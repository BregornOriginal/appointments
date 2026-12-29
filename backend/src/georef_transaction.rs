//! T-007.3A.2 deterministic orchestration core.
//!
//! The core owns transaction ordering and business-policy delegation. A
//! technical driver owns all effects. The current driver contract is
//! deliberately database-agnostic; the SQLx adapter implements the technical boundary.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

use crate::geographic::GeographicProvince;
use crate::georef_academic_evidence::ApprovedAcademicBaselineEvidence;
use crate::georef_admission::{
    AdmissionDecision, AdmissionRejection, CatalogState, LocalityInventory,
};
use crate::georef_lifecycle::{
    LifecycleCounters, LifecycleOperation, LifecyclePlan, LifecyclePlanningError, PersistedCatalog,
    PersistedStateError,
};
use crate::georef_provisioning_persistence::{
    ConsumedAttempt, LocalTarget, ValidatedAttemptContext,
};
use crate::georef_validation::ValidatedCandidate;

pub(crate) enum AdmissionAuthority<'a> {
    Official(Box<crate::georef_authorization::DispatchPermit>),
    LocalAcademic {
        consumed: ConsumedAttempt,
        evidence: &'a ApprovedAcademicBaselineEvidence,
        target: &'a LocalTarget,
    },
}

impl AdmissionAuthority<'_> {
    fn source(&self) -> &str {
        match self {
            Self::Official(permit) => permit.source(),
            Self::LocalAcademic { evidence, .. } => evidence.admission_source(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcademicSuccessOutcome {
    Committed,
    NoOp,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CandidateIdentity {
    snapshot_id: String,
    schema_version: u32,
    provinces_sha256: String,
    localities_sha256: String,
}

impl CandidateIdentity {
    pub fn snapshot_id(&self) -> &str {
        &self.snapshot_id
    }
    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }
    pub fn provinces_sha256(&self) -> &str {
        &self.provinces_sha256
    }
    pub fn localities_sha256(&self) -> &str {
        &self.localities_sha256
    }

    pub(crate) fn from_candidate(candidate: &ValidatedCandidate) -> Self {
        Self {
            snapshot_id: candidate.manifest().snapshot_id.clone(),
            schema_version: candidate.manifest().schema_version,
            provinces_sha256: candidate
                .manifest()
                .normalized_sha256
                .provinces_json
                .clone(),
            localities_sha256: candidate
                .manifest()
                .normalized_sha256
                .localities_json
                .clone(),
        }
    }
}

/// A trusted approval capability. Its fields and operational issuance are private.
///
/// ```compile_fail
/// use bookflow_backend::georef_transaction::ApprovalCapability;
/// let _ = ApprovalCapability { identity: todo!(), expected_active_snapshot_id: None, authorized_source: "x".into() };
/// ```
///
/// ```compile_fail
/// use bookflow_backend::georef_transaction::test_support;
/// let _ = test_support::issue_approval;
/// ```
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalCapability {
    identity: CandidateIdentity,
    expected_active_snapshot_id: Option<String>,
    authorized_source: String,
}

#[cfg(test)]
impl ApprovalCapability {
    pub fn candidate_identity(&self) -> &CandidateIdentity {
        &self.identity
    }
    pub fn expected_active_snapshot_id(&self) -> Option<&str> {
        self.expected_active_snapshot_id.as_deref()
    }
    pub fn authorized_source(&self) -> &str {
        &self.authorized_source
    }
}

#[cfg(test)]
#[doc(hidden)]
pub mod test_support {
    use super::{ApprovalCapability, CandidateIdentity};
    use crate::georef_validation::ValidatedCandidate;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ApprovalMutation {
        SnapshotId,
        ProvincesHash,
        LocalitiesHash,
        SchemaVersion,
        ExpectedActiveSnapshot,
        AuthorizedSource,
    }

    pub fn issue_approval(
        candidate: &ValidatedCandidate,
        expected: Option<&str>,
        source: &str,
    ) -> Result<ApprovalCapability, &'static str> {
        if source.trim().is_empty() {
            return Err("authorized source must be nonblank");
        }
        Ok(ApprovalCapability {
            identity: CandidateIdentity::from_candidate(candidate),
            expected_active_snapshot_id: expected.map(str::to_owned),
            authorized_source: source.to_owned(),
        })
    }

    pub fn identity_for_test() -> CandidateIdentity {
        CandidateIdentity {
            snapshot_id: "candidate".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
        }
    }

    pub fn other_identity_for_test() -> CandidateIdentity {
        CandidateIdentity {
            snapshot_id: "different-candidate".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
        }
    }

    pub fn issue_mutated_approval(
        candidate: &ValidatedCandidate,
        expected: Option<&str>,
        source: &str,
        mutation: ApprovalMutation,
    ) -> Result<ApprovalCapability, &'static str> {
        let mut approval = issue_approval(candidate, expected, source)?;
        match mutation {
            ApprovalMutation::SnapshotId => approval.identity.snapshot_id.push_str("-wrong"),
            ApprovalMutation::ProvincesHash => approval.identity.provinces_sha256.push('0'),
            ApprovalMutation::LocalitiesHash => approval.identity.localities_sha256.push('0'),
            ApprovalMutation::SchemaVersion => approval.identity.schema_version += 1,
            ApprovalMutation::ExpectedActiveSnapshot => {
                approval.expected_active_snapshot_id = Some("wrong-active".into())
            }
            ApprovalMutation::AuthorizedSource => approval.authorized_source.clear(),
        }
        Ok(approval)
    }

    pub fn identity_with_mutation(
        candidate: &ValidatedCandidate,
        mutation: ApprovalMutation,
    ) -> CandidateIdentity {
        let mut identity = CandidateIdentity::from_candidate(candidate);
        match mutation {
            ApprovalMutation::SnapshotId => identity.snapshot_id.push_str("-wrong"),
            ApprovalMutation::ProvincesHash => identity.provinces_sha256.push('0'),
            ApprovalMutation::LocalitiesHash => identity.localities_sha256.push('0'),
            ApprovalMutation::SchemaVersion => identity.schema_version += 1,
            ApprovalMutation::ExpectedActiveSnapshot => {}
            ApprovalMutation::AuthorizedSource => {}
        }
        identity
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionPhase {
    CandidateBinding,
    ConnectionAcquisition,
    Begin,
    TransactionSettings,
    AdvisoryLock,
    AcademicAttemptLock,
    SingletonRowLock,
    PersistedStateLoad,
    AdmissionValidation,
    LifecycleValidation,
    SourceValidation,
    SequenceAllocation,
    SnapshotPersistence,
    ProvincePersistence,
    LocalityPersistence,
    Activation,
    AcademicOutcomePersistence,
    CommitDispatch,
    Rollback,
    ConnectionDisposal,
    Reconciliation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlState(String);
impl SqlState {
    pub fn new(code: impl Into<String>) -> Self {
        Self(code.into())
    }
    pub fn code(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransactionCause {
    AuthorizationMismatch,
    MissingAuthorizedSource,
    StaleCas,
    HistoricalReplay,
    ContentAlias,
    SnapshotIdentityConflict,
    IdentityConflict,
    CompletenessReduction,
    ProvinceReassignment,
    SequenceOverflow,
    InvalidPersistedState,
    InitialBaselineRejection,
    ConnectionAcquisitionTimeout,
    ImplementationPending,
    LockTimeout,
    StatementTimeoutOrCancellation,
    Deadlock,
    SerializationFailure,
    ServerTransactionTimeout,
    ConnectionFailure,
    ApplicationDeadline,
    Cancellation,
    RollbackFailure,
    CleanupFailure,
    UncertainCommit,
    ConstraintViolation,
    DatabaseFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionOutcome {
    NotStarted,
    RolledBack,
    Committed,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanupOutcome {
    NotStarted,
    Succeeded,
    Failed { failure: Box<TechnicalFailure> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainRejection {
    Admission(AdmissionRejection),
    Lifecycle(LifecyclePlanningError),
    Persisted(PersistedStateError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionError {
    pub cause: TransactionCause,
    pub phase: TransactionPhase,
    pub sqlstate: Option<SqlState>,
    pub outcome: TransactionOutcome,
    pub cleanup: CleanupOutcome,
    pub domain_rejection: Option<Box<DomainRejection>>,
    pub rollback_failure: Option<TechnicalFailure>,
    pub cleanup_failure: Option<TechnicalFailure>,
    pub primary_failure: Option<TechnicalFailure>,
    pub uncertain_commit: Option<UncertainCommitEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedAdmissionResult {
    pub decision: AdmissionDecision,
    pub snapshot_id: String,
    pub admission_sequence: Option<i64>,
    pub counters: LifecycleCounters,
    pub transaction_outcome: TransactionOutcome,
    pub cleanup: CleanupOutcome,
    pub activated_at: Option<DateTime<Utc>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmissionResult {
    Confirmed(ConfirmedAdmissionResult),
}

/// Diagnostic evidence is readable by the technical boundary but its fields
/// are not public construction inputs and it cannot create trusted context.
///
/// ```compile_fail
/// use bookflow_backend::georef_transaction::UncertainCommitEvidence;
/// let _ = UncertainCommitEvidence {
///     capability_id: "caller".into(), evidence_id: "caller".into(),
///     attempt_id: "caller".into(), candidate_identity: todo!(),
///     pre_attempt_active_snapshot_id: None, pre_attempt_max_sequence: None,
///     pre_attempt_inventory: todo!(), expected_post_admission_inventory: todo!(),
///     pre_attempt_geographic_state: todo!(), expected_post_admission_geographic_state: todo!(),
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UncertainCommitEvidence {
    pub(crate) capability_id: String,
    pub(crate) evidence_id: String,
    pub(crate) attempt_id: String,
    pub(crate) candidate_identity: CandidateIdentity,
    pub(crate) pre_attempt_active_snapshot_id: Option<String>,
    pub(crate) pre_attempt_max_sequence: Option<i64>,
    pub(crate) pre_attempt_inventory: LocalityInventory,
    pub(crate) expected_post_admission_inventory: LocalityInventory,
    pub(crate) pre_attempt_geographic_state: GeographicState,
    pub(crate) expected_post_admission_geographic_state: GeographicState,
}

/// Opaque, read-only context returned by an uncertain admission. It contains
/// no permit and cannot be used to dispatch another admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationContext {
    evidence: UncertainCommitEvidence,
}

impl ReconciliationContext {
    pub fn capability_id(&self) -> &str {
        &self.evidence.capability_id
    }

    pub fn evidence_id(&self) -> &str {
        &self.evidence.evidence_id
    }

    pub fn attempt_id(&self) -> &str {
        &self.evidence.attempt_id
    }

    pub fn candidate_identity(&self) -> &CandidateIdentity {
        &self.evidence.candidate_identity
    }

    pub fn pre_attempt_active_snapshot_id(&self) -> Option<&str> {
        self.evidence.pre_attempt_active_snapshot_id.as_deref()
    }

    pub fn pre_attempt_maximum_sequence(&self) -> Option<i64> {
        self.evidence.pre_attempt_max_sequence
    }

    pub(crate) fn evidence(&self) -> &UncertainCommitEvidence {
        &self.evidence
    }

    pub(crate) fn matches_pre_attempt(
        &self,
        observed: &crate::georef_authorization::ReconciledState,
    ) -> bool {
        observed.active_snapshot_id == self.evidence.pre_attempt_active_snapshot_id
            && observed.maximum_sequence == self.evidence.pre_attempt_max_sequence
    }
}

#[cfg(test)]
impl ReconciliationContext {
    pub fn for_test(
        capability_id: &str,
        evidence_id: &str,
        attempt_id: &str,
        active_snapshot_id: Option<&str>,
        maximum_sequence: Option<i64>,
        _geographic_state_digest: &str,
    ) -> Self {
        Self {
            evidence: UncertainCommitEvidence {
                capability_id: capability_id.into(),
                evidence_id: evidence_id.into(),
                attempt_id: attempt_id.into(),
                candidate_identity: CandidateIdentity {
                    snapshot_id: "test-candidate".into(),
                    schema_version: 1,
                    provinces_sha256: "p".into(),
                    localities_sha256: "l".into(),
                },
                pre_attempt_active_snapshot_id: active_snapshot_id.map(str::to_owned),
                pre_attempt_max_sequence: maximum_sequence,
                pre_attempt_inventory: LocalityInventory::default(),
                expected_post_admission_inventory: LocalityInventory::default(),
                pre_attempt_geographic_state: GeographicState::default(),
                expected_post_admission_geographic_state: GeographicState::default(),
            },
        }
    }
}

impl TransactionError {
    pub fn reconciliation_context(&self) -> Option<ReconciliationContext> {
        self.uncertain_commit
            .as_ref()
            .map(|evidence| ReconciliationContext {
                evidence: evidence.clone(),
            })
    }
}

/// Opaque result produced only by context-bound reconciliation. A diagnostic
/// `ReconciliationResult` cannot be converted into this type by callers.
///
/// ```compile_fail
/// use bookflow_backend::georef_transaction::TrustedReconciliationResult;
/// let _ = TrustedReconciliationResult { context: todo!(), classification: todo!() };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedReconciliationResult {
    context: ReconciliationContext,
    classification: ReconciliationResult,
}

impl TrustedReconciliationResult {
    pub(crate) fn context(&self) -> &ReconciliationContext {
        &self.context
    }

    pub(crate) fn classification(&self) -> &ReconciliationResult {
        &self.classification
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct GeographicState {
    pub provinces: BTreeMap<String, GeographicProvinceState>,
    pub localities: BTreeMap<String, GeographicLocalityState>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GeographicProvinceState {
    pub name: String,
    pub source: Option<String>,
    pub observation_snapshot_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GeographicLocalityState {
    pub province_id: String,
    pub name: String,
    pub department_id: Option<String>,
    pub department_name: Option<String>,
    pub category: String,
    pub source: Option<String>,
    pub available: bool,
    pub last_seen_snapshot_id: String,
    pub retired_in_snapshot_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedPersistedState {
    catalog: CatalogState,
    persisted: PersistedCatalog,
    max_admission_sequence: Option<i64>,
    activation_timestamp: Option<DateTime<Utc>>,
    admission_sequences: BTreeMap<String, i64>,
    geographic_state: GeographicState,
}
impl LockedPersistedState {
    #[cfg(test)]
    pub(super) fn new(
        catalog: CatalogState,
        persisted: PersistedCatalog,
        max: Option<i64>,
        activation_timestamp: Option<DateTime<Utc>>,
        admission_sequences: BTreeMap<String, i64>,
    ) -> Self {
        Self::try_new(
            catalog,
            persisted,
            max,
            activation_timestamp,
            admission_sequences,
        )
        .expect("consistent locked state fixture")
    }
    pub fn try_new(
        catalog: CatalogState,
        persisted: PersistedCatalog,
        max: Option<i64>,
        activation_timestamp: Option<DateTime<Utc>>,
        admission_sequences: BTreeMap<String, i64>,
    ) -> Result<Self, PersistedStateError> {
        let catalog_active = catalog.active_snapshot_id();
        let persisted_active = persisted
            .active_snapshot()
            .map(|snapshot| snapshot.snapshot_id.as_str());
        if catalog_active != persisted_active {
            return Err(PersistedStateError::CatalogProjectionMismatch);
        }
        if catalog_active.is_some() != activation_timestamp.is_some() {
            return Err(PersistedStateError::CatalogProjectionMismatch);
        }
        let catalog_active_snapshot = catalog.accepted().iter().find(|snapshot| snapshot.active);
        if catalog_active_snapshot != persisted.active_snapshot() {
            return Err(PersistedStateError::CatalogProjectionMismatch);
        }
        let persisted_inventory = persisted.localities().iter().fold(
            LocalityInventory::default(),
            |mut inventory, stored| {
                let id = stored.locality().id().as_str().to_owned();
                if stored.locality().is_available() {
                    inventory
                        .available_by_province
                        .entry(stored.locality().province_id().as_str().to_owned())
                        .or_default()
                        .insert(id);
                } else {
                    inventory.retired_ids.insert(id);
                }
                inventory
            },
        );
        if catalog.inventory() != &persisted_inventory {
            return Err(PersistedStateError::CatalogProjectionMismatch);
        }
        let accepted = catalog.accepted();
        if admission_sequences.len() != accepted.len()
            || admission_sequences
                .keys()
                .any(|id| !accepted.iter().any(|snapshot| snapshot.snapshot_id == *id))
            || admission_sequences.values().any(|sequence| *sequence <= 0)
        {
            return Err(PersistedStateError::CatalogProjectionMismatch);
        }
        let mut values = admission_sequences.values().copied().collect::<Vec<_>>();
        values.sort_unstable();
        if values.windows(2).any(|pair| pair[0] == pair[1]) || max != values.last().copied() {
            return Err(PersistedStateError::CatalogProjectionMismatch);
        }
        let geographic_state = geographic_state_from_persisted(&persisted);
        Ok(Self {
            catalog,
            persisted,
            max_admission_sequence: max,
            activation_timestamp,
            admission_sequences,
            geographic_state,
        })
    }
    pub fn catalog(&self) -> &CatalogState {
        &self.catalog
    }
    pub fn persisted(&self) -> &PersistedCatalog {
        &self.persisted
    }
    pub fn max_admission_sequence(&self) -> Option<i64> {
        self.max_admission_sequence
    }
    pub fn activation_timestamp(&self) -> Option<DateTime<Utc>> {
        self.activation_timestamp
    }
    pub fn admission_sequences(&self) -> &BTreeMap<String, i64> {
        &self.admission_sequences
    }
    pub fn geographic_state(&self) -> &GeographicState {
        &self.geographic_state
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconciliationResult {
    ExactCandidateActive,
    ExactCandidateHistorical,
    CandidateAbsentExpectedStateUnchanged,
    CandidateAbsentExpectedStateChanged,
    IdentityConflict,
    Unavailable { error: Box<TransactionError> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationObservation {
    pub accepted_snapshots: Vec<ObservedSnapshot>,
    pub active_snapshot_id: Option<String>,
    pub max_admission_sequence: Option<i64>,
    pub persisted_state_consistent: bool,
    pub rollback_failure: Option<TechnicalFailure>,
    pub cleanup_failure: Option<TechnicalFailure>,
    pub observed_inventory: Option<LocalityInventory>,
    pub observed_geographic_state: Option<GeographicState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedSnapshot {
    pub snapshot_id: String,
    pub schema_version: u32,
    pub provinces_sha256: String,
    pub localities_sha256: String,
    pub active: bool,
}

impl ObservedSnapshot {
    fn matches(&self, identity: &CandidateIdentity) -> bool {
        self.snapshot_id == identity.snapshot_id
            && self.schema_version == identity.schema_version
            && self.provinces_sha256 == identity.provinces_sha256
            && self.localities_sha256 == identity.localities_sha256
    }

    fn content_matches(&self, identity: &CandidateIdentity) -> bool {
        self.schema_version == identity.schema_version
            && self.provinces_sha256 == identity.provinces_sha256
            && self.localities_sha256 == identity.localities_sha256
    }
}

fn geographic_state_from_persisted(persisted: &PersistedCatalog) -> GeographicState {
    let provinces = persisted
        .provinces()
        .iter()
        .map(|province| {
            (
                province.id().to_owned(),
                GeographicProvinceState {
                    name: province.name().to_owned(),
                    source: Some(province.source().to_owned()),
                    observation_snapshot_id: province.observation_snapshot_id().to_owned(),
                },
            )
        })
        .collect();
    let localities = persisted
        .localities()
        .iter()
        .map(|stored| {
            let locality = stored.locality();
            (
                locality.id().as_str().to_owned(),
                GeographicLocalityState {
                    province_id: locality.province_id().as_str().to_owned(),
                    name: locality.name().to_owned(),
                    department_id: locality.department_id().map(str::to_owned),
                    department_name: locality.department_name().map(str::to_owned),
                    category: locality.category().to_owned(),
                    source: stored.source().map(str::to_owned),
                    available: locality.is_available(),
                    last_seen_snapshot_id: stored.last_seen_snapshot_id().to_owned(),
                    retired_in_snapshot_id: stored.retired_in_snapshot_id().map(str::to_owned),
                },
            )
        })
        .collect();
    GeographicState {
        provinces,
        localities,
    }
}

pub(crate) fn expected_geographic_state_after_plan(
    candidate: &ValidatedCandidate,
    persisted: &PersistedCatalog,
    plan: &LifecyclePlan,
    source: &str,
) -> GeographicState {
    let mut state = geographic_state_from_persisted(persisted);
    if plan.operations().is_empty() {
        return state;
    }
    for province in candidate.provinces() {
        let existing = state
            .provinces
            .entry(province.id().as_str().to_owned())
            .or_insert_with(|| GeographicProvinceState {
                name: province.name().to_owned(),
                source: Some(source.to_owned()),
                observation_snapshot_id: plan.snapshot_id().to_owned(),
            });
        existing.name = province.name().to_owned();
        existing.observation_snapshot_id = plan.snapshot_id().to_owned();
    }
    for operation in plan.operations() {
        let locality = operation.locality();
        let geo = locality.locality();
        state.localities.insert(
            geo.id().as_str().to_owned(),
            GeographicLocalityState {
                province_id: geo.province_id().as_str().to_owned(),
                name: geo.name().to_owned(),
                department_id: geo.department_id().map(str::to_owned),
                department_name: geo.department_name().map(str::to_owned),
                category: geo.category().to_owned(),
                source: locality
                    .source()
                    .map(str::to_owned)
                    .or_else(|| {
                        persisted
                            .localities()
                            .iter()
                            .find(|stored| stored.locality().id() == geo.id())
                            .and_then(|stored| stored.source().map(str::to_owned))
                    })
                    .or_else(|| Some(source.to_owned())),
                available: geo.is_available(),
                last_seen_snapshot_id: locality.last_seen_snapshot_id().to_owned(),
                retired_in_snapshot_id: locality.retired_in_snapshot_id().map(str::to_owned),
            },
        );
    }
    state
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransactionBudget {
    admission_started: Instant,
    application_deadline: Instant,
    connection_deadline: Instant,
    cleanup_started: Option<Instant>,
    cleanup_deadline: Option<Instant>,
}
impl TransactionBudget {
    fn start(now: Instant) -> Self {
        Self {
            admission_started: now,
            application_deadline: now + Duration::from_secs(90),
            connection_deadline: now + Duration::from_secs(5),
            cleanup_started: None,
            cleanup_deadline: None,
        }
    }
    fn begin_cleanup(&mut self, now: Instant) {
        if self.cleanup_started.is_none() {
            self.cleanup_started = Some(now);
            self.cleanup_deadline = Some(now + Duration::from_secs(10));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechnicalFailure {
    pub cause: TransactionCause,
    pub phase: TransactionPhase,
    pub sqlstate: Option<SqlState>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationFailure {
    pub primary: TechnicalFailure,
    pub rollback_failure: Option<TechnicalFailure>,
    pub cleanup_failure: Option<TechnicalFailure>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitResult {
    Confirmed,
    Uncertain(TechnicalFailure),
    Failed(TechnicalFailure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeginResult {
    Started,
    Failed(TechnicalFailure),
    Uncertain(TechnicalFailure),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionDisposition {
    Reusable,
    Closed,
    Detached,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransactionLifecycleState {
    NoConnection,
    ConnectionAcquired,
    TransactionStarted,
    CommitDispatched,
    CommitConfirmed,
    RollbackConfirmed,
    OutcomeUncertain,
}

/// Technical operations only. The driver supplies observations and failures;
/// it never calculates admission or lifecycle decisions.
#[allow(async_fn_in_trait)]
pub trait TechnicalDriver {
    fn record_phase(&mut self, phase: TransactionPhase);
    async fn now(&mut self) -> Instant;
    async fn activation_time(&mut self) -> DateTime<Utc>;
    async fn cancellation_requested(&mut self) -> bool;
    async fn acquire_connection(&mut self, deadline: Instant) -> Result<(), TechnicalFailure>;
    async fn begin(&mut self, deadline: Instant) -> BeginResult;
    async fn set_transaction_settings(&mut self, deadline: Instant)
    -> Result<(), TechnicalFailure>;
    async fn advisory_lock(&mut self, deadline: Instant) -> Result<(), TechnicalFailure>;
    async fn lock_academic_attempt(
        &mut self,
        _consumed: &ConsumedAttempt,
        _evidence: &ApprovedAcademicBaselineEvidence,
        _target: &LocalTarget,
        _deadline: Instant,
    ) -> Result<ValidatedAttemptContext, TechnicalFailure> {
        Err(TechnicalFailure {
            cause: TransactionCause::ImplementationPending,
            phase: TransactionPhase::AcademicAttemptLock,
            sqlstate: None,
            detail: "academic attempt locking is unavailable for this driver".into(),
        })
    }
    async fn persist_academic_outcome(
        &mut self,
        _context: &ValidatedAttemptContext,
        _outcome: AcademicSuccessOutcome,
        _deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        Err(TechnicalFailure {
            cause: TransactionCause::ImplementationPending,
            phase: TransactionPhase::AcademicOutcomePersistence,
            sqlstate: None,
            detail: "academic outcome persistence is unavailable for this driver".into(),
        })
    }
    async fn singleton_row_lock(&mut self, deadline: Instant) -> Result<(), TechnicalFailure>;
    async fn load_persisted_state(
        &mut self,
        deadline: Instant,
    ) -> Result<LockedPersistedState, TechnicalFailure>;
    async fn load_geographic_state(
        &mut self,
        _deadline: Instant,
    ) -> Result<GeographicState, TechnicalFailure> {
        Err(TechnicalFailure {
            cause: TransactionCause::ImplementationPending,
            phase: TransactionPhase::Reconciliation,
            sqlstate: None,
            detail: "complete geographic reconciliation is unavailable for this driver".into(),
        })
    }
    async fn persist_snapshot(
        &mut self,
        identity: &CandidateIdentity,
        sequence: i64,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure>;
    async fn persist_province(
        &mut self,
        province_index: usize,
        snapshot_id: &str,
        province: &GeographicProvince,
        source: &str,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure>;
    async fn persist_locality(
        &mut self,
        operation_index: usize,
        operation: &LifecycleOperation,
        source: &str,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure>;
    async fn activate(
        &mut self,
        snapshot_id: &str,
        at: DateTime<Utc>,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure>;
    async fn commit(&mut self, deadline: Instant) -> CommitResult;
    async fn rollback(&mut self, deadline: Instant) -> Result<(), TechnicalFailure>;
    async fn dispose_connection(
        &mut self,
        deadline: Instant,
    ) -> Result<ConnectionDisposition, TechnicalFailure>;
    async fn reconcile(
        &mut self,
        evidence: &UncertainCommitEvidence,
        deadline: Instant,
    ) -> Result<ReconciliationObservation, ReconciliationFailure>;
}

pub struct TransactionBoundary<D> {
    driver: D,
    lifecycle: TransactionLifecycleState,
}
// The public error intentionally carries independent rollback, cleanup, and
// uncertain-commit evidence; preserving that shape is more valuable here than
// forcing callers to unpack a boxed error at every orchestration boundary.
#[allow(clippy::result_large_err)]
impl<D: TechnicalDriver> TransactionBoundary<D> {
    pub fn new(driver: D) -> Self {
        Self {
            driver,
            lifecycle: TransactionLifecycleState::NoConnection,
        }
    }
    pub fn driver(&self) -> &D {
        &self.driver
    }
    pub fn driver_mut(&mut self) -> &mut D {
        &mut self.driver
    }

    pub async fn admit(
        &mut self,
        candidate: &ValidatedCandidate,
        permit: crate::georef_authorization::DispatchPermit,
    ) -> Result<AdmissionResult, TransactionError> {
        self.admit_internal(candidate, AdmissionAuthority::Official(Box::new(permit)))
            .await
    }

    pub(crate) async fn admit_academic(
        &mut self,
        candidate: &ValidatedCandidate,
        consumed: ConsumedAttempt,
        evidence: &ApprovedAcademicBaselineEvidence,
        target: &LocalTarget,
    ) -> Result<AdmissionResult, TransactionError> {
        self.admit_internal(
            candidate,
            AdmissionAuthority::LocalAcademic {
                consumed,
                evidence,
                target,
            },
        )
        .await
    }

    async fn admit_internal(
        &mut self,
        candidate: &ValidatedCandidate,
        authority: AdmissionAuthority<'_>,
    ) -> Result<AdmissionResult, TransactionError> {
        let mut budget = TransactionBudget::start(self.driver.now().await);
        self.lifecycle = TransactionLifecycleState::NoConnection;
        self.driver.record_phase(TransactionPhase::CandidateBinding);
        self.checkpoint(&mut budget, TransactionPhase::CandidateBinding)
            .await?;
        if matches!(&authority, AdmissionAuthority::Official(permit) if !permit.binds_candidate(candidate))
        {
            return Err(self
                .error(
                    TransactionCause::AuthorizationMismatch,
                    TransactionPhase::CandidateBinding,
                    TransactionOutcome::NotStarted,
                    None,
                    None,
                )
                .await);
        }
        if authority.source().trim().is_empty() {
            return Err(self
                .error(
                    TransactionCause::MissingAuthorizedSource,
                    TransactionPhase::SourceValidation,
                    TransactionOutcome::NotStarted,
                    None,
                    None,
                )
                .await);
        }
        self.checkpoint(&mut budget, TransactionPhase::ConnectionAcquisition)
            .await?;
        self.driver
            .record_phase(TransactionPhase::ConnectionAcquisition);
        let connection = self
            .driver
            .acquire_connection(budget.connection_deadline)
            .await;
        if let Err(failure) = connection {
            return Err(self.technical_error(failure, &mut budget).await);
        }
        self.lifecycle = TransactionLifecycleState::ConnectionAcquired;
        self.driver.record_phase(TransactionPhase::Begin);
        self.checkpoint(&mut budget, TransactionPhase::Begin)
            .await?;
        match self.driver.begin(budget.application_deadline).await {
            BeginResult::Started => {}
            BeginResult::Failed(failure) => {
                return Err(self.technical_error(failure, &mut budget).await);
            }
            BeginResult::Uncertain(failure) => {
                self.lifecycle = TransactionLifecycleState::OutcomeUncertain;
                let mut error = self
                    .uncertain_technical_error(
                        TransactionCause::UncertainCommit,
                        TransactionPhase::Begin,
                        failure,
                        &mut budget,
                    )
                    .await;
                error.outcome = TransactionOutcome::Uncertain;
                return Err(error);
            }
        }
        self.lifecycle = TransactionLifecycleState::TransactionStarted;
        self.driver
            .record_phase(TransactionPhase::TransactionSettings);
        self.checkpoint(&mut budget, TransactionPhase::TransactionSettings)
            .await?;
        if let Err(failure) = self
            .driver
            .set_transaction_settings(budget.application_deadline)
            .await
        {
            return Err(self.technical_error(failure, &mut budget).await);
        }
        self.driver.record_phase(TransactionPhase::AdvisoryLock);
        self.checkpoint(&mut budget, TransactionPhase::AdvisoryLock)
            .await?;
        if let Err(failure) = self.driver.advisory_lock(budget.application_deadline).await {
            return Err(self.technical_error(failure, &mut budget).await);
        }
        let academic_context = if let AdmissionAuthority::LocalAcademic {
            consumed,
            evidence,
            target,
        } = &authority
        {
            self.driver
                .record_phase(TransactionPhase::AcademicAttemptLock);
            self.checkpoint(&mut budget, TransactionPhase::AcademicAttemptLock)
                .await?;
            match self
                .driver
                .lock_academic_attempt(consumed, evidence, target, budget.application_deadline)
                .await
            {
                Ok(context) => Some(context),
                Err(failure) => return Err(self.technical_error(failure, &mut budget).await),
            }
        } else {
            None
        };
        self.driver.record_phase(TransactionPhase::SingletonRowLock);
        self.checkpoint(&mut budget, TransactionPhase::SingletonRowLock)
            .await?;
        if let Err(failure) = self
            .driver
            .singleton_row_lock(budget.application_deadline)
            .await
        {
            return Err(self.technical_error(failure, &mut budget).await);
        }
        self.driver
            .record_phase(TransactionPhase::PersistedStateLoad);
        self.checkpoint(&mut budget, TransactionPhase::PersistedStateLoad)
            .await?;
        let state = match self
            .driver
            .load_persisted_state(budget.application_deadline)
            .await
        {
            Ok(state) => state,
            Err(failure) => return Err(self.technical_error(failure, &mut budget).await),
        };
        if let Some(context) = &academic_context {
            if !context.witness().matches_pre_state(&state) {
                return Err(self
                    .error(
                        TransactionCause::InvalidPersistedState,
                        TransactionPhase::PersistedStateLoad,
                        TransactionOutcome::RolledBack,
                        None,
                        Some(&mut budget),
                    )
                    .await);
            }
        }
        let authorization = match &authority {
            AdmissionAuthority::Official(permit) => permit.authorization(),
            AdmissionAuthority::LocalAcademic { .. } => crate::georef_admission::Authorization {
                snapshot_id: candidate.manifest().snapshot_id.clone(),
                schema_version: candidate.manifest().schema_version,
                provinces_sha256: candidate
                    .manifest()
                    .normalized_sha256
                    .provinces_json
                    .clone(),
                localities_sha256: candidate
                    .manifest()
                    .normalized_sha256
                    .localities_json
                    .clone(),
                expected_active_snapshot_id: academic_context
                    .as_ref()
                    .and_then(|context| context.witness().expected_active_snapshot_id())
                    .map(str::to_owned),
            },
        };
        self.driver
            .record_phase(TransactionPhase::AdmissionValidation);
        let decision =
            match crate::georef_admission::decide(candidate, &authorization, &state.catalog) {
                Ok(decision) => decision,
                Err(rejection) => {
                    return Err(self
                        .domain_error(
                            rejection,
                            TransactionPhase::AdmissionValidation,
                            &mut budget,
                        )
                        .await);
                }
            };
        if let Some(context) = &academic_context {
            if context.exact_active_noop() != matches!(decision, AdmissionDecision::NoOp) {
                return Err(self
                    .error(
                        TransactionCause::AuthorizationMismatch,
                        TransactionPhase::AdmissionValidation,
                        TransactionOutcome::RolledBack,
                        None,
                        Some(&mut budget),
                    )
                    .await);
            }
        }
        self.driver
            .record_phase(TransactionPhase::LifecycleValidation);
        let plan =
            match crate::georef_lifecycle::plan_lifecycle(candidate, &state.persisted, &decision) {
                Ok(plan) => plan,
                Err(rejection) => return Err(self.lifecycle_error(rejection, &mut budget).await),
            };
        self.driver.record_phase(TransactionPhase::SourceValidation);
        if matches!(decision, AdmissionDecision::NoOp) {
            return self
                .finish_noop(
                    candidate,
                    state,
                    &authority,
                    academic_context.as_ref(),
                    &mut budget,
                )
                .await;
        }
        self.driver
            .record_phase(TransactionPhase::SequenceAllocation);
        let sequence = match state.max_admission_sequence {
            None => 1,
            Some(value) => match value.checked_add(1) {
                Some(sequence) => sequence,
                None => {
                    return Err(self
                        .error(
                            TransactionCause::SequenceOverflow,
                            TransactionPhase::SequenceAllocation,
                            TransactionOutcome::RolledBack,
                            None,
                            Some(&mut budget),
                        )
                        .await);
                }
            },
        };
        self.driver
            .record_phase(TransactionPhase::SnapshotPersistence);
        self.checkpoint(&mut budget, TransactionPhase::SnapshotPersistence)
            .await?;
        if let Err(failure) = self
            .driver
            .persist_snapshot(
                &CandidateIdentity::from_candidate(candidate),
                sequence,
                budget.application_deadline,
            )
            .await
        {
            return Err(self.technical_error(failure, &mut budget).await);
        }
        self.driver
            .record_phase(TransactionPhase::ProvincePersistence);
        for (index, province) in candidate.provinces().iter().enumerate() {
            self.checkpoint(&mut budget, TransactionPhase::ProvincePersistence)
                .await?;
            if let Err(failure) = self
                .driver
                .persist_province(
                    index,
                    &candidate.manifest().snapshot_id,
                    province,
                    authority.source(),
                    budget.application_deadline,
                )
                .await
            {
                return Err(self.technical_error(failure, &mut budget).await);
            }
        }
        self.driver
            .record_phase(TransactionPhase::LocalityPersistence);
        for (index, operation) in plan.operations().iter().enumerate() {
            self.checkpoint(&mut budget, TransactionPhase::LocalityPersistence)
                .await?;
            if let Err(failure) = self
                .driver
                .persist_locality(
                    index,
                    operation,
                    authority.source(),
                    budget.application_deadline,
                )
                .await
            {
                return Err(self.technical_error(failure, &mut budget).await);
            }
        }
        self.driver.record_phase(TransactionPhase::Activation);
        self.checkpoint(&mut budget, TransactionPhase::Activation)
            .await?;
        let activated_at = self.driver.activation_time().await;
        if let Err(failure) = self
            .driver
            .activate(
                &candidate.manifest().snapshot_id,
                activated_at,
                budget.application_deadline,
            )
            .await
        {
            return Err(self.technical_error(failure, &mut budget).await);
        }
        if let Some(context) = &academic_context {
            let expected_inventory =
                crate::georef_lifecycle::expected_inventory_after_plan(&plan, state.persisted());
            let expected_geography = expected_geographic_state_after_plan(
                candidate,
                state.persisted(),
                &plan,
                authority.source(),
            );
            if !context
                .witness()
                .matches_expected_post_state(&expected_inventory, &expected_geography)
            {
                return Err(self
                    .error(
                        TransactionCause::InvalidPersistedState,
                        TransactionPhase::AcademicOutcomePersistence,
                        TransactionOutcome::RolledBack,
                        None,
                        Some(&mut budget),
                    )
                    .await);
            }
            let actual = match self
                .driver
                .load_persisted_state(budget.application_deadline)
                .await
            {
                Ok(state) => state,
                Err(failure) => return Err(self.technical_error(failure, &mut budget).await),
            };
            if actual.catalog.active_snapshot_id()
                != Some(candidate.manifest().snapshot_id.as_str())
                || actual.max_admission_sequence != Some(sequence)
                || actual.catalog.inventory() != &expected_inventory
                || actual.geographic_state() != &expected_geography
                || !context.witness().matches_actual_post_state(&actual)
            {
                return Err(self
                    .error(
                        TransactionCause::InvalidPersistedState,
                        TransactionPhase::AcademicOutcomePersistence,
                        TransactionOutcome::RolledBack,
                        None,
                        Some(&mut budget),
                    )
                    .await);
            }
            if let Err(failure) = self
                .driver
                .persist_academic_outcome(
                    context,
                    AcademicSuccessOutcome::Committed,
                    budget.application_deadline,
                )
                .await
            {
                return Err(self.technical_error(failure, &mut budget).await);
            }
        }
        self.driver.record_phase(TransactionPhase::CommitDispatch);
        self.checkpoint(&mut budget, TransactionPhase::CommitDispatch)
            .await?;
        self.lifecycle = TransactionLifecycleState::CommitDispatched;
        match self.driver.commit(budget.application_deadline).await {
            CommitResult::Confirmed => {
                self.finish_confirmed(
                    candidate,
                    decision,
                    plan,
                    sequence,
                    activated_at,
                    &mut budget,
                )
                .await
            }
            CommitResult::Uncertain(failure) => {
                self.lifecycle = TransactionLifecycleState::OutcomeUncertain;
                let expected_post_admission_inventory =
                    crate::georef_lifecycle::expected_inventory_after_plan(
                        &plan,
                        state.persisted(),
                    );
                let expected_post_admission_geographic_state = expected_geographic_state_after_plan(
                    candidate,
                    state.persisted(),
                    &plan,
                    authority.source(),
                );
                let pre_attempt_geographic_state = state.geographic_state().clone();
                Err(self
                    .uncertain_error(
                        candidate,
                        state,
                        &authority,
                        academic_context.as_ref(),
                        expected_post_admission_inventory,
                        pre_attempt_geographic_state,
                        expected_post_admission_geographic_state,
                        Some(failure),
                        &mut budget,
                    )
                    .await)
            }
            CommitResult::Failed(failure) => Err(self.technical_error(failure, &mut budget).await),
        }
    }

    async fn finish_noop(
        &mut self,
        candidate: &ValidatedCandidate,
        state: LockedPersistedState,
        authority: &AdmissionAuthority<'_>,
        academic_context: Option<&ValidatedAttemptContext>,
        budget: &mut TransactionBudget,
    ) -> Result<AdmissionResult, TransactionError> {
        if let Some(context) = academic_context {
            if !context.exact_active_noop()
                || !context.witness().matches_pre_state(&state)
                || !context.witness().matches_expected_post_state(
                    state.catalog.inventory(),
                    state.geographic_state(),
                )
            {
                return Err(self
                    .error(
                        TransactionCause::InvalidPersistedState,
                        TransactionPhase::AcademicOutcomePersistence,
                        TransactionOutcome::RolledBack,
                        None,
                        Some(budget),
                    )
                    .await);
            }
            if let Err(failure) = self
                .driver
                .persist_academic_outcome(
                    context,
                    AcademicSuccessOutcome::NoOp,
                    budget.application_deadline,
                )
                .await
            {
                return Err(self.technical_error(failure, budget).await);
            }
        }
        self.driver.record_phase(TransactionPhase::CommitDispatch);
        self.checkpoint(budget, TransactionPhase::CommitDispatch)
            .await?;
        self.lifecycle = TransactionLifecycleState::CommitDispatched;
        match self.driver.commit(budget.application_deadline).await {
            CommitResult::Confirmed => {
                self.lifecycle = TransactionLifecycleState::CommitConfirmed;
                let cleanup = self.cleanup(budget, TransactionOutcome::Committed).await;
                Ok(AdmissionResult::Confirmed(ConfirmedAdmissionResult {
                    decision: AdmissionDecision::NoOp,
                    snapshot_id: candidate.manifest().snapshot_id.clone(),
                    admission_sequence: None,
                    counters: LifecycleCounters::default(),
                    transaction_outcome: TransactionOutcome::Committed,
                    cleanup,
                    activated_at: state.activation_timestamp,
                }))
            }
            CommitResult::Uncertain(failure) => {
                self.lifecycle = TransactionLifecycleState::OutcomeUncertain;
                let expected_post_admission_inventory = state.catalog.inventory().clone();
                let geographic_state = state.geographic_state().clone();
                Err(self
                    .uncertain_error(
                        candidate,
                        state,
                        authority,
                        academic_context,
                        expected_post_admission_inventory,
                        geographic_state.clone(),
                        geographic_state,
                        Some(failure),
                        budget,
                    )
                    .await)
            }
            CommitResult::Failed(failure) => Err(self.technical_error(failure, budget).await),
        }
    }

    async fn finish_confirmed(
        &mut self,
        candidate: &ValidatedCandidate,
        decision: AdmissionDecision,
        plan: LifecyclePlan,
        sequence: i64,
        activated_at: DateTime<Utc>,
        budget: &mut TransactionBudget,
    ) -> Result<AdmissionResult, TransactionError> {
        self.lifecycle = TransactionLifecycleState::CommitConfirmed;
        let cleanup = self.cleanup(budget, TransactionOutcome::Committed).await;
        Ok(AdmissionResult::Confirmed(ConfirmedAdmissionResult {
            decision,
            snapshot_id: candidate.manifest().snapshot_id.clone(),
            admission_sequence: Some(sequence),
            counters: plan.counters().clone(),
            transaction_outcome: TransactionOutcome::Committed,
            cleanup,
            activated_at: Some(activated_at),
        }))
    }

    async fn cleanup(
        &mut self,
        budget: &mut TransactionBudget,
        outcome: TransactionOutcome,
    ) -> CleanupOutcome {
        budget.begin_cleanup(self.driver.now().await);
        self.driver
            .record_phase(TransactionPhase::ConnectionDisposal);
        match self
            .driver
            .dispose_connection(budget.cleanup_deadline.unwrap())
            .await
        {
            Ok(_) => CleanupOutcome::Succeeded,
            Err(mut failure) if outcome == TransactionOutcome::Committed => {
                failure.detail = format!("{} (after confirmed commit)", failure.detail);
                CleanupOutcome::Failed {
                    failure: Box::new(failure),
                }
            }
            Err(failure) => CleanupOutcome::Failed {
                failure: Box::new(failure),
            },
        }
    }
    async fn checkpoint(
        &mut self,
        budget: &mut TransactionBudget,
        phase: TransactionPhase,
    ) -> Result<(), TransactionError> {
        if self.driver.cancellation_requested().await {
            return Err(self
                .error(
                    TransactionCause::Cancellation,
                    phase,
                    TransactionOutcome::NotStarted,
                    None,
                    Some(budget),
                )
                .await);
        }
        if self.driver.now().await > budget.application_deadline {
            return Err(self
                .error(
                    TransactionCause::ApplicationDeadline,
                    phase,
                    TransactionOutcome::NotStarted,
                    None,
                    Some(budget),
                )
                .await);
        }
        Ok(())
    }
    async fn technical_error(
        &mut self,
        failure: TechnicalFailure,
        budget: &mut TransactionBudget,
    ) -> TransactionError {
        let mut error = self
            .error(
                failure.cause.clone(),
                failure.phase,
                TransactionOutcome::RolledBack,
                failure.sqlstate.clone(),
                Some(budget),
            )
            .await;
        error.primary_failure = Some(failure);
        error
    }
    async fn uncertain_technical_error(
        &mut self,
        cause: TransactionCause,
        phase: TransactionPhase,
        failure: TechnicalFailure,
        budget: &mut TransactionBudget,
    ) -> TransactionError {
        let mut error = self
            .error(
                cause,
                phase,
                TransactionOutcome::Uncertain,
                failure.sqlstate.clone(),
                Some(budget),
            )
            .await;
        error.primary_failure = Some(failure);
        error
    }
    async fn domain_error(
        &mut self,
        rejection: AdmissionRejection,
        phase: TransactionPhase,
        budget: &mut TransactionBudget,
    ) -> TransactionError {
        let cause = match rejection {
            AdmissionRejection::StaleCas => TransactionCause::StaleCas,
            AdmissionRejection::HistoricalReplay => TransactionCause::HistoricalReplay,
            AdmissionRejection::ContentAlias => TransactionCause::ContentAlias,
            AdmissionRejection::SnapshotIdentityConflict => {
                TransactionCause::SnapshotIdentityConflict
            }
            AdmissionRejection::CompletenessReduction { .. } => {
                TransactionCause::CompletenessReduction
            }
            AdmissionRejection::InitialBaselineMismatch => {
                TransactionCause::InitialBaselineRejection
            }
            _ => TransactionCause::InvalidPersistedState,
        };
        self.error_with_domain(
            cause,
            phase,
            TransactionOutcome::RolledBack,
            DomainRejection::Admission(rejection),
            budget,
        )
        .await
    }
    async fn lifecycle_error(
        &mut self,
        rejection: LifecyclePlanningError,
        budget: &mut TransactionBudget,
    ) -> TransactionError {
        self.error_with_domain(
            TransactionCause::ProvinceReassignment,
            TransactionPhase::LifecycleValidation,
            TransactionOutcome::RolledBack,
            DomainRejection::Lifecycle(rejection),
            budget,
        )
        .await
    }
    #[allow(clippy::too_many_arguments)]
    async fn uncertain_error(
        &mut self,
        candidate: &ValidatedCandidate,
        state: LockedPersistedState,
        authority: &AdmissionAuthority<'_>,
        academic_context: Option<&ValidatedAttemptContext>,
        expected_post_admission_inventory: LocalityInventory,
        pre_attempt_geographic_state: GeographicState,
        expected_post_admission_geographic_state: GeographicState,
        primary_failure: Option<TechnicalFailure>,
        budget: &mut TransactionBudget,
    ) -> TransactionError {
        let (capability_id, evidence_id, attempt_id) = match (authority, academic_context) {
            (AdmissionAuthority::Official(permit), _) => (
                permit.capability_id().as_str().to_owned(),
                permit.evidence_id().to_owned(),
                permit.attempt_id().to_owned(),
            ),
            (AdmissionAuthority::LocalAcademic { .. }, Some(context)) => (
                context.capability_id().to_string(),
                context.evidence_id().to_owned(),
                context.attempt_id().to_string(),
            ),
            (AdmissionAuthority::LocalAcademic { .. }, None) => {
                unreachable!("academic commit requires validated context")
            }
        };
        let evidence = UncertainCommitEvidence {
            capability_id,
            evidence_id,
            attempt_id,
            candidate_identity: CandidateIdentity::from_candidate(candidate),
            pre_attempt_active_snapshot_id: state.catalog.active_snapshot_id().map(str::to_owned),
            pre_attempt_max_sequence: state.max_admission_sequence,
            pre_attempt_inventory: state.catalog.inventory().clone(),
            expected_post_admission_inventory,
            pre_attempt_geographic_state,
            expected_post_admission_geographic_state,
        };
        budget.begin_cleanup(self.driver.now().await);
        self.driver
            .record_phase(TransactionPhase::ConnectionDisposal);
        let cleanup = match self
            .driver
            .dispose_connection(budget.cleanup_deadline.unwrap())
            .await
        {
            Ok(ConnectionDisposition::Reusable) => CleanupOutcome::Failed {
                failure: Box::new(TechnicalFailure {
                    cause: TransactionCause::CleanupFailure,
                    phase: TransactionPhase::ConnectionDisposal,
                    sqlstate: None,
                    detail: "uncertain connection was reported reusable".into(),
                }),
            },
            Ok(ConnectionDisposition::Closed | ConnectionDisposition::Detached) => {
                CleanupOutcome::Succeeded
            }
            Err(failure) => CleanupOutcome::Failed {
                failure: Box::new(failure),
            },
        };
        let mut error = self
            .error(
                TransactionCause::UncertainCommit,
                TransactionPhase::CommitDispatch,
                TransactionOutcome::Uncertain,
                None,
                None,
            )
            .await;
        error.cleanup = cleanup;
        error.uncertain_commit = Some(evidence);
        error.primary_failure = primary_failure;
        error
    }
    async fn error(
        &mut self,
        cause: TransactionCause,
        phase: TransactionPhase,
        outcome: TransactionOutcome,
        sqlstate: Option<SqlState>,
        budget: Option<&mut TransactionBudget>,
    ) -> TransactionError {
        let mut rollback_failure = None;
        let mut cleanup_failure = None;
        let mut cleanup = CleanupOutcome::NotStarted;
        let mut effective_outcome = outcome;
        if let Some(budget) = budget {
            let transaction_exists = matches!(
                self.lifecycle,
                TransactionLifecycleState::TransactionStarted
                    | TransactionLifecycleState::CommitDispatched
            );
            let connection_exists =
                !matches!(self.lifecycle, TransactionLifecycleState::NoConnection);
            if transaction_exists {
                budget.begin_cleanup(self.driver.now().await);
                self.driver.record_phase(TransactionPhase::Rollback);
                match self.driver.rollback(budget.cleanup_deadline.unwrap()).await {
                    Ok(()) => {
                        self.lifecycle = TransactionLifecycleState::RollbackConfirmed;
                        effective_outcome = TransactionOutcome::RolledBack;
                    }
                    Err(failure) => {
                        rollback_failure = Some(failure);
                        self.lifecycle = TransactionLifecycleState::OutcomeUncertain;
                        effective_outcome = TransactionOutcome::Uncertain;
                    }
                }
            } else if outcome != TransactionOutcome::Uncertain {
                effective_outcome = TransactionOutcome::NotStarted;
            }
            if connection_exists {
                budget.begin_cleanup(self.driver.now().await);
                self.driver
                    .record_phase(TransactionPhase::ConnectionDisposal);
                cleanup = match self
                    .driver
                    .dispose_connection(budget.cleanup_deadline.unwrap())
                    .await
                {
                    Ok(ConnectionDisposition::Reusable)
                        if effective_outcome == TransactionOutcome::Uncertain =>
                    {
                        let failure = TechnicalFailure {
                            cause: TransactionCause::CleanupFailure,
                            phase: TransactionPhase::ConnectionDisposal,
                            sqlstate: None,
                            detail: "uncertain connection was reported reusable".into(),
                        };
                        cleanup_failure = Some(failure.clone());
                        CleanupOutcome::Failed {
                            failure: Box::new(failure),
                        }
                    }
                    Ok(_) => CleanupOutcome::Succeeded,
                    Err(failure) => {
                        cleanup_failure = Some(failure.clone());
                        CleanupOutcome::Failed {
                            failure: Box::new(failure),
                        }
                    }
                };
            }
        }
        TransactionError {
            cause,
            phase,
            sqlstate,
            outcome: effective_outcome,
            cleanup,
            domain_rejection: None,
            rollback_failure,
            cleanup_failure,
            primary_failure: None,
            uncertain_commit: None,
        }
    }
    async fn error_with_domain(
        &mut self,
        cause: TransactionCause,
        phase: TransactionPhase,
        outcome: TransactionOutcome,
        rejection: DomainRejection,
        budget: &mut TransactionBudget,
    ) -> TransactionError {
        let mut error = self.error(cause, phase, outcome, None, Some(budget)).await;
        error.domain_rejection = Some(Box::new(rejection));
        error
    }
}

#[allow(clippy::result_large_err)]
impl<D: TechnicalDriver> TransactionBoundary<D> {
    /// Reconciliation entry point using only the opaque context returned by
    /// the uncertain admission outcome. The consumed permit is not needed.
    pub async fn reconcile_context(
        &mut self,
        context: &ReconciliationContext,
    ) -> Result<TrustedReconciliationResult, TransactionError> {
        let classification = self.reconcile(context.evidence()).await?;
        Ok(TrustedReconciliationResult {
            context: context.clone(),
            classification,
        })
    }

    pub async fn reconcile(
        &mut self,
        evidence: &UncertainCommitEvidence,
    ) -> Result<ReconciliationResult, TransactionError> {
        let reconciliation_deadline = self.driver.now().await + Duration::from_secs(10);
        let observation = match self
            .driver
            .reconcile(evidence, reconciliation_deadline)
            .await
        {
            Ok(observation) => observation,
            Err(failure) => {
                let primary = failure.primary;
                let error = TransactionError {
                    cause: primary.cause.clone(),
                    phase: primary.phase,
                    sqlstate: primary.sqlstate.clone(),
                    outcome: TransactionOutcome::Uncertain,
                    cleanup: CleanupOutcome::NotStarted,
                    domain_rejection: None,
                    rollback_failure: failure.rollback_failure,
                    cleanup_failure: failure.cleanup_failure,
                    primary_failure: Some(primary),
                    uncertain_commit: Some(evidence.clone()),
                };
                return Ok(ReconciliationResult::Unavailable {
                    error: Box::new(error),
                });
            }
        };
        let candidate_identity = &evidence.candidate_identity;
        let _observed_inventory = match observation.observed_inventory.as_ref() {
            Some(inventory) => inventory,
            None => {
                return Ok(ReconciliationResult::Unavailable {
                    error: Box::new(TransactionError {
                        cause: TransactionCause::InvalidPersistedState,
                        phase: TransactionPhase::Reconciliation,
                        sqlstate: None,
                        outcome: TransactionOutcome::Uncertain,
                        cleanup: CleanupOutcome::NotStarted,
                        domain_rejection: None,
                        rollback_failure: observation.rollback_failure,
                        cleanup_failure: observation.cleanup_failure,
                        primary_failure: None,
                        uncertain_commit: Some(evidence.clone()),
                    }),
                });
            }
        };
        let observed_geographic_state = match observation.observed_geographic_state.as_ref() {
            Some(state) => state,
            None => {
                return Ok(ReconciliationResult::Unavailable {
                    error: Box::new(TransactionError {
                        cause: TransactionCause::InvalidPersistedState,
                        phase: TransactionPhase::Reconciliation,
                        sqlstate: None,
                        outcome: TransactionOutcome::Uncertain,
                        cleanup: CleanupOutcome::NotStarted,
                        domain_rejection: None,
                        rollback_failure: observation.rollback_failure,
                        cleanup_failure: observation.cleanup_failure,
                        primary_failure: None,
                        uncertain_commit: Some(evidence.clone()),
                    }),
                });
            }
        };
        if !observation.persisted_state_consistent
            || observation.rollback_failure.is_some()
            || observation.cleanup_failure.is_some()
        {
            return Ok(ReconciliationResult::Unavailable {
                error: Box::new(TransactionError {
                    cause: TransactionCause::InvalidPersistedState,
                    phase: TransactionPhase::Reconciliation,
                    sqlstate: None,
                    outcome: TransactionOutcome::Uncertain,
                    cleanup: CleanupOutcome::NotStarted,
                    domain_rejection: None,
                    rollback_failure: observation.rollback_failure,
                    cleanup_failure: observation.cleanup_failure,
                    primary_failure: None,
                    uncertain_commit: Some(evidence.clone()),
                }),
            });
        }
        let exact = observation
            .accepted_snapshots
            .iter()
            .find(|snapshot| snapshot.matches(candidate_identity));
        let identity_conflict = observation.accepted_snapshots.iter().any(|snapshot| {
            snapshot.snapshot_id == candidate_identity.snapshot_id
                && !snapshot.matches(candidate_identity)
                || snapshot.snapshot_id != candidate_identity.snapshot_id
                    && snapshot.content_matches(candidate_identity)
        });
        let state_unchanged = observation.persisted_state_consistent
            && observation.active_snapshot_id == evidence.pre_attempt_active_snapshot_id
            && observation.max_admission_sequence == evidence.pre_attempt_max_sequence
            && observation
                .observed_inventory
                .as_ref()
                .is_some_and(|inventory| inventory == &evidence.pre_attempt_inventory)
            && observed_geographic_state == &evidence.pre_attempt_geographic_state;
        let expected_active_state_matches = observation
            .observed_inventory
            .as_ref()
            .is_some_and(|inventory| inventory == &evidence.expected_post_admission_inventory)
            && observed_geographic_state == &evidence.expected_post_admission_geographic_state;
        Ok(if identity_conflict {
            ReconciliationResult::IdentityConflict
        } else if exact.is_some_and(|snapshot| {
            snapshot.active
                && observation.active_snapshot_id.as_deref() == Some(snapshot.snapshot_id.as_str())
                && expected_active_state_matches
        }) {
            ReconciliationResult::ExactCandidateActive
        } else if exact.is_some_and(|snapshot| {
            snapshot.active
                && observation.active_snapshot_id.as_deref() == Some(snapshot.snapshot_id.as_str())
        }) {
            ReconciliationResult::IdentityConflict
        } else if exact.is_some_and(|snapshot| !snapshot.active) {
            ReconciliationResult::ExactCandidateHistorical
        } else if exact.is_none() && state_unchanged {
            ReconciliationResult::CandidateAbsentExpectedStateUnchanged
        } else {
            ReconciliationResult::CandidateAbsentExpectedStateChanged
        })
    }
}

#[cfg(test)]
#[path = "georef_transaction_acceptance.rs"]
mod acceptance;
