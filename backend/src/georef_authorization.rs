//! Deterministic operator authorization and capability lifecycle foundation.
//!
//! This module deliberately has no production authentication provider, durable
//! registry, or operational issuer. Test-only adapters create validated inputs
//! so the binding, lifecycle, replay, and reconciliation rules can be exercised
//! without claiming operational trust.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(test)]
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(test)]
use uuid::Uuid;

use crate::georef_transaction::CandidateIdentity;

/// Production academic authorization input. It cannot represent an official
/// acquisition or be constructed from caller-supplied provenance fields.
pub struct LocalAcademicAuthorization {
    candidate: CandidateIdentity,
    evidence_id: String,
    target: String,
}

impl LocalAcademicAuthorization {
    pub(crate) fn from_verified_evidence(
        evidence: &crate::georef_academic_evidence::ApprovedAcademicBaselineEvidence,
    ) -> Self {
        Self {
            candidate: CandidateIdentity::from_candidate(evidence.candidate()),
            evidence_id: format!(
                "{}:{}",
                evidence.approval_reference(),
                crate::georef_academic_evidence::MANIFEST_SHA256
            ),
            target: evidence.target().to_owned(),
        }
    }

    pub fn candidate(&self) -> &CandidateIdentity {
        &self.candidate
    }
    pub fn evidence_id(&self) -> &str {
        &self.evidence_id
    }
    pub fn target(&self) -> &str {
        &self.target
    }
}

#[cfg(test)]
const PROPOSED_CAPABILITY_LIFETIME: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthorizationError {
    #[error("operator authentication is missing or invalid")]
    InvalidOperatorAuthentication,
    #[error("operator is not an active global administrator")]
    OperatorNotAuthorized,
    #[error("producer is not trusted")]
    UntrustedProducer,
    #[error("evidence reference is missing, revoked, or substituted")]
    EvidenceReferenceInvalid,
    #[error("candidate binding mismatch: {0}")]
    CandidateMismatch(&'static str),
    #[error("source binding mismatch")]
    SourceMismatch,
    #[error("environment binding mismatch")]
    EnvironmentMismatch,
    #[error("expected active snapshot binding mismatch")]
    ExpectedActiveSnapshotMismatch,
    #[error("capability has expired")]
    Expired,
    #[error("clock precedes capability issuance")]
    BeforeIssuance,
    #[error("capability has been revoked")]
    Revoked,
    #[error("capability has been cancelled")]
    Cancelled,
    #[error("capability has already been consumed")]
    AlreadyConsumed,
    #[error("fresh human authorization is required")]
    FreshAuthorizationRequired,
    #[error("reconciliation and authorization attempts do not match")]
    AttemptMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityId(String);

impl CapabilityId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticatedOperator {
    operator_id: String,
    active_global_administrator: bool,
}

impl AuthenticatedOperator {
    pub fn operator_id(&self) -> &str {
        &self.operator_id
    }

    pub fn is_active_global_administrator(&self) -> bool {
        self.active_global_administrator
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceReferenceRecord {
    evidence_id: String,
    candidate: CandidateIdentity,
    source: String,
    environment: String,
    expected_active_snapshot_id: Option<String>,
    producer_id: String,
    province_count: usize,
    locality_count: usize,
    revoked: bool,
}

impl EvidenceReferenceRecord {
    pub fn evidence_id(&self) -> &str {
        &self.evidence_id
    }

    pub fn candidate(&self) -> &CandidateIdentity {
        &self.candidate
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn environment(&self) -> &str {
        &self.environment
    }

    pub fn expected_active_snapshot_id(&self) -> Option<&str> {
        self.expected_active_snapshot_id.as_deref()
    }

    pub fn producer_id(&self) -> &str {
        &self.producer_id
    }

    pub fn record_counts(&self) -> (usize, usize) {
        (self.province_count, self.locality_count)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedCatalogState {
    active_snapshot_id: Option<String>,
    maximum_sequence: Option<i64>,
    geographic_state_digest: String,
}

impl ExpectedCatalogState {
    pub fn active_snapshot_id(&self) -> Option<&str> {
        self.active_snapshot_id.as_deref()
    }

    pub fn maximum_sequence(&self) -> Option<i64> {
        self.maximum_sequence
    }

    pub fn geographic_state_digest(&self) -> &str {
        &self.geographic_state_digest
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationPolicy {
    capability_lifetime: Duration,
    allowed_environment: String,
    allowed_producer: String,
}

impl AuthorizationPolicy {
    pub fn capability_lifetime(&self) -> Duration {
        self.capability_lifetime
    }

    pub fn allowed_environment(&self) -> &str {
        &self.allowed_environment
    }

    pub fn allowed_producer(&self) -> &str {
        &self.allowed_producer
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationAuditEvent {
    pub capability_id: CapabilityId,
    pub operator_id: String,
    pub evidence_id: String,
    pub event: AuthorizationAuditKind,
    pub at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizationAuditKind {
    Issued,
    Revoked,
    Cancelled,
    Consumed,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
enum CapabilityState {
    Issued { expires_at: u64 },
    Revoked,
    Cancelled,
    Consumed { at: u64 },
    Expired,
}

/// Opaque authorization issued only by the authorization boundary.
///
/// ```compile_fail
/// use bookflow_backend::georef_authorization::ApprovalCapability;
/// let _ = ApprovalCapability { id: todo!(), operator: todo!(), evidence: todo!(), state: todo!(), issued_at: 0 };
/// ```
///
/// ```compile_fail
/// use bookflow_backend::georef_authorization::ApprovalCapability;
/// let _: ApprovalCapability = serde_json::from_str("{}").unwrap();
/// ```
#[derive(Debug, Clone)]
pub struct ApprovalCapability {
    id: CapabilityId,
    operator: AuthenticatedOperator,
    evidence: EvidenceReferenceRecord,
    expected_catalog_state: ExpectedCatalogState,
    state: Arc<Mutex<CapabilityState>>,
    clock: Arc<AtomicU64>,
    issued_at: u64,
}

impl ApprovalCapability {
    pub fn id(&self) -> &CapabilityId {
        &self.id
    }

    pub fn operator(&self) -> &AuthenticatedOperator {
        &self.operator
    }

    pub fn evidence(&self) -> &EvidenceReferenceRecord {
        &self.evidence
    }

    pub fn issued_at(&self) -> u64 {
        self.issued_at
    }

    pub fn expected_catalog_state(&self) -> &ExpectedCatalogState {
        &self.expected_catalog_state
    }

    pub fn expected_active_snapshot_id(&self) -> Option<&str> {
        self.expected_catalog_state.active_snapshot_id.as_deref()
    }

    pub fn audit_event(&self, event: AuthorizationAuditKind, at: u64) -> AuthorizationAuditEvent {
        AuthorizationAuditEvent {
            capability_id: self.id.clone(),
            operator_id: self.operator.operator_id.clone(),
            evidence_id: self.evidence.evidence_id.clone(),
            event,
            at,
        }
    }

    /// The linearization point is the mutex-protected `Issued -> Consumed`
    /// transition. Revocation and cancellation take the same lock. Whichever
    /// operation acquires it first determines whether dispatch is permitted.
    pub fn consume(&self) -> Result<DispatchPermit, AuthorizationError> {
        let now = self.clock.load(Ordering::SeqCst);
        let mut state = self.state.lock().expect("capability state lock poisoned");
        match *state {
            CapabilityState::Issued { .. } if now < self.issued_at => {
                Err(AuthorizationError::BeforeIssuance)
            }
            CapabilityState::Issued { expires_at } if now >= expires_at => {
                *state = CapabilityState::Expired;
                Err(AuthorizationError::Expired)
            }
            CapabilityState::Issued { .. } => {
                *state = CapabilityState::Consumed { at: now };
                Ok(DispatchPermit {
                    capability_id: self.id.clone(),
                    attempt_id: format!("{}:{}", self.id.as_str(), now),
                    candidate: self.evidence.candidate.clone(),
                    province_count: self.evidence.province_count,
                    locality_count: self.evidence.locality_count,
                    source: self.evidence.source.clone(),
                    environment: self.evidence.environment.clone(),
                    operator_id: self.operator.operator_id.clone(),
                    producer_id: self.evidence.producer_id.clone(),
                    evidence_id: self.evidence.evidence_id.clone(),
                    expected_catalog_state: self.expected_catalog_state.clone(),
                    consumed_at: now,
                })
            }
            CapabilityState::Revoked => Err(AuthorizationError::Revoked),
            CapabilityState::Cancelled => Err(AuthorizationError::Cancelled),
            CapabilityState::Consumed { .. } => Err(AuthorizationError::AlreadyConsumed),
            CapabilityState::Expired => Err(AuthorizationError::Expired),
        }
    }

    pub fn revoke(&self) -> Result<(), AuthorizationError> {
        let mut state = self.state.lock().expect("capability state lock poisoned");
        match *state {
            CapabilityState::Issued { .. } => {
                *state = CapabilityState::Revoked;
                Ok(())
            }
            CapabilityState::Revoked => Ok(()),
            CapabilityState::Cancelled => Err(AuthorizationError::Cancelled),
            CapabilityState::Consumed { .. } => Err(AuthorizationError::AlreadyConsumed),
            CapabilityState::Expired => Err(AuthorizationError::Expired),
        }
    }

    pub fn cancel(&self) -> Result<(), AuthorizationError> {
        let mut state = self.state.lock().expect("capability state lock poisoned");
        match *state {
            CapabilityState::Issued { .. } => {
                *state = CapabilityState::Cancelled;
                Ok(())
            }
            CapabilityState::Revoked => Err(AuthorizationError::Revoked),
            CapabilityState::Cancelled => Ok(()),
            CapabilityState::Consumed { .. } => Err(AuthorizationError::AlreadyConsumed),
            CapabilityState::Expired => Err(AuthorizationError::Expired),
        }
    }
}

/// Opaque proof that the capability's single-use state transition succeeded.
/// It can only be returned by `ApprovalCapability::consume`.
///
/// ```compile_fail
/// use bookflow_backend::georef_authorization::DispatchPermit;
/// let _: DispatchPermit = serde_json::from_str("{}").unwrap();
/// ```
///
/// ```compile_fail
/// use bookflow_backend::georef_authorization::DispatchPermit;
/// let permit: DispatchPermit = todo!();
/// let _ = permit.clone();
/// ```
///
/// ```compile_fail
/// use bookflow_backend::georef_authorization::DispatchPermit;
/// fn consume_twice(permit: DispatchPermit) {
///     drop(permit);
///     drop(permit);
/// }
/// consume_twice(todo!());
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct DispatchPermit {
    capability_id: CapabilityId,
    attempt_id: String,
    candidate: CandidateIdentity,
    province_count: usize,
    locality_count: usize,
    source: String,
    environment: String,
    operator_id: String,
    producer_id: String,
    evidence_id: String,
    expected_catalog_state: ExpectedCatalogState,
    consumed_at: u64,
}

impl DispatchPermit {
    pub fn capability_id(&self) -> &CapabilityId {
        &self.capability_id
    }

    pub fn candidate(&self) -> &CandidateIdentity {
        &self.candidate
    }

    pub fn consumed_at(&self) -> u64 {
        self.consumed_at
    }

    pub fn attempt_id(&self) -> &str {
        &self.attempt_id
    }

    pub fn record_counts(&self) -> (usize, usize) {
        (self.province_count, self.locality_count)
    }

    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn environment(&self) -> &str {
        &self.environment
    }
    pub fn operator_id(&self) -> &str {
        &self.operator_id
    }
    pub fn producer_id(&self) -> &str {
        &self.producer_id
    }
    pub fn evidence_id(&self) -> &str {
        &self.evidence_id
    }
    pub fn expected_catalog_state(&self) -> &ExpectedCatalogState {
        &self.expected_catalog_state
    }

    pub fn expected_active_snapshot_id(&self) -> Option<&str> {
        self.expected_catalog_state.active_snapshot_id.as_deref()
    }

    pub(crate) fn binds_candidate(
        &self,
        candidate: &crate::georef_validation::ValidatedCandidate,
    ) -> bool {
        self.candidate == crate::georef_transaction::CandidateIdentity::from_candidate(candidate)
            && self.province_count == candidate.manifest().record_counts.provinces
            && self.locality_count == candidate.manifest().record_counts.localities
    }

    pub(crate) fn authorization(&self) -> crate::georef_admission::Authorization {
        crate::georef_admission::Authorization {
            snapshot_id: self.candidate.snapshot_id().into(),
            schema_version: self.candidate.schema_version(),
            provinces_sha256: self.candidate.provinces_sha256().into(),
            localities_sha256: self.candidate.localities_sha256().into(),
            expected_active_snapshot_id: self.expected_catalog_state.active_snapshot_id.clone(),
        }
    }

    #[cfg(test)]
    pub fn classify_dispatch(&self, observation: DispatchObservation) -> DispatchDisposition {
        match observation {
            DispatchObservation::ConfirmedCommit => DispatchDisposition::ConfirmedCommit,
            DispatchObservation::Rejected => DispatchDisposition::Rejected,
            DispatchObservation::Uncertain => DispatchDisposition::Uncertain,
        }
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchObservation {
    ConfirmedCommit,
    Rejected,
    Uncertain,
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchDisposition {
    ConfirmedCommit,
    Rejected,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciledState {
    pub candidate_present: bool,
    pub active_snapshot_id: Option<String>,
    pub maximum_sequence: Option<i64>,
    pub geographic_state_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptBoundReconciliationEvidence {
    attempt_id: String,
    evidence_id: String,
    observed: ReconciledState,
    outcome: ReconciliationObservationOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconciliationObservationOutcome {
    CandidateAbsentUnchanged,
    CandidateAbsentChanged,
    CandidatePresent,
    Inconclusive,
}

impl From<bool> for ReconciliationObservationOutcome {
    fn from(value: bool) -> Self {
        if value {
            Self::CandidateAbsentUnchanged
        } else {
            Self::Inconclusive
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshReapprovalAuthorization {
    attempt_id: String,
    evidence_id: String,
    approved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReapprovalDecision {
    EligibleWithFreshAuthorization,
    StateChanged,
    CandidateExists,
    EvidenceInvalid,
    AuthorizationMissing,
    ReconciliationInconclusive,
}

pub fn controlled_reapproval(
    context: &crate::georef_transaction::ReconciliationContext,
    evidence: &AttemptBoundReconciliationEvidence,
    authorization: &FreshReapprovalAuthorization,
) -> ReapprovalDecision {
    if evidence.attempt_id != context.attempt_id()
        || evidence.evidence_id != context.evidence_id()
        || evidence.attempt_id != authorization.attempt_id
        || evidence.evidence_id != authorization.evidence_id
    {
        return ReapprovalDecision::StateChanged;
    }
    match evidence.outcome {
        ReconciliationObservationOutcome::Inconclusive => {
            return ReapprovalDecision::ReconciliationInconclusive;
        }
        ReconciliationObservationOutcome::CandidatePresent => {
            return ReapprovalDecision::CandidateExists;
        }
        ReconciliationObservationOutcome::CandidateAbsentChanged => {
            return ReapprovalDecision::StateChanged;
        }
        ReconciliationObservationOutcome::CandidateAbsentUnchanged => {
            if evidence.observed.candidate_present
                || !context.matches_pre_attempt(&evidence.observed)
            {
                return ReapprovalDecision::StateChanged;
            }
        }
    }
    if !authorization.approved {
        return ReapprovalDecision::AuthorizationMissing;
    }
    ReapprovalDecision::EligibleWithFreshAuthorization
}

/// Trusted eligibility path for the actual typed T-007 reconciliation result.
/// The context supplies the original attempt; callers cannot provide an
/// expected state or turn a diagnostic boolean into authorization evidence.
pub fn controlled_reapproval_from_transaction_result(
    result: &crate::georef_transaction::TrustedReconciliationResult,
    authorization: &FreshReapprovalAuthorization,
) -> ReapprovalDecision {
    let context = result.context();
    if authorization.attempt_id != context.attempt_id()
        || authorization.evidence_id != context.evidence_id()
    {
        return ReapprovalDecision::StateChanged;
    }
    let eligible_state = matches!(
        result.classification(),
        crate::georef_transaction::ReconciliationResult::CandidateAbsentExpectedStateUnchanged
    );
    if !eligible_state {
        return match result.classification() {
            crate::georef_transaction::ReconciliationResult::Unavailable { .. } => {
                ReapprovalDecision::ReconciliationInconclusive
            }
            crate::georef_transaction::ReconciliationResult::CandidateAbsentExpectedStateChanged
            | crate::georef_transaction::ReconciliationResult::IdentityConflict => {
                ReapprovalDecision::StateChanged
            }
            _ => ReapprovalDecision::CandidateExists,
        };
    }
    if authorization.approved {
        ReapprovalDecision::EligibleWithFreshAuthorization
    } else {
        ReapprovalDecision::AuthorizationMissing
    }
}

#[cfg(test)]
fn validate_inputs(
    operator: &AuthenticatedOperator,
    evidence: &EvidenceReferenceRecord,
    candidate: &CandidateIdentity,
    source: &str,
    environment: &str,
    observed_active_snapshot_id: Option<&str>,
) -> Result<(), AuthorizationError> {
    if operator.operator_id.trim().is_empty() {
        return Err(AuthorizationError::InvalidOperatorAuthentication);
    }
    if !operator.active_global_administrator {
        return Err(AuthorizationError::OperatorNotAuthorized);
    }
    if evidence.revoked || evidence.evidence_id.trim().is_empty() || evidence.producer_id.is_empty()
    {
        return Err(AuthorizationError::EvidenceReferenceInvalid);
    }
    if evidence.candidate != *candidate {
        return Err(AuthorizationError::CandidateMismatch("identity"));
    }
    if evidence.source != source {
        return Err(AuthorizationError::SourceMismatch);
    }
    if evidence.environment != environment {
        return Err(AuthorizationError::EnvironmentMismatch);
    }
    if evidence.expected_active_snapshot_id.as_deref() != observed_active_snapshot_id {
        return Err(AuthorizationError::ExpectedActiveSnapshotMismatch);
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub fn policy() -> AuthorizationPolicy {
        AuthorizationPolicy {
            capability_lifetime: PROPOSED_CAPABILITY_LIFETIME,
            allowed_environment: "test".into(),
            allowed_producer: "producer-1".into(),
        }
    }

    pub fn operator(id: &str, active_global_administrator: bool) -> AuthenticatedOperator {
        AuthenticatedOperator {
            operator_id: id.into(),
            active_global_administrator,
        }
    }

    pub fn evidence(
        evidence_id: &str,
        candidate: CandidateIdentity,
        source: &str,
        environment: &str,
        expected_active_snapshot_id: Option<&str>,
        producer_id: &str,
    ) -> EvidenceReferenceRecord {
        EvidenceReferenceRecord {
            evidence_id: evidence_id.into(),
            candidate,
            source: source.into(),
            environment: environment.into(),
            expected_active_snapshot_id: expected_active_snapshot_id.map(str::to_owned),
            producer_id: producer_id.into(),
            province_count: 24,
            locality_count: 4028,
            revoked: false,
        }
    }

    pub fn revoked_evidence(mut evidence: EvidenceReferenceRecord) -> EvidenceReferenceRecord {
        evidence.revoked = true;
        evidence
    }

    pub fn reconciliation(
        attempt_id: &str,
        evidence_id: &str,
        observed: ReconciledState,
        outcome: impl Into<ReconciliationObservationOutcome>,
    ) -> AttemptBoundReconciliationEvidence {
        AttemptBoundReconciliationEvidence {
            attempt_id: attempt_id.into(),
            evidence_id: evidence_id.into(),
            observed,
            outcome: outcome.into(),
        }
    }

    pub fn reapproval_authorization(
        attempt_id: &str,
        evidence_id: &str,
        approved: bool,
    ) -> FreshReapprovalAuthorization {
        FreshReapprovalAuthorization {
            attempt_id: attempt_id.into(),
            evidence_id: evidence_id.into(),
            approved,
        }
    }

    pub fn issue(
        operator: AuthenticatedOperator,
        evidence: EvidenceReferenceRecord,
        candidate: &CandidateIdentity,
        source: &str,
        environment: &str,
        now: u64,
    ) -> Result<(ApprovalCapability, AuthorizationAuditEvent), AuthorizationError> {
        issue_with_observed_state(
            operator,
            evidence.clone(),
            candidate,
            source,
            environment,
            evidence.expected_active_snapshot_id.as_deref(),
            now,
        )
    }

    pub fn issue_with_observed_state(
        operator: AuthenticatedOperator,
        evidence: EvidenceReferenceRecord,
        candidate: &CandidateIdentity,
        source: &str,
        environment: &str,
        observed_active_snapshot_id: Option<&str>,
        now: u64,
    ) -> Result<(ApprovalCapability, AuthorizationAuditEvent), AuthorizationError> {
        issue_with_expected_catalog_state(
            operator,
            evidence,
            candidate,
            source,
            environment,
            ExpectedCatalogState {
                active_snapshot_id: observed_active_snapshot_id.map(str::to_owned),
                maximum_sequence: Some(4),
                geographic_state_digest: "test-geographic-state".into(),
            },
            now,
        )
    }

    pub fn issue_with_expected_catalog_state(
        operator: AuthenticatedOperator,
        evidence: EvidenceReferenceRecord,
        candidate: &CandidateIdentity,
        source: &str,
        environment: &str,
        expected_catalog_state: ExpectedCatalogState,
        now: u64,
    ) -> Result<(ApprovalCapability, AuthorizationAuditEvent), AuthorizationError> {
        let policy = policy();
        if environment != policy.allowed_environment {
            return Err(AuthorizationError::EnvironmentMismatch);
        }
        if evidence.producer_id != policy.allowed_producer {
            return Err(AuthorizationError::UntrustedProducer);
        }
        if expected_catalog_state.maximum_sequence.is_none()
            || expected_catalog_state
                .geographic_state_digest
                .trim()
                .is_empty()
        {
            return Err(AuthorizationError::ExpectedActiveSnapshotMismatch);
        }
        validate_inputs(
            &operator,
            &evidence,
            candidate,
            source,
            environment,
            expected_catalog_state.active_snapshot_id.as_deref(),
        )?;
        let id = CapabilityId(Uuid::new_v4().to_string());
        let capability = ApprovalCapability {
            id: id.clone(),
            operator: operator.clone(),
            evidence: evidence.clone(),
            expected_catalog_state,
            state: Arc::new(Mutex::new(CapabilityState::Issued {
                expires_at: now.saturating_add(policy.capability_lifetime.as_secs()),
            })),
            clock: Arc::new(AtomicU64::new(now)),
            issued_at: now,
        };
        Ok((
            capability,
            AuthorizationAuditEvent {
                capability_id: id,
                operator_id: operator.operator_id,
                evidence_id: evidence.evidence_id,
                event: AuthorizationAuditKind::Issued,
                at: now,
            },
        ))
    }

    pub fn issue_with_missing_expected_state(
        operator: AuthenticatedOperator,
        evidence: EvidenceReferenceRecord,
        candidate: &CandidateIdentity,
        source: &str,
        environment: &str,
        now: u64,
    ) -> Result<(ApprovalCapability, AuthorizationAuditEvent), AuthorizationError> {
        issue_with_expected_catalog_state(
            operator,
            evidence,
            candidate,
            source,
            environment,
            ExpectedCatalogState {
                active_snapshot_id: None,
                maximum_sequence: None,
                geographic_state_digest: String::new(),
            },
            now,
        )
    }

    pub fn consume_at(
        capability: &ApprovalCapability,
        now: u64,
    ) -> Result<DispatchPermit, AuthorizationError> {
        capability.clock.store(now, Ordering::SeqCst);
        capability.consume()
    }

    pub fn issue_test_dispatch_permit_with_catalog_state(
        candidate: &crate::georef_validation::ValidatedCandidate,
        expected_active_snapshot_id: Option<&str>,
        source: &str,
        maximum_sequence: Option<i64>,
        geographic_state_digest: &str,
    ) -> DispatchPermit {
        DispatchPermit {
            capability_id: CapabilityId("test-state-bound-permit".into()),
            attempt_id: "test-state-bound-permit:1".into(),
            candidate: crate::georef_transaction::CandidateIdentity::from_candidate(candidate),
            province_count: candidate.manifest().record_counts.provinces,
            locality_count: candidate.manifest().record_counts.localities,
            source: source.into(),
            environment: "test".into(),
            operator_id: "test-operator".into(),
            producer_id: "producer-1".into(),
            evidence_id: "test-evidence".into(),
            expected_catalog_state: ExpectedCatalogState {
                active_snapshot_id: expected_active_snapshot_id.map(str::to_owned),
                maximum_sequence,
                geographic_state_digest: geographic_state_digest.into(),
            },
            consumed_at: 1,
        }
    }

    pub fn issue_test_dispatch_permit_with_counts(
        candidate: &crate::georef_validation::ValidatedCandidate,
        province_count: usize,
        locality_count: usize,
    ) -> DispatchPermit {
        let mut permit = issue_test_dispatch_permit_with_catalog_state(
            candidate,
            None,
            "test-source",
            Some(4),
            "test-geographic-state",
        );
        permit.province_count = province_count;
        permit.locality_count = locality_count;
        permit
    }

    pub fn issue_test_dispatch_permit_with_identity(
        candidate: &crate::georef_validation::ValidatedCandidate,
        bound_identity: crate::georef_transaction::CandidateIdentity,
        expected_active_snapshot_id: Option<&str>,
        source: &str,
    ) -> DispatchPermit {
        DispatchPermit {
            capability_id: CapabilityId("test-unchecked-permit".into()),
            attempt_id: "test-unchecked-permit:1".into(),
            candidate: bound_identity,
            province_count: candidate.manifest().record_counts.provinces,
            locality_count: candidate.manifest().record_counts.localities,
            source: source.into(),
            environment: "test".into(),
            operator_id: "test-operator".into(),
            producer_id: "producer-1".into(),
            evidence_id: "test-evidence".into(),
            expected_catalog_state: ExpectedCatalogState {
                active_snapshot_id: expected_active_snapshot_id.map(str::to_owned),
                maximum_sequence: None,
                geographic_state_digest: String::new(),
            },
            consumed_at: 1,
        }
    }

    #[allow(dead_code)]
    pub fn now_seconds() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is before Unix epoch")
            .as_secs()
    }
}

#[cfg(test)]
#[path = "georef_authorization_acceptance.rs"]
mod acceptance;
