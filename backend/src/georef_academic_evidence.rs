//! Human-approved local academic baseline. This is not acquisition provenance.
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::georef_validation::{
    INITIAL_LOCALITIES_SHA256, INITIAL_PROVINCES_SHA256, INITIAL_SNAPSHOT_ID, ManifestDto,
    ValidatedCandidate, validate_candidate,
};

pub const APPROVAL_REFERENCE: &str = "M7-R-D04";
pub const OPERATION: &str = "local_academic_provision";
pub(crate) const ACADEMIC_ADMISSION_SOURCE: &str = "local_academic_baseline";
pub const MANIFEST_SHA256: &str =
    "fd32bf1cb377447e66992934b1c2deae1e965c83ff5ac4095183e63b8d51e581";

#[derive(Debug, thiserror::Error)]
pub enum AcademicEvidenceError {
    #[error("academic artifacts cannot be read")]
    Read,
    #[error("academic artifact digest mismatch")]
    Digest,
    #[error("academic manifest is invalid")]
    Manifest,
    #[error("academic candidate is invalid")]
    Candidate,
    #[error("academic evidence is limited to the approved local target and operation")]
    Scope,
}

/// Private fields prevent callers from constructing or deserializing trusted evidence.
pub struct ApprovedAcademicBaselineEvidence {
    candidate: ValidatedCandidate,
    target: String,
}

impl ApprovedAcademicBaselineEvidence {
    pub fn candidate(&self) -> &ValidatedCandidate {
        &self.candidate
    }
    pub fn target(&self) -> &str {
        &self.target
    }
    pub fn approval_reference(&self) -> &'static str {
        APPROVAL_REFERENCE
    }
    pub fn evidence_class(&self) -> &'static str {
        "approved_academic_baseline"
    }

    pub(crate) fn admission_source(&self) -> &'static str {
        ACADEMIC_ADMISSION_SOURCE
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The only production constructor; it never accepts a caller-selected operation.
pub fn verify_approved_local_baseline(
    root: &Path,
    local_target: &str,
) -> Result<ApprovedAcademicBaselineEvidence, AcademicEvidenceError> {
    if local_target != "bookflow-demo" {
        return Err(AcademicEvidenceError::Scope);
    }
    let manifest_bytes =
        std::fs::read(root.join("manifest.json")).map_err(|_| AcademicEvidenceError::Read)?;
    let province_bytes =
        std::fs::read(root.join("provinces.json")).map_err(|_| AcademicEvidenceError::Read)?;
    let locality_bytes =
        std::fs::read(root.join("localities.json")).map_err(|_| AcademicEvidenceError::Read)?;
    if digest(&manifest_bytes) != MANIFEST_SHA256
        || digest(&province_bytes) != INITIAL_PROVINCES_SHA256
        || digest(&locality_bytes) != INITIAL_LOCALITIES_SHA256
    {
        return Err(AcademicEvidenceError::Digest);
    }
    let manifest: ManifestDto =
        serde_json::from_slice(&manifest_bytes).map_err(|_| AcademicEvidenceError::Manifest)?;
    if manifest.snapshot_id != INITIAL_SNAPSHOT_ID
        || manifest.schema_version != 1
        || manifest.record_counts.provinces != 24
        || manifest.record_counts.localities != 4028
        || manifest.normalized_sha256.provinces_json != INITIAL_PROVINCES_SHA256
        || manifest.normalized_sha256.localities_json != INITIAL_LOCALITIES_SHA256
    {
        return Err(AcademicEvidenceError::Manifest);
    }
    // The candidate is constructed from these retained, already-hashed byte buffers.
    let candidate = validate_candidate(manifest, &province_bytes, &locality_bytes)
        .map_err(|_| AcademicEvidenceError::Candidate)?;
    Ok(ApprovedAcademicBaselineEvidence {
        candidate,
        target: local_target.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approved_bytes_validate_and_other_targets_fail() {
        let root = Path::new("data/georef");
        let evidence = verify_approved_local_baseline(root, "bookflow-demo").unwrap();
        assert_eq!(
            evidence.candidate().manifest().snapshot_id,
            INITIAL_SNAPSHOT_ID
        );
        assert!(verify_approved_local_baseline(root, "other").is_err());
    }

    #[test]
    fn every_artifact_substitution_is_rejected() {
        let temporary =
            std::env::temp_dir().join(format!("bookflow-academic-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&temporary).unwrap();
        for name in ["manifest.json", "provinces.json", "localities.json"] {
            std::fs::copy(Path::new("data/georef").join(name), temporary.join(name)).unwrap();
        }
        for name in ["manifest.json", "provinces.json", "localities.json"] {
            let path = temporary.join(name);
            let original = std::fs::read(&path).unwrap();
            let mut changed = original.clone();
            changed[0] ^= 1;
            std::fs::write(&path, changed).unwrap();
            assert!(matches!(
                verify_approved_local_baseline(&temporary, "bookflow-demo"),
                Err(AcademicEvidenceError::Digest)
            ));
            std::fs::write(path, original).unwrap();
        }
        std::fs::remove_dir_all(temporary).unwrap();
    }

    #[test]
    fn changed_artifact_and_matching_manifest_declaration_still_fail() {
        let temporary =
            std::env::temp_dir().join(format!("bookflow-academic-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&temporary).unwrap();
        for name in ["manifest.json", "provinces.json", "localities.json"] {
            std::fs::copy(Path::new("data/georef").join(name), temporary.join(name)).unwrap();
        }
        let provinces = temporary.join("provinces.json");
        let mut bytes = std::fs::read(&provinces).unwrap();
        bytes[0] ^= 1;
        std::fs::write(&provinces, &bytes).unwrap();
        let manifest = temporary.join("manifest.json");
        let mut declared: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
        declared["normalized_sha256"]["provinces_json"] = digest(&bytes).into();
        std::fs::write(manifest, serde_json::to_vec(&declared).unwrap()).unwrap();
        assert!(matches!(
            verify_approved_local_baseline(&temporary, "bookflow-demo"),
            Err(AcademicEvidenceError::Digest)
        ));
        std::fs::remove_dir_all(temporary).unwrap();
    }
}
