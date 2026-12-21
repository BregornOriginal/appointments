//! T-007.3A.1 scenario-specific deterministic acceptance contracts.

use super::*;
use crate::geographic::{GeographicLocality, LocalityId, ProvinceId};
use crate::georef_admission::{AcceptedSnapshot, CatalogState, LocalityInventory};
use crate::georef_authorization::DispatchPermit;
use crate::georef_authorization::test_support as auth_test_support;
use crate::georef_lifecycle::{PersistedCatalog, PersistedLocality, PersistedProvince};
use crate::georef_validation::{ValidatedCandidate, parse_manifest, validate_candidate};
use chrono::TimeZone;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scenario {
    NovelMatchingCas,
    InitialBaseline,
    ExactActiveNoOp,
    StaleCas,
    HistoricalReplay,
    ContentAliases,
    HistoricalContentAlias,
    IdentityConflict,
    GlobalCompleteness,
    ProvincialCompleteness,
    ActiveReassignment,
    RetiredReassignment,
    ApplicationDeadline,
    CancelBeforeCommit,
    CancelAfterTransactionStart,
    CancelAfterLock,
    CancelDuringWrites,
    CancelBeforeCommitDispatch,
    DeadlineAfterLock,
    DeadlineDuringWrites,
    DeadlineBeforeCommit,
    ConnectionFailure,
    BeginFailure,
    BeginUncertain,
    CleanupDeadlineExceeded,
    CompleteRejectedState,
    UntrustedApproval,
    SequenceOverflow,
    RollbackFailure,
    CleanupAfterCommit,
    CancelAfterCommitDispatch,
    MissingSource,
}

#[derive(Debug, Clone)]
struct RecordingDriver {
    phases: Vec<TransactionPhase>,
    attempted_operations: Vec<&'static str>,
    successful_operations: Vec<&'static str>,
    injected_condition: Option<Scenario>,
    state: Option<LockedPersistedState>,
    clock: Instant,
    now_calls: usize,
    snapshot_sequence: Option<i64>,
    activation_timestamp: Option<DateTime<Utc>>,
    commit_count: usize,
    reconcile_count: usize,
    reconciliation_observation: Option<ReconciliationObservation>,
    reconciliation_failure: bool,
    disposal_history: Vec<ConnectionDisposition>,
    rollback_deadline: Option<Instant>,
    disposal_deadline: Option<Instant>,
}

impl Default for RecordingDriver {
    fn default() -> Self {
        Self {
            phases: Vec::new(),
            attempted_operations: Vec::new(),
            successful_operations: Vec::new(),
            injected_condition: None,
            state: None,
            clock: Instant::now(),
            now_calls: 0,
            snapshot_sequence: None,
            activation_timestamp: None,
            commit_count: 0,
            reconcile_count: 0,
            reconciliation_observation: None,
            reconciliation_failure: false,
            disposal_history: Vec::new(),
            rollback_deadline: None,
            disposal_deadline: None,
        }
    }
}

impl RecordingDriver {
    fn technical_failure(
        &self,
        phase: TransactionPhase,
        cause: TransactionCause,
    ) -> TechnicalFailure {
        TechnicalFailure {
            cause,
            phase,
            sqlstate: None,
            detail: "test-injected technical failure".into(),
        }
    }
    fn operation(
        &mut self,
        name: &'static str,
        phase: TransactionPhase,
    ) -> Result<(), TechnicalFailure> {
        self.attempted_operations.push(name);
        if self.injected_condition == Some(Scenario::RollbackFailure) && name == "snapshot" {
            return Err(
                self.technical_failure(phase, TransactionCause::StatementTimeoutOrCancellation)
            );
        }
        self.successful_operations.push(name);
        Ok(())
    }
}

impl TechnicalDriver for RecordingDriver {
    fn record_phase(&mut self, phase: TransactionPhase) {
        self.phases.push(phase);
    }
    async fn now(&mut self) -> Instant {
        self.now_calls += 1;
        if self.injected_condition == Some(Scenario::ApplicationDeadline) && self.now_calls > 1
            || self.injected_condition == Some(Scenario::DeadlineAfterLock)
                && self.attempted_operations.contains(&"singleton_row_lock")
            || self.injected_condition == Some(Scenario::DeadlineDuringWrites)
                && self.attempted_operations.contains(&"snapshot")
            || self.injected_condition == Some(Scenario::DeadlineBeforeCommit)
                && self.attempted_operations.contains(&"activation")
        {
            self.clock + Duration::from_secs(91)
        } else {
            self.clock
        }
    }
    async fn activation_time(&mut self) -> DateTime<Utc> {
        Utc.timestamp_opt(1_700_000_000, 0).single().unwrap()
    }
    async fn cancellation_requested(&mut self) -> bool {
        self.injected_condition == Some(Scenario::CancelBeforeCommit)
            || self.injected_condition == Some(Scenario::CancelAfterTransactionStart)
                && self.attempted_operations.contains(&"begin")
            || self.injected_condition == Some(Scenario::CancelAfterLock)
                && self.attempted_operations.contains(&"advisory_lock")
            || self.injected_condition == Some(Scenario::CancelDuringWrites)
                && self.attempted_operations.contains(&"snapshot")
            || self.injected_condition == Some(Scenario::CancelBeforeCommitDispatch)
                && self.attempted_operations.contains(&"activation")
    }
    async fn acquire_connection(&mut self, _deadline: Instant) -> Result<(), TechnicalFailure> {
        if self.injected_condition == Some(Scenario::ConnectionFailure) {
            self.attempted_operations.push("acquire_connection");
            return Err(self.technical_failure(
                TransactionPhase::ConnectionAcquisition,
                TransactionCause::ConnectionAcquisitionTimeout,
            ));
        }
        self.operation(
            "acquire_connection",
            TransactionPhase::ConnectionAcquisition,
        )
    }
    async fn begin(&mut self, _deadline: Instant) -> BeginResult {
        if self.injected_condition == Some(Scenario::BeginFailure) {
            self.attempted_operations.push("begin");
            return BeginResult::Failed(
                self.technical_failure(
                    TransactionPhase::Begin,
                    TransactionCause::ConnectionFailure,
                ),
            );
        }
        if self.injected_condition == Some(Scenario::BeginUncertain) {
            self.attempted_operations.push("begin");
            return BeginResult::Uncertain(
                self.technical_failure(
                    TransactionPhase::Begin,
                    TransactionCause::ConnectionFailure,
                ),
            );
        }
        match self.operation("begin", TransactionPhase::Begin) {
            Ok(()) => BeginResult::Started,
            Err(failure) => BeginResult::Failed(failure),
        }
    }
    async fn set_transaction_settings(
        &mut self,
        _deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        self.operation(
            "transaction_settings",
            TransactionPhase::TransactionSettings,
        )
    }
    async fn advisory_lock(&mut self, _deadline: Instant) -> Result<(), TechnicalFailure> {
        self.operation("advisory_lock", TransactionPhase::AdvisoryLock)
    }
    async fn singleton_row_lock(&mut self, _deadline: Instant) -> Result<(), TechnicalFailure> {
        self.operation("singleton_row_lock", TransactionPhase::SingletonRowLock)
    }
    async fn load_persisted_state(
        &mut self,
        _deadline: Instant,
    ) -> Result<LockedPersistedState, TechnicalFailure> {
        self.attempted_operations.push("load_persisted_state");
        let state = self.state.clone().unwrap();
        self.successful_operations.push("load_persisted_state");
        Ok(state)
    }
    async fn persist_snapshot(
        &mut self,
        _identity: &CandidateIdentity,
        sequence: i64,
        _deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        self.snapshot_sequence = Some(sequence);
        self.operation("snapshot", TransactionPhase::SnapshotPersistence)
    }
    async fn persist_province(
        &mut self,
        _index: usize,
        _snapshot_id: &str,
        _province: &crate::geographic::GeographicProvince,
        _source: &str,
        _deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        self.operation("province", TransactionPhase::ProvincePersistence)
    }
    async fn persist_locality(
        &mut self,
        _index: usize,
        _operation: &LifecycleOperation,
        _source: &str,
        _deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        self.operation("locality", TransactionPhase::LocalityPersistence)
    }
    async fn activate(
        &mut self,
        _snapshot_id: &str,
        at: DateTime<Utc>,
        _deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        self.activation_timestamp = Some(at);
        self.operation("activation", TransactionPhase::Activation)
    }
    async fn commit(&mut self, _deadline: Instant) -> CommitResult {
        self.commit_count += 1;
        self.attempted_operations.push("commit");
        if self.injected_condition == Some(Scenario::CancelAfterCommitDispatch) {
            return CommitResult::Uncertain(self.technical_failure(
                TransactionPhase::CommitDispatch,
                TransactionCause::UncertainCommit,
            ));
        }
        self.successful_operations.push("commit");
        CommitResult::Confirmed
    }
    async fn rollback(&mut self, deadline: Instant) -> Result<(), TechnicalFailure> {
        self.rollback_deadline = Some(deadline);
        self.attempted_operations.push("rollback");
        if self.injected_condition == Some(Scenario::RollbackFailure) {
            return Err(self.technical_failure(
                TransactionPhase::Rollback,
                TransactionCause::RollbackFailure,
            ));
        }
        self.successful_operations.push("rollback");
        Ok(())
    }
    async fn dispose_connection(
        &mut self,
        deadline: Instant,
    ) -> Result<ConnectionDisposition, TechnicalFailure> {
        self.attempted_operations.push("dispose_connection");
        self.disposal_deadline = Some(deadline);
        self.disposal_history.push(ConnectionDisposition::Closed);
        if self.injected_condition == Some(Scenario::CleanupAfterCommit) {
            return Err(self.technical_failure(
                TransactionPhase::ConnectionDisposal,
                TransactionCause::CleanupFailure,
            ));
        }
        if self.injected_condition == Some(Scenario::CleanupDeadlineExceeded) {
            return Err(self.technical_failure(
                TransactionPhase::ConnectionDisposal,
                TransactionCause::CleanupFailure,
            ));
        }
        if self.injected_condition == Some(Scenario::RollbackFailure) {
            self.successful_operations.push("dispose_connection");
            return Ok(ConnectionDisposition::Reusable);
        }
        self.successful_operations.push("dispose_connection");
        Ok(ConnectionDisposition::Closed)
    }
    async fn reconcile(
        &mut self,
        _evidence: &UncertainCommitEvidence,
        _deadline: Instant,
    ) -> Result<ReconciliationObservation, ReconciliationFailure> {
        self.reconcile_count += 1;
        self.attempted_operations.push("reconcile");
        if self.reconciliation_failure {
            return Err(ReconciliationFailure {
                primary: self.technical_failure(
                    TransactionPhase::Reconciliation,
                    TransactionCause::ConnectionFailure,
                ),
                rollback_failure: None,
                cleanup_failure: None,
            });
        }
        self.successful_operations.push("reconcile");
        Ok(self
            .reconciliation_observation
            .clone()
            .unwrap_or(ReconciliationObservation {
                accepted_snapshots: Vec::new(),
                active_snapshot_id: None,
                max_admission_sequence: None,
                persisted_state_consistent: true,
                rollback_failure: None,
                cleanup_failure: None,
                observed_inventory: Some(LocalityInventory::default()),
                observed_geographic_state: Some(GeographicState::default()),
            }))
    }
}

struct Fixture {
    candidate: ValidatedCandidate,
    approval: DispatchPermit,
    locked_state: LockedPersistedState,
    condition: Scenario,
}

fn canonical_candidate() -> ValidatedCandidate {
    let manifest = parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap();
    let candidate = validate_candidate(
        manifest,
        include_bytes!("../data/georef/provinces.json"),
        include_bytes!("../data/georef/localities.json"),
    )
    .unwrap();

    let authorization = crate::georef_admission::Authorization {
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
        expected_active_snapshot_id: None,
    };
    let state = CatalogState::try_new(None, vec![], LocalityInventory::default()).unwrap();
    let decision = crate::georef_admission::decide(&candidate, &authorization, &state).unwrap();
    assert_eq!(decision, AdmissionDecision::Eligible);
    let plan = crate::georef_lifecycle::plan_lifecycle(
        &candidate,
        &PersistedCatalog::new(None, vec![]),
        &decision,
    )
    .unwrap();
    assert_eq!(plan.counters().inserted, 4028);
    candidate
}

fn accepted(snapshot_id: &str, candidate: &ValidatedCandidate, active: bool) -> AcceptedSnapshot {
    AcceptedSnapshot {
        snapshot_id: snapshot_id.into(),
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
        active,
    }
}

fn observed(snapshot_id: &str, candidate: &ValidatedCandidate, active: bool) -> ObservedSnapshot {
    ObservedSnapshot {
        snapshot_id: snapshot_id.into(),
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
        active,
    }
}

fn other_active(candidate: &ValidatedCandidate) -> AcceptedSnapshot {
    AcceptedSnapshot {
        snapshot_id: "other-active".into(),
        schema_version: candidate.manifest().schema_version,
        provinces_sha256: "1".repeat(64),
        localities_sha256: "2".repeat(64),
        active: true,
    }
}

fn conflict_locality(candidate: &ValidatedCandidate, available: bool) -> PersistedLocality {
    let source = &candidate.localities()[0];
    let locality = GeographicLocality::try_new(
        source.id().clone(),
        ProvinceId::try_new("06").unwrap(),
        source.name(),
        source.department_id().map(str::to_owned),
        source.department_name().map(str::to_owned),
        source.category(),
        available,
    )
    .unwrap();
    if available {
        PersistedLocality::active(locality, "s1")
    } else {
        PersistedLocality::retired(locality, "s1", "s2")
    }
}

fn fixture(condition: Scenario) -> Fixture {
    let candidate = canonical_candidate();
    let accepted_state = match condition {
        Scenario::NovelMatchingCas => vec![other_active(&candidate)],
        Scenario::InitialBaseline => vec![],
        Scenario::StaleCas => vec![other_active(&candidate)],
        Scenario::HistoricalReplay => vec![
            other_active(&candidate),
            AcceptedSnapshot {
                snapshot_id: candidate.manifest().snapshot_id.clone(),
                active: false,
                ..accepted("historical", &candidate, false)
            },
        ],
        Scenario::ContentAliases => vec![AcceptedSnapshot {
            snapshot_id: "other-id".into(),
            ..accepted("other-id", &candidate, true)
        }],
        Scenario::HistoricalContentAlias => vec![
            other_active(&candidate),
            AcceptedSnapshot {
                snapshot_id: "historical-alias".into(),
                active: false,
                ..accepted("historical-alias", &candidate, false)
            },
        ],
        Scenario::IdentityConflict => vec![
            other_active(&candidate),
            AcceptedSnapshot {
                provinces_sha256: "0".repeat(64),
                ..accepted(&candidate.manifest().snapshot_id, &candidate, false)
            },
        ],
        Scenario::ExactActiveNoOp => vec![accepted(
            &candidate.manifest().snapshot_id,
            &candidate,
            true,
        )],
        Scenario::GlobalCompleteness
        | Scenario::ProvincialCompleteness
        | Scenario::CompleteRejectedState
        | Scenario::ActiveReassignment
        | Scenario::RetiredReassignment => vec![other_active(&candidate)],
        Scenario::SequenceOverflow => vec![other_active(&candidate)],
        Scenario::CancelAfterCommitDispatch => vec![other_active(&candidate)],
        _ => vec![],
    };
    let active_id = accepted_state
        .iter()
        .find(|item| item.active)
        .map(|item| item.snapshot_id.clone());
    let inventory = match condition {
        Scenario::GlobalCompleteness => {
            let mut available: HashSet<String> = candidate
                .localities()
                .iter()
                .take(79)
                .map(|item| item.id().as_str().to_owned())
                .collect();
            available.extend((1..=21).map(|index| format!("missing-{index}")));
            LocalityInventory {
                available_by_province: [("02".into(), available)].into_iter().collect(),
                retired_ids: Default::default(),
            }
        }
        Scenario::CompleteRejectedState => LocalityInventory {
            available_by_province: [(
                "02".into(),
                (1..=5).map(|index| format!("missing-{index}")).collect(),
            )]
            .into_iter()
            .collect(),
            retired_ids: Default::default(),
        },
        Scenario::ProvincialCompleteness => {
            let province_two: HashSet<String> = candidate
                .localities()
                .iter()
                .take(79)
                .map(|item| item.id().as_str().to_owned())
                .chain((1..=21).map(|index| format!("missing-{index}")))
                .collect();
            let province_six: HashSet<String> = candidate
                .localities()
                .iter()
                .skip(79)
                .take(900)
                .map(|item| item.id().as_str().to_owned())
                .collect();
            LocalityInventory {
                available_by_province: [("02".into(), province_two), ("06".into(), province_six)]
                    .into_iter()
                    .collect(),
                retired_ids: Default::default(),
            }
        }
        _ => LocalityInventory::default(),
    };
    let active_snapshot = accepted_state.iter().find(|item| item.active).cloned();
    let mut persisted =
        match condition {
            Scenario::ExactActiveNoOp => PersistedCatalog::new(active_snapshot.clone(), vec![]),
            Scenario::ActiveReassignment => PersistedCatalog::new(
                active_snapshot.clone(),
                std::iter::once(conflict_locality(&candidate, true))
                    .chain(candidate.localities().iter().skip(1).map(|locality| {
                        PersistedLocality::active(locality.clone(), "other-active")
                    }))
                    .collect(),
            ),
            Scenario::RetiredReassignment => PersistedCatalog::new(
                active_snapshot.clone(),
                vec![conflict_locality(&candidate, false)],
            ),
            _ => PersistedCatalog::new(active_snapshot, vec![]),
        };
    if persisted.localities().is_empty() && !inventory.available_by_province.is_empty() {
        let active_id = active_id
            .clone()
            .expect("inventory requires active fixture");
        let mut localities = Vec::new();
        for (province_id, locality_ids) in &inventory.available_by_province {
            for locality_id in locality_ids {
                let locality = GeographicLocality::try_new(
                    LocalityId::try_new(locality_id).unwrap(),
                    ProvinceId::try_new(province_id).unwrap(),
                    "fixture locality",
                    None,
                    None,
                    "fixture",
                    true,
                )
                .unwrap();
                localities.push(PersistedLocality::active(locality, active_id.clone()));
            }
        }
        for locality_id in &inventory.retired_ids {
            let locality = GeographicLocality::try_new(
                LocalityId::try_new(locality_id).unwrap(),
                ProvinceId::try_new("02").unwrap(),
                "fixture retired locality",
                None,
                None,
                "fixture",
                false,
            )
            .unwrap();
            localities.push(PersistedLocality::retired(
                locality,
                active_id.clone(),
                active_id.clone(),
            ));
        }
        persisted = PersistedCatalog::new(persisted.active_snapshot().cloned(), localities);
    }
    let coherent_inventory = persisted.localities().iter().fold(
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
    let catalog = CatalogState::try_new(
        active_id.clone(),
        accepted_state.clone(),
        coherent_inventory,
    )
    .unwrap();
    let max_sequence = match condition {
        Scenario::NovelMatchingCas => Some(7),
        Scenario::SequenceOverflow => Some(i64::MAX),
        _ if accepted_state.is_empty() => None,
        _ => Some(accepted_state.len() as i64),
    };
    let admission_sequences = accepted_state
        .iter()
        .enumerate()
        .map(|(index, snapshot)| {
            let sequence =
                if condition == Scenario::SequenceOverflow && index + 1 == accepted_state.len() {
                    i64::MAX
                } else if condition == Scenario::NovelMatchingCas {
                    7
                } else {
                    index as i64 + 1
                };
            (snapshot.snapshot_id.clone(), sequence)
        })
        .collect();
    let locked_state = LockedPersistedState::new(
        catalog,
        persisted,
        max_sequence,
        active_id.map(|_| Utc.timestamp_opt(1_700_000_000, 0).single().unwrap()),
        admission_sequences,
    );
    let actual_state_digest = format!("{:?}", locked_state.geographic_state());
    let approval = match condition {
        Scenario::UntrustedApproval => auth_test_support::issue_test_dispatch_permit_with_identity(
            &candidate,
            crate::georef_transaction::test_support::other_identity_for_test(),
            locked_state
                .persisted()
                .active_snapshot()
                .map(|s| s.snapshot_id.as_str()),
            "test-authorized-georef",
        ),
        Scenario::MissingSource => auth_test_support::issue_test_dispatch_permit_with_identity(
            &candidate,
            CandidateIdentity::from_candidate(&candidate),
            locked_state
                .persisted()
                .active_snapshot()
                .map(|s| s.snapshot_id.as_str()),
            "",
        ),
        Scenario::StaleCas | Scenario::HistoricalReplay => {
            auth_test_support::issue_test_dispatch_permit_with_catalog_state(
                &candidate,
                Some("stale-active"),
                "test-authorized-georef",
                locked_state.max_admission_sequence(),
                &actual_state_digest,
            )
        }
        Scenario::HistoricalContentAlias => {
            auth_test_support::issue_test_dispatch_permit_with_catalog_state(
                &candidate,
                Some("other-active"),
                "test-authorized-georef",
                locked_state.max_admission_sequence(),
                &actual_state_digest,
            )
        }
        Scenario::ExactActiveNoOp => {
            auth_test_support::issue_test_dispatch_permit_with_catalog_state(
                &candidate,
                Some(&candidate.manifest().snapshot_id),
                "test-authorized-georef",
                locked_state.max_admission_sequence(),
                &actual_state_digest,
            )
        }
        Scenario::IdentityConflict
        | Scenario::NovelMatchingCas
        | Scenario::GlobalCompleteness
        | Scenario::ProvincialCompleteness
        | Scenario::ActiveReassignment
        | Scenario::RetiredReassignment
        | Scenario::SequenceOverflow
        | Scenario::CancelAfterCommitDispatch => {
            auth_test_support::issue_test_dispatch_permit_with_catalog_state(
                &candidate,
                Some("other-active"),
                "test-authorized-georef",
                locked_state.max_admission_sequence(),
                &actual_state_digest,
            )
        }
        Scenario::ContentAliases => {
            auth_test_support::issue_test_dispatch_permit_with_catalog_state(
                &candidate,
                Some("other-id"),
                "test-authorized-georef",
                locked_state.max_admission_sequence(),
                &actual_state_digest,
            )
        }
        _ => auth_test_support::issue_test_dispatch_permit_with_catalog_state(
            &candidate,
            locked_state
                .persisted()
                .active_snapshot()
                .map(|s| s.snapshot_id.as_str()),
            "test-authorized-georef",
            locked_state.max_admission_sequence(),
            &actual_state_digest,
        ),
    };
    Fixture {
        candidate,
        approval,
        locked_state,
        condition,
    }
}

async fn invoke(fixture: Fixture) -> (Result<AdmissionResult, TransactionError>, RecordingDriver) {
    let mut boundary = TransactionBoundary::new(RecordingDriver {
        state: Some(fixture.locked_state.clone()),
        injected_condition: Some(fixture.condition),
        ..Default::default()
    });
    let result = boundary.admit(&fixture.candidate, fixture.approval).await;
    debug_assert!(boundary.driver().injected_condition.is_some());
    (result, boundary.driver().clone())
}

#[test]
fn fixture_acc_003_is_novel_and_matching_cas() {
    let fixture = fixture(Scenario::NovelMatchingCas);
    assert_eq!(
        fixture.approval.expected_active_snapshot_id(),
        Some("other-active")
    );
    assert_eq!(fixture.locked_state.max_admission_sequence, Some(7));
}

#[test]
fn locked_state_rejects_inconsistent_catalog_and_persisted_projections() {
    let candidate = canonical_candidate();
    let catalog = CatalogState::try_new(
        Some("other-active".into()),
        vec![other_active(&candidate)],
        LocalityInventory::default(),
    )
    .unwrap();
    let persisted = PersistedCatalog::new(None, vec![]);
    assert_eq!(
        LockedPersistedState::try_new(catalog, persisted, None, None, BTreeMap::new()),
        Err(PersistedStateError::CatalogProjectionMismatch)
    );
}

#[test]
fn unchanged_locality_advances_observation_without_changing_descriptive_state() {
    let candidate = canonical_candidate();
    let active = accepted("other-active", &candidate, true);
    let locality = candidate.localities().first().unwrap().clone();
    let persisted = PersistedCatalog::new(
        Some(active),
        vec![PersistedLocality::active(
            locality.clone(),
            "previous-snapshot",
        )],
    );
    let plan = crate::georef_lifecycle::plan_lifecycle(
        &candidate,
        &persisted,
        &AdmissionDecision::Eligible,
    )
    .unwrap();
    let operation = plan
        .operations()
        .iter()
        .find(|operation| operation.locality().locality().id() == locality.id())
        .expect("candidate locality operation");
    assert!(matches!(operation, LifecycleOperation::Unchanged { .. }));
    assert_eq!(
        operation.locality().last_seen_snapshot_id(),
        candidate.manifest().snapshot_id
    );
    assert_eq!(operation.locality().locality(), &locality);
    assert_eq!(operation.locality().source(), None);
    assert_eq!(plan.counters().unchanged, 1);
}

#[test]
fn geographic_state_is_empty_for_an_uninitialized_catalog() {
    let catalog = CatalogState::try_new(None, vec![], LocalityInventory::default()).unwrap();
    let locked = LockedPersistedState::try_new(
        catalog,
        PersistedCatalog::new(None, vec![]),
        None,
        None,
        BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(locked.geographic_state(), &GeographicState::default());
}

#[test]
fn expected_geographic_state_preserves_existing_province_source() {
    let candidate = canonical_candidate();
    let active = accepted("other-active", &candidate, true);
    let persisted = PersistedCatalog::try_new_with_provinces(
        Some(active.clone()),
        vec![
            PersistedProvince::try_new(
                candidate.provinces()[0].id().as_str(),
                "Persisted province description",
                "historical-source",
                "other-active",
            )
            .unwrap(),
        ],
        vec![],
    )
    .unwrap();
    let decision = AdmissionDecision::Eligible;
    let plan = crate::georef_lifecycle::plan_lifecycle(&candidate, &persisted, &decision).unwrap();
    let expected =
        expected_geographic_state_after_plan(&candidate, &persisted, &plan, "authorized-source");
    let province = expected
        .provinces
        .get(candidate.provinces()[0].id().as_str())
        .unwrap();
    assert_eq!(province.name, candidate.provinces()[0].name());
    assert_eq!(province.source.as_deref(), Some("historical-source"));
    assert_eq!(
        province.observation_snapshot_id,
        candidate.manifest().snapshot_id
    );
}

#[test]
fn exact_noop_preserves_actual_complete_geographic_state() {
    let candidate = canonical_candidate();
    let active = accepted(&candidate.manifest().snapshot_id, &candidate, true);
    let persisted = PersistedCatalog::try_new_with_provinces(
        Some(active),
        vec![
            PersistedProvince::try_new(
                "14",
                "Persisted description",
                "persisted-source",
                &candidate.manifest().snapshot_id,
            )
            .unwrap(),
        ],
        vec![],
    )
    .unwrap();
    let before = geographic_state_from_persisted(&persisted);
    let plan =
        crate::georef_lifecycle::plan_lifecycle(&candidate, &persisted, &AdmissionDecision::NoOp)
            .unwrap();
    let after = expected_geographic_state_after_plan(&candidate, &persisted, &plan, "new-source");
    assert_eq!(after, before);
}

#[tokio::test]
async fn initial_uncertain_admission_can_reconcile_as_absent_unchanged() {
    let fixture = fixture(Scenario::CancelAfterCommitDispatch);
    let evidence = UncertainCommitEvidence {
        capability_id: fixture.approval.capability_id().as_str().into(),
        evidence_id: fixture.approval.evidence_id().into(),
        attempt_id: fixture.approval.attempt_id().into(),
        candidate_identity: CandidateIdentity::from_candidate(&fixture.candidate),
        pre_attempt_active_snapshot_id: None,
        pre_attempt_max_sequence: None,
        pre_attempt_inventory: LocalityInventory::default(),
        expected_post_admission_inventory: LocalityInventory::default(),
        pre_attempt_geographic_state: GeographicState::default(),
        expected_post_admission_geographic_state: GeographicState::default(),
    };
    let mut boundary = TransactionBoundary::new(RecordingDriver {
        reconciliation_observation: Some(ReconciliationObservation {
            accepted_snapshots: vec![],
            active_snapshot_id: None,
            max_admission_sequence: None,
            persisted_state_consistent: true,
            rollback_failure: None,
            cleanup_failure: None,
            observed_inventory: Some(LocalityInventory::default()),
            observed_geographic_state: Some(GeographicState::default()),
        }),
        ..Default::default()
    });
    assert_eq!(
        boundary.reconcile(&evidence).await.unwrap(),
        ReconciliationResult::CandidateAbsentExpectedStateUnchanged
    );
}

#[test]
fn locked_state_rejects_missing_or_inconsistent_sequence_metadata() {
    let candidate = canonical_candidate();
    let accepted_snapshot = accepted("other-active", &candidate, true);
    let catalog = CatalogState::try_new(
        Some("other-active".into()),
        vec![accepted_snapshot.clone()],
        LocalityInventory::default(),
    )
    .unwrap();
    let persisted = PersistedCatalog::new(Some(accepted_snapshot), vec![]);
    assert_eq!(
        LockedPersistedState::try_new(
            catalog.clone(),
            persisted.clone(),
            Some(2),
            None,
            [("other-active".into(), 2)].into_iter().collect(),
        ),
        Err(PersistedStateError::CatalogProjectionMismatch)
    );
    assert_eq!(
        LockedPersistedState::try_new(
            catalog,
            persisted,
            Some(2),
            Some(Utc.timestamp_opt(1_700_000_000, 0).single().unwrap()),
            BTreeMap::new(),
        ),
        Err(PersistedStateError::CatalogProjectionMismatch)
    );
}

#[tokio::test]
async fn cross_cutting_initial_baseline_admission_remains_separate() {
    let (result, driver) = invoke(fixture(Scenario::InitialBaseline)).await;
    let AdmissionResult::Confirmed(confirmed) = result.expect("confirmed baseline admission");
    assert_eq!(confirmed.admission_sequence, Some(1));
    assert_eq!(confirmed.counters.inserted, 4028);
    assert_eq!(driver.snapshot_sequence, Some(1));
}

#[test]
fn fixture_acc_004_has_stale_expected_active() {
    let fixture = fixture(Scenario::StaleCas);
    assert_eq!(
        fixture.approval.expected_active_snapshot_id(),
        Some("stale-active")
    );
}

#[test]
fn fixture_acc_006_mutates_each_identity_field_independently() {
    let candidate = canonical_candidate();
    for mutation in [
        test_support::ApprovalMutation::SnapshotId,
        test_support::ApprovalMutation::SchemaVersion,
        test_support::ApprovalMutation::ProvincesHash,
        test_support::ApprovalMutation::LocalitiesHash,
    ] {
        let approval =
            crate::georef_authorization::test_support::issue_test_dispatch_permit_with_identity(
                &candidate,
                test_support::identity_with_mutation(&candidate, mutation),
                None,
                "test-authorized-georef",
            );
        assert_ne!(
            approval.candidate(),
            &CandidateIdentity::from_candidate(&candidate)
        );
    }
}

#[tokio::test]
async fn t007_acc_006_each_identity_mismatch_rejects_before_connection() {
    let candidate = canonical_candidate();
    for mutation in [
        test_support::ApprovalMutation::SnapshotId,
        test_support::ApprovalMutation::SchemaVersion,
        test_support::ApprovalMutation::ProvincesHash,
        test_support::ApprovalMutation::LocalitiesHash,
    ] {
        let approval = auth_test_support::issue_test_dispatch_permit_with_identity(
            &candidate,
            test_support::identity_with_mutation(&candidate, mutation),
            None,
            "test-authorized-georef",
        );
        let state = LockedPersistedState::new(
            CatalogState::try_new(None, vec![], LocalityInventory::default()).unwrap(),
            PersistedCatalog::new(None, vec![]),
            None,
            None,
            BTreeMap::new(),
        );
        let mut boundary = TransactionBoundary::new(RecordingDriver {
            state: Some(state),
            ..Default::default()
        });
        let result = boundary.admit(&candidate, approval).await;
        expected_red_error(result, TransactionCause::AuthorizationMismatch);
        assert_eq!(
            boundary.driver().phases,
            vec![TransactionPhase::CandidateBinding]
        );
        assert!(boundary.driver().attempted_operations.is_empty());
    }
}

macro_rules! scenario_fixture_test {
    ($name:ident, $scenario:expr) => {
        #[test]
        fn $name() {
            let fixture = fixture($scenario);
            assert_eq!(fixture.condition, $scenario);
            assert!(!fixture.candidate.localities().is_empty());
        }
    };
}

scenario_fixture_test!(
    fixture_acc_007_historical_candidate_stale_cas,
    Scenario::HistoricalReplay
);
scenario_fixture_test!(
    fixture_acc_008_active_and_historical_aliases,
    Scenario::ContentAliases
);
scenario_fixture_test!(
    fixture_acc_008_historical_alias,
    Scenario::HistoricalContentAlias
);
scenario_fixture_test!(
    fixture_acc_009_accepted_id_different_content,
    Scenario::IdentityConflict
);
scenario_fixture_test!(
    fixture_acc_010_global_threshold_violation,
    Scenario::GlobalCompleteness
);
scenario_fixture_test!(
    fixture_acc_011_provincial_threshold_violation_global_satisfied,
    Scenario::ProvincialCompleteness
);
#[test]
fn fixture_acc_011_has_exact_global_and_provincial_metrics() {
    let fixture = fixture(Scenario::ProvincialCompleteness);
    assert_eq!(
        fixture
            .locked_state
            .catalog
            .inventory()
            .available_by_province["02"]
            .len(),
        100
    );
    assert_eq!(
        fixture
            .locked_state
            .catalog
            .inventory()
            .available_by_province["06"]
            .len(),
        900
    );
}
scenario_fixture_test!(
    fixture_acc_012_active_reassignment_completeness_satisfied,
    Scenario::ActiveReassignment
);
scenario_fixture_test!(
    fixture_acc_013_retired_reassignment_completeness_satisfied,
    Scenario::RetiredReassignment
);
scenario_fixture_test!(
    fixture_acc_026_deterministic_deadline_condition,
    Scenario::ApplicationDeadline
);
scenario_fixture_test!(
    fixture_acc_027_explicit_pre_commit_cancellation,
    Scenario::CancelBeforeCommit
);
scenario_fixture_test!(
    fixture_acc_041_complete_rejected_state,
    Scenario::CompleteRejectedState
);

#[test]
fn fixture_acc_043_external_approval_construction_is_not_available() {
    let candidate = canonical_candidate();
    let approval = test_support::issue_mutated_approval(
        &candidate,
        None,
        "test-authorized-georef",
        test_support::ApprovalMutation::SnapshotId,
    )
    .unwrap();
    assert_ne!(
        approval.candidate_identity(),
        &CandidateIdentity::from_candidate(&candidate)
    );
}

scenario_fixture_test!(
    fixture_acc_045_persisted_maximum_sequence,
    Scenario::SequenceOverflow
);
scenario_fixture_test!(
    fixture_acc_049_primary_then_rollback_failure,
    Scenario::RollbackFailure
);
scenario_fixture_test!(
    fixture_acc_050_commit_then_cleanup_failure,
    Scenario::CleanupAfterCommit
);
scenario_fixture_test!(
    fixture_acc_051_cancel_after_commit_dispatch,
    Scenario::CancelAfterCommitDispatch
);
scenario_fixture_test!(
    fixture_acc_052_absent_or_blank_authorized_source,
    Scenario::MissingSource
);
scenario_fixture_test!(
    fixture_acc_053_active_reassignment,
    Scenario::ActiveReassignment
);
scenario_fixture_test!(
    fixture_acc_054_retired_reassignment,
    Scenario::RetiredReassignment
);

fn expected_red_error(result: Result<AdmissionResult, TransactionError>, cause: TransactionCause) {
    let error = result.expect_err("expected deterministic rejection");
    assert_eq!(error.cause, cause);
}

fn assert_no_effective_writes(driver: &RecordingDriver) {
    for operation in ["snapshot", "province", "locality", "activation"] {
        assert!(!driver.attempted_operations.contains(&operation));
        assert!(!driver.successful_operations.contains(&operation));
    }
}

macro_rules! behavioral_rejection_test {
    ($name:ident, $scenario:expr, $cause:expr) => {
        #[tokio::test]
        async fn $name() {
            let (result, driver) = invoke(fixture($scenario)).await;
            expected_red_error(result, $cause);
            assert_no_effective_writes(&driver);
        }
    };
}

#[tokio::test]
async fn t007_acc_003_novel_candidate_matching_cas_commits() {
    let (result, driver) = invoke(fixture(Scenario::NovelMatchingCas)).await;
    let AdmissionResult::Confirmed(confirmed) = result.expect("confirmed admission");
    assert_eq!(confirmed.admission_sequence, Some(8));
    assert_eq!(confirmed.counters.candidate_count, 4028);
    assert_eq!(confirmed.counters.inserted, 4028);
    assert_eq!(confirmed.transaction_outcome, TransactionOutcome::Committed);
    assert_eq!(confirmed.activated_at, driver.activation_timestamp);
    assert_eq!(driver.snapshot_sequence, Some(8));
    assert_eq!(driver.commit_count, 1);
    assert_eq!(driver.reconcile_count, 0);
    assert_eq!(
        driver.phases.first(),
        Some(&TransactionPhase::CandidateBinding)
    );
    assert_eq!(
        driver.phases.last(),
        Some(&TransactionPhase::ConnectionDisposal)
    );
    assert_eq!(
        driver.phases[1..7],
        [
            TransactionPhase::ConnectionAcquisition,
            TransactionPhase::Begin,
            TransactionPhase::TransactionSettings,
            TransactionPhase::AdvisoryLock,
            TransactionPhase::SingletonRowLock,
            TransactionPhase::PersistedStateLoad
        ]
    );
    assert_eq!(
        driver.phases[7..11],
        [
            TransactionPhase::AdmissionValidation,
            TransactionPhase::LifecycleValidation,
            TransactionPhase::SourceValidation,
            TransactionPhase::SequenceAllocation
        ]
    );
    assert!(driver.successful_operations.contains(&"snapshot"));
    assert!(driver.successful_operations.contains(&"province"));
    assert!(driver.successful_operations.contains(&"locality"));
    assert_eq!(
        driver
            .successful_operations
            .iter()
            .filter(|operation| **operation == "province")
            .count(),
        24
    );
    assert_eq!(
        driver
            .successful_operations
            .iter()
            .filter(|operation| **operation == "locality")
            .count(),
        4028
    );
}

#[tokio::test]
async fn cross_cutting_exact_active_noop_has_zero_writes_and_counters() {
    let (result, driver) = invoke(fixture(Scenario::ExactActiveNoOp)).await;
    let AdmissionResult::Confirmed(confirmed) = result.expect("confirmed no-op");
    assert_eq!(confirmed.decision, AdmissionDecision::NoOp);
    assert_eq!(confirmed.admission_sequence, None);
    assert_eq!(confirmed.counters, LifecycleCounters::default());
    assert_eq!(
        confirmed.activated_at,
        Some(Utc.timestamp_opt(1_700_000_000, 0).single().unwrap())
    );
    assert_no_effective_writes(&driver);
    assert_eq!(driver.commit_count, 1);
}

behavioral_rejection_test!(
    t007_acc_004_stale_cas_rejects_before_writes,
    Scenario::StaleCas,
    TransactionCause::StaleCas
);
behavioral_rejection_test!(
    t007_acc_007_historical_replay_precedes_writes,
    Scenario::HistoricalReplay,
    TransactionCause::HistoricalReplay
);
behavioral_rejection_test!(
    t007_acc_008_content_alias_precedes_writes,
    Scenario::ContentAliases,
    TransactionCause::ContentAlias
);
behavioral_rejection_test!(
    t007_acc_008_historical_content_alias_precedes_writes,
    Scenario::HistoricalContentAlias,
    TransactionCause::ContentAlias
);
behavioral_rejection_test!(
    t007_acc_009_identity_conflict_precedes_writes,
    Scenario::IdentityConflict,
    TransactionCause::SnapshotIdentityConflict
);
behavioral_rejection_test!(
    t007_acc_010_global_completeness_rejects,
    Scenario::GlobalCompleteness,
    TransactionCause::CompletenessReduction
);
behavioral_rejection_test!(
    t007_acc_011_provincial_completeness_rejects,
    Scenario::ProvincialCompleteness,
    TransactionCause::CompletenessReduction
);
behavioral_rejection_test!(
    t007_acc_012_active_reassignment_rejects,
    Scenario::ActiveReassignment,
    TransactionCause::ProvinceReassignment
);
behavioral_rejection_test!(
    t007_acc_013_retired_reassignment_rejects,
    Scenario::RetiredReassignment,
    TransactionCause::ProvinceReassignment
);
behavioral_rejection_test!(
    t007_acc_026_application_deadline_is_classified,
    Scenario::ApplicationDeadline,
    TransactionCause::ApplicationDeadline
);
behavioral_rejection_test!(
    t007_acc_027_pre_commit_cancellation_is_classified,
    Scenario::CancelBeforeCommit,
    TransactionCause::Cancellation
);

#[tokio::test]
async fn bf_m7_033_connection_failure_does_not_attempt_rollback() {
    let (result, driver) = invoke(fixture(Scenario::ConnectionFailure)).await;
    expected_red_error(result, TransactionCause::ConnectionAcquisitionTimeout);
    assert!(!driver.attempted_operations.contains(&"rollback"));
    assert!(!driver.attempted_operations.contains(&"dispose_connection"));
}

#[tokio::test]
async fn bf_m7_033_begin_failure_is_not_reported_as_rollback() {
    let (result, driver) = invoke(fixture(Scenario::BeginFailure)).await;
    let error = result.expect_err("failed begin");
    assert_eq!(error.outcome, TransactionOutcome::NotStarted);
    assert!(error.primary_failure.is_some());
    assert!(error.rollback_failure.is_none());
    assert!(!driver.attempted_operations.contains(&"rollback"));
}

#[tokio::test]
async fn bf_m7_033_begin_uncertainty_is_preserved_and_disposed() {
    let (result, driver) = invoke(fixture(Scenario::BeginUncertain)).await;
    let error = result.expect_err("uncertain begin");
    assert_eq!(error.outcome, TransactionOutcome::Uncertain);
    assert_eq!(error.phase, TransactionPhase::Begin);
    assert!(error.primary_failure.is_some());
    assert!(!driver.attempted_operations.contains(&"rollback"));
    assert!(driver.attempted_operations.contains(&"dispose_connection"));
}

#[tokio::test]
async fn bf_m7_034_cancellation_is_checked_after_start_lock_and_write() {
    for (scenario, forbidden) in [
        (Scenario::CancelAfterTransactionStart, "snapshot"),
        (Scenario::CancelAfterLock, "snapshot"),
        (Scenario::CancelDuringWrites, "province"),
        (Scenario::CancelBeforeCommitDispatch, "commit"),
    ] {
        let (result, driver) = invoke(fixture(scenario)).await;
        expected_red_error(result, TransactionCause::Cancellation);
        assert!(!driver.successful_operations.contains(&forbidden));
        assert!(driver.attempted_operations.contains(&"rollback"));
    }
}

#[tokio::test]
async fn bf_m7_034_deadline_is_checked_after_lock_write_and_activation() {
    for (scenario, forbidden) in [
        (Scenario::DeadlineAfterLock, "snapshot"),
        (Scenario::DeadlineDuringWrites, "province"),
        (Scenario::DeadlineBeforeCommit, "commit"),
    ] {
        let (result, driver) = invoke(fixture(scenario)).await;
        expected_red_error(result, TransactionCause::ApplicationDeadline);
        assert!(!driver.successful_operations.contains(&forbidden));
        assert!(driver.attempted_operations.contains(&"rollback"));
    }
}

#[tokio::test]
async fn bf_m7_034_cleanup_budget_is_independent_and_bounded() {
    let (result, driver) = invoke(fixture(Scenario::CleanupDeadlineExceeded)).await;
    let AdmissionResult::Confirmed(confirmed) = result.expect("commit remains confirmed");
    assert_eq!(confirmed.transaction_outcome, TransactionOutcome::Committed);
    assert!(matches!(confirmed.cleanup, CleanupOutcome::Failed { .. }));
    assert_eq!(driver.commit_count, 1);
}

#[tokio::test]
async fn bf_m7_035_reconciliation_classifies_all_six_outcomes() {
    let fixture = fixture(Scenario::CancelAfterCommitDispatch);
    let evidence = UncertainCommitEvidence {
        capability_id: fixture.approval.capability_id().as_str().into(),
        evidence_id: fixture.approval.evidence_id().into(),
        attempt_id: fixture.approval.attempt_id().into(),
        candidate_identity: CandidateIdentity::from_candidate(&fixture.candidate),
        pre_attempt_active_snapshot_id: Some("other-active".into()),
        pre_attempt_max_sequence: None,
        pre_attempt_inventory: LocalityInventory::default(),
        expected_post_admission_inventory: LocalityInventory::default(),
        pre_attempt_geographic_state: GeographicState::default(),
        expected_post_admission_geographic_state: GeographicState::default(),
    };
    let cases = [
        (
            ReconciliationObservation {
                accepted_snapshots: vec![observed(
                    &fixture.candidate.manifest().snapshot_id,
                    &fixture.candidate,
                    true,
                )],
                active_snapshot_id: Some(fixture.candidate.manifest().snapshot_id.clone()),
                max_admission_sequence: None,
                persisted_state_consistent: true,
                rollback_failure: None,
                cleanup_failure: None,
                observed_inventory: Some(LocalityInventory::default()),
                observed_geographic_state: Some(GeographicState::default()),
            },
            ReconciliationResult::ExactCandidateActive,
        ),
        (
            ReconciliationObservation {
                accepted_snapshots: vec![observed(
                    &fixture.candidate.manifest().snapshot_id,
                    &fixture.candidate,
                    false,
                )],
                active_snapshot_id: Some("other-active".into()),
                max_admission_sequence: None,
                persisted_state_consistent: true,
                rollback_failure: None,
                cleanup_failure: None,
                observed_inventory: Some(LocalityInventory::default()),
                observed_geographic_state: Some(GeographicState::default()),
            },
            ReconciliationResult::ExactCandidateHistorical,
        ),
        (
            ReconciliationObservation {
                accepted_snapshots: vec![],
                active_snapshot_id: Some("other-active".into()),
                max_admission_sequence: None,
                persisted_state_consistent: true,
                rollback_failure: None,
                cleanup_failure: None,
                observed_inventory: Some(LocalityInventory::default()),
                observed_geographic_state: Some(GeographicState::default()),
            },
            ReconciliationResult::CandidateAbsentExpectedStateUnchanged,
        ),
        (
            ReconciliationObservation {
                accepted_snapshots: vec![],
                active_snapshot_id: Some("changed-active".into()),
                max_admission_sequence: Some(9),
                persisted_state_consistent: true,
                rollback_failure: None,
                cleanup_failure: None,
                observed_inventory: Some(LocalityInventory::default()),
                observed_geographic_state: Some(GeographicState::default()),
            },
            ReconciliationResult::CandidateAbsentExpectedStateChanged,
        ),
        (
            ReconciliationObservation {
                accepted_snapshots: vec![ObservedSnapshot {
                    snapshot_id: fixture.candidate.manifest().snapshot_id.clone(),
                    schema_version: fixture.candidate.manifest().schema_version,
                    provinces_sha256: "0".repeat(64),
                    localities_sha256: "1".repeat(64),
                    active: false,
                }],
                active_snapshot_id: Some("other-active".into()),
                max_admission_sequence: None,
                persisted_state_consistent: true,
                rollback_failure: None,
                cleanup_failure: None,
                observed_inventory: Some(LocalityInventory::default()),
                observed_geographic_state: Some(GeographicState::default()),
            },
            ReconciliationResult::IdentityConflict,
        ),
    ];
    for (observation, expected) in cases {
        let mut boundary = TransactionBoundary::new(RecordingDriver {
            reconciliation_observation: Some(observation),
            ..Default::default()
        });
        assert_eq!(boundary.reconcile(&evidence).await.unwrap(), expected);
    }
    let mut unavailable = TransactionBoundary::new(RecordingDriver {
        reconciliation_failure: true,
        ..Default::default()
    });
    assert!(matches!(
        unavailable.reconcile(&evidence).await.unwrap(),
        ReconciliationResult::Unavailable { .. }
    ));
}

#[tokio::test]
async fn reconciliation_rejects_invalid_persisted_observations() {
    let fixture = fixture(Scenario::CancelAfterCommitDispatch);
    let evidence = UncertainCommitEvidence {
        capability_id: fixture.approval.capability_id().as_str().into(),
        evidence_id: fixture.approval.evidence_id().into(),
        attempt_id: fixture.approval.attempt_id().into(),
        candidate_identity: CandidateIdentity::from_candidate(&fixture.candidate),
        pre_attempt_active_snapshot_id: Some("other-active".into()),
        pre_attempt_max_sequence: None,
        pre_attempt_inventory: LocalityInventory::default(),
        expected_post_admission_inventory: LocalityInventory::default(),
        pre_attempt_geographic_state: GeographicState::default(),
        expected_post_admission_geographic_state: GeographicState::default(),
    };
    let mut boundary = TransactionBoundary::new(RecordingDriver {
        reconciliation_observation: Some(ReconciliationObservation {
            accepted_snapshots: vec![],
            active_snapshot_id: Some("other-active".into()),
            max_admission_sequence: None,
            persisted_state_consistent: false,
            rollback_failure: None,
            cleanup_failure: None,
            observed_inventory: None,
            observed_geographic_state: None,
        }),
        ..Default::default()
    });
    let result = boundary.reconcile(&evidence).await.unwrap();
    assert!(
        matches!(result, ReconciliationResult::Unavailable { error } if error.cause == TransactionCause::InvalidPersistedState)
    );

    let mut incorrect_active_state = TransactionBoundary::new(RecordingDriver {
        reconciliation_observation: Some(ReconciliationObservation {
            accepted_snapshots: vec![observed(
                &fixture.candidate.manifest().snapshot_id,
                &fixture.candidate,
                true,
            )],
            active_snapshot_id: Some(fixture.candidate.manifest().snapshot_id.clone()),
            max_admission_sequence: None,
            persisted_state_consistent: true,
            rollback_failure: None,
            cleanup_failure: None,
            observed_inventory: Some(LocalityInventory {
                available_by_province: [("01".into(), HashSet::new())].into_iter().collect(),
                retired_ids: HashSet::new(),
            }),
            observed_geographic_state: Some(GeographicState::default()),
        }),
        ..Default::default()
    });
    assert_eq!(
        incorrect_active_state.reconcile(&evidence).await.unwrap(),
        ReconciliationResult::IdentityConflict
    );

    let rollback_failure = TechnicalFailure {
        cause: TransactionCause::RollbackFailure,
        phase: TransactionPhase::Rollback,
        sqlstate: Some(SqlState::new("40P01")),
        detail: "rollback failed".into(),
    };
    let cleanup_failure = TechnicalFailure {
        cause: TransactionCause::CleanupFailure,
        phase: TransactionPhase::ConnectionDisposal,
        sqlstate: None,
        detail: "disposal failed".into(),
    };
    let mut failed_cleanup = TransactionBoundary::new(RecordingDriver {
        reconciliation_observation: Some(ReconciliationObservation {
            accepted_snapshots: vec![],
            active_snapshot_id: Some("other-active".into()),
            max_admission_sequence: None,
            persisted_state_consistent: true,
            rollback_failure: Some(rollback_failure.clone()),
            cleanup_failure: Some(cleanup_failure.clone()),
            observed_inventory: Some(LocalityInventory::default()),
            observed_geographic_state: Some(GeographicState::default()),
        }),
        ..Default::default()
    });
    let ReconciliationResult::Unavailable { error } =
        failed_cleanup.reconcile(&evidence).await.unwrap()
    else {
        panic!("expected unavailable reconciliation");
    };
    assert_eq!(error.rollback_failure, Some(rollback_failure));
    assert_eq!(error.cleanup_failure, Some(cleanup_failure));
}

#[tokio::test]
async fn reconciliation_rejects_inventory_aliases_with_geographic_state_drift() {
    let fixture = fixture(Scenario::CancelAfterCommitDispatch);
    let locality = GeographicLocalityState {
        province_id: "14".into(),
        name: "Expected name".into(),
        department_id: Some("14021".into()),
        department_name: Some("Expected department".into()),
        category: "Localidad simple".into(),
        source: Some("authorized-source".into()),
        available: true,
        last_seen_snapshot_id: "candidate-snapshot".into(),
        retired_in_snapshot_id: None,
    };
    let expected = GeographicState {
        provinces: BTreeMap::new(),
        localities: [("same-id".into(), locality.clone())].into_iter().collect(),
    };
    let evidence = UncertainCommitEvidence {
        capability_id: fixture.approval.capability_id().as_str().into(),
        evidence_id: fixture.approval.evidence_id().into(),
        attempt_id: fixture.approval.attempt_id().into(),
        candidate_identity: CandidateIdentity::from_candidate(&fixture.candidate),
        pre_attempt_active_snapshot_id: Some("other-active".into()),
        pre_attempt_max_sequence: None,
        pre_attempt_inventory: LocalityInventory::default(),
        expected_post_admission_inventory: LocalityInventory::default(),
        pre_attempt_geographic_state: expected.clone(),
        expected_post_admission_geographic_state: expected.clone(),
    };
    for label in ["description", "source", "lifecycle"] {
        let mut observed_geo = expected.clone();
        let observed_locality = observed_geo.localities.get_mut("same-id").unwrap();
        match label {
            "description" => observed_locality.name = "Different name".into(),
            "source" => observed_locality.source = Some("different-source".into()),
            "lifecycle" => observed_locality.last_seen_snapshot_id = "other-snapshot".into(),
            _ => unreachable!(),
        }
        let mut boundary = TransactionBoundary::new(RecordingDriver {
            reconciliation_observation: Some(ReconciliationObservation {
                accepted_snapshots: vec![observed(
                    &fixture.candidate.manifest().snapshot_id,
                    &fixture.candidate,
                    true,
                )],
                active_snapshot_id: Some(fixture.candidate.manifest().snapshot_id.clone()),
                max_admission_sequence: None,
                persisted_state_consistent: true,
                rollback_failure: None,
                cleanup_failure: None,
                observed_inventory: Some(LocalityInventory::default()),
                observed_geographic_state: Some(observed_geo),
            }),
            ..Default::default()
        });
        assert!(
            matches!(
                boundary.reconcile(&evidence).await.unwrap(),
                ReconciliationResult::IdentityConflict
            ),
            "geographic {label} drift must not confirm admission"
        );
    }
}

#[tokio::test]
async fn reconciliation_historical_identity_does_not_require_current_geography_match() {
    let fixture = fixture(Scenario::CancelAfterCommitDispatch);
    let evidence = UncertainCommitEvidence {
        capability_id: fixture.approval.capability_id().as_str().into(),
        evidence_id: fixture.approval.evidence_id().into(),
        attempt_id: fixture.approval.attempt_id().into(),
        candidate_identity: CandidateIdentity::from_candidate(&fixture.candidate),
        pre_attempt_active_snapshot_id: Some("other-active".into()),
        pre_attempt_max_sequence: None,
        pre_attempt_inventory: LocalityInventory::default(),
        expected_post_admission_inventory: LocalityInventory::default(),
        pre_attempt_geographic_state: GeographicState::default(),
        expected_post_admission_geographic_state: GeographicState::default(),
    };
    let mut boundary = TransactionBoundary::new(RecordingDriver {
        reconciliation_observation: Some(ReconciliationObservation {
            accepted_snapshots: vec![observed(
                &fixture.candidate.manifest().snapshot_id,
                &fixture.candidate,
                false,
            )],
            active_snapshot_id: Some("other-active".into()),
            max_admission_sequence: None,
            persisted_state_consistent: true,
            rollback_failure: None,
            cleanup_failure: None,
            observed_inventory: Some(LocalityInventory::default()),
            observed_geographic_state: Some(GeographicState {
                provinces: [(
                    "14".into(),
                    GeographicProvinceState {
                        name: "Later legitimate description".into(),
                        source: Some("later-source".into()),
                        observation_snapshot_id: "later-snapshot".into(),
                    },
                )]
                .into_iter()
                .collect(),
                localities: BTreeMap::new(),
            }),
        }),
        ..Default::default()
    });
    assert_eq!(
        boundary.reconcile(&evidence).await.unwrap(),
        ReconciliationResult::ExactCandidateHistorical
    );
}

#[tokio::test]
async fn red_reconciliation_rejects_missing_inventory_for_exact_active_candidate() {
    let fixture = fixture(Scenario::CancelAfterCommitDispatch);
    let evidence = UncertainCommitEvidence {
        capability_id: fixture.approval.capability_id().as_str().into(),
        evidence_id: fixture.approval.evidence_id().into(),
        attempt_id: fixture.approval.attempt_id().into(),
        candidate_identity: CandidateIdentity::from_candidate(&fixture.candidate),
        pre_attempt_active_snapshot_id: Some("other-active".into()),
        pre_attempt_max_sequence: None,
        pre_attempt_inventory: LocalityInventory::default(),
        expected_post_admission_inventory: LocalityInventory::default(),
        pre_attempt_geographic_state: GeographicState::default(),
        expected_post_admission_geographic_state: GeographicState::default(),
    };
    let mut boundary = TransactionBoundary::new(RecordingDriver {
        reconciliation_observation: Some(ReconciliationObservation {
            accepted_snapshots: vec![observed(
                &fixture.candidate.manifest().snapshot_id,
                &fixture.candidate,
                true,
            )],
            active_snapshot_id: Some(fixture.candidate.manifest().snapshot_id.clone()),
            max_admission_sequence: None,
            persisted_state_consistent: true,
            rollback_failure: None,
            cleanup_failure: None,
            observed_inventory: None,
            observed_geographic_state: None,
        }),
        ..Default::default()
    });
    let result = boundary.reconcile(&evidence).await.unwrap();
    if !matches!(
        &result,
        ReconciliationResult::Unavailable { error }
            if error.cause == TransactionCause::InvalidPersistedState
    ) {
        panic!("observed exact-active reconciliation result: {result:?}");
    }
}

#[tokio::test]
async fn red_reconciliation_rejects_missing_inventory_for_unchanged_absent_candidate() {
    let fixture = fixture(Scenario::CancelAfterCommitDispatch);
    let evidence = UncertainCommitEvidence {
        capability_id: fixture.approval.capability_id().as_str().into(),
        evidence_id: fixture.approval.evidence_id().into(),
        attempt_id: fixture.approval.attempt_id().into(),
        candidate_identity: CandidateIdentity::from_candidate(&fixture.candidate),
        pre_attempt_active_snapshot_id: Some("other-active".into()),
        pre_attempt_max_sequence: None,
        pre_attempt_inventory: LocalityInventory::default(),
        expected_post_admission_inventory: LocalityInventory::default(),
        pre_attempt_geographic_state: GeographicState::default(),
        expected_post_admission_geographic_state: GeographicState::default(),
    };
    let mut boundary = TransactionBoundary::new(RecordingDriver {
        reconciliation_observation: Some(ReconciliationObservation {
            accepted_snapshots: vec![],
            active_snapshot_id: Some("other-active".into()),
            max_admission_sequence: None,
            persisted_state_consistent: true,
            rollback_failure: None,
            cleanup_failure: None,
            observed_inventory: None,
            observed_geographic_state: None,
        }),
        ..Default::default()
    });
    let result = boundary.reconcile(&evidence).await.unwrap();
    if !matches!(
        &result,
        ReconciliationResult::Unavailable { error }
            if error.cause == TransactionCause::InvalidPersistedState
    ) {
        panic!("observed absent-candidate reconciliation result: {result:?}");
    }
}

#[test]
fn red_locked_state_rejects_inventory_projection_mismatch() {
    let candidate = canonical_candidate();
    let active = accepted("other-active", &candidate, true);
    let locality = candidate.localities().first().unwrap();
    let inventory = LocalityInventory {
        available_by_province: [(
            locality.province_id().as_str().to_owned(),
            [locality.id().as_str().to_owned()].into_iter().collect(),
        )]
        .into_iter()
        .collect(),
        retired_ids: HashSet::new(),
    };
    let catalog =
        CatalogState::try_new(Some("other-active".into()), vec![active.clone()], inventory)
            .unwrap();
    let persisted = PersistedCatalog::new(Some(active), vec![]);
    let result = LockedPersistedState::try_new(
        catalog,
        persisted,
        Some(1),
        Some(Utc.timestamp_opt(1_700_000_000, 0).single().unwrap()),
        [("other-active".into(), 1)].into_iter().collect(),
    );
    assert_eq!(result, Err(PersistedStateError::CatalogProjectionMismatch));
}

#[test]
fn red_locked_state_rejects_active_snapshot_hash_mismatch() {
    let candidate = canonical_candidate();
    let catalog_active = accepted("other-active", &candidate, true);
    let persisted_active = AcceptedSnapshot {
        provinces_sha256: "9".repeat(64),
        ..catalog_active.clone()
    };
    let catalog = CatalogState::try_new(
        Some("other-active".into()),
        vec![catalog_active],
        LocalityInventory::default(),
    )
    .unwrap();
    let persisted = PersistedCatalog::new(Some(persisted_active), vec![]);
    let result = LockedPersistedState::try_new(
        catalog,
        persisted,
        Some(1),
        Some(Utc.timestamp_opt(1_700_000_000, 0).single().unwrap()),
        [("other-active".into(), 1)].into_iter().collect(),
    );
    assert_eq!(result, Err(PersistedStateError::CatalogProjectionMismatch));
}

#[tokio::test]
async fn t007_acc_041_rejection_reports_rollback_and_zero_writes() {
    let fixture = fixture(Scenario::CompleteRejectedState);
    let before = fixture.locked_state.clone();
    let (result, driver) = invoke(fixture).await;
    let error = result.expect_err("expected deterministic rejection");
    assert_eq!(error.outcome, TransactionOutcome::RolledBack);
    assert_no_effective_writes(&driver);
    assert_eq!(driver.state, Some(before));
}

#[tokio::test]
async fn t007_acc_043_mutated_external_approval_is_rejected() {
    let (result, driver) = invoke(fixture(Scenario::UntrustedApproval)).await;
    expected_red_error(result, TransactionCause::AuthorizationMismatch);
    assert_eq!(driver.phases, vec![TransactionPhase::CandidateBinding]);
}

behavioral_rejection_test!(
    t007_acc_045_max_sequence_overflow_rejects,
    Scenario::SequenceOverflow,
    TransactionCause::SequenceOverflow
);
#[tokio::test]
async fn t007_acc_049_rollback_failure_is_preserved() {
    let (result, driver) = invoke(fixture(Scenario::RollbackFailure)).await;
    let error = result.expect_err("expected primary failure");
    assert_eq!(
        error.cause,
        TransactionCause::StatementTimeoutOrCancellation
    );
    let primary = error.primary_failure.expect("primary technical failure");
    assert_eq!(primary.phase, TransactionPhase::SnapshotPersistence);
    assert_eq!(
        primary.cause,
        TransactionCause::StatementTimeoutOrCancellation
    );
    assert!(!primary.detail.is_empty());
    let rollback = error.rollback_failure.expect("rollback technical failure");
    assert_eq!(rollback.phase, TransactionPhase::Rollback);
    assert_eq!(rollback.cause, TransactionCause::RollbackFailure);
    assert!(!rollback.detail.is_empty());
    assert_eq!(error.outcome, TransactionOutcome::Uncertain);
    assert!(matches!(error.cleanup, CleanupOutcome::Failed { .. }));
    assert_eq!(driver.rollback_deadline, driver.disposal_deadline);
    assert!(driver.attempted_operations.contains(&"snapshot"));
    assert!(!driver.successful_operations.contains(&"snapshot"));
}

#[tokio::test]
async fn t007_acc_050_confirmed_commit_survives_cleanup_failure() {
    let (result, driver) = invoke(fixture(Scenario::CleanupAfterCommit)).await;
    let AdmissionResult::Confirmed(confirmed) = result.expect("expected confirmed admission");
    assert!(matches!(confirmed.cleanup, CleanupOutcome::Failed { .. }));
    assert_eq!(confirmed.transaction_outcome, TransactionOutcome::Committed);
    assert_eq!(confirmed.admission_sequence, Some(1));
    assert_eq!(confirmed.counters.inserted, 4028);
    assert_eq!(driver.commit_count, 1);
}

#[tokio::test]
async fn t007_acc_051_post_dispatch_cancellation_is_uncertain_without_counters() {
    let (result, driver) = invoke(fixture(Scenario::CancelAfterCommitDispatch)).await;
    let error = result.expect_err("expected uncertain commit");
    assert_eq!(error.outcome, TransactionOutcome::Uncertain);
    let evidence = error.uncertain_commit.expect("uncertain evidence");
    assert_eq!(
        evidence.pre_attempt_active_snapshot_id.as_deref(),
        Some("other-active")
    );
    assert_eq!(evidence.capability_id, "test-state-bound-permit");
    assert_eq!(evidence.evidence_id, "test-evidence");
    assert_eq!(evidence.attempt_id, "test-state-bound-permit:1");
    assert_eq!(driver.commit_count, 1);
    assert_eq!(driver.reconcile_count, 0);
    assert_eq!(driver.disposal_history, vec![ConnectionDisposition::Closed]);
}

#[tokio::test]
async fn consumed_permit_rejects_independent_province_and_locality_count_mismatches() {
    let fixture = fixture(Scenario::NovelMatchingCas);
    let provinces = fixture.candidate.manifest().record_counts.provinces;
    let localities = fixture.candidate.manifest().record_counts.localities;
    let province_mismatch = auth_test_support::issue_test_dispatch_permit_with_counts(
        &fixture.candidate,
        provinces.saturating_sub(1),
        localities,
    );
    let locality_mismatch = auth_test_support::issue_test_dispatch_permit_with_counts(
        &fixture.candidate,
        provinces,
        localities.saturating_sub(1),
    );
    assert!(!province_mismatch.binds_candidate(&fixture.candidate));
    assert!(!locality_mismatch.binds_candidate(&fixture.candidate));
}

#[tokio::test]
async fn uncertain_admission_returns_context_for_bounded_reconciliation_and_reapproval() {
    let (result, _driver) = invoke(fixture(Scenario::CancelAfterCommitDispatch)).await;
    let error = result.expect_err("expected uncertain admission");
    let context = error
        .reconciliation_context()
        .expect("uncertain admission must return reconciliation context");
    assert_eq!(context.capability_id(), "test-state-bound-permit");
    assert_eq!(context.evidence_id(), "test-evidence");

    let unchanged_state = crate::georef_authorization::ReconciledState {
        candidate_present: false,
        active_snapshot_id: context.pre_attempt_active_snapshot_id().map(str::to_owned),
        maximum_sequence: context.pre_attempt_maximum_sequence(),
        geographic_state_digest: "typed-test-observation".into(),
    };
    let unchanged = crate::georef_authorization::test_support::reconciliation(
        context.attempt_id(),
        context.evidence_id(),
        unchanged_state.clone(),
        crate::georef_authorization::ReconciliationObservationOutcome::CandidateAbsentUnchanged,
    );
    let fresh = crate::georef_authorization::test_support::reapproval_authorization(
        context.attempt_id(),
        context.evidence_id(),
        true,
    );
    assert_eq!(
        crate::georef_authorization::controlled_reapproval(&context, &unchanged, &fresh),
        crate::georef_authorization::ReapprovalDecision::EligibleWithFreshAuthorization
    );

    let changed = crate::georef_authorization::test_support::reconciliation(
        context.attempt_id(),
        context.evidence_id(),
        crate::georef_authorization::ReconciledState {
            candidate_present: false,
            active_snapshot_id: context.pre_attempt_active_snapshot_id().map(str::to_owned),
            maximum_sequence: context
                .pre_attempt_maximum_sequence()
                .map(|value| value + 1),
            geographic_state_digest: "typed-test-observation".into(),
        },
        crate::georef_authorization::ReconciliationObservationOutcome::CandidateAbsentChanged,
    );
    assert_eq!(
        crate::georef_authorization::controlled_reapproval(&context, &changed, &fresh),
        crate::georef_authorization::ReapprovalDecision::StateChanged
    );

    let mismatched = crate::georef_authorization::test_support::reconciliation(
        "other-attempt",
        context.evidence_id(),
        unchanged_state,
        crate::georef_authorization::ReconciliationObservationOutcome::CandidateAbsentUnchanged,
    );
    assert_eq!(
        crate::georef_authorization::controlled_reapproval(&context, &mismatched, &fresh),
        crate::georef_authorization::ReapprovalDecision::StateChanged
    );

    let uncertain = error
        .uncertain_commit
        .as_ref()
        .expect("uncertain evidence remains available to the trusted boundary");
    let mut boundary = TransactionBoundary::new(RecordingDriver {
        reconciliation_observation: Some(ReconciliationObservation {
            accepted_snapshots: Vec::new(),
            active_snapshot_id: uncertain.pre_attempt_active_snapshot_id.clone(),
            max_admission_sequence: uncertain.pre_attempt_max_sequence,
            persisted_state_consistent: true,
            rollback_failure: None,
            cleanup_failure: None,
            observed_inventory: Some(uncertain.pre_attempt_inventory.clone()),
            observed_geographic_state: Some(uncertain.pre_attempt_geographic_state.clone()),
        }),
        ..Default::default()
    });
    let trusted = boundary
        .reconcile_context(&context)
        .await
        .expect("technical reconciliation should classify");
    assert_eq!(
        crate::georef_authorization::controlled_reapproval_from_transaction_result(
            &trusted, &fresh,
        ),
        crate::georef_authorization::ReapprovalDecision::EligibleWithFreshAuthorization
    );
    let unrelated_authorization =
        crate::georef_authorization::test_support::reapproval_authorization(
            "unrelated-attempt",
            context.evidence_id(),
            true,
        );
    assert_eq!(
        crate::georef_authorization::controlled_reapproval_from_transaction_result(
            &TransactionBoundary::new(RecordingDriver::default())
                .reconcile_context(&context)
                .await
                .expect("changed-state reconciliation should classify"),
            &unrelated_authorization,
        ),
        crate::georef_authorization::ReapprovalDecision::StateChanged
    );
    assert_eq!(context.capability_id(), "test-state-bound-permit");
}

#[tokio::test]
async fn t007_acc_052_missing_source_rejects_before_snapshot_write() {
    let (result, driver) = invoke(fixture(Scenario::MissingSource)).await;
    expected_red_error(result, TransactionCause::MissingAuthorizedSource);
    assert_eq!(driver.phases, vec![TransactionPhase::CandidateBinding]);
    assert!(driver.attempted_operations.is_empty());
}

behavioral_rejection_test!(
    t007_acc_053_active_reassignment_rejects,
    Scenario::ActiveReassignment,
    TransactionCause::ProvinceReassignment
);
behavioral_rejection_test!(
    t007_acc_054_retired_reassignment_rejects,
    Scenario::RetiredReassignment,
    TransactionCause::ProvinceReassignment
);
