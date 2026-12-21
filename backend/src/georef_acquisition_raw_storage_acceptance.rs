use super::*;
use crate::georef_acquisition::{AcquisitionPolicy, ArtifactRole};
use crate::georef_acquisition_transport::AcquiredArtifact;
use std::time::{SystemTime, UNIX_EPOCH};

fn root() -> PathBuf {
    std::env::temp_dir().join(format!(
        "bookflow-georef-raw-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn evidence() -> RawAcquisitionEvidence {
    let policy = AcquisitionPolicy::approved_initial();
    let artifacts = [
        artifact(
            ArtifactRole::Provinces,
            "https://apis.datos.gob.ar/georef/api/v2.0/provincias.json",
            b"province raw bytes\n",
        ),
        artifact(
            ArtifactRole::Localities,
            "https://apis.datos.gob.ar/georef/api/v2.0/localidades.json",
            b"locality raw bytes\x00",
        ),
    ];
    evidence_from_artifacts(&artifacts, &policy, 37).unwrap()
}

fn artifact(role: ArtifactRole, url: &str, bytes: &[u8]) -> AcquiredArtifact {
    let sha256 = crate::georef_validation::sha256_hex(bytes);
    AcquiredArtifact {
        role,
        requested_url: url.into(),
        final_url: url.into(),
        redirect_chain: vec![url.into()],
        retrieved_at: "2026-12-20T16:00:00Z".into(),
        status: 200,
        content_type: "application/json".into(),
        content_length: Some(bytes.len() as u64),
        response_headers: BTreeMap::from([
            ("content-type".into(), "application/json".into()),
            ("content-length".into(), bytes.len().to_string()),
        ]),
        bytes: bytes.to_vec(),
        sha256,
    }
}

#[test]
fn complete_raw_evidence_is_retained_byte_for_byte_with_metadata_and_hashes() {
    let root = root();
    let storage = RawEvidenceStorage::new(&root).unwrap();
    let evidence = evidence();
    let published = storage.publish(&evidence).unwrap();
    assert_eq!(
        std::fs::read(published.path().join(RAW_PROVINCES_ENTRY)).unwrap(),
        evidence.provinces
    );
    assert_eq!(
        std::fs::read(published.path().join(RAW_LOCALITIES_ENTRY)).unwrap(),
        evidence.localities
    );
    let metadata: RawAcquisitionMetadata =
        serde_json::from_slice(&std::fs::read(published.path().join(RAW_METADATA_ENTRY)).unwrap())
            .unwrap();
    assert_eq!(metadata.acquisition_elapsed_ms, 37);
    assert_eq!(metadata.provinces.byte_count, evidence.provinces.len());
    assert_eq!(metadata.localities.byte_count, evidence.localities.len());
    assert_eq!(
        metadata.provinces.sha256,
        crate::georef_validation::sha256_hex(&evidence.provinces)
    );
    assert_eq!(published.evidence_id().len(), 64);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn independent_reopen_hash_verification_rejects_staged_substitution() {
    let root = root();
    let storage = RawEvidenceStorage::new(&root).unwrap();
    let evidence = evidence();
    assert!(matches!(
        storage.publish_with_staged_substitution(&evidence),
        Err(RawStorageFailure::Content(_))
    ));
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn collision_preserves_existing_raw_evidence() {
    let root = root();
    let storage = RawEvidenceStorage::new(&root).unwrap();
    let evidence = evidence();
    let first = storage.publish(&evidence).unwrap();
    let original = std::fs::read(first.path().join(RAW_PROVINCES_ENTRY)).unwrap();
    assert!(matches!(
        storage.publish(&evidence),
        Err(RawStorageFailure::Collision(_))
    ));
    assert_eq!(
        std::fs::read(first.path().join(RAW_PROVINCES_ENTRY)).unwrap(),
        original
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn persistence_failure_after_writing_cleans_staging() {
    let root = root();
    let storage = RawEvidenceStorage::new(&root).unwrap();
    assert!(matches!(
        storage.publish_with_persistence_failure(&evidence()),
        Err(RawStorageFailure::Filesystem(message)) if message.contains("test-injected")
    ));
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn post_rename_uncertainty_preserves_path_and_identity() {
    let root = root();
    let storage = RawEvidenceStorage::new(&root).unwrap();
    let evidence = evidence();
    let expected_id = content_identity(
        &evidence.provinces,
        &evidence.localities,
        &serde_json::to_vec(&evidence.metadata).unwrap(),
    );
    let result = storage.publish_with_post_rename_failure(&evidence);
    assert!(matches!(
        result,
        Err(RawStorageFailure::PublishedButUnconfirmed { ref path, .. })
            if *path == root.join(&expected_id).display().to_string()
    ));
    assert!(root.join(&expected_id).is_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn raw_evidence_directories_and_files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let root = root();
    let storage = RawEvidenceStorage::new(&root).unwrap();
    let published = storage.publish(&evidence()).unwrap();
    assert_eq!(
        std::fs::metadata(&root).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        std::fs::metadata(published.path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        std::fs::metadata(published.path().join(RAW_PROVINCES_ENTRY))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn symlinked_root_is_rejected() {
    let real_root = root();
    let link_root = root();
    std::fs::create_dir_all(&real_root).unwrap();
    std::os::unix::fs::symlink(&real_root, &link_root).unwrap();
    assert!(matches!(
        RawEvidenceStorage::new(&link_root),
        Err(RawStorageFailure::Filesystem(_)) | Err(RawStorageFailure::Path(_))
    ));
    std::fs::remove_file(link_root).unwrap();
    std::fs::remove_dir_all(real_root).unwrap();
}
