//! Atomic retention of raw Georef acquisition evidence.
//!
//! This format is deliberately separate from the accepted six-entry package.
//! It retains only the original response bytes and observed acquisition
//! metadata; it does not validate or publish a normalized snapshot.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::georef_acquisition::{AcquisitionPolicy, ArtifactRole};
use crate::georef_acquisition_transport::AcquiredArtifact;

pub const RAW_EVIDENCE_FORMAT_VERSION: u32 = 1;
pub const RAW_PROVINCES_ENTRY: &str = "raw/provincias.json";
pub const RAW_LOCALITIES_ENTRY: &str = "raw/localidades.json";
pub const RAW_METADATA_ENTRY: &str = "metadata.json";

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StageFault {
    None,
    Substitute,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawArtifactMetadata {
    pub role: String,
    pub requested_url: String,
    pub final_url: String,
    pub redirect_chain: Vec<String>,
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub content_type: String,
    pub content_encoding: Option<String>,
    pub content_length: Option<u64>,
    pub byte_count: usize,
    pub retrieved_at: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawAcquisitionMetadata {
    pub evidence_format_version: u32,
    pub toolchain: String,
    pub acquisition_policy: String,
    pub acquisition_elapsed_ms: u128,
    pub tls_verification: String,
    pub provinces: RawArtifactMetadata,
    pub localities: RawArtifactMetadata,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawAcquisitionEvidence {
    pub provinces: Vec<u8>,
    pub localities: Vec<u8>,
    pub metadata: RawAcquisitionMetadata,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RawStorageFailure {
    #[error("raw evidence root is invalid: {0}")]
    Root(String),
    #[error("unexpected raw evidence path: {0}")]
    Path(String),
    #[error("raw evidence collision: {0}")]
    Collision(String),
    #[error("raw evidence content is invalid: {0}")]
    Content(String),
    #[error("raw evidence filesystem operation failed: {0}")]
    Filesystem(String),
    #[error(
        "raw evidence was published but final synchronization is unconfirmed at {path}: {detail}"
    )]
    PublishedButUnconfirmed { path: String, detail: String },
    #[error("raw evidence publication failed: {primary}; cleanup failed independently: {cleanup}")]
    CleanupFailure { primary: String, cleanup: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedRawEvidence {
    path: PathBuf,
    evidence_id: String,
}

impl PublishedRawEvidence {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn evidence_id(&self) -> &str {
        &self.evidence_id
    }
}

#[derive(Debug, Clone)]
pub struct RawEvidenceStorage {
    root: PathBuf,
}

impl RawEvidenceStorage {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, RawStorageFailure> {
        let root = root.into();
        if root.exists() {
            reject_link(&root)?;
            ensure_private_directory(&root)?;
        } else {
            create_private_directory(&root)?;
        }
        Ok(Self { root })
    }

    pub fn publish(
        &self,
        evidence: &RawAcquisitionEvidence,
    ) -> Result<PublishedRawEvidence, RawStorageFailure> {
        self.publish_internal(evidence, false, false, StageFault::None)
    }

    #[cfg(test)]
    pub(crate) fn publish_with_persistence_failure(
        &self,
        evidence: &RawAcquisitionEvidence,
    ) -> Result<PublishedRawEvidence, RawStorageFailure> {
        self.publish_internal(evidence, true, false, StageFault::None)
    }

    #[cfg(test)]
    pub(crate) fn publish_with_post_rename_failure(
        &self,
        evidence: &RawAcquisitionEvidence,
    ) -> Result<PublishedRawEvidence, RawStorageFailure> {
        self.publish_internal(evidence, false, true, StageFault::None)
    }

    #[cfg(test)]
    pub(crate) fn publish_with_staged_substitution(
        &self,
        evidence: &RawAcquisitionEvidence,
    ) -> Result<PublishedRawEvidence, RawStorageFailure> {
        self.publish_internal(evidence, false, false, StageFault::Substitute)
    }

    fn publish_internal(
        &self,
        evidence: &RawAcquisitionEvidence,
        fail_after_persistence: bool,
        fail_after_rename: bool,
        stage_fault: StageFault,
    ) -> Result<PublishedRawEvidence, RawStorageFailure> {
        let _ = stage_fault;
        let metadata_bytes = serde_json::to_vec(&evidence.metadata)
            .map_err(|error| RawStorageFailure::Content(error.to_string()))?;
        let evidence_id =
            content_identity(&evidence.provinces, &evidence.localities, &metadata_bytes);
        let destination = self.root.join(&evidence_id);
        if destination.exists() {
            return Err(RawStorageFailure::Collision(
                destination.display().to_string(),
            ));
        }
        let staging = self.root.join(format!(".staging-{}", Uuid::new_v4()));
        create_private_directory(&staging)?;
        let result = (|| {
            write_private_file(&staging.join(RAW_PROVINCES_ENTRY), &evidence.provinces)?;
            if fail_after_persistence {
                return Err(RawStorageFailure::Filesystem(
                    "test-injected persistence failure".into(),
                ));
            }
            write_private_file(&staging.join(RAW_LOCALITIES_ENTRY), &evidence.localities)?;
            write_private_file(&staging.join(RAW_METADATA_ENTRY), &metadata_bytes)?;
            sync_directory(&staging.join("raw"))?;
            sync_directory(&staging)?;
            #[cfg(test)]
            if stage_fault == StageFault::Substitute {
                fs::write(staging.join(RAW_PROVINCES_ENTRY), b"substitution").map_err(fs_error)?;
            }
            let reopened = reopen_and_verify(&staging)?;
            if reopened != evidence_id {
                return Err(RawStorageFailure::Content(
                    "reopened staged bytes do not match calculated evidence identity".into(),
                ));
            }
            if destination.exists() {
                return Err(RawStorageFailure::Collision(
                    destination.display().to_string(),
                ));
            }
            fs::rename(&staging, &destination).map_err(fs_error)?;
            if fail_after_rename {
                return Err(RawStorageFailure::PublishedButUnconfirmed {
                    path: destination.display().to_string(),
                    detail: "test-injected final synchronization failure".into(),
                });
            }
            sync_directory(&self.root).map_err(|error| {
                RawStorageFailure::PublishedButUnconfirmed {
                    path: destination.display().to_string(),
                    detail: error.to_string(),
                }
            })?;
            Ok(PublishedRawEvidence {
                path: destination,
                evidence_id,
            })
        })();
        if result.is_err() && staging.exists() {
            if let Err(cleanup) = fs::remove_dir_all(&staging) {
                return Err(match result {
                    Err(RawStorageFailure::PublishedButUnconfirmed { path, detail }) => {
                        RawStorageFailure::PublishedButUnconfirmed {
                            path,
                            detail: format!("{detail}; cleanup failed: {cleanup}"),
                        }
                    }
                    Err(primary) => RawStorageFailure::CleanupFailure {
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

pub fn evidence_from_artifacts(
    artifacts: &[AcquiredArtifact; 2],
    policy: &AcquisitionPolicy,
    elapsed_ms: u128,
) -> Result<RawAcquisitionEvidence, RawStorageFailure> {
    let provinces = artifacts
        .iter()
        .find(|artifact| artifact.role == ArtifactRole::Provinces)
        .ok_or_else(|| RawStorageFailure::Content("missing provinces artifact".into()))?;
    let localities = artifacts
        .iter()
        .find(|artifact| artifact.role == ArtifactRole::Localities)
        .ok_or_else(|| RawStorageFailure::Content("missing localities artifact".into()))?;
    Ok(RawAcquisitionEvidence {
        provinces: provinces.bytes.clone(),
        localities: localities.bytes.clone(),
        metadata: RawAcquisitionMetadata {
            evidence_format_version: RAW_EVIDENCE_FORMAT_VERSION,
            toolchain: "rustc 1.88.0; cargo 1.88.0".into(),
            acquisition_policy: format!(
                "approved_initial; provinces_limit={}; localities_limit={}; combined_limit={}; connection_timeout_seconds={}; inactivity_timeout_seconds={}; total_deadline_seconds={}; max_redirects={}; automatic_retries={}; identity_content_encoding={}",
                policy.limits().provinces_bytes(),
                policy.limits().localities_bytes(),
                policy.limits().combined_bytes(),
                policy.limits().connection_timeout_seconds(),
                policy.limits().inactivity_timeout_seconds(),
                policy.limits().total_deadline_seconds(),
                policy.limits().max_redirects(),
                policy.limits().automatic_retries(),
                policy.limits().identity_content_encoding(),
            ),
            acquisition_elapsed_ms: elapsed_ms,
            tls_verification: "not separately exposed by the transport; HTTPS request completed under locked rustls/webpki-roots configuration".into(),
            provinces: artifact_metadata(provinces),
            localities: artifact_metadata(localities),
        },
    })
}

fn artifact_metadata(artifact: &AcquiredArtifact) -> RawArtifactMetadata {
    RawArtifactMetadata {
        role: format!("{:?}", artifact.role),
        requested_url: artifact.requested_url.clone(),
        final_url: artifact.final_url.clone(),
        redirect_chain: artifact.redirect_chain.clone(),
        status: artifact.status,
        headers: artifact.response_headers.clone(),
        content_type: artifact.content_type.clone(),
        content_encoding: artifact.response_headers.get("content-encoding").cloned(),
        content_length: artifact.content_length,
        byte_count: artifact.bytes.len(),
        retrieved_at: artifact.retrieved_at.clone(),
        sha256: artifact.sha256.clone(),
    }
}

fn reopen_and_verify(staging: &Path) -> Result<String, RawStorageFailure> {
    let provinces = read_exact_file(&staging.join(RAW_PROVINCES_ENTRY))?;
    let localities = read_exact_file(&staging.join(RAW_LOCALITIES_ENTRY))?;
    let metadata_bytes = read_exact_file(&staging.join(RAW_METADATA_ENTRY))?;
    let _: RawAcquisitionMetadata = serde_json::from_slice(&metadata_bytes)
        .map_err(|error| RawStorageFailure::Content(error.to_string()))?;
    Ok(content_identity(&provinces, &localities, &metadata_bytes))
}

fn content_identity(provinces: &[u8], localities: &[u8], metadata: &[u8]) -> String {
    let mut hasher = Sha256::new();
    for bytes in [provinces, localities, metadata] {
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn read_exact_file(path: &Path) -> Result<Vec<u8>, RawStorageFailure> {
    reject_link(path)?;
    fs::read(path).map_err(fs_error)
}

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), RawStorageFailure> {
    if let Some(parent) = path.parent() {
        create_private_directory(parent)?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(fs_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(fs_error)?;
    }
    file.write_all(bytes).map_err(fs_error)?;
    file.sync_all().map_err(fs_error)
}

fn reject_link(path: &Path) -> Result<(), RawStorageFailure> {
    let metadata = fs::symlink_metadata(path).map_err(fs_error)?;
    if metadata.file_type().is_symlink() {
        return Err(RawStorageFailure::Path(format!("link: {}", path.display())));
    }
    #[cfg(unix)]
    if metadata.is_file() {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() > 1 {
            return Err(RawStorageFailure::Path(format!(
                "hard link: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn create_private_directory(path: &Path) -> Result<(), RawStorageFailure> {
    if path.exists() {
        ensure_private_directory(path)
    } else {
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
}

fn ensure_private_directory(path: &Path) -> Result<(), RawStorageFailure> {
    if !path.is_dir() {
        return Err(RawStorageFailure::Root(format!(
            "not a directory: {}",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path).map_err(fs_error)?.permissions().mode() & 0o777;
        if mode != 0o700 {
            return Err(RawStorageFailure::Root(format!(
                "directory mode is {mode:o}"
            )));
        }
    }
    Ok(())
}

fn sync_directory(path: &Path) -> Result<(), RawStorageFailure> {
    File::open(path)
        .and_then(|file| file.sync_all())
        .map_err(fs_error)
}

fn fs_error(error: std::io::Error) -> RawStorageFailure {
    RawStorageFailure::Filesystem(error.to_string())
}

#[cfg(test)]
#[path = "georef_acquisition_raw_storage_acceptance.rs"]
mod acceptance;
