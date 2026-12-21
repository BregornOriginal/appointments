use super::*;
use crate::georef_acquisition::{
    AcquisitionPolicy, EvidencePackage, ProvenanceDocument, canonical_evidence_digest,
};
use crate::georef_normalization::{NORMALIZATION_POLICY_ID, normalize_raw};
use crate::georef_validation::{
    LocalityDto, ProvinceDto, RawHashesDto, parse_manifest, sha256_hex,
};
use std::time::{SystemTime, UNIX_EPOCH};

fn root() -> PathBuf {
    std::env::temp_dir().join(format!(
        "bookflow-georef-storage-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn valid_package() -> (BTreeMap<String, Vec<u8>>, String, AcquisitionPolicy) {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let mut manifest = parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap();
    manifest.raw_sha256 = Some(RawHashesDto {
        provincias_json: sha256_hex(provinces),
        localidades_json: sha256_hex(localities),
    });
    let manifest_json = serde_json::json!({
        "snapshot_id": manifest.snapshot_id,
        "schema_version": manifest.schema_version,
        "retrieved_at": manifest.retrieved_at,
        "source": manifest.source,
        "source_urls": manifest.source_urls,
        "raw_sha256": manifest.raw_sha256.as_ref().map(|raw| serde_json::json!({
            "provincias_json": raw.provincias_json,
            "localidades_json": raw.localidades_json
        })),
        "normalized_sha256": {
            "provinces_json": manifest.normalized_sha256.provinces_json,
            "localities_json": manifest.normalized_sha256.localities_json
        },
        "record_counts": {
            "provinces": manifest.record_counts.provinces,
            "localities": manifest.record_counts.localities
        },
        "transformation": manifest.transformation,
        "license": manifest.license,
        "attribution": manifest.attribution,
        "modified": manifest.modified
    });
    let mut provenance = ProvenanceDocument {
        provenance_schema_version: 1,
        evidence_id: None,
        snapshot_id: manifest.snapshot_id.clone(),
        schema_version: manifest.schema_version,
        normalized_provinces_sha256: manifest.normalized_sha256.provinces_json.clone(),
        normalized_localities_sha256: manifest.normalized_sha256.localities_json.clone(),
        raw_provinces_sha256: manifest
            .raw_sha256
            .as_ref()
            .unwrap()
            .provincias_json
            .clone(),
        raw_localities_sha256: manifest
            .raw_sha256
            .as_ref()
            .unwrap()
            .localidades_json
            .clone(),
        producer_id: "approved-option-a-producer".into(),
        provinces_url_chain: vec![
            "https://apis.datos.gob.ar/georef/api/v2.0/provincias.json".into(),
        ],
        localities_url_chain: vec![
            "https://apis.datos.gob.ar/georef/api/v2.0/localidades.json".into(),
        ],
        tls_verified: true,
        retrieved_at: "2026-12-17T01:08:11Z".into(),
        transformation_policy_id: "t005-normalization-v1".into(),
        publisher_signature: None,
        canonical_evidence_sha256: None,
    };
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    entries.insert(RAW_PROVINCES_ENTRY.into(), provinces.to_vec());
    entries.insert(RAW_LOCALITIES_ENTRY.into(), localities.to_vec());
    entries.insert(NORMALIZED_PROVINCES_ENTRY.into(), provinces.to_vec());
    entries.insert(NORMALIZED_LOCALITIES_ENTRY.into(), localities.to_vec());
    entries.insert(
        MANIFEST_ENTRY.into(),
        serde_json::to_vec(&manifest_json).unwrap(),
    );
    entries.insert(
        PROVENANCE_ENTRY.into(),
        serde_json::to_vec(&provenance).unwrap(),
    );
    let borrowed = entries
        .iter()
        .map(|(name, bytes)| (name.clone(), bytes.as_slice()))
        .collect();
    let digest =
        canonical_evidence_digest(&manifest, &EvidencePackage::new(borrowed), &provenance).unwrap();
    provenance.evidence_id = Some(digest.clone());
    entries.insert(
        PROVENANCE_ENTRY.into(),
        serde_json::to_vec(&provenance).unwrap(),
    );
    (entries, digest, AcquisitionPolicy::approved_initial())
}

fn changed_package() -> (BTreeMap<String, Vec<u8>>, String) {
    let (mut entries, _, _) = valid_package();
    let mut normalized: serde_json::Value =
        serde_json::from_slice(&entries[NORMALIZED_PROVINCES_ENTRY]).unwrap();
    normalized[0]["name"] = serde_json::Value::String("Buenos Aires (quarantine)".into());
    let normalized_bytes = serde_json::to_vec(&normalized).unwrap();
    entries.insert(NORMALIZED_PROVINCES_ENTRY.into(), normalized_bytes);

    let mut manifest: serde_json::Value = serde_json::from_slice(&entries[MANIFEST_ENTRY]).unwrap();
    manifest["normalized_sha256"]["provinces_json"] =
        serde_json::Value::String(sha256_hex(&entries[NORMALIZED_PROVINCES_ENTRY]));
    entries.insert(
        MANIFEST_ENTRY.into(),
        serde_json::to_vec(&manifest).unwrap(),
    );

    let mut provenance: ProvenanceDocument =
        serde_json::from_slice(&entries[PROVENANCE_ENTRY]).unwrap();
    provenance.normalized_provinces_sha256 = manifest["normalized_sha256"]["provinces_json"]
        .as_str()
        .unwrap()
        .into();
    provenance.evidence_id = None;
    provenance.canonical_evidence_sha256 = None;
    entries.insert(
        PROVENANCE_ENTRY.into(),
        serde_json::to_vec(&provenance).unwrap(),
    );
    let manifest = parse_manifest(&entries[MANIFEST_ENTRY]).unwrap();
    let borrowed = entries
        .iter()
        .map(|(name, bytes)| (name.clone(), bytes.as_slice()))
        .collect();
    let digest =
        canonical_evidence_digest(&manifest, &EvidencePackage::new(borrowed), &provenance).unwrap();
    provenance.evidence_id = Some(digest.clone());
    provenance.canonical_evidence_sha256 = Some(digest.clone());
    entries.insert(
        PROVENANCE_ENTRY.into(),
        serde_json::to_vec(&provenance).unwrap(),
    );
    (entries, digest)
}

fn fixture_workflow_package(
    raw_provinces: &[u8],
    raw_localities: &[u8],
    normalized_provinces: &[u8],
    normalized_localities: &[u8],
) -> (BTreeMap<String, Vec<u8>>, String) {
    let mut manifest: serde_json::Value =
        serde_json::from_slice(include_bytes!("../data/georef/manifest.json")).unwrap();
    manifest["raw_sha256"]["provincias_json"] =
        serde_json::Value::String(sha256_hex(raw_provinces));
    manifest["raw_sha256"]["localidades_json"] =
        serde_json::Value::String(sha256_hex(raw_localities));
    manifest["normalized_sha256"]["provinces_json"] =
        serde_json::Value::String(sha256_hex(normalized_provinces));
    manifest["normalized_sha256"]["localities_json"] =
        serde_json::Value::String(sha256_hex(normalized_localities));
    manifest["transformation"] = serde_json::Value::String(NORMALIZATION_POLICY_ID.into());
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::from([
        (RAW_PROVINCES_ENTRY.into(), raw_provinces.to_vec()),
        (RAW_LOCALITIES_ENTRY.into(), raw_localities.to_vec()),
        (
            NORMALIZED_PROVINCES_ENTRY.into(),
            normalized_provinces.to_vec(),
        ),
        (
            NORMALIZED_LOCALITIES_ENTRY.into(),
            normalized_localities.to_vec(),
        ),
        (
            MANIFEST_ENTRY.into(),
            serde_json::to_vec(&manifest).unwrap(),
        ),
    ]);
    let baseline_entries = valid_package().0;
    let mut provenance: ProvenanceDocument =
        serde_json::from_slice(&baseline_entries[PROVENANCE_ENTRY]).unwrap();
    provenance.evidence_id = None;
    provenance.canonical_evidence_sha256 = None;
    provenance.transformation_policy_id = NORMALIZATION_POLICY_ID.into();
    let parsed_manifest = parse_manifest(&entries[MANIFEST_ENTRY]).unwrap();
    provenance.snapshot_id = parsed_manifest.snapshot_id.clone();
    provenance.schema_version = parsed_manifest.schema_version;
    provenance.raw_provinces_sha256 = sha256_hex(raw_provinces);
    provenance.raw_localities_sha256 = sha256_hex(raw_localities);
    provenance.normalized_provinces_sha256 = sha256_hex(normalized_provinces);
    provenance.normalized_localities_sha256 = sha256_hex(normalized_localities);
    entries.insert(
        PROVENANCE_ENTRY.into(),
        serde_json::to_vec(&provenance).unwrap(),
    );
    let borrowed = entries
        .iter()
        .map(|(name, bytes)| (name.clone(), bytes.as_slice()))
        .collect();
    let digest = canonical_evidence_digest(
        &parsed_manifest,
        &EvidencePackage::new(borrowed),
        &provenance,
    )
    .unwrap();
    provenance.evidence_id = Some(digest.clone());
    provenance.canonical_evidence_sha256 = Some(digest.clone());
    entries.insert(
        PROVENANCE_ENTRY.into(),
        serde_json::to_vec(&provenance).unwrap(),
    );
    (entries, digest)
}

#[test]
fn validated_package_is_published_atomically_and_collision_preserves_existing_evidence() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity, policy) = valid_package();
    let published = storage.publish(&identity, &entries, &policy).unwrap();
    assert!(published.path().is_dir());
    let original = std::fs::read(published.path().join(PROVENANCE_ENTRY)).unwrap();
    assert!(matches!(
        storage.publish(&identity, &entries, &policy),
        Err(StorageFailure::Collision(_))
    ));
    assert_eq!(
        std::fs::read(published.path().join(PROVENANCE_ENTRY)).unwrap(),
        original
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn incomplete_unsafe_and_malformed_packages_are_rejected_without_publication() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (valid, identity, policy) = valid_package();
    let mut incomplete = valid.clone();
    incomplete.remove(PROVENANCE_ENTRY);
    assert!(matches!(
        storage.publish(&identity, &incomplete, &policy),
        Err(StorageFailure::Incomplete(entry)) if entry == PROVENANCE_ENTRY
    ));
    let mut unsafe_entries = valid.clone();
    unsafe_entries.insert("../escape".into(), b"no".into());
    assert!(matches!(
        storage.publish(&identity, &unsafe_entries, &policy),
        Err(StorageFailure::Path(_))
    ));
    let mut malformed = valid.clone();
    malformed.insert(MANIFEST_ENTRY.into(), b"{}".into());
    assert!(matches!(
        storage.publish(&identity, &malformed, &policy),
        Err(StorageFailure::ContentInvalid(_))
    ));
    assert!(!root.join(&identity).exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn staged_artifact_substitution_and_identity_mismatch_are_rejected() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (mut entries, identity, policy) = valid_package();
    entries.insert(RAW_PROVINCES_ENTRY.into(), b"substituted".into());
    assert!(matches!(
        storage.publish(&identity, &entries, &policy),
        Err(StorageFailure::ContentInvalid(_))
    ));
    let (valid, _, _) = valid_package();
    assert!(matches!(
        storage.publish(&"0".repeat(64), &valid, &policy),
        Err(StorageFailure::IdentityMismatch(_))
    ));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn completed_write_then_staged_substitution_is_rejected_before_publication() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity, policy) = valid_package();
    assert!(matches!(
        storage.publish_with_staged_substitution(&identity, &entries, &policy),
        Err(StorageFailure::ContentInvalid(_))
    ));
    assert!(!root.join(&identity).exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn completed_write_then_unexpected_staged_entry_is_rejected_before_publication() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity, policy) = valid_package();
    assert!(matches!(
        storage.publish_with_staged_unexpected_entry(&identity, &entries, &policy),
        Err(StorageFailure::Path(_))
    ));
    assert!(!root.join(&identity).exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn changed_content_is_quarantined_without_touching_accepted_publication() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity, policy) = valid_package();
    let accepted = storage.publish(&identity, &entries, &policy).unwrap();
    let accepted_manifest = std::fs::read(accepted.path().join(MANIFEST_ENTRY)).unwrap();
    let (entries, quarantine_id) = changed_package();
    assert_ne!(quarantine_id, identity);
    let quarantined = storage.quarantine(&quarantine_id, &entries).unwrap();
    assert!(quarantined.path().is_dir());
    assert_eq!(
        std::fs::read(accepted.path().join(MANIFEST_ENTRY)).unwrap(),
        accepted_manifest
    );
    assert!(root.join("quarantine").join(&quarantine_id).is_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn local_fixture_workflow_normalizes_verifies_and_quarantines_without_baseline_change() {
    let baseline_provinces: Vec<ProvinceDto> =
        serde_json::from_slice(include_bytes!("../data/georef/provinces.json")).unwrap();
    let baseline_localities: Vec<LocalityDto> =
        serde_json::from_slice(include_bytes!("../data/georef/localities.json")).unwrap();
    let raw_provinces = serde_json::to_vec(
        &baseline_provinces
            .iter()
            .map(|province| {
                serde_json::json!({
                    "id": province.id,
                    "nombre": province.name,
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let raw_localities = serde_json::to_vec(
        &baseline_localities
            .iter()
            .map(|locality| {
                let department = match (&locality.department_id, &locality.department_name) {
                    (Some(id), Some(name)) => serde_json::json!({"id": id, "nombre": name}),
                    (None, None) => serde_json::Value::Null,
                    _ => unreachable!("accepted baseline has no partial department pair"),
                };
                serde_json::json!({
                    "id": locality.id,
                    "nombre": locality.name,
                    "provincia": {"id": locality.province_id},
                    "departamento": department,
                    "categoria": locality.category,
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let first = normalize_raw(&raw_provinces, &raw_localities).unwrap();
    let second = normalize_raw(&raw_provinces, &raw_localities).unwrap();
    assert_eq!(first, second);
    let (entries, identity) = fixture_workflow_package(
        &raw_provinces,
        &raw_localities,
        &first.provinces.bytes,
        &first.localities.bytes,
    );
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let policy = AcquisitionPolicy::approved_initial();
    assert!(matches!(
        storage.publish(&identity, &entries, &policy),
        Err(StorageFailure::ContentInvalid(_))
    ));
    let quarantined = storage.quarantine(&identity, &entries).unwrap();
    assert_eq!(
        std::fs::read(quarantined.path().join(NORMALIZED_PROVINCES_ENTRY)).unwrap(),
        first.provinces.bytes
    );
    assert!(!root.join(&identity).exists());
    assert_eq!(
        sha256_hex(include_bytes!("../data/georef/provinces.json")),
        "c774bbad458f88bd6c6ae363f19252f63f101605f6c218488d8cea30f94fb199"
    );
    assert_eq!(
        sha256_hex(include_bytes!("../data/georef/localities.json")),
        "c0b40ab493b4220fc450038a3f108e706a1fda3b71fcc16b6919ab8608994242"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn quarantine_rejects_arbitrary_identity_and_inconsistent_hashes() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, _) = changed_package();
    assert!(matches!(
        storage.quarantine(&"a".repeat(64), &entries),
        Err(StorageFailure::IdentityMismatch(_))
    ));
    let mut inconsistent = entries;
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&inconsistent[MANIFEST_ENTRY]).unwrap();
    manifest["normalized_sha256"]["provinces_json"] = serde_json::Value::String("0".repeat(64));
    inconsistent.insert(
        MANIFEST_ENTRY.into(),
        serde_json::to_vec(&manifest).unwrap(),
    );
    assert!(matches!(
        storage.quarantine(&"b".repeat(64), &inconsistent),
        Err(StorageFailure::ContentInvalid(_))
    ));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn quarantine_reopens_staged_entries_and_rejects_substitution() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity) = changed_package();
    assert!(matches!(
        storage.quarantine_with_staged_substitution(&identity, &entries),
        Err(StorageFailure::ContentInvalid(_))
    ));
    assert!(!root.join("quarantine").join(&identity).exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn quarantine_cleanup_rejects_incomplete_package_before_publication() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (mut entries, _, _) = valid_package();
    entries.remove(PROVENANCE_ENTRY);
    assert!(matches!(
        storage.quarantine(&"b".repeat(64), &entries),
        Err(StorageFailure::Incomplete(entry)) if entry == PROVENANCE_ENTRY
    ));
    assert!(!root.join("quarantine").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn persistence_failure_after_writes_cleans_staging_without_publication() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity, policy) = valid_package();
    assert!(matches!(
        storage.publish_with_persistence_failure(&identity, &entries, &policy),
        Err(StorageFailure::Filesystem(message)) if message.contains("test-injected")
    ));
    assert!(!root.join(&identity).exists());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn quarantine_pre_rename_failure_cleans_staging_and_preserves_destination_identity() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity) = changed_package();
    assert!(matches!(
        storage.quarantine_with_persistence_failure(&identity, &entries),
        Err(StorageFailure::Filesystem(message)) if message.contains("test-injected")
    ));
    assert!(!root.join("quarantine").join(&identity).exists());
    assert_eq!(
        std::fs::read_dir(root.join("quarantine")).unwrap().count(),
        0
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn quarantine_post_rename_failure_preserves_path_and_reports_uncertainty() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity) = changed_package();
    let result = storage.quarantine_with_post_rename_failure(&identity, &entries);
    assert!(matches!(
        result,
        Err(StorageFailure::PublishedButUnconfirmed { ref path, cleanup: None, .. })
            if *path == root.join("quarantine").join(&identity).display().to_string()
    ));
    assert!(root.join("quarantine").join(&identity).is_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn post_rename_failure_reports_published_but_unconfirmed_and_preserves_package() {
    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity, policy) = valid_package();
    let result = storage.publish_with_post_rename_failure(&identity, &entries, &policy);
    assert!(matches!(
        result,
        Err(StorageFailure::PublishedButUnconfirmed { .. })
    ));
    assert!(root.join(&identity).is_dir());
    assert_eq!(
        std::fs::read(root.join(&identity).join(MANIFEST_ENTRY)).unwrap(),
        entries[MANIFEST_ENTRY]
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn symlinked_root_and_hard_link_collision_are_rejected_without_overwrite() {
    let real_root = root();
    let link_root = root();
    std::fs::create_dir_all(&real_root).unwrap();
    std::os::unix::fs::symlink(&real_root, &link_root).unwrap();
    assert!(matches!(
        EvidenceStorage::new(&link_root),
        Err(StorageFailure::Path(_))
    ));
    std::fs::remove_file(&link_root).unwrap();
    std::fs::remove_dir_all(&real_root).unwrap();

    let root = root();
    let storage = EvidenceStorage::new(&root).unwrap();
    let (entries, identity, policy) = valid_package();
    let source = root.join("existing-file");
    std::fs::write(&source, b"preserve").unwrap();
    let destination = root.join(&identity);
    std::fs::hard_link(&source, &destination).unwrap();
    assert!(matches!(
        storage.publish(&identity, &entries, &policy),
        Err(StorageFailure::Collision(_))
    ));
    assert_eq!(std::fs::read(&source).unwrap(), b"preserve");
    std::fs::remove_dir_all(root).unwrap();
}
