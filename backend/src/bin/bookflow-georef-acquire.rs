//! Non-importing Georef acquisition preparation entry point.
//!
//! This binary is intentionally a preparation boundary. It does not issue an
//! operational capability, write PostgreSQL, or replace the accepted baseline.

use bookflow_backend::georef_acquisition::AcquisitionPolicy;
use bookflow_backend::georef_acquisition_raw_storage::{
    RawEvidenceStorage, evidence_from_artifacts,
};
use bookflow_backend::georef_acquisition_transport::AcquiredArtifact;
use bookflow_backend::georef_acquisition_transport::HttpsAcquisition;
use std::time::Instant;

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 1 || args[0] != "prepare" {
        return Err("usage: bookflow-georef-acquire prepare".into());
    }
    let policy = AcquisitionPolicy::approved_initial();
    let acquisition = HttpsAcquisition::new(policy).map_err(|error| error.to_string())?;
    let started = Instant::now();
    let artifacts = acquisition
        .acquire()
        .await
        .map_err(|error| error.to_string())?;
    let elapsed_ms = started.elapsed().as_millis();
    let policy = AcquisitionPolicy::approved_initial();
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let evidence_root =
        std::path::PathBuf::from(home).join(".local/share/bookflow/georef-evidence");
    let published = retain_acquired_artifacts(&artifacts, &policy, elapsed_ms, evidence_root)?;
    println!(
        "raw evidence retained path={} evidence_id={} elapsed_ms={}",
        published.path().display(),
        published.evidence_id(),
        elapsed_ms
    );
    Ok(())
}

fn retain_acquired_artifacts(
    artifacts: &[AcquiredArtifact; 2],
    policy: &AcquisitionPolicy,
    elapsed_ms: u128,
    evidence_root: std::path::PathBuf,
) -> Result<bookflow_backend::georef_acquisition_raw_storage::PublishedRawEvidence, String> {
    let evidence = evidence_from_artifacts(artifacts, policy, elapsed_ms)
        .map_err(|error| error.to_string())?;
    let storage = RawEvidenceStorage::new(evidence_root).map_err(|error| error.to_string())?;
    storage
        .publish(&evidence)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bookflow_backend::georef_acquisition::ArtifactRole;
    use std::collections::BTreeMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn command_boundary_retains_synthetic_acquired_artifacts() {
        let root = std::env::temp_dir().join(format!(
            "bookflow-georef-command-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let policy = AcquisitionPolicy::approved_initial();
        let make = |role, url: &str, bytes: &[u8]| AcquiredArtifact {
            role,
            requested_url: url.into(),
            final_url: url.into(),
            redirect_chain: vec![url.into()],
            retrieved_at: "2026-12-20T16:00:00Z".into(),
            status: 200,
            content_type: "application/json".into(),
            content_length: Some(bytes.len() as u64),
            response_headers: BTreeMap::from([("content-type".into(), "application/json".into())]),
            bytes: bytes.to_vec(),
            sha256: bookflow_backend::georef_validation::sha256_hex(bytes),
        };
        let artifacts = [
            make(
                ArtifactRole::Provinces,
                "https://apis.datos.gob.ar/georef/api/v2.0/provincias.json",
                b"{}",
            ),
            make(
                ArtifactRole::Localities,
                "https://apis.datos.gob.ar/georef/api/v2.0/localidades.json",
                b"[]",
            ),
        ];
        let published = retain_acquired_artifacts(&artifacts, &policy, 4, root.clone()).unwrap();
        assert_eq!(
            std::fs::read(published.path().join("raw/provincias.json")).unwrap(),
            b"{}"
        );
        assert_eq!(
            std::fs::read(published.path().join("raw/localidades.json")).unwrap(),
            b"[]"
        );
        assert!(published.path().join("metadata.json").is_file());
        std::fs::remove_dir_all(root).unwrap();
    }
}
