use bookflow_backend::geographic::{
    GeographicLocality, GeographicProvince, LocalityId, ProvinceId,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, postgres::PgPoolOptions};

#[derive(Debug, Deserialize)]
struct Manifest {
    snapshot_id: String,
    schema_version: u32,
    normalized_sha256: Hashes,
    record_counts: Counts,
}
#[derive(Debug, Deserialize)]
struct Hashes {
    provinces_json: String,
    localities_json: String,
}
#[derive(Debug, Deserialize)]
struct Counts {
    provinces: usize,
    localities: usize,
}
#[derive(Debug, Deserialize)]
struct ProvinceRecord {
    id: String,
    name: String,
}
#[derive(Debug, Deserialize)]
struct LocalityRecord {
    id: String,
    province_id: String,
    name: String,
    department_id: Option<String>,
    department_name: Option<String>,
    category: String,
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 1 || args[0] != "import" {
        return Err("usage: bookflow-georef import".into());
    }
    import_authorization_guard()?;
    let root =
        std::env::var("BOOKFLOW_GEOREF_DIR").unwrap_or_else(|_| "backend/data/georef".into());
    let manifest: Manifest = read_json(&format!("{root}/manifest.json"))?;
    let provinces_bytes =
        std::fs::read(format!("{root}/provinces.json")).map_err(|e| e.to_string())?;
    let localities_bytes =
        std::fs::read(format!("{root}/localities.json")).map_err(|e| e.to_string())?;
    if sha256_hex(&provinces_bytes) != manifest.normalized_sha256.provinces_json
        || sha256_hex(&localities_bytes) != manifest.normalized_sha256.localities_json
    {
        return Err("normalized snapshot checksum mismatch".into());
    }
    let province_records: Vec<ProvinceRecord> =
        serde_json::from_slice(&provinces_bytes).map_err(|e| e.to_string())?;
    let locality_records: Vec<LocalityRecord> =
        serde_json::from_slice(&localities_bytes).map_err(|e| e.to_string())?;
    let provinces: Vec<GeographicProvince> = province_records
        .into_iter()
        .map(|r| {
            GeographicProvince::try_new(
                ProvinceId::try_new(r.id).map_err(|e| e.to_string())?,
                r.name,
            )
            .map_err(|e| e.to_string())
        })
        .collect::<Result<_, _>>()?;
    let localities: Vec<GeographicLocality> = locality_records
        .into_iter()
        .map(|r| {
            GeographicLocality::try_new(
                LocalityId::try_new(r.id).map_err(|e| e.to_string())?,
                ProvinceId::try_new(r.province_id).map_err(|e| e.to_string())?,
                r.name,
                r.department_id,
                r.department_name,
                r.category,
                true,
            )
            .map_err(|e| e.to_string())
        })
        .collect::<Result<_, _>>()?;
    if manifest.schema_version != 1
        || provinces.len() != manifest.record_counts.provinces
        || localities.len() != manifest.record_counts.localities
    {
        return Err("manifest record validation failed".into());
    }
    validate(&provinces, &localities)?;
    let url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set".to_owned())?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .map_err(|e| e.to_string())?;
    import_snapshot(&pool, &manifest, &provinces, &localities).await
}

fn import_authorization_guard() -> Result<(), String> {
    Err("Georef imports are disabled until T-007 transactional orchestration is approved".into())
}

fn sha256_hex(input: &[u8]) -> String {
    Sha256::digest(input)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn read_json<T: for<'a> Deserialize<'a>>(path: &str) -> Result<T, String> {
    serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

fn validate(
    provinces: &[GeographicProvince],
    localities: &[GeographicLocality],
) -> Result<(), String> {
    let mut province_ids = std::collections::HashSet::new();
    for item in provinces {
        if !province_ids.insert(item.id().as_str()) {
            return Err("duplicate province identifier".into());
        }
    }
    let mut locality_ids = std::collections::HashSet::new();
    for item in localities {
        if !locality_ids.insert(item.id().as_str()) {
            return Err("duplicate locality identifier".into());
        }
        if !province_ids.contains(item.province_id().as_str()) {
            return Err(format!("unknown province reference {}", item.province_id()));
        }
    }
    Ok(())
}

async fn import_snapshot(
    pool: &PgPool,
    manifest: &Manifest,
    provinces: &[GeographicProvince],
    localities: &[GeographicLocality],
) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('bookflow.georef.import'))")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let existing = sqlx::query(
        "SELECT provinces_sha256, localities_sha256 FROM georef_snapshots WHERE snapshot_id=$1",
    )
    .bind(&manifest.snapshot_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    if let Some(row) = existing {
        let p: String = sqlx::Row::try_get(&row, "provinces_sha256").map_err(|e| e.to_string())?;
        let l: String = sqlx::Row::try_get(&row, "localities_sha256").map_err(|e| e.to_string())?;
        if p != manifest.normalized_sha256.provinces_json
            || l != manifest.normalized_sha256.localities_json
        {
            return Err("snapshot ID conflicts with accepted checksums".into());
        }
        return Ok(());
    }
    let mut inserted = 0usize;
    let mut unchanged = 0usize;
    for item in provinces {
        let result = sqlx::query("INSERT INTO geographic_provinces (id,name,source,snapshot_version) VALUES ($1,$2,'georef',$3) ON CONFLICT (id) DO UPDATE SET name=EXCLUDED.name,source=EXCLUDED.source,snapshot_version=EXCLUDED.snapshot_version WHERE geographic_provinces.name IS DISTINCT FROM EXCLUDED.name OR geographic_provinces.snapshot_version IS DISTINCT FROM EXCLUDED.snapshot_version").bind(item.id().as_str()).bind(item.name()).bind(&manifest.snapshot_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
        if result.rows_affected() == 0 {
            unchanged += 1;
        } else {
            inserted += 1;
        }
    }
    for item in localities {
        sqlx::query("INSERT INTO geographic_localities (id,province_id,name,department_id,department_name,category,source,snapshot_version,available) VALUES ($1,$2,$3,$4,$5,$6,'georef',$7,TRUE) ON CONFLICT (id) DO UPDATE SET province_id=EXCLUDED.province_id,name=EXCLUDED.name,department_id=EXCLUDED.department_id,department_name=EXCLUDED.department_name,category=EXCLUDED.category,source=EXCLUDED.source,snapshot_version=EXCLUDED.snapshot_version,available=TRUE").bind(item.id().as_str()).bind(item.province_id().as_str()).bind(item.name()).bind(item.department_id()).bind(item.department_name()).bind(item.category()).bind(&manifest.snapshot_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }
    sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, provinces_sha256, localities_sha256) VALUES ($1,$2,$3,$4)").bind(&manifest.snapshot_id).bind(manifest.schema_version as i32).bind(&manifest.normalized_sha256.provinces_json).bind(&manifest.normalized_sha256.localities_json).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    println!(
        "snapshot={} provinces_changed={inserted} unchanged={unchanged} localities={}",
        manifest.snapshot_id,
        localities.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn operational_import_is_fail_closed_until_t007() {
        assert_eq!(
            super::import_authorization_guard().unwrap_err(),
            "Georef imports are disabled until T-007 transactional orchestration is approved"
        );
    }

    #[test]
    fn sha256_known_answer_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }
    #[test]
    fn normalized_artifact_hashes_match_approved_identity() {
        let provinces = std::fs::read("data/georef/provinces.json").unwrap();
        let localities = std::fs::read("data/georef/localities.json").unwrap();
        assert_eq!(
            sha256_hex(&provinces),
            "c774bbad458f88bd6c6ae363f19252f63f101605f6c218488d8cea30f94fb199"
        );
        assert_eq!(
            sha256_hex(&localities),
            "c0b40ab493b4220fc450038a3f108e706a1fda3b71fcc16b6919ab8608994242"
        );
    }
}
