use bookflow_backend::geographic::{
    GeographicLocality, GeographicProvince, LocalityId, ProvinceId,
};
use bookflow_backend::{
    auth::{AuthConfig, JwksProvider},
    config::Config,
    georef_operational_cli::{self, OperationalFailure, OperationalOutcome, OperationalRequest},
    identity::PostgresIdentityRepository,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{collections::HashMap, path::Path, sync::Arc};
use uuid::Uuid;

const APPROVED_TARGET: &str = "bookflow-demo";
const APPROVED_SNAPSHOT: &str = "georef-v2.0-2026-12-16";
const USAGE: &str = "usage: bookflow-georef provision <plan|apply|reconcile> --target bookflow-demo --snapshot georef-v2.0-2026-12-16 [--confirm-target bookflow-demo --confirm-snapshot georef-v2.0-2026-12-16 | --attempt-id UUID]";

#[derive(Debug, PartialEq, Eq)]
enum ProvisionCommand {
    Plan,
    Apply,
    Reconcile(Uuid),
}

fn parse_provision(args: &[String]) -> Result<ProvisionCommand, &'static str> {
    if args.len() == 2 && args[1] == "--help" {
        return Err(USAGE);
    }
    if args.len() < 6 || args.first().map(String::as_str) != Some("provision") {
        return Err(USAGE);
    }
    let mut target = None;
    let mut snapshot = None;
    let mut confirmed_target = None;
    let mut confirmed_snapshot = None;
    let mut attempt = None;
    let mut index = 2;
    while index < args.len() {
        if index + 1 >= args.len() {
            return Err(USAGE);
        }
        let slot = match args[index].as_str() {
            "--target" => &mut target,
            "--snapshot" => &mut snapshot,
            "--confirm-target" => &mut confirmed_target,
            "--confirm-snapshot" => &mut confirmed_snapshot,
            "--attempt-id" => &mut attempt,
            _ => return Err(USAGE),
        };
        if slot.replace(args[index + 1].clone()).is_some() {
            return Err(USAGE);
        }
        index += 2;
    }
    if target.as_deref() != Some(APPROVED_TARGET) || snapshot.as_deref() != Some(APPROVED_SNAPSHOT)
    {
        return Err(USAGE);
    }
    match args[1].as_str() {
        "plan"
            if confirmed_target.is_none() && confirmed_snapshot.is_none() && attempt.is_none() =>
        {
            Ok(ProvisionCommand::Plan)
        }
        "apply"
            if confirmed_target.as_deref() == Some(APPROVED_TARGET)
                && confirmed_snapshot.as_deref() == Some(APPROVED_SNAPSHOT)
                && attempt.is_none() =>
        {
            Ok(ProvisionCommand::Apply)
        }
        "reconcile" if confirmed_target.is_none() && confirmed_snapshot.is_none() => {
            let id = attempt.ok_or(USAGE)?.parse::<Uuid>().map_err(|_| USAGE)?;
            if id.is_nil() {
                return Err(USAGE);
            }
            Ok(ProvisionCommand::Reconcile(id))
        }
        _ => Err(USAGE),
    }
}

fn supported_help(args: &[String]) -> bool {
    (args.len() == 2 && args[0] == "provision" && args[1] == "--help")
        || (args.len() == 3
            && args[0] == "provision"
            && matches!(args[1].as_str(), "plan" | "apply" | "reconcile")
            && args[2] == "--help")
}

fn exit_code(result: &Result<OperationalOutcome, OperationalFailure>) -> i32 {
    match result {
        Ok(
            OperationalOutcome::PlanValidated { .. }
            | OperationalOutcome::AdmissionCommitted
            | OperationalOutcome::AdmissionNoOp
            | OperationalOutcome::RecoveryCommitted
            | OperationalOutcome::RecoveryNoOp
            | OperationalOutcome::RecoveryNotCommitted,
        ) => 0,
        Ok(OperationalOutcome::RecoveryInconclusive) | Err(OperationalFailure::Inconclusive) => 4,
        Err(
            OperationalFailure::InvalidInput
            | OperationalFailure::Evidence
            | OperationalFailure::Target,
        ) => 2,
        Err(OperationalFailure::Authentication | OperationalFailure::Authorization) => 3,
        Err(
            OperationalFailure::IssuanceUnresolved
            | OperationalFailure::ConsumptionUncertain { .. }
            | OperationalFailure::DispatchUncertain { .. }
            | OperationalFailure::ReconciliationUncertain { .. },
        ) => 5,
        Err(OperationalFailure::Technical) => 6,
    }
}

fn failure_message(error: &OperationalFailure) -> String {
    match error {
        OperationalFailure::ConsumptionUncertain { attempt_id } =>
            format!("outcome=consumption_uncertain attempt_id={attempt_id}; obtain authorized ledger-state review; do not reconcile or redispatch automatically"),
        OperationalFailure::DispatchUncertain { attempt_id } =>
            format!("outcome=dispatch_uncertain attempt_id={attempt_id}; run provision reconcile with fresh authentication"),
        OperationalFailure::ReconciliationUncertain { attempt_id } =>
            format!("outcome=reconciliation_uncertain attempt_id={attempt_id}; retain identifier and initiate a separate authenticated observation"),
        OperationalFailure::IssuanceUnresolved =>
            "outcome=issuance_unresolved; no confirmed attempt identifier is available; stop and obtain authorized ledger review before any new apply".into(),
        OperationalFailure::InvalidInput => "outcome=invalid_input".into(),
        OperationalFailure::Evidence => "outcome=invalid_evidence".into(),
        OperationalFailure::Target => "outcome=invalid_target".into(),
        OperationalFailure::Authentication => "outcome=authentication_rejected".into(),
        OperationalFailure::Authorization => "outcome=authorization_rejected".into(),
        OperationalFailure::Inconclusive => "outcome=inconclusive".into(),
        OperationalFailure::Technical => "outcome=technical_failure".into(),
    }
}

async fn run_provision(args: &[String]) -> i32 {
    if supported_help(args) {
        println!("{USAGE}");
        return 0;
    }
    let command = match parse_provision(args) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let database_url = match std::env::var("DATABASE_URL") {
        Ok(url) => url,
        Err(_) => {
            eprintln!("approved target configuration unavailable");
            return 6;
        }
    };
    let root = std::env::var("BOOKFLOW_GEOREF_DIR").unwrap_or_else(|_| "data/georef".into());
    let pool = match PgPoolOptions::new()
        .max_connections(3)
        .connect(&database_url)
        .await
    {
        Ok(pool) => pool,
        Err(_) => {
            eprintln!("approved target connection unavailable");
            return 6;
        }
    };
    let request = OperationalRequest {
        pool: &pool,
        root: Path::new(&root),
        alias: APPROVED_TARGET,
        snapshot: APPROVED_SNAPSHOT,
        database_url: &database_url,
    };
    let result = if matches!(command, ProvisionCommand::Plan) {
        georef_operational_cli::plan(
            &pool,
            Path::new(&root),
            APPROVED_TARGET,
            APPROVED_SNAPSHOT,
            &database_url,
        )
        .await
    } else {
        let config = match Config::from_env() {
            Ok(config) => config,
            Err(_) => {
                eprintln!("required authentication configuration is unavailable");
                return 6;
            }
        };
        let provider = match JwksProvider::new(
            config.auth_discovery_url.clone(),
            config.auth_issuer.clone(),
            config.auth_allow_http,
            config.auth_allowed_jwks_origin.clone(),
        ) {
            Ok(provider) => provider,
            Err(_) => {
                eprintln!("authentication configuration is invalid");
                return 6;
            }
        };
        let auth = AuthConfig {
            keys: Arc::new(HashMap::new()),
            issuer: config.auth_issuer,
            audience: config.auth_audience,
            discovery_url: config.auth_discovery_url,
            provider: Some(Arc::new(provider)),
            auth_allow_http: config.auth_allow_http,
            auth_allowed_jwks_origin: config.auth_allowed_jwks_origin,
        };
        let identities = PostgresIdentityRepository::new(pool.clone());
        let display = |url: &str| println!("Open in a host browser: {url}");
        match command {
            ProvisionCommand::Apply => {
                georef_operational_cli::apply(&request, &auth, &identities, display, |id| {
                    println!("attempt_id={id}")
                })
                .await
            }
            ProvisionCommand::Reconcile(id) => {
                georef_operational_cli::reconcile(&request, id, &auth, &identities, display).await
            }
            ProvisionCommand::Plan => unreachable!(),
        }
    };
    match &result {
        Ok(OperationalOutcome::PlanValidated {
            active_snapshot_id,
            maximum_sequence,
        }) => println!(
            "outcome=PlanValidated target={APPROVED_TARGET} snapshot={APPROVED_SNAPSHOT} schema=1 artifacts=validated provinces=24 localities=4028 active_snapshot={active_snapshot_id:?} maximum_sequence={maximum_sequence:?} authorization=none"
        ),
        Ok(outcome) => println!("outcome={outcome:?}"),
        Err(error) => eprintln!("{}", failure_message(error)),
    }
    exit_code(&result)
}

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
    if args.first().map(String::as_str) == Some("provision") {
        std::process::exit(run_provision(&args).await);
    }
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
    fn provision_commands_require_exact_arguments_and_confirmation() {
        use super::{APPROVED_SNAPSHOT, ProvisionCommand, parse_provision};
        let base = [
            "provision",
            "plan",
            "--target",
            "bookflow-demo",
            "--snapshot",
            APPROVED_SNAPSHOT,
        ];
        let args = |items: &[&str]| {
            items
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(parse_provision(&args(&base)), Ok(ProvisionCommand::Plan));
        let mut apply = base;
        apply[1] = "apply";
        assert!(parse_provision(&args(&apply)).is_err());
        let mut confirmed = args(&apply);
        confirmed.extend(args(&[
            "--confirm-target",
            "bookflow-demo",
            "--confirm-snapshot",
            APPROVED_SNAPSHOT,
        ]));
        assert_eq!(parse_provision(&confirmed), Ok(ProvisionCommand::Apply));
        confirmed[7] = "other".into();
        assert!(parse_provision(&confirmed).is_err());
        let mut duplicate = args(&base);
        duplicate.extend(args(&["--target", "bookflow-demo"]));
        assert!(parse_provision(&duplicate).is_err());
        let mut unknown = args(&base);
        unknown.extend(args(&["--yes", "true"]));
        assert!(parse_provision(&unknown).is_err());
        let mut conflicting = args(&base);
        conflicting.extend(args(&[
            "--attempt-id",
            "f6a94fbf-78f2-4dfb-bb0a-aa1904bfed6c",
        ]));
        assert!(parse_provision(&conflicting).is_err());
        let mut reconcile = args(&base);
        reconcile[1] = "reconcile".into();
        reconcile.extend(args(&[
            "--attempt-id",
            "f6a94fbf-78f2-4dfb-bb0a-aa1904bfed6c",
        ]));
        assert!(matches!(
            parse_provision(&reconcile),
            Ok(ProvisionCommand::Reconcile(_))
        ));
        reconcile[7] = "not-a-uuid".into();
        assert!(parse_provision(&reconcile).is_err());
        reconcile[7] = uuid::Uuid::nil().to_string();
        assert!(parse_provision(&reconcile).is_err());
        assert!(parse_provision(&args(&["provision", "unknown"])).is_err());
        assert!(
            parse_provision(&args(&[
                "provision",
                "plan",
                "--target",
                "other",
                "--snapshot",
                APPROVED_SNAPSHOT
            ]))
            .is_err()
        );
    }

    #[test]
    fn help_is_only_successful_for_supported_subcommands() {
        use super::supported_help;
        let arguments = |items: &[&str]| {
            items
                .iter()
                .map(|item| (*item).to_owned())
                .collect::<Vec<_>>()
        };
        for items in [
            vec!["provision", "--help"],
            vec!["provision", "plan", "--help"],
            vec!["provision", "apply", "--help"],
            vec!["provision", "reconcile", "--help"],
        ] {
            assert!(supported_help(&arguments(&items)));
        }
        assert!(!supported_help(&arguments(&[
            "provision",
            "unknown",
            "--help"
        ])));
        assert!(!supported_help(&arguments(&[
            "provision",
            "apply",
            "--help",
            "--target",
            "bookflow-demo"
        ])));
    }

    #[test]
    fn provision_exit_statuses_are_distinct() {
        use super::{OperationalFailure, OperationalOutcome, exit_code};
        assert_eq!(
            exit_code(&Ok(OperationalOutcome::PlanValidated {
                active_snapshot_id: None,
                maximum_sequence: None
            })),
            0
        );
        assert_eq!(exit_code(&Ok(OperationalOutcome::AdmissionNoOp)), 0);
        assert_eq!(exit_code(&Ok(OperationalOutcome::RecoveryInconclusive)), 4);
        assert_eq!(exit_code(&Err(OperationalFailure::Authentication)), 3);
        assert_eq!(exit_code(&Err(OperationalFailure::Evidence)), 2);
        assert_eq!(
            exit_code(&Err(OperationalFailure::DispatchUncertain {
                attempt_id: uuid::Uuid::new_v4()
            })),
            5
        );
        assert_eq!(exit_code(&Err(OperationalFailure::Technical)), 6);
        assert_eq!(exit_code(&Err(OperationalFailure::IssuanceUnresolved)), 5);
    }

    #[test]
    fn operational_diagnostics_never_echo_sensitive_values() {
        use super::{OperationalFailure, failure_message};
        let sentinel_values = [
            "access-token-sentinel",
            "refresh-token-sentinel",
            "authorization-code-sentinel",
            "pkce-verifier-sentinel",
            "database-password-sentinel",
            "postgres://bookflow:database-password-sentinel@database/bookflow",
        ];
        let errors = [
            OperationalFailure::Authentication,
            OperationalFailure::Authorization,
            OperationalFailure::Evidence,
            OperationalFailure::Target,
            OperationalFailure::IssuanceUnresolved,
            OperationalFailure::Technical,
            OperationalFailure::DispatchUncertain {
                attempt_id: uuid::Uuid::new_v4(),
            },
        ];
        for error in errors {
            let emitted = failure_message(&error);
            for sensitive in sentinel_values {
                assert!(!emitted.contains(sensitive));
            }
        }
    }

    #[test]
    fn all_d20_uncertainty_variants_have_exit_code_five_and_phase_diagnostics() {
        use super::{OperationalFailure, exit_code, failure_message};
        let id = uuid::Uuid::new_v4();
        let cases = [
            (
                OperationalFailure::IssuanceUnresolved,
                "issuance_unresolved",
            ),
            (
                OperationalFailure::ConsumptionUncertain { attempt_id: id },
                "consumption_uncertain",
            ),
            (
                OperationalFailure::DispatchUncertain { attempt_id: id },
                "dispatch_uncertain",
            ),
            (
                OperationalFailure::ReconciliationUncertain { attempt_id: id },
                "reconciliation_uncertain",
            ),
        ];
        for (error, diagnostic) in cases {
            assert_eq!(exit_code(&Err(error)), 5);
            assert!(failure_message(&error).contains(diagnostic));
        }
        let consumption =
            failure_message(&OperationalFailure::ConsumptionUncertain { attempt_id: id });
        assert!(!consumption.contains("run provision reconcile"));
        assert!(
            failure_message(&OperationalFailure::DispatchUncertain { attempt_id: id })
                .contains("run provision reconcile")
        );
    }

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
