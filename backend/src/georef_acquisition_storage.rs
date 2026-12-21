//! Protected staging and atomic publication of complete evidence packages.
//!
//! The supported boundary is a dedicated native-filesystem root owned by the
//! acquisition process. This module rejects links and unexpected paths, but
//! does not claim resistance to an adversary who can mutate the root between
//! independent filesystem calls; that stronger verification remains deferred.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::georef_acquisition::{
    AcquisitionPolicy, EvidencePackage, MANIFEST_ENTRY, NORMALIZED_LOCALITIES_ENTRY,
    NORMALIZED_PROVINCES_ENTRY, PROVENANCE_ENTRY, RAW_LOCALITIES_ENTRY, RAW_PROVINCES_ENTRY,
    validate_evidence_package,
};
use crate::georef_validation::{parse_manifest, sha256_hex, validate_candidate};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StageFault {
    None,
    Substitute,
    Unexpected,
}

const EXPECTED_ENTRIES: [&str; 6] = [
    RAW_PROVINCES_ENTRY,
    RAW_LOCALITIES_ENTRY,
    NORMALIZED_PROVINCES_ENTRY,
    NORMALIZED_LOCALITIES_ENTRY,
    MANIFEST_ENTRY,
    PROVENANCE_ENTRY,
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StorageFailure {
    #[error("storage root is invalid: {0}")]
    Root(String),
    #[error("unexpected evidence path: {0}")]
    Path(String),
    #[error("incomplete evidence package: {0}")]
    Incomplete(String),
    #[error("evidence package collision: {0}")]
    Collision(String),
    #[error("filesystem operation failed: {0}")]
    Filesystem(String),
    #[error("staged evidence content rejected: {0}")]
    ContentInvalid(String),
    #[error("publication identity mismatch: {0}")]
    IdentityMismatch(String),
    #[error("package was published but final synchronization is unconfirmed at {path}: {detail}")]
    PublishedButUnconfirmed {
        path: String,
        detail: String,
        cleanup: Option<String>,
    },
    #[error("publication failed: {primary}; cleanup failed independently: {cleanup}")]
    CleanupFailure { primary: String, cleanup: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedEvidence {
    path: PathBuf,
}

impl PublishedEvidence {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantinedEvidence {
    path: PathBuf,
}

impl QuarantinedEvidence {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Debug, Clone)]
pub struct EvidenceStorage {
    root: PathBuf,
}

impl EvidenceStorage {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, StorageFailure> {
        let root = root.into();
        if root.exists() {
            reject_link(&root)?;
            ensure_private_existing_directory(&root)?;
        } else {
            create_private_directory(&root)?;
        }
        Ok(Self { root })
    }

    pub fn publish(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
        policy: &AcquisitionPolicy,
    ) -> Result<PublishedEvidence, StorageFailure> {
        self.publish_internal(evidence_id, entries, policy, None, false, StageFault::None)
    }

    /// Preserve a package that did not match the accepted baseline without
    /// passing it through accepted-evidence validation or publishing it as
    /// accepted evidence. The six-entry T-005 package shape is retained.
    pub fn quarantine(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
    ) -> Result<QuarantinedEvidence, StorageFailure> {
        self.quarantine_internal(evidence_id, entries, None, false, StageFault::None)
    }

    #[cfg(test)]
    pub(crate) fn quarantine_with_persistence_failure(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
    ) -> Result<QuarantinedEvidence, StorageFailure> {
        self.quarantine_internal(evidence_id, entries, Some(1), false, StageFault::None)
    }

    #[cfg(test)]
    pub(crate) fn quarantine_with_post_rename_failure(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
    ) -> Result<QuarantinedEvidence, StorageFailure> {
        self.quarantine_internal(evidence_id, entries, None, true, StageFault::None)
    }

    #[cfg(test)]
    pub(crate) fn quarantine_with_staged_substitution(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
    ) -> Result<QuarantinedEvidence, StorageFailure> {
        self.quarantine_internal(evidence_id, entries, None, false, StageFault::Substitute)
    }

    fn quarantine_internal(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
        fail_after_entries: Option<usize>,
        fail_after_rename: bool,
        stage_fault: StageFault,
    ) -> Result<QuarantinedEvidence, StorageFailure> {
        if !is_digest_identity(evidence_id) {
            return Err(StorageFailure::IdentityMismatch(
                "quarantine identity must be the calculated canonical evidence digest".into(),
            ));
        }
        validate_entry_shape(entries)?;
        let quarantine_root = self.root.join("quarantine");
        if !quarantine_root.exists() {
            create_private_directory(&quarantine_root)?;
        }
        reject_link(&quarantine_root)?;
        ensure_private_existing_directory(&quarantine_root)?;
        let destination = quarantine_root.join(evidence_id);
        if destination.exists() {
            return Err(StorageFailure::Collision(destination.display().to_string()));
        }
        let staging = quarantine_root.join(format!(".staging-{}", Uuid::new_v4()));
        create_private_directory(&staging)?;
        let result = (|| {
            for (written, (entry, bytes)) in entries.iter().enumerate() {
                let path = safe_child(&staging, entry)?;
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(fs_error)?;
                    set_private_directory(parent)?;
                }
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                let mut file = options.open(&path).map_err(fs_error)?;
                set_private_file(&file)?;
                file.write_all(bytes).map_err(fs_error)?;
                file.sync_all().map_err(fs_error)?;
                reject_link(&path)?;
                if fail_after_entries == Some(written + 1) {
                    return Err(StorageFailure::Filesystem(
                        "test-injected persistence failure".into(),
                    ));
                }
            }
            sync_directory(&staging.join("raw"))?;
            sync_directory(&staging.join("normalized"))?;
            sync_directory(&staging)?;
            match stage_fault {
                StageFault::None => {}
                StageFault::Substitute => {
                    fs::write(staging.join(RAW_PROVINCES_ENTRY), b"staged substitution")
                        .map_err(fs_error)?;
                }
                StageFault::Unexpected => {
                    fs::write(staging.join("raw/unexpected.json"), b"unexpected")
                        .map_err(fs_error)?;
                }
            }
            let staged = read_staged_entries(&staging)?;
            for expected in EXPECTED_ENTRIES {
                if staged.get(expected) != entries.get(expected) {
                    return Err(StorageFailure::ContentInvalid(format!(
                        "staged entry differs from supplied content: {expected}"
                    )));
                }
            }
            let actual_identity = verify_quarantine_integrity(&staged)?;
            if actual_identity != evidence_id {
                return Err(StorageFailure::IdentityMismatch(
                    "directory identity does not match independently calculated canonical evidence digest".into(),
                ));
            }
            fs::rename(&staging, &destination).map_err(fs_error)?;
            if let Err(error) = sync_directory_injected(&quarantine_root, fail_after_rename) {
                return Err(StorageFailure::PublishedButUnconfirmed {
                    path: destination.display().to_string(),
                    detail: error.to_string(),
                    cleanup: None,
                });
            }
            Ok(QuarantinedEvidence { path: destination })
        })();
        if result.is_err() && staging.exists() {
            if let Err(cleanup) = fs::remove_dir_all(&staging) {
                return Err(match result {
                    Err(StorageFailure::PublishedButUnconfirmed { path, detail, .. }) => {
                        StorageFailure::PublishedButUnconfirmed {
                            path,
                            detail,
                            cleanup: Some(cleanup.to_string()),
                        }
                    }
                    Err(primary) => StorageFailure::CleanupFailure {
                        primary: primary.to_string(),
                        cleanup: cleanup.to_string(),
                    },
                    Ok(_) => unreachable!(),
                });
            }
        }
        result
    }

    #[cfg(test)]
    pub(crate) fn publish_with_persistence_failure(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
        policy: &AcquisitionPolicy,
    ) -> Result<PublishedEvidence, StorageFailure> {
        self.publish_internal(
            evidence_id,
            entries,
            policy,
            Some(1),
            false,
            StageFault::None,
        )
    }

    #[cfg(test)]
    pub(crate) fn publish_with_post_rename_failure(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
        policy: &AcquisitionPolicy,
    ) -> Result<PublishedEvidence, StorageFailure> {
        self.publish_internal(evidence_id, entries, policy, None, true, StageFault::None)
    }

    #[cfg(test)]
    pub(crate) fn publish_with_staged_substitution(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
        policy: &AcquisitionPolicy,
    ) -> Result<PublishedEvidence, StorageFailure> {
        self.publish_internal(
            evidence_id,
            entries,
            policy,
            None,
            false,
            StageFault::Substitute,
        )
    }

    #[cfg(test)]
    pub(crate) fn publish_with_staged_unexpected_entry(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
        policy: &AcquisitionPolicy,
    ) -> Result<PublishedEvidence, StorageFailure> {
        self.publish_internal(
            evidence_id,
            entries,
            policy,
            None,
            false,
            StageFault::Unexpected,
        )
    }

    fn publish_internal(
        &self,
        evidence_id: &str,
        entries: &BTreeMap<String, Vec<u8>>,
        policy: &AcquisitionPolicy,
        fail_after_entries: Option<usize>,
        fail_after_rename: bool,
        stage_fault: StageFault,
    ) -> Result<PublishedEvidence, StorageFailure> {
        if !is_digest_identity(evidence_id) {
            return Err(StorageFailure::IdentityMismatch(
                "publication identity must be lowercase canonical SHA-256".into(),
            ));
        }
        for expected in EXPECTED_ENTRIES {
            if !entries.contains_key(expected) {
                return Err(StorageFailure::Incomplete(expected.into()));
            }
        }
        if let Some(unexpected) = entries
            .keys()
            .find(|entry| !EXPECTED_ENTRIES.contains(&entry.as_str()))
        {
            return Err(StorageFailure::Path(unexpected.clone()));
        }
        let destination = self.root.join(evidence_id);
        if destination.exists() {
            return Err(StorageFailure::Collision(destination.display().to_string()));
        }
        let staging = self.root.join(format!(".staging-{}", Uuid::new_v4()));
        create_private_directory(&staging)?;
        let result = (|| {
            for (written, (entry, bytes)) in entries.iter().enumerate() {
                let path = safe_child(&staging, entry)?;
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(fs_error)?;
                    set_private_directory(parent)?;
                }
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                let mut file = options.open(&path).map_err(fs_error)?;
                set_private_file(&file)?;
                file.write_all(bytes).map_err(fs_error)?;
                file.sync_all().map_err(fs_error)?;
                reject_link(&path)?;
                if fail_after_entries == Some(written + 1) {
                    return Err(StorageFailure::Filesystem(
                        "test-injected persistence failure".into(),
                    ));
                }
            }
            sync_directory(&staging.join("raw"))?;
            sync_directory(&staging.join("normalized"))?;
            sync_directory(&staging)?;
            match stage_fault {
                StageFault::None => {}
                StageFault::Substitute => {
                    #[cfg(test)]
                    fs::write(staging.join(RAW_PROVINCES_ENTRY), b"staged substitution")
                        .map_err(fs_error)?;
                }
                StageFault::Unexpected => {
                    #[cfg(test)]
                    fs::write(staging.join("raw/unexpected.json"), b"unexpected")
                        .map_err(fs_error)?;
                }
            }
            let staged = read_staged_entries(&staging)?;
            let borrowed = staged
                .iter()
                .map(|(name, bytes)| (name.clone(), bytes.as_slice()))
                .collect();
            let validated = validate_evidence_package(&EvidencePackage::new(borrowed), policy)
                .map_err(|error| StorageFailure::ContentInvalid(error.to_string()))?;
            if validated.evidence_identity().canonical_sha256 != evidence_id {
                return Err(StorageFailure::IdentityMismatch(
                    "directory identity does not match calculated canonical evidence digest".into(),
                ));
            }
            if destination.exists() {
                return Err(StorageFailure::Collision(destination.display().to_string()));
            }
            fs::rename(&staging, &destination).map_err(fs_error)?;
            if let Err(error) = sync_published_root(&self.root, fail_after_rename) {
                return Err(StorageFailure::PublishedButUnconfirmed {
                    path: destination.display().to_string(),
                    detail: error.to_string(),
                    cleanup: None,
                });
            }
            Ok(PublishedEvidence { path: destination })
        })();
        if result.is_err() && staging.exists() {
            if let Err(cleanup) = fs::remove_dir_all(&staging) {
                return Err(match result {
                    Err(StorageFailure::PublishedButUnconfirmed { path, detail, .. }) => {
                        StorageFailure::PublishedButUnconfirmed {
                            path,
                            detail,
                            cleanup: Some(cleanup.to_string()),
                        }
                    }
                    Err(primary) => StorageFailure::CleanupFailure {
                        primary: primary.to_string(),
                        cleanup: cleanup.to_string(),
                    },
                    Ok(_) => unreachable!(),
                });
            }
        }
        result
    }
}

fn safe_child(root: &Path, entry: &str) -> Result<PathBuf, StorageFailure> {
    if !EXPECTED_ENTRIES.contains(&entry) || entry.contains("..") {
        return Err(StorageFailure::Path(entry.into()));
    }
    Ok(root.join(entry))
}

fn validate_entry_shape(entries: &BTreeMap<String, Vec<u8>>) -> Result<(), StorageFailure> {
    for expected in EXPECTED_ENTRIES {
        if !entries.contains_key(expected) {
            return Err(StorageFailure::Incomplete(expected.into()));
        }
    }
    if let Some(unexpected) = entries
        .keys()
        .find(|entry| !EXPECTED_ENTRIES.contains(&entry.as_str()))
    {
        return Err(StorageFailure::Path(unexpected.clone()));
    }
    Ok(())
}

fn verify_quarantine_integrity(
    entries: &BTreeMap<String, Vec<u8>>,
) -> Result<String, StorageFailure> {
    validate_entry_shape(entries)?;
    let manifest = parse_manifest(&entries[MANIFEST_ENTRY])
        .map_err(|error| StorageFailure::ContentInvalid(error.to_string()))?;
    let provenance: crate::georef_acquisition::ProvenanceDocument =
        serde_json::from_slice(&entries[PROVENANCE_ENTRY])
            .map_err(|error| StorageFailure::ContentInvalid(error.to_string()))?;
    let policy = AcquisitionPolicy::approved_initial();
    if provenance.provenance_schema_version != crate::georef_acquisition::PROVENANCE_SCHEMA_VERSION
        || provenance.producer_id.trim().is_empty()
        || provenance.retrieved_at.trim().is_empty()
        || provenance.transformation_policy_id.trim().is_empty()
        || provenance.provinces_url_chain.is_empty()
        || provenance.localities_url_chain.is_empty()
        || provenance.provinces_url_chain.len() > usize::from(policy.limits().max_redirects()) + 1
        || provenance.localities_url_chain.len() > usize::from(policy.limits().max_redirects()) + 1
    {
        return Err(StorageFailure::ContentInvalid(
            "provenance metadata is incomplete or unsupported".into(),
        ));
    }
    for url in &provenance.provinces_url_chain {
        policy
            .validate_source(url, crate::georef_acquisition::ArtifactRole::Provinces)
            .map_err(|error| StorageFailure::ContentInvalid(error.to_string()))?;
    }
    for url in &provenance.localities_url_chain {
        policy
            .validate_source(url, crate::georef_acquisition::ArtifactRole::Localities)
            .map_err(|error| StorageFailure::ContentInvalid(error.to_string()))?;
    }
    let raw = manifest
        .raw_sha256
        .as_ref()
        .ok_or_else(|| StorageFailure::ContentInvalid("raw_sha256 is required".into()))?;
    if sha256_hex(&entries[RAW_PROVINCES_ENTRY]) != raw.provincias_json
        || sha256_hex(&entries[RAW_LOCALITIES_ENTRY]) != raw.localidades_json
        || sha256_hex(&entries[NORMALIZED_PROVINCES_ENTRY])
            != manifest.normalized_sha256.provinces_json
        || sha256_hex(&entries[NORMALIZED_LOCALITIES_ENTRY])
            != manifest.normalized_sha256.localities_json
    {
        return Err(StorageFailure::ContentInvalid(
            "manifest hashes do not match staged artifact bytes".into(),
        ));
    }
    if !policy.limits().accepts(
        entries[RAW_PROVINCES_ENTRY].len(),
        entries[RAW_LOCALITIES_ENTRY].len(),
    ) {
        return Err(StorageFailure::ContentInvalid(
            "raw artifacts exceed approved resource limits".into(),
        ));
    }
    if provenance.snapshot_id != manifest.snapshot_id
        || provenance.schema_version != manifest.schema_version
        || provenance.raw_provinces_sha256 != raw.provincias_json
        || provenance.raw_localities_sha256 != raw.localidades_json
        || provenance.normalized_provinces_sha256 != manifest.normalized_sha256.provinces_json
        || provenance.normalized_localities_sha256 != manifest.normalized_sha256.localities_json
    {
        return Err(StorageFailure::ContentInvalid(
            "provenance does not bind manifest and artifact hashes".into(),
        ));
    }
    if provenance.publisher_signature.is_some() {
        return Err(StorageFailure::ContentInvalid(
            "publisher signature claims are unsupported".into(),
        ));
    }
    validate_candidate(
        manifest.clone(),
        &entries[NORMALIZED_PROVINCES_ENTRY],
        &entries[NORMALIZED_LOCALITIES_ENTRY],
    )
    .map_err(|error| StorageFailure::ContentInvalid(error.to_string()))?;
    let borrowed = entries
        .iter()
        .map(|(name, bytes)| (name.clone(), bytes.as_slice()))
        .collect();
    let package = crate::georef_acquisition::EvidencePackage::new(borrowed);
    let digest =
        crate::georef_acquisition::canonical_evidence_digest(&manifest, &package, &provenance)
            .map_err(|error| StorageFailure::ContentInvalid(error.to_string()))?;
    if provenance.evidence_id.as_deref() != Some(digest.as_str())
        || provenance.canonical_evidence_sha256.as_deref() != Some(digest.as_str())
    {
        return Err(StorageFailure::IdentityMismatch(
            "provenance identity does not match calculated canonical evidence digest".into(),
        ));
    }
    Ok(digest)
}

fn reject_link(path: &Path) -> Result<(), StorageFailure> {
    let metadata = fs::symlink_metadata(path).map_err(fs_error)?;
    if metadata.file_type().is_symlink() {
        return Err(StorageFailure::Path(format!("link: {}", path.display())));
    }
    #[cfg(unix)]
    if metadata.is_file() {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() > 1 {
            return Err(StorageFailure::Path(format!(
                "hard link: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn set_private_directory(path: &Path) -> Result<(), StorageFailure> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(fs_error)?;
    }
    Ok(())
}

fn create_private_directory(path: &Path) -> Result<(), StorageFailure> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(path)
            .map_err(fs_error)?;
    }
    #[cfg(not(unix))]
    fs::create_dir(path).map_err(fs_error)?;
    Ok(())
}

fn ensure_private_existing_directory(path: &Path) -> Result<(), StorageFailure> {
    if !path.is_dir() {
        return Err(StorageFailure::Root(format!(
            "storage root is not a directory: {}",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path).map_err(fs_error)?.permissions().mode() & 0o777;
        if mode != 0o700 {
            return Err(StorageFailure::Root(format!(
                "existing storage root is not already private: {mode:o}"
            )));
        }
    }
    Ok(())
}

fn set_private_file(file: &File) -> Result<(), StorageFailure> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(fs_error)?;
    }
    Ok(())
}

fn sync_directory(path: &Path) -> Result<(), StorageFailure> {
    File::open(path)
        .and_then(|file| file.sync_all())
        .map_err(fs_error)
}

fn fs_error(error: std::io::Error) -> StorageFailure {
    StorageFailure::Filesystem(error.to_string())
}

fn is_digest_identity(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn read_staged_entries(staging: &Path) -> Result<BTreeMap<String, Vec<u8>>, StorageFailure> {
    inspect_staged_tree(staging)?;
    let mut entries = BTreeMap::new();
    for entry in EXPECTED_ENTRIES {
        let path = safe_child(staging, entry)?;
        reject_link(&path)?;
        entries.insert(entry.into(), fs::read(path).map_err(fs_error)?);
    }
    Ok(entries)
}

fn sync_published_root(path: &Path, inject_failure: bool) -> Result<(), StorageFailure> {
    sync_directory_injected(path, inject_failure)
}

fn sync_directory_injected(path: &Path, inject_failure: bool) -> Result<(), StorageFailure> {
    if inject_failure {
        return Err(StorageFailure::Filesystem(
            "test-injected final synchronization failure".into(),
        ));
    }
    sync_directory(path)
}

fn inspect_staged_tree(staging: &Path) -> Result<(), StorageFailure> {
    for entry in fs::read_dir(staging).map_err(fs_error)? {
        let entry = entry.map_err(fs_error)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        reject_link(&path)?;
        match name.as_str() {
            "raw" => inspect_staged_directory(&path, &[RAW_PROVINCES_ENTRY, RAW_LOCALITIES_ENTRY])?,
            "normalized" => inspect_staged_directory(
                &path,
                &[NORMALIZED_PROVINCES_ENTRY, NORMALIZED_LOCALITIES_ENTRY],
            )?,
            MANIFEST_ENTRY | PROVENANCE_ENTRY if path.is_file() => {}
            _ => return Err(StorageFailure::Path(name)),
        }
    }
    Ok(())
}

fn inspect_staged_directory(path: &Path, expected: &[&str]) -> Result<(), StorageFailure> {
    if !path.is_dir() {
        return Err(StorageFailure::Path(path.display().to_string()));
    }
    let directory = path.file_name().unwrap().to_string_lossy();
    for entry in fs::read_dir(path).map_err(fs_error)? {
        let entry = entry.map_err(fs_error)?;
        let child = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        reject_link(&child)?;
        let relative = format!("{directory}/{name}");
        if !expected.contains(&relative.as_str()) || !child.is_file() {
            return Err(StorageFailure::Path(relative));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "georef_acquisition_storage_acceptance.rs"]
mod acceptance;
