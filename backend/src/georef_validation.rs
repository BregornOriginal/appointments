use std::collections::HashSet;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::geographic::{GeographicLocality, GeographicProvince, LocalityId, ProvinceId};

pub const INITIAL_SNAPSHOT_ID: &str = "georef-v2.0-2026-12-16";
pub const INITIAL_PROVINCES_SHA256: &str =
    "c774bbad458f88bd6c6ae363f19252f63f101605f6c218488d8cea30f94fb199";
pub const INITIAL_LOCALITIES_SHA256: &str =
    "c0b40ab493b4220fc450038a3f108e706a1fda3b71fcc16b6919ab8608994242";
pub const APPROVED_PROVINCE_IDS: [&str; 24] = [
    "02", "06", "10", "14", "18", "22", "26", "30", "34", "38", "42", "46", "50", "54", "58", "62",
    "66", "70", "74", "78", "82", "86", "90", "94",
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestDto {
    pub snapshot_id: String,
    pub schema_version: u32,
    pub retrieved_at: Option<String>,
    pub source: Option<String>,
    pub source_urls: Option<Vec<String>>,
    pub raw_sha256: Option<RawHashesDto>,
    pub normalized_sha256: HashesDto,
    pub record_counts: CountsDto,
    pub transformation: Option<String>,
    pub license: Option<String>,
    pub attribution: Option<String>,
    pub modified: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HashesDto {
    pub provinces_json: String,
    pub localities_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawHashesDto {
    pub provincias_json: String,
    pub localidades_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountsDto {
    pub provinces: usize,
    pub localities: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvinceDto {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalityDto {
    pub id: String,
    pub province_id: String,
    pub name: String,
    pub department_id: Option<String>,
    pub department_name: Option<String>,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CandidateValidationError {
    #[error("manifest JSON is invalid: {0}")]
    Manifest(String),
    #[error("province artifact JSON is invalid: {0}")]
    ProvinceArtifactJson(String),
    #[error("locality artifact JSON is invalid: {0}")]
    LocalityArtifactJson(String),
    #[error("snapshot_id must be nonblank")]
    BlankSnapshotId,
    #[error("schema_version must equal 1")]
    UnsupportedSchemaVersion,
    #[error("{field} must be lowercase canonical SHA-256 hex")]
    NoncanonicalHash { field: &'static str },
    #[error("{field} checksum does not match artifact bytes")]
    ArtifactChecksumMismatch { field: &'static str },
    #[error("{field} record count does not match parsed records")]
    RecordCountMismatch { field: &'static str },
    #[error("province collection must be nonempty")]
    EmptyProvinces,
    #[error("locality collection must be nonempty")]
    EmptyLocalities,
    #[error("duplicate province identifier: {0}")]
    DuplicateProvince(String),
    #[error("duplicate locality identifier: {0}")]
    DuplicateLocality(String),
    #[error("unknown locality province reference: {0}")]
    UnknownProvinceReference(String),
    #[error("approved jurisdiction set mismatch")]
    JurisdictionSetMismatch,
    #[error("invalid geographic record: {0}")]
    Domain(String),
}

/// A candidate that has passed every candidate-independent validation rule.
///
/// ```compile_fail
/// use bookflow_backend::georef_validation::ValidatedCandidate;
/// let _candidate = ValidatedCandidate { manifest: todo!(), provinces: vec![], localities: vec![] };
/// ```
///
/// ```compile_fail
/// use bookflow_backend::georef_validation::ValidatedCandidate;
/// fn mutate(candidate: &mut ValidatedCandidate) {
///     candidate.manifest().snapshot_id = "changed".into();
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedCandidate {
    manifest: ManifestDto,
    provinces: Vec<GeographicProvince>,
    localities: Vec<GeographicLocality>,
}

#[cfg(test)]
#[path = "georef_validation_acceptance.rs"]
mod acceptance;

impl ValidatedCandidate {
    pub fn manifest(&self) -> &ManifestDto {
        &self.manifest
    }
    pub fn provinces(&self) -> &[GeographicProvince] {
        &self.provinces
    }
    pub fn localities(&self) -> &[GeographicLocality] {
        &self.localities
    }

    #[cfg(test)]
    pub(crate) fn test_fixture(
        manifest: ManifestDto,
        provinces: Vec<GeographicProvince>,
        localities: Vec<GeographicLocality>,
    ) -> Self {
        Self {
            manifest,
            provinces,
            localities,
        }
    }
}

pub fn parse_manifest(input: &[u8]) -> Result<ManifestDto, CandidateValidationError> {
    serde_json::from_slice(input).map_err(|e| CandidateValidationError::Manifest(e.to_string()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn validate_candidate(
    manifest: ManifestDto,
    province_bytes: &[u8],
    locality_bytes: &[u8],
) -> Result<ValidatedCandidate, CandidateValidationError> {
    if manifest.snapshot_id.trim().is_empty() {
        return Err(CandidateValidationError::BlankSnapshotId);
    }
    if manifest.schema_version != 1 {
        return Err(CandidateValidationError::UnsupportedSchemaVersion);
    }
    for (field, value) in [
        (
            "provinces_sha256",
            &manifest.normalized_sha256.provinces_json,
        ),
        (
            "localities_sha256",
            &manifest.normalized_sha256.localities_json,
        ),
    ] {
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(CandidateValidationError::NoncanonicalHash { field });
        }
    }
    if let Some(raw) = &manifest.raw_sha256 {
        for (field, value) in [
            ("raw_provincias_sha256", &raw.provincias_json),
            ("raw_localidades_sha256", &raw.localidades_json),
        ] {
            if value.len() != 64
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return Err(CandidateValidationError::NoncanonicalHash {
                    field: if field == "raw_provincias_sha256" {
                        "raw_provincias_sha256"
                    } else {
                        "raw_localidades_sha256"
                    },
                });
            }
        }
    }
    if sha256_hex(province_bytes) != manifest.normalized_sha256.provinces_json {
        return Err(CandidateValidationError::ArtifactChecksumMismatch {
            field: "provinces_sha256",
        });
    }
    if sha256_hex(locality_bytes) != manifest.normalized_sha256.localities_json {
        return Err(CandidateValidationError::ArtifactChecksumMismatch {
            field: "localities_sha256",
        });
    }
    let province_dtos: Vec<ProvinceDto> = serde_json::from_slice(province_bytes)
        .map_err(|e| CandidateValidationError::ProvinceArtifactJson(e.to_string()))?;
    let locality_dtos: Vec<LocalityDto> = serde_json::from_slice(locality_bytes)
        .map_err(|e| CandidateValidationError::LocalityArtifactJson(e.to_string()))?;
    if province_dtos.is_empty() {
        return Err(CandidateValidationError::EmptyProvinces);
    }
    if locality_dtos.is_empty() {
        return Err(CandidateValidationError::EmptyLocalities);
    }
    if province_dtos.len() != manifest.record_counts.provinces {
        return Err(CandidateValidationError::RecordCountMismatch { field: "provinces" });
    }
    if locality_dtos.len() != manifest.record_counts.localities {
        return Err(CandidateValidationError::RecordCountMismatch {
            field: "localities",
        });
    }
    let mut province_ids = HashSet::new();
    let mut provinces = Vec::with_capacity(province_dtos.len());
    for dto in province_dtos {
        if !province_ids.insert(dto.id.clone()) {
            return Err(CandidateValidationError::DuplicateProvince(dto.id));
        }
        provinces.push(
            GeographicProvince::try_new(
                ProvinceId::try_new(dto.id)
                    .map_err(|e| CandidateValidationError::Domain(e.to_string()))?,
                dto.name,
            )
            .map_err(|e| CandidateValidationError::Domain(e.to_string()))?,
        );
    }
    let approved: HashSet<&str> = APPROVED_PROVINCE_IDS.into_iter().collect();
    if province_ids.len() != approved.len()
        || !province_ids.iter().all(|id| approved.contains(id.as_str()))
    {
        return Err(CandidateValidationError::JurisdictionSetMismatch);
    }
    let mut locality_ids = HashSet::new();
    let mut localities = Vec::with_capacity(locality_dtos.len());
    for dto in locality_dtos {
        if !locality_ids.insert(dto.id.clone()) {
            return Err(CandidateValidationError::DuplicateLocality(dto.id));
        }
        if !province_ids.contains(&dto.province_id) {
            return Err(CandidateValidationError::UnknownProvinceReference(
                dto.province_id,
            ));
        }
        localities.push(
            GeographicLocality::try_new(
                LocalityId::try_new(dto.id)
                    .map_err(|e| CandidateValidationError::Domain(e.to_string()))?,
                ProvinceId::try_new(dto.province_id)
                    .map_err(|e| CandidateValidationError::Domain(e.to_string()))?,
                dto.name,
                dto.department_id,
                dto.department_name,
                dto.category,
                true,
            )
            .map_err(|e| CandidateValidationError::Domain(e.to_string()))?,
        );
    }
    Ok(ValidatedCandidate {
        manifest,
        provinces,
        localities,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (ManifestDto, Vec<u8>, Vec<u8>) {
        let provinces =
            "[{\"id\":\"02\",\"name\":\"Córdoba\"},{\"id\":\"06\",\"name\":\"Buenos Aires\"}]"
                .as_bytes()
                .to_vec();
        let localities = "[{\"id\":\"0001\",\"province_id\":\"02\",\"name\":\"San José\",\"department_id\":null,\"department_name\":null,\"category\":\"localidad\"}]".as_bytes().to_vec();
        let manifest = ManifestDto {
            snapshot_id: "s1".into(),
            schema_version: 1,
            retrieved_at: None,
            source: None,
            source_urls: None,
            raw_sha256: None,
            normalized_sha256: HashesDto {
                provinces_json: sha256_hex(&provinces),
                localities_json: sha256_hex(&localities),
            },
            record_counts: CountsDto {
                provinces: 2,
                localities: 1,
            },
            transformation: None,
            license: None,
            attribution: None,
            modified: None,
        };
        (manifest, provinces, localities)
    }

    #[test]
    fn rejects_unknown_manifest_fields() {
        assert!(matches!(parse_manifest(br#"{"snapshot_id":"s","schema_version":1,"normalized_sha256":{"provinces_json":"x","localities_json":"x"},"record_counts":{"provinces":1,"localities":1},"extra":true}"#), Err(CandidateValidationError::Manifest(_))));
    }

    #[test]
    fn accepts_the_approved_manifest_shape() {
        let manifest = parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap();
        assert_eq!(manifest.snapshot_id, INITIAL_SNAPSHOT_ID);
        assert_eq!(manifest.record_counts.provinces, 24);
        assert_eq!(manifest.record_counts.localities, 4028);
    }

    #[test]
    fn validates_the_real_approved_baseline_and_preserves_names_and_ids() {
        let manifest = parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap();
        let candidate = validate_candidate(
            manifest,
            include_bytes!("../data/georef/provinces.json"),
            include_bytes!("../data/georef/localities.json"),
        )
        .unwrap();
        assert_eq!(candidate.provinces().len(), 24);
        assert_eq!(candidate.localities().len(), 4028);
        assert_eq!(candidate.provinces()[0].id().as_str(), "06");
        assert_eq!(candidate.localities()[0].id().as_str(), "1402131004");
        assert_eq!(candidate.localities()[0].name(), "1° de Agosto");
    }

    #[test]
    fn distinguishes_artifact_json_errors() {
        let (mut manifest, provinces, localities) = fixture();
        manifest.normalized_sha256.provinces_json = sha256_hex(b"not-json");
        let error = validate_candidate(manifest.clone(), b"not-json", &localities);
        assert!(matches!(
            error,
            Err(CandidateValidationError::ProvinceArtifactJson(_))
        ));
        manifest.normalized_sha256.provinces_json = sha256_hex(&provinces);
        manifest.normalized_sha256.localities_json = sha256_hex(b"not-json");
        let error = validate_candidate(manifest, &provinces, b"not-json");
        assert!(matches!(
            error,
            Err(CandidateValidationError::LocalityArtifactJson(_))
        ));
    }

    #[test]
    fn red_raw_hashes_must_be_canonical_when_present() {
        let mut manifest = parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap();
        manifest.raw_sha256.as_mut().unwrap().provincias_json = "A".repeat(64);
        let result = validate_candidate(
            manifest,
            include_bytes!("../data/georef/provinces.json"),
            include_bytes!("../data/georef/localities.json"),
        );
        assert!(matches!(
            result,
            Err(CandidateValidationError::NoncanonicalHash { .. })
        ));
    }

    #[test]
    fn red_missing_required_manifest_fields_are_rejected() {
        let result = parse_manifest(br#"{"schema_version":1,"normalized_sha256":{"provinces_json":"x","localities_json":"x"},"record_counts":{"provinces":1,"localities":1}}"#);
        assert!(result.is_err());
    }

    #[test]
    fn red_null_required_manifest_fields_are_rejected() {
        let result = parse_manifest(br#"{"snapshot_id":null,"schema_version":1,"normalized_sha256":{"provinces_json":"x","localities_json":"x"},"record_counts":{"provinces":1,"localities":1}}"#);
        assert!(result.is_err());
    }

    #[test]
    fn red_invalid_artifact_checksum_is_distinct_for_each_artifact() {
        let (mut manifest, provinces, localities) = fixture();
        manifest.normalized_sha256.provinces_json = "0".repeat(64);
        assert!(matches!(
            validate_candidate(manifest.clone(), &provinces, &localities),
            Err(CandidateValidationError::ArtifactChecksumMismatch {
                field: "provinces_sha256"
            })
        ));
        manifest.normalized_sha256.provinces_json = sha256_hex(&provinces);
        manifest.normalized_sha256.localities_json = "0".repeat(64);
        assert!(matches!(
            validate_candidate(manifest, &provinces, &localities),
            Err(CandidateValidationError::ArtifactChecksumMismatch {
                field: "localities_sha256"
            })
        ));
    }

    #[test]
    fn red_count_mismatches_are_distinct_for_each_artifact() {
        let (mut manifest, provinces, localities) = fixture();
        manifest.record_counts.provinces += 1;
        assert!(matches!(
            validate_candidate(manifest.clone(), &provinces, &localities),
            Err(CandidateValidationError::RecordCountMismatch { field: "provinces" })
        ));
        manifest.record_counts.provinces -= 1;
        manifest.record_counts.localities += 1;
        assert!(matches!(
            validate_candidate(manifest, &provinces, &localities),
            Err(CandidateValidationError::RecordCountMismatch {
                field: "localities"
            })
        ));
    }

    #[test]
    fn red_empty_collections_are_rejected_after_structural_hash_validation() {
        let empty = b"[]";
        let mut manifest = parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap();
        manifest.normalized_sha256.provinces_json = sha256_hex(empty);
        manifest.normalized_sha256.localities_json =
            sha256_hex(include_bytes!("../data/georef/localities.json"));
        manifest.record_counts.provinces = 0;
        let result = validate_candidate(
            manifest,
            empty,
            include_bytes!("../data/georef/localities.json"),
        );
        assert!(matches!(
            result,
            Err(CandidateValidationError::EmptyProvinces)
        ));
    }

    #[test]
    fn validates_hashes_counts_and_domain_records() {
        let (mut manifest, provinces, localities) = fixture();
        manifest.normalized_sha256.provinces_json = "A".repeat(64);
        assert!(matches!(
            validate_candidate(manifest, &provinces, &localities),
            Err(CandidateValidationError::NoncanonicalHash { .. })
        ));
    }

    #[test]
    fn preserves_leading_zero_identifiers_and_names() {
        let (mut manifest, _, localities) = fixture();
        let mut all = Vec::new();
        for id in APPROVED_PROVINCE_IDS {
            all.push(format!("{{\"id\":\"{id}\",\"name\":\"Nombre {id}\"}}"));
        }
        let provinces = format!("[{}]", all.join(",")).into_bytes();
        manifest.record_counts.provinces = 24;
        manifest.normalized_sha256.provinces_json = sha256_hex(&provinces);
        let result = validate_candidate(manifest, &provinces, &localities);
        assert!(result.is_ok());
    }
}
