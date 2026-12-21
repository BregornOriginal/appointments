use super::*;
use crate::georef_validation::{ManifestDto, RawHashesDto, parse_manifest, sha256_hex};
use std::collections::BTreeMap;

const RAW_PROVINCES: &str = "raw/provincias.json";
const RAW_LOCALITIES: &str = "raw/localidades.json";
const NORMALIZED_PROVINCES: &str = "normalized/provinces.json";
const NORMALIZED_LOCALITIES: &str = "normalized/localities.json";
const MANIFEST: &str = "manifest.json";
const PROVENANCE: &str = "provenance.json";

fn policy() -> AcquisitionPolicy {
    AcquisitionPolicy::approved_initial()
}

fn valid_manifest(provinces: &[u8], localities: &[u8]) -> ManifestDto {
    let mut manifest = parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap();
    manifest.raw_sha256 = Some(RawHashesDto {
        provincias_json: sha256_hex(provinces),
        localidades_json: sha256_hex(localities),
    });
    manifest
}

fn package_with(
    manifest: ManifestDto,
    provenance: ProvenanceDocument,
    provinces: &[u8],
    localities: &[u8],
) -> EvidencePackage<'static> {
    package_with_artifacts(
        manifest, provenance, provinces, localities, provinces, localities,
    )
}

fn package_with_artifacts(
    manifest: ManifestDto,
    provenance: ProvenanceDocument,
    raw_provinces: &[u8],
    raw_localities: &[u8],
    normalized_provinces: &[u8],
    normalized_localities: &[u8],
) -> EvidencePackage<'static> {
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
    let manifest = Box::leak(
        serde_json::to_vec(&manifest_json)
            .unwrap()
            .into_boxed_slice(),
    );
    let provenance = Box::leak(serde_json::to_vec(&provenance).unwrap().into_boxed_slice());
    let raw_provinces = Box::leak(raw_provinces.to_vec().into_boxed_slice());
    let raw_localities = Box::leak(raw_localities.to_vec().into_boxed_slice());
    let normalized_provinces = Box::leak(normalized_provinces.to_vec().into_boxed_slice());
    let normalized_localities = Box::leak(normalized_localities.to_vec().into_boxed_slice());
    let mut entries = BTreeMap::new();
    entries.insert(RAW_PROVINCES.into(), raw_provinces as &'static [u8]);
    entries.insert(RAW_LOCALITIES.into(), raw_localities as &'static [u8]);
    entries.insert(
        NORMALIZED_PROVINCES.into(),
        normalized_provinces as &'static [u8],
    );
    entries.insert(
        NORMALIZED_LOCALITIES.into(),
        normalized_localities as &'static [u8],
    );
    entries.insert(MANIFEST.into(), manifest as &'static [u8]);
    entries.insert(PROVENANCE.into(), provenance as &'static [u8]);
    EvidencePackage::new(entries)
}

fn valid_provenance(manifest: &ManifestDto) -> ProvenanceDocument {
    ProvenanceDocument {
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
    }
}

#[test]
fn allowlist_accepts_exact_sources_and_rejects_each_source_dimension() {
    let p = policy();
    assert!(
        p.validate_source(
            "https://apis.datos.gob.ar/georef/api/v2.0/provincias.json",
            ArtifactRole::Provinces
        )
        .is_ok()
    );
    for url in [
        "http://apis.datos.gob.ar/georef/api/v2.0/provincias.json",
        "https://user:pass@apis.datos.gob.ar/georef/api/v2.0/provincias.json",
        "https://evil.example/georef/api/v2.0/provincias.json",
        "https://apis.datos.gob.ar:8443/georef/api/v2.0/provincias.json",
        "https://apis.datos.gob.ar/georef/api/v2.0/other.json",
    ] {
        assert!(matches!(
            p.validate_source(url, ArtifactRole::Provinces),
            Err(SecurityRejection::SourcePolicy(_))
        ));
    }
    assert!(matches!(
        p.validate_source(
            "https://apis.datos.gob.ar/georef/api/v2.0/provincias.json",
            ArtifactRole::Localities
        ),
        Err(SecurityRejection::SourcePolicy(_))
    ));
}

#[test]
fn resource_limits_are_inclusive_at_boundary_and_reject_above_it() {
    let limits = ResourceLimits::approved();
    assert!(limits.accepts(1 << 20, 16 << 20));
    assert!(!limits.accepts((1 << 20) + 1, 16 << 20));
    assert!(!limits.accepts(1 << 20, (16 << 20) + 1));
    assert!(!limits.accepts(usize::MAX, 1));
}

#[test]
fn package_validation_accepts_the_approved_baseline() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let provenance = valid_provenance(&manifest);
    let package = package_with(manifest, provenance, provinces, localities);
    let evidence = validate_evidence_package(&package, &policy()).unwrap();
    assert_eq!(
        evidence.snapshot_identity().snapshot_id,
        INITIAL_SNAPSHOT_ID
    );
    assert_eq!(evidence.candidate().provinces().len(), 24);
    assert_eq!(evidence.candidate().localities().len(), 4028);
}

#[test]
fn malformed_provenance_and_package_entries_fail_closed() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let mut entries = package_with(
        manifest.clone(),
        valid_provenance(&manifest),
        provinces,
        localities,
    )
    .into_entries_for_test();
    entries.remove(PROVENANCE);
    assert!(matches!(
        validate_evidence_package(&EvidencePackage::new(entries), &policy()),
        Err(SecurityRejection::MissingPackageEntry(_))
    ));
    let mut entries = package_with(
        manifest.clone(),
        valid_provenance(&manifest),
        provinces,
        localities,
    )
    .into_entries_for_test();
    entries.insert("unexpected.txt".into(), b"unexpected");
    assert!(matches!(
        validate_evidence_package(&EvidencePackage::new(entries), &policy()),
        Err(SecurityRejection::UnexpectedPackageEntry(_))
    ));
}

#[test]
fn every_required_package_entry_is_independently_rejected_when_missing() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    for missing in [
        RAW_PROVINCES,
        RAW_LOCALITIES,
        NORMALIZED_PROVINCES,
        NORMALIZED_LOCALITIES,
        MANIFEST,
        PROVENANCE,
    ] {
        let mut entries = package_with(
            manifest.clone(),
            valid_provenance(&manifest),
            provinces,
            localities,
        )
        .into_entries_for_test();
        entries.remove(missing);
        assert!(matches!(
            validate_evidence_package(&EvidencePackage::new(entries), &policy()),
            Err(SecurityRejection::MissingPackageEntry(entry)) if entry == missing
        ));
    }
}

#[test]
fn raw_and_normalized_checksum_mismatches_are_distinct() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let mut manifest = valid_manifest(provinces, localities);
    manifest.raw_sha256.as_mut().unwrap().provincias_json = "0".repeat(64);
    let package = package_with(
        manifest,
        valid_provenance(&valid_manifest(provinces, localities)),
        provinces,
        localities,
    );
    assert!(matches!(
        validate_evidence_package(&package, &policy()),
        Err(SecurityRejection::RawChecksumMismatch { .. })
    ));

    let mut manifest = valid_manifest(provinces, localities);
    manifest.normalized_sha256.provinces_json = "0".repeat(64);
    let provenance = valid_provenance(&manifest);
    let package = package_with(manifest, provenance, provinces, localities);
    assert!(matches!(
        validate_evidence_package(&package, &policy()),
        Err(SecurityRejection::NormalizedChecksumMismatch { .. })
            | Err(SecurityRejection::BaselineMismatch(_))
    ));
}

#[test]
fn snapshot_identity_is_stable_while_evidence_identity_includes_retrieval_metadata() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let mut first = valid_provenance(&manifest);
    let mut second = first.clone();
    second.retrieved_at = "2026-12-18T01:08:11Z".into();
    assert_eq!(snapshot_identity(&manifest), snapshot_identity(&manifest));
    let first_package = package_with(manifest.clone(), first.clone(), provinces, localities);
    let second_package = package_with(manifest.clone(), second.clone(), provinces, localities);
    let first_evidence = validate_evidence_package(&first_package, &policy()).unwrap();
    let second_evidence = validate_evidence_package(&second_package, &policy()).unwrap();
    assert_eq!(
        first_evidence.snapshot_identity(),
        second_evidence.snapshot_identity()
    );
    let first_digest = canonical_evidence_digest(&manifest, &first_package, &first).unwrap();
    let second_digest = canonical_evidence_digest(&manifest, &second_package, &second).unwrap();
    assert_ne!(first_digest, second_digest);
    first.evidence_id = Some("forged".into());
    second.evidence_id = Some("different".into());
    assert_eq!(
        canonical_evidence_digest(&manifest, &first_package, &first).unwrap(),
        first_digest
    );
    assert_eq!(
        canonical_evidence_digest(&manifest, &second_package, &second).unwrap(),
        second_digest
    );
}

#[test]
fn recomputed_hashes_without_trusted_binding_do_not_validate_evidence() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let provenance = valid_provenance(&manifest);
    let package = package_with(manifest, provenance, provinces, localities);
    let evidence = validate_evidence_package(&package, &policy()).unwrap();
    let reference = TrustedEvidenceReference::test_only("0".repeat(64));
    assert!(matches!(
        bind_trusted_evidence(&evidence, &reference),
        Err(SecurityRejection::TrustedBinding(_))
    ));
}

#[test]
fn an_independent_matching_reference_can_bind_only_declared_calculated_identity() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let first = package_with(
        manifest.clone(),
        valid_provenance(&manifest),
        provinces,
        localities,
    );
    let digest =
        canonical_evidence_digest(&manifest, &first, &valid_provenance(&manifest)).unwrap();
    let mut provenance = valid_provenance(&manifest);
    provenance.evidence_id = Some(digest.clone());
    let package = package_with(manifest, provenance, provinces, localities);
    let evidence = validate_evidence_package(&package, &policy()).unwrap();
    let reference = TrustedEvidenceReference::test_only(digest);
    assert_eq!(
        bind_trusted_evidence(&evidence, &reference)
            .unwrap()
            .evidence_digest(),
        evidence.evidence_identity().canonical_sha256
    );
}

#[test]
fn malformed_json_unknown_fields_and_missing_metadata_are_independent_rejections() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    for malformed in [
        br"{}".as_slice(),
        br#"{"provenance_schema_version":1,"unknown":true}"#.as_slice(),
    ] {
        let mut entries = package_with(
            manifest.clone(),
            valid_provenance(&manifest),
            provinces,
            localities,
        )
        .into_entries_for_test();
        entries.insert(PROVENANCE.into(), malformed);
        assert!(matches!(
            validate_evidence_package(&EvidencePackage::new(entries), &policy()),
            Err(SecurityRejection::MalformedProvenance(_))
        ));
    }
}

#[test]
fn snapshot_schema_hash_and_count_baseline_claims_are_checked_independently() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let baseline = valid_manifest(provinces, localities);

    let mut snapshot = baseline.clone();
    snapshot.snapshot_id = "different-snapshot".into();
    assert!(matches!(
        validate_evidence_package(
            &package_with(
                snapshot.clone(),
                valid_provenance(&snapshot),
                provinces,
                localities
            ),
            &policy()
        ),
        Err(SecurityRejection::BaselineMismatch(_))
    ));

    let mut schema = baseline.clone();
    schema.schema_version = 2;
    assert!(
        validate_evidence_package(
            &package_with(
                schema.clone(),
                valid_provenance(&schema),
                provinces,
                localities
            ),
            &policy()
        )
        .is_err()
    );

    let mut provinces_hash = baseline.clone();
    provinces_hash.normalized_sha256.provinces_json = "0".repeat(64);
    assert!(matches!(
        validate_evidence_package(
            &package_with(
                provinces_hash.clone(),
                valid_provenance(&provinces_hash),
                provinces,
                localities
            ),
            &policy()
        ),
        Err(SecurityRejection::NormalizedChecksumMismatch(_))
    ));

    let mut localities_hash = baseline.clone();
    localities_hash.normalized_sha256.localities_json = "0".repeat(64);
    assert!(matches!(
        validate_evidence_package(
            &package_with(
                localities_hash.clone(),
                valid_provenance(&localities_hash),
                provinces,
                localities
            ),
            &policy()
        ),
        Err(SecurityRejection::NormalizedChecksumMismatch(_))
    ));

    let mut counts = baseline;
    counts.record_counts.localities = 4027;
    assert!(
        validate_evidence_package(
            &package_with(
                counts.clone(),
                valid_provenance(&counts),
                provinces,
                localities
            ),
            &policy()
        )
        .is_err()
    );
}

#[test]
fn missing_identity_and_caller_declared_tls_do_not_establish_trusted_provenance() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let provenance = valid_provenance(&manifest);
    let package = package_with(manifest, provenance, provinces, localities);
    let evidence = validate_evidence_package(&package, &policy()).unwrap();
    let reference =
        TrustedEvidenceReference::test_only(evidence.evidence_identity().canonical_sha256.clone());
    assert!(matches!(
        bind_trusted_evidence(&evidence, &reference),
        Err(SecurityRejection::TrustedBinding(_))
    ));
}

#[test]
fn modified_raw_artifact_with_recomputed_hashes_fails_original_trusted_reference() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let original = package_with(
        manifest.clone(),
        valid_provenance(&manifest),
        provinces,
        localities,
    );
    let original_evidence = validate_evidence_package(&original, &policy()).unwrap();
    let original_digest = original_evidence
        .evidence_identity()
        .canonical_sha256
        .clone();
    let mut original_provenance = valid_provenance(&manifest);
    original_provenance.evidence_id = Some(original_digest.clone());
    let original_bound_package =
        package_with(manifest.clone(), original_provenance, provinces, localities);
    let original_bound = validate_evidence_package(&original_bound_package, &policy()).unwrap();
    let trusted = TrustedEvidenceReference::test_only(original_digest);
    assert!(bind_trusted_evidence(&original_bound, &trusted).is_ok());
    let mut modified = provinces.to_vec();
    modified.push(b' ');
    let modified_manifest = valid_manifest(&modified, localities);
    let modified_package = package_with_artifacts(
        modified_manifest.clone(),
        valid_provenance(&modified_manifest),
        &modified,
        localities,
        provinces,
        localities,
    );
    let mut modified_provenance = valid_provenance(&modified_manifest);
    let modified_without_identity =
        validate_evidence_package(&modified_package, &policy()).unwrap();
    let modified_digest = modified_without_identity
        .evidence_identity()
        .canonical_sha256
        .clone();
    modified_provenance.evidence_id = Some(modified_digest);
    let modified_package = package_with_artifacts(
        modified_manifest,
        modified_provenance,
        &modified,
        localities,
        provinces,
        localities,
    );
    let modified_evidence = validate_evidence_package(&modified_package, &policy()).unwrap();
    assert!(matches!(
        bind_trusted_evidence(&modified_evidence, &trusted),
        Err(SecurityRejection::TrustedBinding(_))
    ));
}

#[test]
fn canonical_digest_returns_typed_error_for_incomplete_package() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let mut entries = package_with(
        manifest.clone(),
        valid_provenance(&manifest),
        provinces,
        localities,
    )
    .into_entries_for_test();
    entries.remove(RAW_LOCALITIES);
    let package = EvidencePackage::new(entries);
    assert!(matches!(
        canonical_evidence_digest(&manifest, &package, &valid_provenance(&manifest)),
        Err(SecurityRejection::MissingPackageEntry(entry)) if entry == RAW_LOCALITIES
    ));
}

#[test]
fn independent_manifest_metadata_changes_change_the_canonical_digest() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let baseline = valid_manifest(provinces, localities);
    let baseline_provenance = valid_provenance(&baseline);
    let baseline_package = package_with(
        baseline.clone(),
        baseline_provenance.clone(),
        provinces,
        localities,
    );
    let expected =
        canonical_evidence_digest(&baseline, &baseline_package, &baseline_provenance).unwrap();
    let mut variants = Vec::new();
    let mut retrieved = baseline.clone();
    retrieved.retrieved_at = Some("2026-12-18T01:08:11Z".into());
    variants.push(retrieved);
    let mut source = baseline.clone();
    source.source = Some("different reviewed description".into());
    variants.push(source);
    let mut source_urls = baseline.clone();
    source_urls.source_urls = Some(vec!["https://example.invalid".into()]);
    variants.push(source_urls);
    let mut transformation = baseline.clone();
    transformation.transformation = Some("different-policy".into());
    variants.push(transformation);
    let mut license = baseline.clone();
    license.license = Some("different-license".into());
    variants.push(license);
    let mut attribution = baseline.clone();
    attribution.attribution = Some("different-attribution".into());
    variants.push(attribution);
    let mut modified = baseline.clone();
    modified.modified = Some(false);
    variants.push(modified);
    for variant in variants {
        let provenance = valid_provenance(&variant);
        let package = package_with(variant.clone(), provenance.clone(), provinces, localities);
        let digest = canonical_evidence_digest(&variant, &package, &provenance).unwrap();
        assert_ne!(digest, expected);
    }
}

#[test]
fn unsupported_publisher_signature_is_rejected() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let mut provenance = valid_provenance(&manifest);
    provenance.publisher_signature = Some("self-declared".into());
    let package = package_with(manifest, provenance, provinces, localities);
    assert!(matches!(
        validate_evidence_package(&package, &policy()),
        Err(SecurityRejection::UnsupportedPublisherSignature)
    ));
}

#[test]
fn artifact_role_redirect_chains_are_validated_independently() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let mut provenance = valid_provenance(&manifest);
    provenance.localities_url_chain[0] =
        "https://evil.example/georef/api/v2.0/localidades.json".into();
    let package = package_with(manifest, provenance, provinces, localities);
    assert!(matches!(
        validate_evidence_package(&package, &policy()),
        Err(SecurityRejection::SourcePolicy(_))
    ));
}

#[test]
fn independent_snapshot_and_baseline_mismatches_are_rejected() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let mut manifest = valid_manifest(provinces, localities);
    manifest.snapshot_id = "other-snapshot".into();
    let provenance = valid_provenance(&manifest);
    let package = package_with(manifest, provenance, provinces, localities);
    assert!(matches!(
        validate_evidence_package(&package, &policy()),
        Err(SecurityRejection::BaselineMismatch(_))
    ));
}

#[test]
fn candidate_and_evidence_are_immutable_borrowed_outputs() {
    let provinces = include_bytes!("../data/georef/provinces.json");
    let localities = include_bytes!("../data/georef/localities.json");
    let manifest = valid_manifest(provinces, localities);
    let package = package_with(
        manifest,
        valid_provenance(&valid_manifest(provinces, localities)),
        provinces,
        localities,
    );
    let evidence = validate_evidence_package(&package, &policy()).unwrap();
    let before = evidence.snapshot_identity().clone();
    assert_eq!(&before, evidence.snapshot_identity());
}
