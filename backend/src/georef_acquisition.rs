//! Deterministic, network-independent Georef acquisition and provenance foundation.
//!
//! This module validates reviewed evidence packages only. It does not perform
//! network acquisition, operator authentication, capability issuance, or
//! database admission.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::georef_validation::{
    INITIAL_LOCALITIES_SHA256, INITIAL_PROVINCES_SHA256, INITIAL_SNAPSHOT_ID, ManifestDto,
    ValidatedCandidate, validate_candidate,
};

pub const PROVENANCE_SCHEMA_VERSION: u32 = 1;
pub const CANONICAL_EVIDENCE_SCHEMA_VERSION: u32 = 1;
pub const RAW_PROVINCES_ENTRY: &str = "raw/provincias.json";
pub const RAW_LOCALITIES_ENTRY: &str = "raw/localidades.json";
pub const NORMALIZED_PROVINCES_ENTRY: &str = "normalized/provinces.json";
pub const NORMALIZED_LOCALITIES_ENTRY: &str = "normalized/localities.json";
pub const MANIFEST_ENTRY: &str = "manifest.json";
pub const PROVENANCE_ENTRY: &str = "provenance.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ArtifactRole {
    Provinces,
    Localities,
}

/// The approved limits cannot be constructed or mutated by ordinary callers.
///
/// ```compile_fail
/// use bookflow_backend::georef_acquisition::ResourceLimits;
/// let mut limits = ResourceLimits::approved();
/// limits.combined_bytes = 1;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimits {
    provinces_bytes: usize,
    localities_bytes: usize,
    combined_bytes: usize,
    connection_timeout_seconds: u64,
    inactivity_timeout_seconds: u64,
    total_deadline_seconds: u64,
    max_redirects: u8,
    automatic_retries: bool,
    identity_content_encoding: bool,
}

impl ResourceLimits {
    pub const fn approved() -> Self {
        Self {
            provinces_bytes: 1 << 20,
            localities_bytes: 16 << 20,
            combined_bytes: 17 << 20,
            connection_timeout_seconds: 5,
            inactivity_timeout_seconds: 10,
            total_deadline_seconds: 60,
            max_redirects: 2,
            automatic_retries: false,
            identity_content_encoding: true,
        }
    }

    pub const fn accepts(&self, provinces: usize, localities: usize) -> bool {
        let Some(combined) = provinces.checked_add(localities) else {
            return false;
        };
        provinces <= self.provinces_bytes
            && localities <= self.localities_bytes
            && combined <= self.combined_bytes
    }

    pub const fn provinces_bytes(&self) -> usize {
        self.provinces_bytes
    }
    pub const fn localities_bytes(&self) -> usize {
        self.localities_bytes
    }
    pub const fn combined_bytes(&self) -> usize {
        self.combined_bytes
    }
    pub const fn connection_timeout_seconds(&self) -> u64 {
        self.connection_timeout_seconds
    }
    pub const fn inactivity_timeout_seconds(&self) -> u64 {
        self.inactivity_timeout_seconds
    }
    pub const fn total_deadline_seconds(&self) -> u64 {
        self.total_deadline_seconds
    }
    pub const fn automatic_retries(&self) -> bool {
        self.automatic_retries
    }
    pub const fn identity_content_encoding(&self) -> bool {
        self.identity_content_encoding
    }
}

/// The approved policy is intentionally an opaque value: no public constructor
/// accepts caller-selected hosts, paths, transport requirements, or limits.
///
/// ```compile_fail
/// use bookflow_backend::georef_acquisition::AcquisitionPolicy;
/// let mut policy = AcquisitionPolicy::approved_initial();
/// policy.source_host = "evil.example".into();
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcquisitionPolicy {
    source_host: String,
    provinces_path: String,
    localities_path: String,
    limits: ResourceLimits,
    #[cfg(test)]
    test_port: Option<u16>,
}

impl AcquisitionPolicy {
    pub fn approved_initial() -> Self {
        Self {
            source_host: "apis.datos.gob.ar".into(),
            provinces_path: "/georef/api/v2.0/provincias.json".into(),
            localities_path: "/georef/api/v2.0/localidades.json".into(),
            limits: ResourceLimits::approved(),
            #[cfg(test)]
            test_port: None,
        }
    }

    pub fn validate_source(&self, url: &str, role: ArtifactRole) -> Result<(), SecurityRejection> {
        let parsed = reqwest::Url::parse(url)
            .map_err(|error| SecurityRejection::SourcePolicy(error.to_string()))?;
        let expected_path = match role {
            ArtifactRole::Provinces => &self.provinces_path,
            ArtifactRole::Localities => &self.localities_path,
        };
        let port_ok = {
            #[cfg(test)]
            if let Some(port) = self.test_port {
                parsed.port() == Some(port)
            } else {
                parsed.port().is_none()
            }
            #[cfg(not(test))]
            {
                parsed.port().is_none()
            }
        };
        if parsed.scheme() != "https"
            || parsed.host_str() != Some(self.source_host.as_str())
            || !port_ok
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.path() != expected_path
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(SecurityRejection::SourcePolicy(format!(
                "URL is not the exact allowlisted {role:?} source"
            )));
        }
        Ok(())
    }

    pub fn source_url(&self, role: ArtifactRole) -> String {
        let path = match role {
            ArtifactRole::Provinces => &self.provinces_path,
            ArtifactRole::Localities => &self.localities_path,
        };
        #[cfg(test)]
        if let Some(port) = self.test_port {
            return format!("https://{}:{}{}", self.source_host, port, path);
        }
        format!("https://{}{}", self.source_host, path)
    }

    #[cfg(test)]
    pub(crate) fn test_loopback(port: u16) -> Self {
        Self::test_loopback_with_limits(port, ResourceLimits::approved())
    }

    #[cfg(test)]
    pub(crate) fn test_loopback_with_limits(port: u16, limits: ResourceLimits) -> Self {
        Self {
            source_host: "127.0.0.1".into(),
            provinces_path: "/georef/api/v2.0/provincias.json".into(),
            localities_path: "/georef/api/v2.0/localidades.json".into(),
            limits,
            test_port: Some(port),
        }
    }

    #[cfg(test)]
    pub(crate) const fn test_limits(
        connection_timeout_seconds: u64,
        inactivity_timeout_seconds: u64,
        total_deadline_seconds: u64,
    ) -> ResourceLimits {
        let approved = ResourceLimits::approved();
        ResourceLimits {
            connection_timeout_seconds,
            inactivity_timeout_seconds,
            total_deadline_seconds,
            ..approved
        }
    }

    pub const fn limits(&self) -> &ResourceLimits {
        &self.limits
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvenanceDocument {
    pub provenance_schema_version: u32,
    pub evidence_id: Option<String>,
    pub snapshot_id: String,
    pub schema_version: u32,
    pub normalized_provinces_sha256: String,
    pub normalized_localities_sha256: String,
    pub raw_provinces_sha256: String,
    pub raw_localities_sha256: String,
    pub producer_id: String,
    pub provinces_url_chain: Vec<String>,
    pub localities_url_chain: Vec<String>,
    pub tls_verified: bool,
    pub retrieved_at: String,
    pub transformation_policy_id: String,
    pub publisher_signature: Option<String>,
    pub canonical_evidence_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotIdentity {
    pub snapshot_id: String,
    pub schema_version: u32,
    pub provinces_sha256: String,
    pub localities_sha256: String,
    pub province_count: usize,
    pub locality_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceIdentity {
    pub canonical_sha256: String,
}

/// The reference is opaque and can only be supplied by a trusted binding
/// seam. Ordinary consumers cannot construct it from package contents.
///
/// ```compile_fail
/// use bookflow_backend::georef_acquisition::TrustedEvidenceReference;
/// let _ = TrustedEvidenceReference { digest: "x".into() };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedEvidenceReference {
    digest: String,
}

impl TrustedEvidenceReference {
    #[cfg(test)]
    pub(crate) fn test_only(digest: String) -> Self {
        Self { digest }
    }
}

/// A successful trusted binding is opaque and has no public constructor.
///
/// ```compile_fail
/// use bookflow_backend::georef_acquisition::TrustedEvidenceBinding;
/// let _ = TrustedEvidenceBinding { evidence_digest: "x".into() };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedEvidenceBinding {
    evidence_digest: String,
}

impl TrustedEvidenceBinding {
    pub fn evidence_digest(&self) -> &str {
        &self.evidence_digest
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidencePackage<'a> {
    entries: BTreeMap<String, &'a [u8]>,
}

impl<'a> EvidencePackage<'a> {
    pub fn new(entries: BTreeMap<String, &'a [u8]>) -> Self {
        Self { entries }
    }

    #[cfg(test)]
    pub(crate) fn into_entries_for_test(self) -> BTreeMap<String, &'a [u8]> {
        self.entries
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEvidence {
    candidate: ValidatedCandidate,
    snapshot_identity: SnapshotIdentity,
    evidence_identity: EvidenceIdentity,
    provenance: ProvenanceDocument,
}

impl ValidatedEvidence {
    pub fn candidate(&self) -> &ValidatedCandidate {
        &self.candidate
    }
    pub fn snapshot_identity(&self) -> &SnapshotIdentity {
        &self.snapshot_identity
    }
    pub fn evidence_identity(&self) -> &EvidenceIdentity {
        &self.evidence_identity
    }
    pub fn provenance(&self) -> &ProvenanceDocument {
        &self.provenance
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecurityRejection {
    #[error("source policy rejected: {0}")]
    SourcePolicy(String),
    #[error("resource limit rejected: {0}")]
    ResourceLimit(String),
    #[error("malformed manifest: {0}")]
    MalformedManifest(String),
    #[error("malformed provenance: {0}")]
    MalformedProvenance(String),
    #[error("missing package entry: {0}")]
    MissingPackageEntry(String),
    #[error("unexpected package entry: {0}")]
    UnexpectedPackageEntry(String),
    #[error("raw checksum mismatch for {0}")]
    RawChecksumMismatch(&'static str),
    #[error("normalized checksum mismatch for {0}")]
    NormalizedChecksumMismatch(&'static str),
    #[error("candidate validation rejected: {0}")]
    CandidateValidation(String),
    #[error("provenance identity mismatch: {0}")]
    ProvenanceIdentityMismatch(String),
    #[error("evidence identity mismatch: {0}")]
    EvidenceIdentityMismatch(String),
    #[error("unsupported publisher signature claim")]
    UnsupportedPublisherSignature,
    #[error("trusted evidence binding rejected: {0}")]
    TrustedBinding(String),
    #[error("approved baseline mismatch: {0}")]
    BaselineMismatch(String),
}

pub fn snapshot_identity(manifest: &ManifestDto) -> SnapshotIdentity {
    SnapshotIdentity {
        snapshot_id: manifest.snapshot_id.clone(),
        schema_version: manifest.schema_version,
        provinces_sha256: manifest.normalized_sha256.provinces_json.clone(),
        localities_sha256: manifest.normalized_sha256.localities_json.clone(),
        province_count: manifest.record_counts.provinces,
        locality_count: manifest.record_counts.localities,
    }
}

#[derive(Serialize)]
struct CanonicalEvidence<'a> {
    canonical_representation_version: u32,
    manifest: CanonicalManifest<'a>,
    raw_artifacts: [CanonicalArtifact<'a>; 2],
    normalized_artifacts: [CanonicalArtifact<'a>; 2],
    provenance: CanonicalProvenance<'a>,
}

#[derive(Serialize)]
struct CanonicalManifest<'a> {
    snapshot_id: &'a str,
    schema_version: u32,
    retrieved_at: &'a Option<String>,
    source: &'a Option<String>,
    source_urls: &'a Option<Vec<String>>,
    raw_sha256: Option<CanonicalRawHashes<'a>>,
    normalized_sha256: CanonicalHashes<'a>,
    record_counts: CanonicalCounts,
    transformation: &'a Option<String>,
    license: &'a Option<String>,
    attribution: &'a Option<String>,
    modified: &'a Option<bool>,
}

#[derive(Serialize)]
struct CanonicalRawHashes<'a> {
    provincias_json: &'a str,
    localidades_json: &'a str,
}

#[derive(Serialize)]
struct CanonicalHashes<'a> {
    provinces_json: &'a str,
    localities_json: &'a str,
}

#[derive(Serialize)]
struct CanonicalCounts {
    provinces: usize,
    localities: usize,
}

#[derive(Serialize)]
struct CanonicalArtifact<'a> {
    role: &'a str,
    entry: &'a str,
    sha256: String,
}

#[derive(Serialize)]
struct CanonicalProvenance<'a> {
    provenance_schema_version: u32,
    snapshot_id: &'a str,
    schema_version: u32,
    normalized_provinces_sha256: &'a str,
    normalized_localities_sha256: &'a str,
    raw_provinces_sha256: &'a str,
    raw_localities_sha256: &'a str,
    producer_id: &'a str,
    provinces_url_chain: &'a Vec<String>,
    localities_url_chain: &'a Vec<String>,
    tls_verified: bool,
    retrieved_at: &'a str,
    transformation_policy_id: &'a str,
    publisher_signature: &'a Option<String>,
}

/// Hashes a versioned representation with self-referential identity fields
/// removed. Retrieval and manifest metadata remain evidence metadata and
/// therefore change evidence identity without changing snapshot identity.
pub fn canonical_evidence_digest(
    manifest: &ManifestDto,
    package: &EvidencePackage<'_>,
    provenance: &ProvenanceDocument,
) -> Result<String, SecurityRejection> {
    let raw_provinces = package
        .entries
        .get(RAW_PROVINCES_ENTRY)
        .ok_or_else(|| SecurityRejection::MissingPackageEntry(RAW_PROVINCES_ENTRY.into()))?;
    let raw_localities = package
        .entries
        .get(RAW_LOCALITIES_ENTRY)
        .ok_or_else(|| SecurityRejection::MissingPackageEntry(RAW_LOCALITIES_ENTRY.into()))?;
    let normalized_provinces = package
        .entries
        .get(NORMALIZED_PROVINCES_ENTRY)
        .ok_or_else(|| SecurityRejection::MissingPackageEntry(NORMALIZED_PROVINCES_ENTRY.into()))?;
    let normalized_localities = package
        .entries
        .get(NORMALIZED_LOCALITIES_ENTRY)
        .ok_or_else(|| {
            SecurityRejection::MissingPackageEntry(NORMALIZED_LOCALITIES_ENTRY.into())
        })?;
    let canonical = CanonicalEvidence {
        canonical_representation_version: CANONICAL_EVIDENCE_SCHEMA_VERSION,
        manifest: CanonicalManifest {
            snapshot_id: &manifest.snapshot_id,
            schema_version: manifest.schema_version,
            retrieved_at: &manifest.retrieved_at,
            source: &manifest.source,
            source_urls: &manifest.source_urls,
            raw_sha256: manifest.raw_sha256.as_ref().map(|raw| CanonicalRawHashes {
                provincias_json: &raw.provincias_json,
                localidades_json: &raw.localidades_json,
            }),
            normalized_sha256: CanonicalHashes {
                provinces_json: &manifest.normalized_sha256.provinces_json,
                localities_json: &manifest.normalized_sha256.localities_json,
            },
            record_counts: CanonicalCounts {
                provinces: manifest.record_counts.provinces,
                localities: manifest.record_counts.localities,
            },
            transformation: &manifest.transformation,
            license: &manifest.license,
            attribution: &manifest.attribution,
            modified: &manifest.modified,
        },
        raw_artifacts: [
            CanonicalArtifact {
                role: "provinces",
                entry: RAW_PROVINCES_ENTRY,
                sha256: sha256_hex(raw_provinces),
            },
            CanonicalArtifact {
                role: "localities",
                entry: RAW_LOCALITIES_ENTRY,
                sha256: sha256_hex(raw_localities),
            },
        ],
        normalized_artifacts: [
            CanonicalArtifact {
                role: "provinces",
                entry: NORMALIZED_PROVINCES_ENTRY,
                sha256: sha256_hex(normalized_provinces),
            },
            CanonicalArtifact {
                role: "localities",
                entry: NORMALIZED_LOCALITIES_ENTRY,
                sha256: sha256_hex(normalized_localities),
            },
        ],
        provenance: CanonicalProvenance {
            provenance_schema_version: provenance.provenance_schema_version,
            snapshot_id: &provenance.snapshot_id,
            schema_version: provenance.schema_version,
            normalized_provinces_sha256: &provenance.normalized_provinces_sha256,
            normalized_localities_sha256: &provenance.normalized_localities_sha256,
            raw_provinces_sha256: &provenance.raw_provinces_sha256,
            raw_localities_sha256: &provenance.raw_localities_sha256,
            producer_id: &provenance.producer_id,
            provinces_url_chain: &provenance.provinces_url_chain,
            localities_url_chain: &provenance.localities_url_chain,
            tls_verified: provenance.tls_verified,
            retrieved_at: &provenance.retrieved_at,
            transformation_policy_id: &provenance.transformation_policy_id,
            publisher_signature: &provenance.publisher_signature,
        },
    };
    let bytes = serde_json::to_vec(&canonical).expect("canonical evidence DTO is serializable");
    Ok(sha256_hex(&bytes))
}

pub fn bind_trusted_evidence(
    evidence: &ValidatedEvidence,
    reference: &TrustedEvidenceReference,
) -> Result<TrustedEvidenceBinding, SecurityRejection> {
    let declared =
        evidence.provenance.evidence_id.as_deref().ok_or_else(|| {
            SecurityRejection::TrustedBinding("evidence identity is absent".into())
        })?;
    if declared != evidence.evidence_identity.canonical_sha256
        || reference.digest != evidence.evidence_identity.canonical_sha256
    {
        return Err(SecurityRejection::TrustedBinding(
            "independent trusted reference does not match calculated evidence identity".into(),
        ));
    }
    Ok(TrustedEvidenceBinding {
        evidence_digest: reference.digest.clone(),
    })
}

pub fn validate_evidence_package(
    package: &EvidencePackage<'_>,
    policy: &AcquisitionPolicy,
) -> Result<ValidatedEvidence, SecurityRejection> {
    let expected = [
        RAW_PROVINCES_ENTRY,
        RAW_LOCALITIES_ENTRY,
        NORMALIZED_PROVINCES_ENTRY,
        NORMALIZED_LOCALITIES_ENTRY,
        MANIFEST_ENTRY,
        PROVENANCE_ENTRY,
    ];
    for entry in expected {
        if !package.entries.contains_key(entry) {
            return Err(SecurityRejection::MissingPackageEntry(entry.into()));
        }
    }
    if let Some(unexpected) = package
        .entries
        .keys()
        .find(|entry| !expected.contains(&entry.as_str()))
    {
        return Err(SecurityRejection::UnexpectedPackageEntry(
            unexpected.clone(),
        ));
    }

    let manifest: ManifestDto = serde_json::from_slice(package.entries[MANIFEST_ENTRY])
        .map_err(|error| SecurityRejection::MalformedManifest(error.to_string()))?;
    let provenance: ProvenanceDocument = serde_json::from_slice(package.entries[PROVENANCE_ENTRY])
        .map_err(|error| SecurityRejection::MalformedProvenance(error.to_string()))?;
    if provenance.provenance_schema_version != PROVENANCE_SCHEMA_VERSION
        || provenance.producer_id.trim().is_empty()
        || provenance.retrieved_at.trim().is_empty()
        || provenance.transformation_policy_id.trim().is_empty()
        || provenance.provinces_url_chain.is_empty()
        || provenance.localities_url_chain.is_empty()
        || provenance.provinces_url_chain.len() > usize::from(policy.limits.max_redirects()) + 1
        || provenance.localities_url_chain.len() > usize::from(policy.limits.max_redirects()) + 1
    {
        return Err(SecurityRejection::MalformedProvenance(
            "unsupported or incomplete provenance metadata".into(),
        ));
    }
    for url in &provenance.provinces_url_chain {
        policy.validate_source(url, ArtifactRole::Provinces)?;
    }
    for url in &provenance.localities_url_chain {
        policy.validate_source(url, ArtifactRole::Localities)?;
    }
    if provenance.publisher_signature.is_some() {
        return Err(SecurityRejection::UnsupportedPublisherSignature);
    }

    let raw_provinces = package.entries[RAW_PROVINCES_ENTRY];
    let raw_localities = package.entries[RAW_LOCALITIES_ENTRY];
    let normalized_provinces = package.entries[NORMALIZED_PROVINCES_ENTRY];
    let normalized_localities = package.entries[NORMALIZED_LOCALITIES_ENTRY];
    if !policy
        .limits
        .accepts(raw_provinces.len(), raw_localities.len())
    {
        return Err(SecurityRejection::ResourceLimit(
            "raw artifact package exceeds approved limits".into(),
        ));
    }
    let raw = manifest
        .raw_sha256
        .as_ref()
        .ok_or_else(|| SecurityRejection::MalformedManifest("raw_sha256 is required".into()))?;
    if sha256_hex(raw_provinces) != raw.provincias_json {
        return Err(SecurityRejection::RawChecksumMismatch("provincias_json"));
    }
    if sha256_hex(raw_localities) != raw.localidades_json {
        return Err(SecurityRejection::RawChecksumMismatch("localidades_json"));
    }
    if sha256_hex(normalized_provinces) != manifest.normalized_sha256.provinces_json {
        return Err(SecurityRejection::NormalizedChecksumMismatch(
            "provinces_json",
        ));
    }
    if sha256_hex(normalized_localities) != manifest.normalized_sha256.localities_json {
        return Err(SecurityRejection::NormalizedChecksumMismatch(
            "localities_json",
        ));
    }

    let identity = snapshot_identity(&manifest);
    if identity.snapshot_id != INITIAL_SNAPSHOT_ID
        || identity.schema_version != 1
        || identity.provinces_sha256 != INITIAL_PROVINCES_SHA256
        || identity.localities_sha256 != INITIAL_LOCALITIES_SHA256
        || identity.province_count != 24
        || identity.locality_count != 4028
    {
        return Err(SecurityRejection::BaselineMismatch(
            "content differs from the independently approved initial snapshot".into(),
        ));
    }
    if provenance.snapshot_id != identity.snapshot_id
        || provenance.schema_version != identity.schema_version
        || provenance.normalized_provinces_sha256 != identity.provinces_sha256
        || provenance.normalized_localities_sha256 != identity.localities_sha256
        || provenance.raw_provinces_sha256 != raw.provincias_json
        || provenance.raw_localities_sha256 != raw.localidades_json
    {
        return Err(SecurityRejection::ProvenanceIdentityMismatch(
            "provenance does not bind the exact manifest identity".into(),
        ));
    }
    let canonical_digest = canonical_evidence_digest(&manifest, package, &provenance)?;
    if let Some(expected_digest) = &provenance.canonical_evidence_sha256 {
        if expected_digest != &canonical_digest {
            return Err(SecurityRejection::EvidenceIdentityMismatch(
                "canonical digest does not match the self-excluded provenance representation"
                    .into(),
            ));
        }
    }
    if let Some(declared_id) = &provenance.evidence_id {
        if declared_id != &canonical_digest {
            return Err(SecurityRejection::EvidenceIdentityMismatch(
                "declared evidence identity does not match the canonical representation".into(),
            ));
        }
    }
    let candidate = validate_candidate(manifest, normalized_provinces, normalized_localities)
        .map_err(|error| SecurityRejection::CandidateValidation(error.to_string()))?;
    Ok(ValidatedEvidence {
        candidate,
        snapshot_identity: identity,
        evidence_identity: EvidenceIdentity {
            canonical_sha256: canonical_digest,
        },
        provenance,
    })
}

impl ResourceLimits {
    pub const fn max_redirects(&self) -> u8 {
        self.max_redirects
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
#[path = "georef_acquisition_acceptance.rs"]
mod acceptance;
