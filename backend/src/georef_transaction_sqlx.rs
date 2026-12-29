//! SQLx 0.8.6 technical boundary for the georeference transaction.
//!
//! This module owns a single `PoolConnection<Postgres>`.  It deliberately does
//! not construct `sqlx::Transaction`: explicit BEGIN/COMMIT/ROLLBACK keeps
//! connection ownership visible to the orchestration boundary and permits an
//! uncertain connection to be closed or detached rather than pooled.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Row, pool::PoolConnection};
use uuid::Uuid;

use crate::auth::AuthConfig;
use crate::geographic::{GeographicLocality, GeographicProvince, LocalityId, ProvinceId};
use crate::georef_academic_evidence::ApprovedAcademicBaselineEvidence;
use crate::georef_admission::{AcceptedSnapshot, CatalogState, LocalityInventory};
use crate::georef_authorization::DispatchPermit;
use crate::georef_cli_auth::CliAuthError;
use crate::georef_lifecycle::{
    LifecycleOperation, PersistedCatalog, PersistedLocality, PersistedProvince,
};
use crate::georef_provisioning_persistence::{
    self, ConsumedAttempt, LocalTarget, ProvisioningError, RecoveryClassification,
    RecoveryExecutor, StateWitness, ValidatedAttemptContext,
};
use crate::georef_transaction::{
    AcademicSuccessOutcome, AdmissionResult, BeginResult, CandidateIdentity, CommitResult,
    ConnectionDisposition, GeographicLocalityState, GeographicProvinceState, GeographicState,
    LockedPersistedState, ObservedSnapshot, ReconciliationFailure, ReconciliationObservation,
    SqlState, TechnicalDriver, TechnicalFailure, TransactionBoundary, TransactionCause,
    TransactionError, TransactionPhase, UncertainCommitEvidence,
};
use crate::identity::IdentityRepository;

// Stable, application-owned advisory-lock key. It is intentionally not derived
// from candidate data, so all admissions serialize before state is loaded.
const GEOREF_ADVISORY_LOCK_KEY: i64 = 0x4745_4f52_4546;

#[derive(Debug, thiserror::Error)]
pub(crate) enum AcademicRecoveryError {
    #[error("fresh recovery authentication failed: {0}")]
    Authentication(#[from] CliAuthError),
    #[error("recovery binding or authority failed: {0}")]
    Provisioning(#[from] ProvisioningError),
    #[error("recovery transaction failed: {0:?}")]
    Technical(TechnicalFailure),
    #[error("recovery transaction outcome is uncertain for attempt {attempt_id}")]
    Uncertain { attempt_id: Uuid },
}

pub(crate) struct SqlxTechnicalDriver {
    pool: PgPool,
    connection: Option<PoolConnection<Postgres>>,
    cancellation_requested: Arc<AtomicBool>,
}

/// Captures a complete witness through the T-007 locked state loader without
/// issuing a capability or writing geography.
pub(crate) async fn capture_academic_witness(
    pool: PgPool,
    evidence: &ApprovedAcademicBaselineEvidence,
) -> Result<StateWitness, ProvisioningError> {
    let mut driver = SqlxTechnicalDriver::new(pool);
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    driver
        .acquire_connection(deadline)
        .await
        .map_err(|_| ProvisioningError::Database)?;
    if !matches!(driver.begin(deadline).await, BeginResult::Started) {
        let _ = driver.dispose_connection(deadline).await;
        return Err(ProvisioningError::Database);
    }
    let result = async {
        driver
            .set_transaction_settings(deadline)
            .await
            .map_err(|_| ProvisioningError::Database)?;
        driver
            .advisory_lock(deadline)
            .await
            .map_err(|_| ProvisioningError::Database)?;
        driver
            .singleton_row_lock(deadline)
            .await
            .map_err(|_| ProvisioningError::Database)?;
        let state = driver
            .load_persisted_state(deadline)
            .await
            .map_err(|_| ProvisioningError::Database)?;
        let candidate = evidence.candidate();
        let identity = CandidateIdentity::from_candidate(candidate);
        let authorization = crate::georef_admission::Authorization {
            snapshot_id: identity.snapshot_id().to_owned(),
            schema_version: identity.schema_version(),
            provinces_sha256: identity.provinces_sha256().to_owned(),
            localities_sha256: identity.localities_sha256().to_owned(),
            expected_active_snapshot_id: state.catalog().active_snapshot_id().map(str::to_owned),
        };
        let decision = crate::georef_admission::decide(candidate, &authorization, state.catalog())
            .map_err(|_| ProvisioningError::Witness)?;
        let plan = crate::georef_lifecycle::plan_lifecycle(candidate, state.persisted(), &decision)
            .map_err(|_| ProvisioningError::Witness)?;
        let post_inventory =
            crate::georef_lifecycle::expected_inventory_after_plan(&plan, state.persisted());
        let post_geography = crate::georef_transaction::expected_geographic_state_after_plan(
            candidate,
            state.persisted(),
            &plan,
            evidence.admission_source(),
        );
        StateWitness::from_locked_observation(
            identity,
            state.catalog().active_snapshot_id().map(str::to_owned),
            state.max_admission_sequence(),
            state.catalog().inventory().clone(),
            state.geographic_state().clone(),
            post_inventory,
            post_geography,
            matches!(decision, crate::georef_admission::AdmissionDecision::NoOp),
        )
    }
    .await;
    let rollback = driver.rollback(deadline).await;
    let disposal = driver.dispose_connection(deadline).await;
    if rollback.is_err() || disposal.is_err() {
        return Err(ProvisioningError::Database);
    }
    result
}

/// A single-use production execution boundary. Its future owns the driver
/// and any acquired connection until a terminal cleanup path is reached.
pub struct SqlxExecutionBoundary {
    driver: Option<SqlxTechnicalDriver>,
}

#[allow(dead_code)]
impl SqlxExecutionBoundary {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self {
            driver: Some(SqlxTechnicalDriver::new(pool)),
        }
    }

    pub fn new_with_cancellation(pool: PgPool, cancellation_requested: Arc<AtomicBool>) -> Self {
        Self {
            driver: Some(SqlxTechnicalDriver::new_with_cancellation(
                pool,
                cancellation_requested,
            )),
        }
    }

    pub fn cancellation_handle(&self) -> Arc<AtomicBool> {
        self.driver
            .as_ref()
            .expect("single-use boundary consumed once")
            .cancellation_handle()
    }

    pub async fn admit_once(
        self,
        candidate: &crate::georef_validation::ValidatedCandidate,
        permit: DispatchPermit,
    ) -> Result<AdmissionResult, TransactionError> {
        TransactionBoundary::new(self.driver.expect("single-use boundary consumed once"))
            .admit(candidate, permit)
            .await
    }

    pub(crate) async fn admit_academic_once(
        self,
        consumed: ConsumedAttempt,
        evidence: &ApprovedAcademicBaselineEvidence,
        target: &LocalTarget,
    ) -> Result<AdmissionResult, TransactionError> {
        TransactionBoundary::new(self.driver.expect("single-use boundary consumed once"))
            .admit_academic(evidence.candidate(), consumed, evidence, target)
            .await
    }

    pub async fn reconcile_once(
        self,
        evidence: &UncertainCommitEvidence,
    ) -> Result<crate::georef_transaction::ReconciliationResult, TransactionError> {
        TransactionBoundary::new(self.driver.expect("single-use boundary consumed once"))
            .reconcile(evidence)
            .await
    }

    /// Restart-safe academic recovery. Authentication precedes transaction
    /// acquisition; authority is rechecked under M5 coordination before the
    /// geographic lock. This path never invokes admission.
    pub(crate) async fn reconcile_academic_once(
        self,
        attempt_id: Uuid,
        evidence: &ApprovedAcademicBaselineEvidence,
        target: &LocalTarget,
        auth_config: &AuthConfig,
        identities: &dyn IdentityRepository,
        display_authorization_url: impl FnOnce(&str),
    ) -> Result<RecoveryClassification, AcademicRecoveryError> {
        let executor = georef_provisioning_persistence::authenticate_recovery_executor(
            auth_config,
            identities,
            display_authorization_url,
        )
        .await?;
        self.driver
            .expect("single-use boundary consumed once")
            .reconcile_academic(attempt_id, evidence, target, &executor)
            .await
    }
}

#[allow(dead_code)]
impl SqlxTechnicalDriver {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self {
            pool,
            connection: None,
            cancellation_requested: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn new_with_cancellation(
        pool: PgPool,
        cancellation_requested: Arc<AtomicBool>,
    ) -> Self {
        Self {
            pool,
            connection: None,
            cancellation_requested,
        }
    }

    pub(crate) fn cancellation_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancellation_requested)
    }

    pub(crate) async fn reconcile_academic(
        mut self,
        attempt_id: Uuid,
        evidence: &ApprovedAcademicBaselineEvidence,
        target: &LocalTarget,
        executor: &RecoveryExecutor,
    ) -> Result<RecoveryClassification, AcademicRecoveryError> {
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        self.acquire_connection(deadline)
            .await
            .map_err(AcademicRecoveryError::Technical)?;
        match self.begin(deadline).await {
            BeginResult::Started => {}
            BeginResult::Failed(failure) => {
                let _ = self.dispose_connection(deadline).await;
                return Err(AcademicRecoveryError::Technical(failure));
            }
            BeginResult::Uncertain(_) => {
                let _ = self.dispose_connection(deadline).await;
                return Err(AcademicRecoveryError::Uncertain { attempt_id });
            }
        }
        let result: Result<RecoveryClassification, AcademicRecoveryError> = async {
            self.set_transaction_settings(deadline)
                .await
                .map_err(AcademicRecoveryError::Technical)?;
            // M5 authority coordination is acquired before T-007's geographic
            // sequence. Revocation holds the same coordination row first.
            let connection = self
                .connection_mut(TransactionPhase::Reconciliation)
                .map_err(AcademicRecoveryError::Technical)?;
            tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                georef_provisioning_persistence::lock_recovery_executor(connection, executor),
            )
            .await
            .map_err(|_| {
                AcademicRecoveryError::Technical(Self::failure(
                    TransactionPhase::Reconciliation,
                    TransactionCause::ApplicationDeadline,
                    "recovery authority lock exceeded deadline",
                ))
            })??;
            self.advisory_lock(deadline)
                .await
                .map_err(AcademicRecoveryError::Technical)?;
            let connection = self
                .connection_mut(TransactionPhase::Reconciliation)
                .map_err(AcademicRecoveryError::Technical)?;
            let attempt = tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                georef_provisioning_persistence::load_for_recovery(
                    connection, attempt_id, evidence, target,
                ),
            )
            .await
            .map_err(|_| {
                AcademicRecoveryError::Technical(Self::failure(
                    TransactionPhase::Reconciliation,
                    TransactionCause::ApplicationDeadline,
                    "recovery attempt lock exceeded deadline",
                ))
            })??;
            self.singleton_row_lock(deadline)
                .await
                .map_err(AcademicRecoveryError::Technical)?;
            let state = self
                .load_persisted_state(deadline)
                .await
                .map_err(AcademicRecoveryError::Technical)?;
            let connection = self
                .connection_mut(TransactionPhase::Reconciliation)
                .map_err(AcademicRecoveryError::Technical)?;
            let marker = tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                georef_provisioning_persistence::recovery_success_marker(connection, &attempt),
            )
            .await
            .map_err(|_| {
                AcademicRecoveryError::Technical(Self::failure(
                    TransactionPhase::Reconciliation,
                    TransactionCause::ApplicationDeadline,
                    "recovery audit observation exceeded deadline",
                ))
            })??;
            let classification = georef_provisioning_persistence::classify_recovery(
                &attempt,
                marker.as_deref(),
                &state,
            );
            let connection = self
                .connection_mut(TransactionPhase::Reconciliation)
                .map_err(AcademicRecoveryError::Technical)?;
            tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                georef_provisioning_persistence::persist_recovery_observation(
                    connection,
                    &attempt,
                    executor,
                    classification,
                ),
            )
            .await
            .map_err(|_| {
                AcademicRecoveryError::Technical(Self::failure(
                    TransactionPhase::Reconciliation,
                    TransactionCause::ApplicationDeadline,
                    "recovery outcome persistence exceeded deadline",
                ))
            })??;
            Ok(classification)
        }
        .await;
        match result {
            Ok(classification) => match self.commit(deadline).await {
                CommitResult::Confirmed => {
                    self.dispose_connection(deadline)
                        .await
                        .map_err(AcademicRecoveryError::Technical)?;
                    Ok(classification)
                }
                CommitResult::Failed(_) | CommitResult::Uncertain(_) => {
                    let _ = self.dispose_connection(deadline).await;
                    Err(AcademicRecoveryError::Uncertain { attempt_id })
                }
            },
            Err(error) => {
                let rollback = self.rollback(deadline).await;
                let disposal = self.dispose_connection(deadline).await;
                if rollback.is_err() || disposal.is_err() {
                    Err(AcademicRecoveryError::Uncertain { attempt_id })
                } else {
                    Err(error)
                }
            }
        }
    }

    fn cause_for_sqlstate(code: Option<&str>, constraint: Option<&str>) -> TransactionCause {
        match code {
            Some("55P03") => TransactionCause::LockTimeout,
            Some("57014") => TransactionCause::StatementTimeoutOrCancellation,
            Some("40P01") => TransactionCause::Deadlock,
            Some("40001") => TransactionCause::SerializationFailure,
            Some("25P04") => TransactionCause::ServerTransactionTimeout,
            Some("23505")
                if matches!(
                    constraint,
                    Some("georef_snapshots_pkey" | "georef_snapshots_content_identity_unique")
                ) =>
            {
                TransactionCause::IdentityConflict
            }
            Some("23505") => TransactionCause::ConstraintViolation,
            Some(value) if value.starts_with("23") => TransactionCause::ConstraintViolation,
            Some(value) if value.starts_with("08") => TransactionCause::ConnectionFailure,
            Some(_) => TransactionCause::DatabaseFailure,
            None => TransactionCause::ConnectionFailure,
        }
    }

    fn failure(
        phase: TransactionPhase,
        cause: TransactionCause,
        detail: impl Into<String>,
    ) -> TechnicalFailure {
        TechnicalFailure {
            cause,
            phase,
            sqlstate: None,
            detail: detail.into(),
        }
    }

    fn sql_failure(phase: TransactionPhase, error: sqlx::Error) -> TechnicalFailure {
        let (sqlstate, cause) = match &error {
            sqlx::Error::Database(db) => {
                let state = db.code().map(SqlState::new);
                let cause = Self::cause_for_sqlstate(db.code().as_deref(), db.constraint());
                (state, cause)
            }
            sqlx::Error::PoolTimedOut => (None, TransactionCause::ConnectionAcquisitionTimeout),
            sqlx::Error::Io(_) | sqlx::Error::Tls(_) => (None, TransactionCause::ConnectionFailure),
            _ => (None, TransactionCause::ConnectionFailure),
        };
        TechnicalFailure {
            cause,
            phase,
            sqlstate,
            detail: error.to_string(),
        }
    }

    fn provisioning_failure(phase: TransactionPhase, error: ProvisioningError) -> TechnicalFailure {
        let cause = match &error {
            ProvisioningError::Unavailable
            | ProvisioningError::Forbidden
            | ProvisioningError::Target => TransactionCause::AuthorizationMismatch,
            ProvisioningError::Witness => TransactionCause::InvalidPersistedState,
            ProvisioningError::Database => TransactionCause::DatabaseFailure,
        };
        Self::failure(phase, cause, error.to_string())
    }

    async fn bounded<T, F>(
        deadline: Instant,
        phase: TransactionPhase,
        future: F,
    ) -> Result<T, TechnicalFailure>
    where
        F: Future<Output = Result<T, sqlx::Error>>,
    {
        match tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), future).await {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(error)) => Err(Self::sql_failure(phase, error)),
            Err(_) => Err(Self::failure(
                phase,
                TransactionCause::ApplicationDeadline,
                "technical operation exceeded application deadline",
            )),
        }
    }

    fn connection_mut(
        &mut self,
        phase: TransactionPhase,
    ) -> Result<&mut PoolConnection<Postgres>, TechnicalFailure> {
        self.connection.as_mut().ok_or_else(|| {
            Self::failure(
                phase,
                TransactionCause::ConnectionFailure,
                "transaction connection is not owned",
            )
        })
    }
}

impl TechnicalDriver for SqlxTechnicalDriver {
    fn record_phase(&mut self, _phase: TransactionPhase) {}
    async fn now(&mut self) -> Instant {
        Instant::now()
    }
    async fn activation_time(&mut self) -> DateTime<Utc> {
        Utc::now()
    }
    async fn cancellation_requested(&mut self) -> bool {
        self.cancellation_requested.load(Ordering::Acquire)
    }

    async fn acquire_connection(&mut self, deadline: Instant) -> Result<(), TechnicalFailure> {
        match tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            self.pool.acquire(),
        )
        .await
        {
            Ok(Ok(mut connection)) => {
                connection.close_on_drop();
                self.connection = Some(connection);
                Ok(())
            }
            Ok(Err(error)) => Err(Self::sql_failure(
                TransactionPhase::ConnectionAcquisition,
                error,
            )),
            Err(_) => Err(Self::failure(
                TransactionPhase::ConnectionAcquisition,
                TransactionCause::ConnectionAcquisitionTimeout,
                "connection acquisition deadline exceeded",
            )),
        }
    }

    async fn begin(&mut self, deadline: Instant) -> BeginResult {
        let result = match self.connection_mut(TransactionPhase::Begin) {
            Ok(connection) => {
                Self::bounded(
                    deadline,
                    TransactionPhase::Begin,
                    sqlx::query("BEGIN").execute(&mut **connection),
                )
                .await
            }
            Err(error) => return BeginResult::Uncertain(error),
        };
        match result {
            Ok(_) => BeginResult::Started,
            Err(error) if error.sqlstate.is_some() => BeginResult::Failed(error),
            Err(error) => BeginResult::Uncertain(error),
        }
    }

    async fn set_transaction_settings(
        &mut self,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        let connection = self.connection_mut(TransactionPhase::TransactionSettings)?;
        for sql in [
            "SET TRANSACTION ISOLATION LEVEL READ COMMITTED",
            "SET LOCAL lock_timeout = '5s'",
            "SET LOCAL statement_timeout = '60s'",
            "SET LOCAL transaction_timeout = '95s'",
        ] {
            Self::bounded(
                deadline,
                TransactionPhase::TransactionSettings,
                sqlx::query(sql).execute(&mut **connection),
            )
            .await?;
        }
        Ok(())
    }
    async fn advisory_lock(&mut self, deadline: Instant) -> Result<(), TechnicalFailure> {
        let connection = self.connection_mut(TransactionPhase::AdvisoryLock)?;
        Self::bounded(
            deadline,
            TransactionPhase::AdvisoryLock,
            sqlx::query("SELECT pg_advisory_xact_lock($1)")
                .bind(GEOREF_ADVISORY_LOCK_KEY)
                .execute(&mut **connection),
        )
        .await
        .map(|_| ())
    }
    async fn lock_academic_attempt(
        &mut self,
        consumed: &ConsumedAttempt,
        evidence: &ApprovedAcademicBaselineEvidence,
        target: &LocalTarget,
        deadline: Instant,
    ) -> Result<ValidatedAttemptContext, TechnicalFailure> {
        let phase = TransactionPhase::AcademicAttemptLock;
        let connection = self.connection_mut(phase)?;
        match tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            georef_provisioning_persistence::validate_consumed_attempt(
                connection,
                consumed,
                &CandidateIdentity::from_candidate(evidence.candidate()),
                target,
                evidence,
            ),
        )
        .await
        {
            Ok(Ok(context)) => Ok(context),
            Ok(Err(error)) => Err(Self::provisioning_failure(phase, error)),
            Err(_) => Err(Self::failure(
                phase,
                TransactionCause::ApplicationDeadline,
                "academic attempt lock or validation exceeded application deadline",
            )),
        }
    }

    async fn persist_academic_outcome(
        &mut self,
        context: &ValidatedAttemptContext,
        outcome: AcademicSuccessOutcome,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        let phase = TransactionPhase::AcademicOutcomePersistence;
        let connection = self.connection_mut(phase)?;
        match tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            georef_provisioning_persistence::persist_academic_outcome(connection, context, outcome),
        )
        .await
        {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(Self::provisioning_failure(phase, error)),
            Err(_) => Err(Self::failure(
                phase,
                TransactionCause::ApplicationDeadline,
                "academic outcome persistence exceeded application deadline",
            )),
        }
    }
    async fn singleton_row_lock(&mut self, deadline: Instant) -> Result<(), TechnicalFailure> {
        let connection = self.connection_mut(TransactionPhase::SingletonRowLock)?;
        let rows = Self::bounded(
            deadline,
            TransactionPhase::SingletonRowLock,
            sqlx::query(
                "SELECT singleton FROM georef_catalog_state WHERE singleton=TRUE FOR UPDATE",
            )
            .fetch_all(&mut **connection),
        )
        .await?;
        if rows.len() != 1 {
            return Err(Self::failure(
                TransactionPhase::SingletonRowLock,
                TransactionCause::InvalidPersistedState,
                "singleton lock did not observe exactly one row",
            ));
        }
        Ok(())
    }
    async fn load_persisted_state(
        &mut self,
        deadline: Instant,
    ) -> Result<LockedPersistedState, TechnicalFailure> {
        let connection = self.connection_mut(TransactionPhase::PersistedStateLoad)?;
        let snapshots = Self::bounded(deadline, TransactionPhase::PersistedStateLoad, sqlx::query("SELECT snapshot_id, schema_version, provinces_sha256, localities_sha256, admission_sequence, (snapshot_id = (SELECT active_snapshot_id FROM georef_catalog_state WHERE singleton=TRUE)) AS active FROM georef_snapshots ORDER BY admission_sequence").fetch_all(&mut **connection)).await?;
        let accepted = snapshots
            .iter()
            .map(|row| {
                Ok(AcceptedSnapshot {
                    snapshot_id: row
                        .try_get("snapshot_id")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                    schema_version: row
                        .try_get::<i32, _>("schema_version")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?
                        as u32,
                    provinces_sha256: row
                        .try_get("provinces_sha256")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                    localities_sha256: row
                        .try_get("localities_sha256")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                    active: row
                        .try_get("active")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                })
            })
            .collect::<Result<Vec<_>, TechnicalFailure>>()?;
        let active_id = accepted
            .iter()
            .find(|s| s.active)
            .map(|s| s.snapshot_id.clone());
        let provinces = Self::bounded(
            deadline,
            TransactionPhase::PersistedStateLoad,
            sqlx::query(
                "SELECT id, name, source, snapshot_id FROM geographic_provinces ORDER BY id",
            )
            .fetch_all(&mut **connection),
        )
        .await?;
        if provinces.iter().any(|row| {
            row.try_get::<String, _>("id")
                .map_or(true, |id| id.trim().is_empty())
                || row
                    .try_get::<String, _>("name")
                    .map_or(true, |name| name.trim().is_empty())
                || row
                    .try_get::<String, _>("source")
                    .map_or(true, |source| source.trim().is_empty())
        }) {
            return Err(Self::failure(
                TransactionPhase::PersistedStateLoad,
                TransactionCause::InvalidPersistedState,
                "persisted province metadata is malformed",
            ));
        }
        let province_ids = provinces
            .iter()
            .map(|row| row.try_get::<String, _>("id"))
            .collect::<Result<std::collections::BTreeSet<_>, _>>()
            .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?;
        let snapshot_ids = accepted
            .iter()
            .map(|snapshot| snapshot.snapshot_id.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        for row in &provinces {
            let snapshot_id = row
                .try_get::<String, _>("snapshot_id")
                .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?;
            if !snapshot_ids.contains(snapshot_id.as_str()) {
                return Err(Self::failure(
                    TransactionPhase::PersistedStateLoad,
                    TransactionCause::InvalidPersistedState,
                    "province observation references an unknown snapshot",
                ));
            }
        }
        let persisted_provinces = provinces
            .iter()
            .map(|row| {
                PersistedProvince::try_new(
                    row.try_get::<String, _>("id")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                    row.try_get::<String, _>("name")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                    row.try_get::<String, _>("source")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                    row.try_get::<String, _>("snapshot_id")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                )
                .map_err(|e| {
                    Self::failure(
                        TransactionPhase::PersistedStateLoad,
                        TransactionCause::InvalidPersistedState,
                        e.to_string(),
                    )
                })
            })
            .collect::<Result<Vec<_>, TechnicalFailure>>()?;
        let local_rows = Self::bounded(deadline, TransactionPhase::PersistedStateLoad, sqlx::query("SELECT id, province_id, name, department_id, department_name, category, source, last_seen_snapshot_id, retired_in_snapshot_id, available FROM geographic_localities ORDER BY id").fetch_all(&mut **connection)).await?;
        let mut persisted = Vec::with_capacity(local_rows.len());
        let mut inventory = LocalityInventory::default();
        for row in local_rows {
            let province_id = row
                .try_get::<String, _>("province_id")
                .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?;
            let source = row
                .try_get::<Option<String>, _>("source")
                .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?;
            let last_seen_snapshot_id = row
                .try_get::<String, _>("last_seen_snapshot_id")
                .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?;
            let retired_in_snapshot_id = row
                .try_get::<Option<String>, _>("retired_in_snapshot_id")
                .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?;
            if !province_ids.contains(&province_id)
                || source
                    .as_deref()
                    .is_none_or(|value| value.trim().is_empty())
                || !snapshot_ids.contains(last_seen_snapshot_id.as_str())
                || retired_in_snapshot_id
                    .as_deref()
                    .is_some_and(|id| !snapshot_ids.contains(id))
            {
                return Err(Self::failure(
                    TransactionPhase::PersistedStateLoad,
                    TransactionCause::InvalidPersistedState,
                    "persisted locality references malformed province, source, or snapshot metadata",
                ));
            }
            let locality = GeographicLocality::try_new(
                LocalityId::try_new(
                    row.try_get::<String, _>("id")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                )
                .map_err(|e| {
                    Self::failure(
                        TransactionPhase::PersistedStateLoad,
                        TransactionCause::InvalidPersistedState,
                        e.to_string(),
                    )
                })?,
                ProvinceId::try_new(province_id).map_err(|e| {
                    Self::failure(
                        TransactionPhase::PersistedStateLoad,
                        TransactionCause::InvalidPersistedState,
                        e.to_string(),
                    )
                })?,
                row.try_get::<String, _>("name")
                    .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                row.try_get("department_id")
                    .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                row.try_get("department_name")
                    .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                row.try_get::<String, _>("category")
                    .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                row.try_get("available")
                    .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
            )
            .map_err(|e| {
                Self::failure(
                    TransactionPhase::PersistedStateLoad,
                    TransactionCause::InvalidPersistedState,
                    e.to_string(),
                )
            })?;
            let available = locality.is_available();
            let province = locality.province_id().as_str().to_owned();
            let id = locality.id().as_str().to_owned();
            let stored = PersistedLocality::try_new(
                locality,
                last_seen_snapshot_id,
                retired_in_snapshot_id,
                source,
            )
            .map_err(|e| {
                Self::failure(
                    TransactionPhase::PersistedStateLoad,
                    TransactionCause::InvalidPersistedState,
                    e.to_string(),
                )
            })?;
            if available {
                inventory
                    .available_by_province
                    .entry(province)
                    .or_default()
                    .insert(id);
            } else {
                inventory.retired_ids.insert(id);
            }
            persisted.push(stored);
        }
        let catalog =
            CatalogState::try_new(active_id, accepted.clone(), inventory).map_err(|e| {
                Self::failure(
                    TransactionPhase::PersistedStateLoad,
                    TransactionCause::InvalidPersistedState,
                    e.to_string(),
                )
            })?;
        let active = accepted.iter().find(|s| s.active).cloned();
        let persisted_catalog =
            PersistedCatalog::try_new_with_provinces(active, persisted_provinces, persisted)
                .map_err(|e| {
                    Self::failure(
                        TransactionPhase::PersistedStateLoad,
                        TransactionCause::InvalidPersistedState,
                        e.to_string(),
                    )
                })?;
        let max = snapshots
            .last()
            .map(|row| row.try_get::<i64, _>("admission_sequence"))
            .transpose()
            .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?;
        let admission_sequences = snapshots
            .iter()
            .map(|row| {
                Ok((
                    row.try_get::<String, _>("snapshot_id")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                    row.try_get::<i64, _>("admission_sequence")
                        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?,
                ))
            })
            .collect::<Result<BTreeMap<_, _>, TechnicalFailure>>()?;
        let activation = Self::bounded(
            deadline,
            TransactionPhase::PersistedStateLoad,
            sqlx::query("SELECT activated_at FROM georef_catalog_state WHERE singleton=TRUE")
                .fetch_one(&mut **connection),
        )
        .await?
        .try_get("activated_at")
        .map_err(|e| Self::sql_failure(TransactionPhase::PersistedStateLoad, e))?;
        LockedPersistedState::try_new(
            catalog,
            persisted_catalog,
            max,
            activation,
            admission_sequences,
        )
        .map_err(|e| {
            Self::failure(
                TransactionPhase::PersistedStateLoad,
                TransactionCause::InvalidPersistedState,
                e.to_string(),
            )
        })
    }

    async fn load_geographic_state(
        &mut self,
        deadline: Instant,
    ) -> Result<GeographicState, TechnicalFailure> {
        let provinces = Self::bounded(
            deadline,
            TransactionPhase::Reconciliation,
            sqlx::query(
                "SELECT id, name, source, snapshot_id FROM geographic_provinces ORDER BY id",
            )
            .fetch_all(&mut **self.connection_mut(TransactionPhase::Reconciliation)?),
        )
        .await?;
        let mut province_state = BTreeMap::new();
        for row in provinces {
            let id: String = row
                .try_get("id")
                .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?;
            let name: String = row
                .try_get("name")
                .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?;
            let source: String = row
                .try_get("source")
                .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?;
            let observation_snapshot_id: String = row
                .try_get("snapshot_id")
                .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?;
            if id.trim().is_empty()
                || name.trim().is_empty()
                || source.trim().is_empty()
                || observation_snapshot_id.trim().is_empty()
            {
                return Err(Self::failure(
                    TransactionPhase::Reconciliation,
                    TransactionCause::InvalidPersistedState,
                    "persisted geographic province representation is incomplete",
                ));
            }
            province_state.insert(
                id,
                GeographicProvinceState {
                    name,
                    source: Some(source),
                    observation_snapshot_id,
                },
            );
        }
        let localities = Self::bounded(
            deadline,
            TransactionPhase::Reconciliation,
            sqlx::query("SELECT id, province_id, name, department_id, department_name, category, source, last_seen_snapshot_id, retired_in_snapshot_id, available FROM geographic_localities ORDER BY id")
                .fetch_all(&mut **self.connection_mut(TransactionPhase::Reconciliation)?),
        )
        .await?;
        let mut locality_state = BTreeMap::new();
        for row in localities {
            let id: String = row
                .try_get("id")
                .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?;
            let source: Option<String> = row
                .try_get("source")
                .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?;
            let last_seen_snapshot_id: String = row
                .try_get("last_seen_snapshot_id")
                .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?;
            if id.trim().is_empty()
                || source
                    .as_deref()
                    .is_none_or(|value| value.trim().is_empty())
                || last_seen_snapshot_id.trim().is_empty()
            {
                return Err(Self::failure(
                    TransactionPhase::Reconciliation,
                    TransactionCause::InvalidPersistedState,
                    "persisted geographic locality representation is incomplete",
                ));
            }
            locality_state.insert(
                id,
                GeographicLocalityState {
                    province_id: row
                        .try_get("province_id")
                        .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?,
                    name: row
                        .try_get("name")
                        .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?,
                    department_id: row
                        .try_get("department_id")
                        .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?,
                    department_name: row
                        .try_get("department_name")
                        .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?,
                    category: row
                        .try_get("category")
                        .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?,
                    source,
                    available: row
                        .try_get("available")
                        .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?,
                    last_seen_snapshot_id,
                    retired_in_snapshot_id: row
                        .try_get("retired_in_snapshot_id")
                        .map_err(|e| Self::sql_failure(TransactionPhase::Reconciliation, e))?,
                },
            );
        }
        Ok(GeographicState {
            provinces: province_state,
            localities: locality_state,
        })
    }
    async fn persist_snapshot(
        &mut self,
        identity: &CandidateIdentity,
        sequence: i64,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        let connection = self.connection_mut(TransactionPhase::SnapshotPersistence)?;
        let result = Self::bounded(deadline, TransactionPhase::SnapshotPersistence, sqlx::query("INSERT INTO georef_snapshots (snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ($1,$2,$3,$4,$5)").bind(identity.snapshot_id()).bind(identity.schema_version() as i32).bind(sequence).bind(identity.provinces_sha256()).bind(identity.localities_sha256()).execute(&mut **connection)).await?;
        if result.rows_affected() != 1 {
            return Err(Self::failure(
                TransactionPhase::SnapshotPersistence,
                TransactionCause::ConstraintViolation,
                "snapshot insert affected an unexpected number of rows",
            ));
        }
        Ok(())
    }
    async fn persist_province(
        &mut self,
        _index: usize,
        snapshot_id: &str,
        province: &GeographicProvince,
        source: &str,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        if source.trim().is_empty() {
            return Err(Self::failure(
                TransactionPhase::SourceValidation,
                TransactionCause::MissingAuthorizedSource,
                "source must be nonblank",
            ));
        }
        let connection = self.connection_mut(TransactionPhase::ProvincePersistence)?;
        let result = Self::bounded(deadline,TransactionPhase::ProvincePersistence,sqlx::query("INSERT INTO geographic_provinces (id,name,source,snapshot_id) VALUES ($1,$2,$3,$4) ON CONFLICT (id) DO UPDATE SET name=EXCLUDED.name,snapshot_id=EXCLUDED.snapshot_id").bind(province.id().as_str()).bind(province.name()).bind(source).bind(snapshot_id).execute(&mut **connection)).await?;
        if result.rows_affected() != 1 {
            return Err(Self::failure(
                TransactionPhase::ProvincePersistence,
                TransactionCause::ConstraintViolation,
                "province write affected an unexpected number of rows",
            ));
        }
        Ok(())
    }
    async fn persist_locality(
        &mut self,
        _index: usize,
        operation: &LifecycleOperation,
        source: &str,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        let connection = self.connection_mut(TransactionPhase::LocalityPersistence)?;
        let locality = operation.locality();
        let geo = locality.locality();
        let id = geo.id().as_str();
        let result = match operation {
            LifecycleOperation::Inserted { .. } => sqlx::query("INSERT INTO geographic_localities (id,province_id,name,department_id,department_name,category,source,last_seen_snapshot_id,available) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,TRUE)").bind(id).bind(geo.province_id().as_str()).bind(geo.name()).bind(geo.department_id()).bind(geo.department_name()).bind(geo.category()).bind(source).bind(locality.last_seen_snapshot_id()).execute(&mut **connection),
            LifecycleOperation::Updated { .. } => sqlx::query("UPDATE geographic_localities SET name=$2,department_id=$3,department_name=$4,category=$5,last_seen_snapshot_id=$6 WHERE id=$1").bind(id).bind(geo.name()).bind(geo.department_id()).bind(geo.department_name()).bind(geo.category()).bind(locality.last_seen_snapshot_id()).execute(&mut **connection),
            LifecycleOperation::Retired { .. } => sqlx::query("UPDATE geographic_localities SET available=FALSE,retired_in_snapshot_id=$2 WHERE id=$1").bind(id).bind(locality.retired_in_snapshot_id()).execute(&mut **connection),
            LifecycleOperation::ObservedRetired { .. } => sqlx::query("UPDATE geographic_localities SET last_seen_snapshot_id=$2 WHERE id=$1").bind(id).bind(locality.last_seen_snapshot_id()).execute(&mut **connection),
            LifecycleOperation::Unchanged { .. } => sqlx::query("UPDATE geographic_localities SET last_seen_snapshot_id=$2 WHERE id=$1").bind(id).bind(locality.last_seen_snapshot_id()).execute(&mut **connection),
        };
        let result = Self::bounded(deadline, TransactionPhase::LocalityPersistence, result).await?;
        if result.rows_affected() != 1 {
            return Err(Self::failure(
                TransactionPhase::LocalityPersistence,
                TransactionCause::InvalidPersistedState,
                "expected exactly one locality row",
            ));
        }
        Ok(())
    }
    async fn activate(
        &mut self,
        snapshot_id: &str,
        at: DateTime<Utc>,
        deadline: Instant,
    ) -> Result<(), TechnicalFailure> {
        let c = self.connection_mut(TransactionPhase::Activation)?;
        let result = Self::bounded(deadline,TransactionPhase::Activation,sqlx::query("UPDATE georef_catalog_state SET active_snapshot_id=$1,activated_at=$2 WHERE singleton=TRUE").bind(snapshot_id).bind(at).execute(&mut **c)).await?;
        if result.rows_affected() != 1 {
            return Err(Self::failure(
                TransactionPhase::Activation,
                TransactionCause::ConstraintViolation,
                "singleton activation affected an unexpected number of rows",
            ));
        }
        Ok(())
    }
    async fn commit(&mut self, deadline: Instant) -> CommitResult {
        let Some(mut connection) = self.connection.take() else {
            return CommitResult::Uncertain(Self::failure(
                TransactionPhase::CommitDispatch,
                TransactionCause::ConnectionFailure,
                "transaction connection is not owned",
            ));
        };
        connection.close_on_drop();
        let mut commit = Box::pin(sqlx::query("COMMIT").execute(&mut *connection));
        let cancellation = Arc::clone(&self.cancellation_requested);
        let deadline = tokio::time::Instant::from_std(deadline);
        loop {
            tokio::select! {
                biased;
                result = &mut commit => {
                    drop(commit);
                    self.connection = Some(connection);
                    return match result {
                        Ok(_) => CommitResult::Confirmed,
                        Err(error) => CommitResult::Uncertain(Self::sql_failure(
                            TransactionPhase::CommitDispatch,
                            error,
                        )),
                    };
                }
                _ = tokio::time::sleep(std::time::Duration::from_millis(1)) => {
                    if cancellation.load(Ordering::Acquire) {
                        drop(commit);
                        self.connection = Some(connection);
                        return CommitResult::Uncertain(Self::failure(
                            TransactionPhase::CommitDispatch,
                            TransactionCause::Cancellation,
                            "caller cancellation observed while commit confirmation was pending",
                        ));
                    }
                }
                _ = tokio::time::sleep_until(deadline) => {
                    drop(commit);
                    self.connection = Some(connection);
                    return CommitResult::Uncertain(Self::failure(
                        TransactionPhase::CommitDispatch,
                        TransactionCause::ApplicationDeadline,
                        "commit confirmation deadline exhausted",
                    ));
                }
            }
        }
    }
    async fn rollback(&mut self, deadline: Instant) -> Result<(), TechnicalFailure> {
        let c = self.connection_mut(TransactionPhase::Rollback)?;
        Self::bounded(
            deadline,
            TransactionPhase::Rollback,
            sqlx::query("ROLLBACK").execute(&mut **c),
        )
        .await
        .map(|_| ())
    }
    async fn dispose_connection(
        &mut self,
        deadline: Instant,
    ) -> Result<ConnectionDisposition, TechnicalFailure> {
        let Some(mut connection) = self.connection.take() else {
            return Ok(ConnectionDisposition::Closed);
        };
        connection.close_on_drop();
        match tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), connection.close())
            .await
        {
            Ok(Ok(())) => Ok(ConnectionDisposition::Closed),
            Ok(Err(e)) => Err(Self::sql_failure(TransactionPhase::ConnectionDisposal, e)),
            Err(_) => Err(Self::failure(
                TransactionPhase::ConnectionDisposal,
                TransactionCause::CleanupFailure,
                "connection close deadline exhausted; disposal was not confirmed",
            )),
        }
    }
    async fn reconcile(
        &mut self,
        _evidence: &UncertainCommitEvidence,
        deadline: Instant,
    ) -> Result<ReconciliationObservation, ReconciliationFailure> {
        let mut connection = match tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            self.pool.acquire(),
        )
        .await
        {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => {
                return Err(ReconciliationFailure {
                    primary: Self::sql_failure(TransactionPhase::Reconciliation, e),
                    rollback_failure: None,
                    cleanup_failure: None,
                });
            }
            Err(_) => {
                return Err(ReconciliationFailure {
                    primary: Self::failure(
                        TransactionPhase::Reconciliation,
                        TransactionCause::ConnectionAcquisitionTimeout,
                        "reconciliation acquisition deadline exceeded",
                    ),
                    rollback_failure: None,
                    cleanup_failure: None,
                });
            }
        };
        connection.close_on_drop();
        self.connection = Some(connection);
        let lock_deadline = Instant::now() + std::time::Duration::from_secs(5);
        let lock_deadline = lock_deadline.min(deadline);
        let mut transaction_started = false;
        let result = async {
            Self::bounded(
                deadline,
                TransactionPhase::Reconciliation,
                sqlx::query("BEGIN")
                    .execute(&mut **self.connection_mut(TransactionPhase::Reconciliation)?),
            )
            .await?;
            transaction_started = true;
            Self::bounded(
                deadline,
                TransactionPhase::Reconciliation,
                sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
                    .execute(&mut **self.connection_mut(TransactionPhase::Reconciliation)?),
            )
            .await?;
            for sql in [
                "SET LOCAL lock_timeout = '5s'",
                "SET LOCAL statement_timeout = '60s'",
                "SET LOCAL transaction_timeout = '95s'",
            ] {
                Self::bounded(
                    deadline,
                    TransactionPhase::Reconciliation,
                    sqlx::query(sql)
                        .execute(&mut **self.connection_mut(TransactionPhase::Reconciliation)?),
                )
                .await?;
            }
            Self::bounded(
                lock_deadline,
                TransactionPhase::Reconciliation,
                sqlx::query("SELECT pg_advisory_xact_lock($1)")
                    .bind(GEOREF_ADVISORY_LOCK_KEY)
                    .execute(&mut **self.connection_mut(TransactionPhase::Reconciliation)?),
            )
            .await?;
            let singleton = Self::bounded(
                lock_deadline,
                TransactionPhase::Reconciliation,
                sqlx::query(
                    "SELECT singleton FROM georef_catalog_state WHERE singleton=TRUE FOR UPDATE",
                )
                .fetch_all(&mut **self.connection_mut(TransactionPhase::Reconciliation)?),
            )
            .await?;
            if singleton.len() != 1 {
                return Err(Self::failure(
                    TransactionPhase::Reconciliation,
                    TransactionCause::InvalidPersistedState,
                    "singleton lock did not observe exactly one row",
                ));
            }
            let state = self.load_persisted_state(deadline).await?;
            let observed_geographic_state = state.geographic_state().clone();
            let accepted_snapshots = state
                .catalog()
                .accepted()
                .iter()
                .map(|snapshot| ObservedSnapshot {
                    snapshot_id: snapshot.snapshot_id.clone(),
                    schema_version: snapshot.schema_version,
                    provinces_sha256: snapshot.provinces_sha256.clone(),
                    localities_sha256: snapshot.localities_sha256.clone(),
                    active: snapshot.active,
                })
                .collect();
            let active_snapshot_id = state.catalog().active_snapshot_id().map(str::to_owned);
            let max_admission_sequence = state.max_admission_sequence();
            Ok::<_, TechnicalFailure>(ReconciliationObservation {
                accepted_snapshots,
                active_snapshot_id,
                max_admission_sequence,
                persisted_state_consistent: true,
                rollback_failure: None,
                cleanup_failure: None,
                observed_inventory: Some(state.catalog().inventory().clone()),
                observed_geographic_state: Some(observed_geographic_state),
            })
        }
        .await;
        let rollback_result = if transaction_started {
            Some(match self.connection_mut(TransactionPhase::Rollback) {
                Ok(connection) => Self::bounded(
                    deadline,
                    TransactionPhase::Rollback,
                    sqlx::query("ROLLBACK").execute(&mut **connection),
                )
                .await
                .map(|_| ()),
                Err(failure) => Err(failure),
            })
        } else {
            None
        };
        let connection_result = self.dispose_connection(deadline).await;
        match result {
            Ok(mut observation) => {
                if let Some(Err(failure)) = rollback_result {
                    observation.rollback_failure = Some(failure);
                }
                if let Err(failure) = connection_result {
                    observation.cleanup_failure = Some(failure);
                }
                Ok(observation)
            }
            Err(primary) => Err(ReconciliationFailure {
                primary,
                rollback_failure: rollback_result.and_then(Result::err),
                cleanup_failure: connection_result.err(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SqlxTechnicalDriver;
    use crate::geographic_persistence::PostgresGeographicRepository;
    use crate::georef_admission::LocalityInventory;
    use crate::georef_authorization::test_support as authorization_test_support;
    use crate::georef_transaction::{
        AdmissionResult, CleanupOutcome, GeographicState, TechnicalDriver, TransactionCause,
        TransactionOutcome, TransactionPhase, UncertainCommitEvidence,
    };
    use crate::georef_validation::{parse_manifest, sha256_hex, validate_candidate};
    use sqlx::{PgPool, postgres::PgPoolOptions};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Instant,
    };

    static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

    async fn isolated_database() -> (PgPool, PgPool, String) {
        let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
        let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.clone().database("postgres"))
            .await
            .unwrap();
        let name = format!("bookflow_t0093_{}", uuid::Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE {name}"))
            .execute(&admin)
            .await
            .unwrap();
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options.database(&name))
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        (pool, admin, name)
    }

    async fn cleanup_database(pool: PgPool, admin: PgPool, name: String) {
        pool.close().await;
        sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
            .execute(&admin)
            .await
            .unwrap();
        admin.close().await;
    }

    fn approved_candidate() -> crate::georef_validation::ValidatedCandidate {
        approved_artifact().candidate()
    }

    #[derive(Debug, Clone)]
    struct SnapshotArtifact {
        manifest_bytes: Vec<u8>,
        province_bytes: Vec<u8>,
        locality_bytes: Vec<u8>,
    }

    impl SnapshotArtifact {
        fn candidate(&self) -> crate::georef_validation::ValidatedCandidate {
            validate_candidate(
                parse_manifest(&self.manifest_bytes).unwrap(),
                &self.province_bytes,
                &self.locality_bytes,
            )
            .unwrap()
        }
    }

    fn approved_artifact() -> SnapshotArtifact {
        SnapshotArtifact {
            manifest_bytes: include_bytes!("../data/georef/manifest.json").to_vec(),
            province_bytes: include_bytes!("../data/georef/provinces.json").to_vec(),
            locality_bytes: include_bytes!("../data/georef/localities.json").to_vec(),
        }
    }

    fn alias_artifact(source: &SnapshotArtifact, snapshot_id: &str) -> SnapshotArtifact {
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&source.manifest_bytes).unwrap();
        manifest["snapshot_id"] = serde_json::Value::String(snapshot_id.into());
        SnapshotArtifact {
            manifest_bytes: serde_json::to_vec(&manifest).unwrap(),
            province_bytes: source.province_bytes.clone(),
            locality_bytes: source.locality_bytes.clone(),
        }
    }

    fn modified_artifact(
        snapshot_id: &str,
        mutate: impl FnOnce(&mut Vec<serde_json::Value>, &mut Vec<serde_json::Value>),
    ) -> SnapshotArtifact {
        let mut provinces: Vec<serde_json::Value> =
            serde_json::from_slice(include_bytes!("../data/georef/provinces.json")).unwrap();
        let mut localities: Vec<serde_json::Value> =
            serde_json::from_slice(include_bytes!("../data/georef/localities.json")).unwrap();
        mutate(&mut provinces, &mut localities);
        let province_bytes = serde_json::to_vec(&provinces).unwrap();
        let locality_bytes = serde_json::to_vec(&localities).unwrap();
        let mut manifest: serde_json::Value =
            serde_json::from_slice(include_bytes!("../data/georef/manifest.json")).unwrap();
        manifest["snapshot_id"] = serde_json::Value::String(snapshot_id.into());
        manifest["normalized_sha256"]["provinces_json"] =
            serde_json::Value::String(sha256_hex(&province_bytes));
        manifest["normalized_sha256"]["localities_json"] =
            serde_json::Value::String(sha256_hex(&locality_bytes));
        manifest["record_counts"]["provinces"] = serde_json::json!(provinces.len());
        manifest["record_counts"]["localities"] = serde_json::json!(localities.len());
        let manifest_bytes = serde_json::to_vec(&manifest).unwrap();
        SnapshotArtifact {
            manifest_bytes,
            province_bytes,
            locality_bytes,
        }
    }

    fn candidate_variant(
        snapshot_id: &str,
        mutate: impl FnOnce(&mut Vec<serde_json::Value>, &mut Vec<serde_json::Value>),
    ) -> crate::georef_validation::ValidatedCandidate {
        modified_artifact(snapshot_id, mutate).candidate()
    }

    #[test]
    fn t00911_artifact_alias_and_lifecycle_preconditions_are_deterministic() {
        let baseline = approved_artifact();
        let alias = alias_artifact(&baseline, "t00911-unit-alias");
        let baseline_candidate = baseline.candidate();
        let alias_candidate = alias.candidate();
        assert_eq!(baseline.province_bytes, alias.province_bytes);
        assert_eq!(baseline.locality_bytes, alias.locality_bytes);
        assert_eq!(
            baseline_candidate
                .manifest()
                .normalized_sha256
                .provinces_json,
            alias_candidate.manifest().normalized_sha256.provinces_json
        );
        assert_eq!(
            baseline_candidate
                .manifest()
                .normalized_sha256
                .localities_json,
            alias_candidate.manifest().normalized_sha256.localities_json
        );
        assert_ne!(
            baseline_candidate.manifest().snapshot_id,
            alias_candidate.manifest().snapshot_id
        );

        let modified_artifact = modified_artifact("t00911-unit-modified", |_, localities| {
            localities[0]["name"] = serde_json::Value::String("T009.11 unit change".into());
        });
        let modified = modified_artifact.candidate();
        assert_ne!(
            baseline_candidate
                .manifest()
                .normalized_sha256
                .localities_json,
            modified.manifest().normalized_sha256.localities_json
        );
        let active_alias = alias_artifact(&modified_artifact, "t00911-unit-active-alias");
        let active_alias_candidate = active_alias.candidate();
        assert_eq!(
            modified_artifact.province_bytes,
            active_alias.province_bytes
        );
        assert_eq!(
            modified_artifact.locality_bytes,
            active_alias.locality_bytes
        );
        assert_eq!(
            modified.manifest().normalized_sha256.provinces_json,
            active_alias_candidate
                .manifest()
                .normalized_sha256
                .provinces_json
        );
        assert_eq!(
            modified.manifest().normalized_sha256.localities_json,
            active_alias_candidate
                .manifest()
                .normalized_sha256
                .localities_json
        );
        assert_ne!(
            modified.manifest().snapshot_id,
            active_alias_candidate.manifest().snapshot_id
        );

        let mut localities: Vec<serde_json::Value> =
            serde_json::from_slice(&baseline.locality_bytes).unwrap();
        let province = localities[0]["province_id"].clone();
        let province_count = localities
            .iter()
            .filter(|locality| locality["province_id"] == province)
            .count();
        let provincial_remove = province_count / 5 + 1;
        let global_remove = localities.len() / 5 + 1;
        assert!(global_remove as f64 / localities.len() as f64 > 0.20);
        assert!(provincial_remove as f64 / province_count as f64 > 0.20);

        let retired_id = T00911_RETIRED_ID;
        assert!(
            localities
                .iter()
                .any(|locality| locality["id"] == retired_id)
        );
        let before = localities.len();
        localities.retain(|locality| locality["id"] != retired_id);
        assert_eq!(localities.len(), before - 1);
        assert!(
            !localities
                .iter()
                .any(|locality| locality["id"] == retired_id)
        );
        let observed: Vec<serde_json::Value> =
            serde_json::from_slice(&baseline.locality_bytes).unwrap();
        assert!(observed.iter().any(|locality| locality["id"] == retired_id));

        let active = baseline_candidate
            .localities()
            .iter()
            .find(|locality| locality.id().as_str() == T00911_ACTIVE_REASSIGN_ID)
            .unwrap();
        assert_eq!(active.province_id().as_str(), "14");
        assert_ne!(active.province_id().as_str(), "06");
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct T009State {
        snapshots: Vec<(
            String,
            i32,
            i64,
            String,
            String,
            chrono::DateTime<chrono::Utc>,
        )>,
        active: (Option<String>, Option<chrono::DateTime<chrono::Utc>>),
        provinces: String,
        geography: String,
        profiles: String,
        m6: Vec<(String, String)>,
    }

    async fn state(pool: &PgPool) -> T009State {
        T009State {
            snapshots: sqlx::query_as(
                "SELECT snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256, imported_at FROM georef_snapshots ORDER BY admission_sequence",
            )
            .fetch_all(pool)
            .await
            .unwrap(),
            active: sqlx::query_as(
                "SELECT active_snapshot_id, activated_at FROM georef_catalog_state WHERE singleton=TRUE",
            )
            .fetch_one(pool)
            .await
            .unwrap(),
            provinces: sqlx::query_scalar(
                "SELECT md5(coalesce(string_agg(concat_ws('|', id, name, source, snapshot_id), E'\\n' ORDER BY id), '')) FROM geographic_provinces",
            )
            .fetch_one(pool)
            .await
            .unwrap(),
            geography: sqlx::query_scalar(
                "SELECT md5(coalesce(string_agg(concat_ws('|', id, province_id, name, coalesce(department_id,''), coalesce(department_name,''), category, source, last_seen_snapshot_id, coalesce(retired_in_snapshot_id,''), available::text), E'\\n' ORDER BY id), '')) FROM geographic_localities",
            )
            .fetch_one(pool)
            .await
            .unwrap(),
            profiles: sqlx::query_scalar(
                "SELECT md5(coalesce(string_agg(concat_ws('|', clinic_id::text, coalesce(locality_id,''), coalesce(address_line,''), coalesce(postal_code,''), coalesce(public_phone,''), coalesce(public_email,''), coalesce(website_url,''), coalesce(short_description,'')), E'\\n' ORDER BY clinic_id), '')) FROM clinic_directory_profiles",
            )
            .fetch_one(pool)
            .await
            .unwrap(),
            m6: sqlx::query_as(
                "SELECT kind, row_text FROM (SELECT 'clinic' AS kind, concat_ws('|', id::text, slug, name, timezone, publication_status::text) AS row_text FROM clinics WHERE id IN ('00000000-0000-0000-0000-000000000902','00000000-0000-0000-0000-000000000907') UNION ALL SELECT 'membership', concat_ws('|', clinic_id::text, user_id::text, status::text) FROM clinic_memberships WHERE clinic_id='00000000-0000-0000-0000-000000000902' UNION ALL SELECT 'appointment', concat_ws('|', id::text, clinic_id::text, patient_id::text, professional_id::text, service_id::text, starts_at::text, ends_at::text, status::text) FROM appointments WHERE id='00000000-0000-0000-0000-000000000906' UNION ALL SELECT 'audit', concat_ws('|', actor_user_id::text, clinic_id::text, operation::text, target_type::text, target_id::text, resulting_state::text) FROM clinic_operational_audit WHERE clinic_id='00000000-0000-0000-0000-000000000902') rows ORDER BY kind, row_text",
            )
            .fetch_all(pool)
            .await
            .unwrap(),
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct ExactPersistedState {
        snapshots: serde_json::Value,
        catalog: serde_json::Value,
        provinces: serde_json::Value,
        localities: serde_json::Value,
        profiles: serde_json::Value,
        users: serde_json::Value,
        clinics: serde_json::Value,
        memberships: serde_json::Value,
        membership_roles: serde_json::Value,
        professionals: serde_json::Value,
        services: serde_json::Value,
        patient_profiles: serde_json::Value,
        appointments: serde_json::Value,
        audits: serde_json::Value,
    }

    async fn json_rows(pool: &PgPool, table: &str, order_by: &str) -> serde_json::Value {
        let sql = format!(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM (SELECT * FROM {table} ORDER BY {order_by}) t"
        );
        sqlx::query_scalar(&sql).fetch_one(pool).await.unwrap()
    }

    async fn exact_state(pool: &PgPool) -> ExactPersistedState {
        ExactPersistedState {
            snapshots: json_rows(pool, "georef_snapshots", "admission_sequence").await,
            catalog: json_rows(pool, "georef_catalog_state", "singleton").await,
            provinces: json_rows(pool, "geographic_provinces", "id").await,
            localities: json_rows(pool, "geographic_localities", "id").await,
            profiles: json_rows(pool, "clinic_directory_profiles", "clinic_id").await,
            users: json_rows(pool, "users", "id").await,
            clinics: json_rows(pool, "clinics", "id").await,
            memberships: json_rows(pool, "clinic_memberships", "clinic_id,user_id").await,
            membership_roles: json_rows(pool, "clinic_membership_roles", "clinic_id,user_id,role")
                .await,
            professionals: json_rows(pool, "professionals", "id").await,
            services: json_rows(pool, "services", "id").await,
            patient_profiles: json_rows(pool, "patient_profiles", "user_id").await,
            appointments: json_rows(pool, "appointments", "id").await,
            audits: json_rows(pool, "clinic_operational_audit", "occurred_at,id").await,
        }
    }

    fn permit(
        candidate: &crate::georef_validation::ValidatedCandidate,
        expected_active: Option<&str>,
        expected_sequence: Option<i64>,
    ) -> crate::georef_authorization::DispatchPermit {
        authorization_test_support::issue_test_dispatch_permit_with_catalog_state(
            candidate,
            expected_active,
            "georef-test",
            expected_sequence,
            "test-geographic-state",
        )
    }

    async fn wait_for_activity_pids(pool: &PgPool, pattern: &str, count: usize) -> Vec<i32> {
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        while Instant::now() < deadline {
            let pids: Vec<i32> = sqlx::query_scalar(
                "SELECT pid FROM pg_stat_activity WHERE datname=current_database() AND pid <> pg_backend_pid() AND state='active' AND query LIKE $1 ORDER BY pid",
            )
            .bind(pattern)
            .fetch_all(pool)
            .await
            .unwrap();
            if pids.len() >= count {
                return pids;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        Vec::new()
    }

    async fn activity_snapshot(pool: &PgPool, pid: i32) -> String {
        sqlx::query_scalar::<_, String>(
            "SELECT COALESCE((SELECT jsonb_build_object('pid', pid, 'datname', datname, 'usename', usename, 'state', state, 'wait_event_type', wait_event_type, 'wait_event', wait_event, 'query', query, 'blocking_pids', pg_blocking_pids(pid))::text FROM pg_stat_activity WHERE pid=$1), jsonb_build_object('pid', $1, 'gone', true)::text)",
        )
        .bind(pid)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    const T00911_ACTIVE_REASSIGN_ID: &str = "1402131004";
    const T00911_RETIRED_ID: &str = "06547030";
    const T00913_COMMIT_BARRIER_KEY: i64 = 0x0054_494d_454f_5554;

    async fn seed_m6(pool: &PgPool) {
        let user = uuid::Uuid::from_u128(0x901);
        let clinic = uuid::Uuid::from_u128(0x902);
        let professional = uuid::Uuid::from_u128(0x903);
        let service = uuid::Uuid::from_u128(0x904);
        let patient = uuid::Uuid::from_u128(0x905);
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,'t00911-m6')")
            .bind(user)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,'t00911-m6-patient')")
            .bind(patient)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,'t00911-m6','T009.11 M6','UTC','published')")
            .bind(clinic)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,'t00911-no-profile','T009.11 No Profile','UTC','draft')")
            .bind(uuid::Uuid::from_u128(0x907))
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')",
        )
        .bind(clinic)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner')",
        )
        .bind(clinic)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'T009.11 Professional',true)")
            .bind(professional)
            .bind(clinic)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'T009.11 Service',30,100,true)")
            .bind(service)
            .bind(clinic)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'service_create','service',$3,NULL,'{}')")
            .bind(user)
            .bind(clinic)
            .bind(service)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO patient_profiles(user_id,first_name,last_name) VALUES($1,'M6','Patient')",
        )
        .bind(patient)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO appointments(id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status) VALUES($1,$2,$3,$4,$5,'2027-02-01 09:00:00+00','2027-02-01 09:30:00+00','confirmed')")
            .bind(uuid::Uuid::from_u128(0x906))
            .bind(clinic)
            .bind(patient)
            .bind(professional)
            .bind(service)
            .execute(pool)
            .await
            .unwrap();
    }

    async fn seed_m6_profile(pool: &PgPool, locality_id: &str) {
        sqlx::query(
            "INSERT INTO clinic_directory_profiles(clinic_id,locality_id,address_line) VALUES($1,$2,'M6 address')",
        )
        .bind(uuid::Uuid::from_u128(0x902))
        .bind(locality_id)
        .execute(pool)
        .await
        .unwrap();
    }

    #[test]
    fn sqlstate_classes_preserve_constraint_identity_and_connection_distinctions() {
        assert_eq!(
            SqlxTechnicalDriver::cause_for_sqlstate(
                Some("23505"),
                Some("georef_snapshots_content_identity_unique"),
            ),
            TransactionCause::IdentityConflict
        );
        assert_eq!(
            SqlxTechnicalDriver::cause_for_sqlstate(Some("23505"), Some("unrelated_unique")),
            TransactionCause::ConstraintViolation
        );
        assert_eq!(
            SqlxTechnicalDriver::cause_for_sqlstate(Some("23514"), None),
            TransactionCause::ConstraintViolation
        );
        assert_eq!(
            SqlxTechnicalDriver::cause_for_sqlstate(Some("08006"), None),
            TransactionCause::ConnectionFailure
        );
        assert_eq!(
            SqlxTechnicalDriver::cause_for_sqlstate(Some("25P04"), None),
            TransactionCause::ServerTransactionTimeout
        );
    }

    #[tokio::test]
    async fn cancellation_is_caller_owned_and_observed_by_the_driver() {
        let pool = PgPool::connect_lazy("postgres://invalid.invalid/bookflow").unwrap();
        let driver = SqlxTechnicalDriver::new(pool);
        let handle = driver.cancellation_handle();
        let mut driver = driver;
        assert!(!driver.cancellation_requested().await);
        handle.store(true, Ordering::Release);
        assert!(driver.cancellation_requested().await);
    }

    #[tokio::test]
    async fn single_use_execution_boundary_owns_the_future_and_driver() {
        let pool = PgPool::connect_lazy("postgres://invalid.invalid/bookflow").unwrap();
        let boundary = super::SqlxExecutionBoundary::new(pool);
        let evidence = UncertainCommitEvidence {
            capability_id: "test-capability".into(),
            evidence_id: "test-evidence".into(),
            attempt_id: "test-attempt".into(),
            candidate_identity: crate::georef_transaction::test_support::identity_for_test(),
            pre_attempt_active_snapshot_id: None,
            pre_attempt_max_sequence: None,
            pre_attempt_inventory: LocalityInventory::default(),
            expected_post_admission_inventory: LocalityInventory::default(),
            pre_attempt_geographic_state: GeographicState::default(),
            expected_post_admission_geographic_state: GeographicState::default(),
        };
        let future = boundary.reconcile_once(&evidence);
        drop(future);
    }

    #[tokio::test]
    async fn caller_cancellation_is_bound_to_the_single_use_boundary() {
        let pool = PgPool::connect_lazy("postgres://invalid.invalid/bookflow").unwrap();
        let boundary = super::SqlxExecutionBoundary::new(pool);
        let handle = boundary.cancellation_handle();
        assert!(!handle.load(Ordering::Acquire));
        handle.store(true, Ordering::Release);
        assert!(boundary.cancellation_handle().load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn t009_postgres_initial_admission_and_exact_reimport_noop() {
        let (pool, admin, name) = isolated_database().await;
        let candidate = approved_candidate();
        let initial_permit =
            authorization_test_support::issue_test_dispatch_permit_with_catalog_state(
                &candidate,
                None,
                "georef-test",
                None,
                "test-geographic-state",
            );
        let initial = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate, initial_permit)
            .await
            .unwrap();
        match initial {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.snapshot_id, candidate.manifest().snapshot_id);
                assert_eq!(result.admission_sequence, Some(1));
                assert_eq!(result.counters.candidate_count, 4028);
                assert_eq!(result.counters.inserted, 4028);
                assert_eq!(result.counters.updated, 0);
                assert_eq!(result.counters.retired, 0);
                assert_eq!(result.counters.reactivated, 0);
            }
        }
        let snapshot_count: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_snapshots")
            .fetch_one(&pool)
            .await
            .unwrap();
        let locality_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM geographic_localities WHERE available")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(snapshot_count, 1);
        assert_eq!(locality_count, 4028);

        let persisted_sequence: i64 = sqlx::query_scalar(
            "SELECT admission_sequence FROM georef_snapshots WHERE snapshot_id = $1",
        )
        .bind(&candidate.manifest().snapshot_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let persisted_imported_at: chrono::DateTime<chrono::Utc> =
            sqlx::query_scalar("SELECT imported_at FROM georef_snapshots WHERE snapshot_id = $1")
                .bind(&candidate.manifest().snapshot_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let persisted_activated_at: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
            "SELECT activated_at FROM georef_catalog_state WHERE singleton = TRUE",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let persisted_active_id: String = sqlx::query_scalar(
            "SELECT active_snapshot_id FROM georef_catalog_state WHERE singleton = TRUE",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let persisted_geography: String = sqlx::query_scalar(
            "SELECT md5(coalesce(string_agg(concat_ws('|', id, province_id, name, coalesce(department_id, ''), coalesce(department_name, ''), category, source, last_seen_snapshot_id, coalesce(retired_in_snapshot_id, ''), available::text), E'\\n' ORDER BY id), '')) FROM geographic_localities",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let persisted_profiles: String = sqlx::query_scalar(
            "SELECT md5(coalesce(string_agg(concat_ws('|', clinic_id::text, coalesce(locality_id, ''), coalesce(address_line, ''), coalesce(postal_code, ''), coalesce(public_phone, ''), coalesce(public_email, ''), coalesce(website_url, ''), coalesce(short_description, '')), E'\\n' ORDER BY clinic_id), '')) FROM clinic_directory_profiles",
        )
        .fetch_one(&pool)
        .await
        .unwrap();

        let noop_permit = authorization_test_support::issue_test_dispatch_permit_with_catalog_state(
            &candidate,
            Some(&candidate.manifest().snapshot_id),
            "georef-test",
            Some(1),
            "test-geographic-state",
        );
        let noop = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate, noop_permit)
            .await
            .unwrap();
        match noop {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.snapshot_id, candidate.manifest().snapshot_id);
                assert_eq!(result.admission_sequence, None);
                assert_eq!(result.counters, Default::default());
                assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
            }
        }
        let snapshot_count_after_noop: i64 =
            sqlx::query_scalar("SELECT count(*) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap();
        let sequence_after_noop: i64 = sqlx::query_scalar(
            "SELECT admission_sequence FROM georef_snapshots WHERE snapshot_id = $1",
        )
        .bind(&candidate.manifest().snapshot_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let imported_after_noop: chrono::DateTime<chrono::Utc> =
            sqlx::query_scalar("SELECT imported_at FROM georef_snapshots WHERE snapshot_id = $1")
                .bind(&candidate.manifest().snapshot_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let activated_after_noop: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
            "SELECT activated_at FROM georef_catalog_state WHERE singleton = TRUE",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let active_id_after_noop: String = sqlx::query_scalar(
            "SELECT active_snapshot_id FROM georef_catalog_state WHERE singleton = TRUE",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let geography_after_noop: String = sqlx::query_scalar(
            "SELECT md5(coalesce(string_agg(concat_ws('|', id, province_id, name, coalesce(department_id, ''), coalesce(department_name, ''), category, source, last_seen_snapshot_id, coalesce(retired_in_snapshot_id, ''), available::text), E'\\n' ORDER BY id), '')) FROM geographic_localities",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let profiles_after_noop: String = sqlx::query_scalar(
            "SELECT md5(coalesce(string_agg(concat_ws('|', clinic_id::text, coalesce(locality_id, ''), coalesce(address_line, ''), coalesce(postal_code, ''), coalesce(public_phone, ''), coalesce(public_email, ''), coalesce(website_url, ''), coalesce(short_description, '')), E'\\n' ORDER BY clinic_id), '')) FROM clinic_directory_profiles",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(snapshot_count_after_noop, 1);
        assert_eq!(sequence_after_noop, persisted_sequence);
        assert_eq!(sequence_after_noop, 1);
        assert_eq!(imported_after_noop, persisted_imported_at);
        assert_eq!(activated_after_noop, persisted_activated_at);
        assert_eq!(active_id_after_noop, persisted_active_id);
        assert_eq!(geography_after_noop, persisted_geography);
        assert_eq!(profiles_after_noop, persisted_profiles);
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00911_postgres_modified_rejections_retirement_profiles_and_m6() {
        let (pool, admin, name) = isolated_database().await;
        seed_m6(&pool).await;
        let baseline_artifact = approved_artifact();
        let baseline = baseline_artifact.candidate();
        let baseline_id = baseline.manifest().snapshot_id.clone();
        let retired = baseline
            .localities()
            .iter()
            .find(|locality| locality.id().as_str() == T00911_RETIRED_ID)
            .expect("official retirement locality exists in approved baseline");
        let retired_id = retired.id().as_str().to_owned();
        let retired_province = retired.province_id().as_str().to_owned();
        assert_ne!(retired_province, "14");
        assert!(baseline.localities().iter().any(|locality| {
            locality.id().as_str() == T00911_ACTIVE_REASSIGN_ID
                && locality.province_id().as_str() == "14"
        }));
        let modified = candidate_variant("t00911-modified", |_, localities| {
            let locality = localities
                .iter_mut()
                .find(|locality| locality["id"] == T00911_ACTIVE_REASSIGN_ID)
                .expect("modified snapshot locality exists");
            locality["name"] = serde_json::Value::String("T009.11 modified".into());
        });
        let m6_before = state(&pool).await.m6;
        let initial = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&baseline, permit(&baseline, None, None))
            .await
            .unwrap();
        let initial_counters = match initial {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.admission_sequence, Some(1));
                assert_eq!(result.counters.candidate_count, 4028);
                assert_eq!(result.counters.inserted, 4028);
                result.counters
            }
        };
        assert_eq!(initial_counters.retired, 0);
        assert_eq!(state(&pool).await.m6, m6_before);
        seed_m6_profile(&pool, &retired_id).await;
        let m6_with_profile = state(&pool).await;
        let repository = PostgresGeographicRepository::new(pool.clone());
        let profile_before_retirement = repository
            .get_profile(uuid::Uuid::from_u128(0x902))
            .await
            .unwrap()
            .expect("profile before retirement");
        assert_eq!(
            profile_before_retirement.locality_id().unwrap().as_str(),
            retired_id
        );

        let modified_result = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&modified, permit(&modified, Some(&baseline_id), Some(1)))
            .await
            .unwrap();
        match modified_result {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.admission_sequence, Some(2));
                assert_eq!(result.counters.candidate_count, 4028);
                assert_eq!(result.counters.updated, 1);
                assert_eq!(result.counters.inserted, 0);
                assert_eq!(result.counters.retired, 0);
                assert_eq!(result.counters.reactivated, 0);
            }
        }
        assert_eq!(state(&pool).await.m6, m6_with_profile.m6);
        assert_eq!(state(&pool).await.profiles, m6_with_profile.profiles);
        eprintln!("T00911_GROUP=baseline_modified_m6 PASS");

        let rejection_cases = [
            (
                "same-id-conflict",
                candidate_variant(&baseline_id, |_, localities| {
                    localities[0]["name"] = serde_json::Value::String("conflict".into());
                }),
                TransactionCause::SnapshotIdentityConflict,
            ),
            (
                "content-alias",
                alias_artifact(&baseline_artifact, "t00911-alias").candidate(),
                TransactionCause::ContentAlias,
            ),
            (
                "historical-replay",
                baseline.clone(),
                TransactionCause::HistoricalReplay,
            ),
            (
                "stale-cas",
                candidate_variant("t00911-stale", |_, localities| {
                    localities[1]["name"] = serde_json::Value::String("stale candidate".into());
                }),
                TransactionCause::StaleCas,
            ),
        ];
        let alias = &rejection_cases[1].1;
        assert_eq!(
            alias.manifest().normalized_sha256.provinces_json,
            baseline.manifest().normalized_sha256.provinces_json,
            "alias must preserve exact province artifact hash"
        );
        assert_eq!(
            alias.manifest().normalized_sha256.localities_json,
            baseline.manifest().normalized_sha256.localities_json,
            "alias must preserve exact locality artifact hash"
        );
        for (label, candidate, expected) in rejection_cases {
            let before = state(&pool).await;
            let error = super::SqlxExecutionBoundary::new(pool.clone())
                .admit_once(&candidate, permit(&candidate, Some(&baseline_id), Some(1)))
                .await
                .expect_err(label);
            assert_eq!(error.cause, expected, "{label}: {error:?}");
            assert_eq!(error.outcome, TransactionOutcome::RolledBack);
            assert_eq!(
                state(&pool).await,
                before,
                "{label} changed persisted state"
            );
        }
        eprintln!("T00911_GROUP=identity_alias_replay_cas_rejections PASS");

        let global_missing = candidate_variant("t00911-global-missing", |_, localities| {
            localities.truncate(3200);
        });
        let before_global_missing = state(&pool).await;
        let completeness = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &global_missing,
                permit(&global_missing, Some("t00911-modified"), Some(2)),
            )
            .await
            .expect_err("global completeness rejection");
        assert_eq!(completeness.cause, TransactionCause::CompletenessReduction);
        assert_eq!(completeness.outcome, TransactionOutcome::RolledBack);
        assert_eq!(state(&pool).await, before_global_missing);
        let provincial_count = baseline
            .localities()
            .iter()
            .filter(|locality| locality.province_id().as_str() == retired_province)
            .count();
        let provincial_remove = provincial_count / 5 + 1;
        assert!(provincial_remove > provincial_count / 5);
        let provincial_missing = candidate_variant("t00911-provincial-missing", |_, localities| {
            let mut removed = 0;
            localities.retain(|locality| {
                if locality["province_id"] == retired_province && removed < provincial_remove {
                    removed += 1;
                    false
                } else {
                    true
                }
            });
        });
        let before_provincial_missing = state(&pool).await;
        let completeness = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &provincial_missing,
                permit(&provincial_missing, Some("t00911-modified"), Some(2)),
            )
            .await
            .expect_err("provincial completeness rejection");
        assert_eq!(completeness.cause, TransactionCause::CompletenessReduction);
        assert_eq!(completeness.outcome, TransactionOutcome::RolledBack);
        assert_eq!(state(&pool).await, before_provincial_missing);
        eprintln!("T00911_GROUP=empty_validation_and_completeness_rejections PASS");

        let empty_localities = {
            let mut manifest: serde_json::Value =
                serde_json::from_slice(include_bytes!("../data/georef/manifest.json")).unwrap();
            manifest["snapshot_id"] = serde_json::Value::String("t00911-empty".into());
            manifest["record_counts"]["localities"] = serde_json::json!(0);
            let provinces = include_bytes!("../data/georef/provinces.json").to_vec();
            let empty = b"[]".to_vec();
            manifest["normalized_sha256"]["provinces_json"] =
                serde_json::Value::String(sha256_hex(&provinces));
            manifest["normalized_sha256"]["localities_json"] =
                serde_json::Value::String(sha256_hex(&empty));
            validate_candidate(
                parse_manifest(&serde_json::to_vec(&manifest).unwrap()).unwrap(),
                &provinces,
                &empty,
            )
        };
        assert!(matches!(
            empty_localities,
            Err(crate::georef_validation::CandidateValidationError::EmptyLocalities)
        ));
        assert_eq!(state(&pool).await, before_global_missing);

        let retirement_candidate = candidate_variant("t00911-retirement", |_, localities| {
            let before = localities.len();
            localities.retain(|locality| locality["id"] != T00911_RETIRED_ID);
            assert_eq!(localities.len(), before - 1);
        });
        let retirement = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &retirement_candidate,
                permit(&retirement_candidate, Some("t00911-modified"), Some(2)),
            )
            .await
            .unwrap();
        match retirement {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.admission_sequence, Some(3));
                assert_eq!(result.counters.candidate_count, 4027);
                assert_eq!(result.counters.retired, 1);
                assert_eq!(result.counters.observed_retired, 0);
            }
        }
        let retired: (bool, Option<String>, String) = sqlx::query_as(
            "SELECT available, retired_in_snapshot_id, last_seen_snapshot_id FROM geographic_localities WHERE id=$1",
        )
        .bind(&retired_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            retired,
            (
                false,
                Some("t00911-retirement".into()),
                "t00911-modified".into()
            )
        );

        let observed = candidate_variant("t00911-observed", |_, localities| {
            let locality = localities
                .iter_mut()
                .find(|locality| locality["id"] == T00911_ACTIVE_REASSIGN_ID)
                .expect("observed snapshot locality exists");
            locality["name"] = serde_json::Value::String("T009.11 observed".into());
        });
        let observed_result = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &observed,
                permit(&observed, Some("t00911-retirement"), Some(3)),
            )
            .await
            .unwrap();
        match observed_result {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.admission_sequence, Some(4));
                assert_eq!(result.counters.observed_retired, 1);
                assert_eq!(result.counters.retired, 0);
            }
        }
        let observed_last_seen: String = sqlx::query_scalar(
            "SELECT last_seen_snapshot_id FROM geographic_localities WHERE id=$1",
        )
        .bind(&retired_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(observed_last_seen, "t00911-observed");
        eprintln!("T00911_GROUP=retirement_and_observation PASS");

        let reassignment = candidate_variant("t00911-active-reassignment", |_, localities| {
            let locality = localities
                .iter_mut()
                .find(|locality| locality["id"] == T00911_ACTIVE_REASSIGN_ID)
                .expect("active reassignment locality exists");
            locality["province_id"] = serde_json::Value::String("06".into());
        });
        let before_reassignment = state(&pool).await;
        let error = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &reassignment,
                permit(&reassignment, Some("t00911-observed"), Some(4)),
            )
            .await
            .expect_err("active locality reassignment");
        assert_eq!(error.cause, TransactionCause::ProvinceReassignment);
        assert_eq!(state(&pool).await, before_reassignment);

        let retired_reassignment =
            candidate_variant("t00911-retired-reassignment", |_, localities| {
                let locality = localities
                    .iter_mut()
                    .find(|locality| locality["id"] == T00911_RETIRED_ID)
                    .expect("retired reassignment locality exists");
                locality["province_id"] = serde_json::Value::String("14".into());
            });
        let before_retired_reassignment = state(&pool).await;
        let error = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &retired_reassignment,
                permit(&retired_reassignment, Some("t00911-observed"), Some(4)),
            )
            .await
            .expect_err("retired locality reassignment");
        assert_eq!(error.cause, TransactionCause::ProvinceReassignment);
        assert_eq!(state(&pool).await, before_retired_reassignment);

        assert!(
            repository
                .get_profile(uuid::Uuid::from_u128(0x907))
                .await
                .unwrap()
                .is_none()
        );
        let retired_profile = repository
            .get_profile(uuid::Uuid::from_u128(0x902))
            .await
            .unwrap()
            .expect("retired locality profile");
        assert_eq!(retired_profile.locality_id().unwrap().as_str(), retired_id);
        assert_eq!(
            retired_profile.locality_id().unwrap().as_str(),
            profile_before_retirement.locality_id().unwrap().as_str()
        );
        let province = crate::geographic::ProvinceId::try_new(&retired_province).unwrap();
        let available = repository
            .list_localities_by_province(&province)
            .await
            .unwrap();
        assert!(
            available
                .iter()
                .all(|locality| locality.id().as_str() != retired_id)
        );
        assert_eq!(state(&pool).await.m6, m6_before);
        assert_eq!(state(&pool).await.profiles, m6_with_profile.profiles);
        eprintln!("T00911_GROUP=reassignment_profiles_availability_m6 PASS");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_active_content_alias_rejects_without_state_change() {
        let (pool, admin, name) = isolated_database().await;
        let baseline_artifact = approved_artifact();
        let baseline = baseline_artifact.candidate();
        let modified_artifact = modified_artifact("t00912-active-modified", |_, localities| {
            localities[0]["name"] = serde_json::Value::String("T009.12 active change".into());
        });
        let modified = modified_artifact.candidate();
        super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&baseline, permit(&baseline, None, None))
            .await
            .unwrap();
        super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &modified,
                permit(&modified, Some(&baseline.manifest().snapshot_id), Some(1)),
            )
            .await
            .unwrap();
        let active_alias = alias_artifact(&modified_artifact, "t00912-active-alias").candidate();
        assert_eq!(
            active_alias.manifest().normalized_sha256.localities_json,
            modified.manifest().normalized_sha256.localities_json
        );
        let before = state(&pool).await;
        let error = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &active_alias,
                permit(
                    &active_alias,
                    Some(&modified.manifest().snapshot_id),
                    Some(2),
                ),
            )
            .await
            .expect_err("active content alias");
        assert_eq!(error.cause, TransactionCause::ContentAlias);
        assert_eq!(error.outcome, TransactionOutcome::RolledBack);
        assert_eq!(state(&pool).await, before);
        eprintln!("T00912_GROUP=active_content_alias PASS");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_rollback_observes_geography_write_before_failure() {
        let (pool, admin, name) = isolated_database().await;
        seed_m6(&pool).await;
        let m6_before = state(&pool).await.m6;
        sqlx::query("CREATE FUNCTION t00912_fail_after_locality() RETURNS trigger LANGUAGE plpgsql AS $$ DECLARE observed integer; BEGIN IF current_setting('t00912.first_locality_seen', true) IS NULL THEN PERFORM set_config('t00912.first_locality_seen', '1', true); RETURN NEW; END IF; SELECT count(*) INTO observed FROM geographic_localities WHERE id <> NEW.id; IF observed < 1 THEN RAISE EXCEPTION 'T00912_PRECONDITION_UNSATISFIED' USING ERRCODE='23514'; END IF; RAISE EXCEPTION 'T00912_PRECEDING_LOCALITY_WRITE_VISIBLE' USING ERRCODE='23514', DETAIL=format('observed_locality_rows=%s', observed); END; $$")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE TRIGGER t00912_fail_after_locality_trigger AFTER INSERT ON geographic_localities FOR EACH ROW EXECUTE FUNCTION t00912_fail_after_locality()")
            .execute(&pool)
            .await
            .unwrap();
        let candidate = approved_candidate();
        let error = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate, permit(&candidate, None, None))
            .await
            .expect_err("post-geography trigger must fail");
        assert_eq!(error.cause, TransactionCause::ConstraintViolation);
        assert_eq!(error.phase, TransactionPhase::LocalityPersistence);
        assert_eq!(error.outcome, TransactionOutcome::RolledBack);
        assert_eq!(
            error.sqlstate.as_ref().map(|state| state.code()),
            Some("23514")
        );
        assert!(
            error
                .primary_failure
                .unwrap()
                .detail
                .contains("T00912_PRECEDING_LOCALITY_WRITE_VISIBLE")
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM geographic_provinces")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM geographic_localities")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        assert_eq!(state(&pool).await.m6, m6_before);
        eprintln!("T00912_GROUP=rollback_after_geography_write PASS");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_transaction_settings_are_observed_at_runtime() {
        let (pool, admin, name) = isolated_database().await;
        sqlx::query("CREATE FUNCTION t00912_capture_settings() RETURNS trigger LANGUAGE plpgsql AS $$ DECLARE lock_ms bigint; statement_ms bigint; transaction_ms bigint; BEGIN SELECT setting::bigint INTO lock_ms FROM pg_settings WHERE name='lock_timeout'; SELECT setting::bigint INTO statement_ms FROM pg_settings WHERE name='statement_timeout'; SELECT setting::bigint INTO transaction_ms FROM pg_settings WHERE name='transaction_timeout'; RAISE EXCEPTION 'T00912_SETTINGS lock_timeout_ms=%s;statement_timeout_ms=%s;transaction_timeout_ms=%s', lock_ms, statement_ms, transaction_ms USING ERRCODE='23514'; END; $$")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE TRIGGER t00912_capture_settings_trigger BEFORE INSERT ON geographic_provinces FOR EACH ROW EXECUTE FUNCTION t00912_capture_settings()")
            .execute(&pool)
            .await
            .unwrap();
        let candidate = approved_candidate();
        let error = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate, permit(&candidate, None, None))
            .await
            .expect_err("settings trigger must stop the test admission");
        assert_eq!(error.phase, TransactionPhase::ProvincePersistence);
        assert_eq!(
            error.sqlstate.as_ref().map(|state| state.code()),
            Some("23514")
        );
        let detail = error.primary_failure.unwrap().detail;
        assert!(detail.contains("T00912_SETTINGS"));
        assert!(detail.contains("lock_timeout_ms=5000"));
        assert!(detail.contains("statement_timeout_ms=60000"));
        assert!(detail.contains("transaction_timeout_ms=95000"));
        eprintln!("T00912_GROUP=transaction_settings_runtime_inspection PASS");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_statement_and_server_timeout_sqlstates_are_distinct() {
        let (pool, admin, name) = isolated_database().await;
        let mut statement_connection = pool.acquire().await.unwrap();
        sqlx::query("SET statement_timeout='50ms'")
            .execute(&mut *statement_connection)
            .await
            .unwrap();
        let statement_error = sqlx::query("SELECT pg_sleep(1)")
            .execute(&mut *statement_connection)
            .await
            .expect_err("statement timeout must fire");
        let statement_code = statement_error
            .as_database_error()
            .and_then(|error| error.code())
            .map(|code| code.to_string());
        assert_eq!(statement_code.as_deref(), Some("57014"));
        let _ = statement_connection.close().await;

        let mut transaction_connection = pool.acquire().await.unwrap();
        sqlx::query("BEGIN")
            .execute(&mut *transaction_connection)
            .await
            .unwrap();
        sqlx::query("SET LOCAL transaction_timeout='50ms'")
            .execute(&mut *transaction_connection)
            .await
            .unwrap();
        let transaction_error = sqlx::query("SELECT pg_sleep(1)")
            .execute(&mut *transaction_connection)
            .await
            .expect_err("server transaction timeout must fire");
        let transaction_code = transaction_error
            .as_database_error()
            .and_then(|error| error.code())
            .map(|code| code.to_string());
        assert_eq!(transaction_code.as_deref(), Some("25P04"));
        let _ = transaction_connection.close().await;
        let mut fresh_connection = pool.acquire().await.unwrap();
        let fresh_value: i32 = sqlx::query_scalar("SELECT 1")
            .fetch_one(&mut *fresh_connection)
            .await
            .unwrap();
        assert_eq!(fresh_value, 1);
        let _ = fresh_connection.close().await;
        eprintln!("T00912_GROUP=statement_and_server_timeout_sqlstates PASS");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_pre_dispatch_cancellation_is_bounded() {
        let (pool, admin, name) = isolated_database().await;
        let candidate = approved_candidate();
        let cancellation = Arc::new(AtomicBool::new(true));
        let error = super::SqlxExecutionBoundary::new_with_cancellation(pool.clone(), cancellation)
            .admit_once(&candidate, permit(&candidate, None, None))
            .await
            .expect_err("pre-dispatch cancellation must stop the boundary");
        assert_eq!(error.cause, TransactionCause::Cancellation);
        assert_eq!(error.outcome, TransactionOutcome::NotStarted);
        assert_eq!(error.phase, TransactionPhase::CandidateBinding);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        eprintln!("T00912_GROUP=pre_dispatch_cancellation PASS");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_overlapping_identical_new_admissions_are_one_admission_one_noop() {
        let (pool, admin, name) = isolated_database().await;
        let baseline = approved_candidate();
        super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&baseline, permit(&baseline, None, None))
            .await
            .unwrap();
        let candidate = candidate_variant("t00912-identical-new", |_, localities| {
            localities[0]["name"] = serde_json::Value::String("identical new content".into());
        });
        let expected_active = baseline.manifest().snapshot_id.clone();
        let mut control = pool.acquire().await.unwrap();
        sqlx::query("BEGIN").execute(&mut *control).await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(super::GEOREF_ADVISORY_LOCK_KEY)
            .execute(&mut *control)
            .await
            .unwrap();
        let pool_a = pool.clone();
        let candidate_a = candidate.clone();
        let active_a = expected_active.clone();
        let task_a = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new(pool_a)
                .admit_once(&candidate_a, permit(&candidate_a, Some(&active_a), Some(1)))
                .await
        });
        let pool_b = pool.clone();
        let candidate_b = candidate.clone();
        let active_b = expected_active.clone();
        let task_b = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new(pool_b)
                .admit_once(&candidate_b, permit(&candidate_b, Some(&active_b), Some(1)))
                .await
        });
        let pids = wait_for_activity_pids(&pool, "%pg_advisory_xact_lock%", 2).await;
        assert!(
            pids.len() >= 2,
            "two transaction PIDs were not observed: {pids:?}"
        );
        sqlx::query("COMMIT").execute(&mut *control).await.unwrap();
        drop(control);
        let (result_a, result_b) =
            tokio::time::timeout(std::time::Duration::from_secs(15), async {
                (task_a.await.unwrap(), task_b.await.unwrap())
            })
            .await
            .unwrap();
        let mut admitted = 0;
        let mut noop = 0;
        for result in [result_a, result_b] {
            match result.unwrap() {
                AdmissionResult::Confirmed(result) if result.admission_sequence == Some(2) => {
                    admitted += 1;
                    assert_eq!(result.counters.updated, 1);
                    assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
                }
                AdmissionResult::Confirmed(result) => {
                    noop += 1;
                    assert_eq!(result.admission_sequence, None);
                    assert_eq!(result.counters, Default::default());
                    assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
                }
            }
        }
        assert_eq!((admitted, noop), (1, 1));
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap(),
            2
        );
        assert_eq!(state(&pool).await.snapshots.len(), 2);
        eprintln!("T00912_GROUP=overlap_identical_new_one_admission_one_noop PASS pids={pids:?}");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_inflight_cancellation_waiting_on_row_lock_rolls_back() {
        let (pool, admin, name) = isolated_database().await;
        let candidate = approved_candidate();
        let before = state(&pool).await;
        let mut control = pool.acquire().await.unwrap();
        sqlx::query("BEGIN").execute(&mut *control).await.unwrap();
        sqlx::query("SELECT singleton FROM georef_catalog_state WHERE singleton=TRUE FOR UPDATE")
            .fetch_one(&mut *control)
            .await
            .unwrap();
        let cancellation = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancellation);
        let pool_task = pool.clone();
        let task = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new_with_cancellation(pool_task, cancellation)
                .admit_once(&candidate, permit(&candidate, None, None))
                .await
        });
        let pids = wait_for_activity_pids(&pool, "%georef_catalog_state%FOR UPDATE%", 1).await;
        assert_eq!(pids.len(), 1, "row-lock wait was not observed: {pids:?}");
        signal.store(true, Ordering::Release);
        sqlx::query("COMMIT").execute(&mut *control).await.unwrap();
        drop(control);
        let error = tokio::time::timeout(std::time::Duration::from_secs(15), task)
            .await
            .unwrap()
            .unwrap()
            .expect_err("in-flight cancellation must stop at the next checkpoint");
        assert_eq!(error.cause, TransactionCause::Cancellation);
        assert_eq!(error.phase, TransactionPhase::PersistedStateLoad);
        assert_eq!(error.outcome, TransactionOutcome::RolledBack);
        assert_eq!(state(&pool).await, before);
        eprintln!("T00912_GROUP=inflight_cancellation_row_lock_barrier PASS pids={pids:?}");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_real_application_deadline_during_delayed_writes() {
        let (pool, admin, name) = isolated_database().await;
        let before = state(&pool).await;
        sqlx::query("CREATE FUNCTION t00912_delay_each_locality() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_sleep(0.03); RETURN NEW; END; $$")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE TRIGGER t00912_delay_each_locality_trigger BEFORE INSERT ON geographic_localities FOR EACH ROW EXECUTE FUNCTION t00912_delay_each_locality()")
            .execute(&pool)
            .await
            .unwrap();
        let candidate = approved_candidate();
        let started = Instant::now();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(125),
            super::SqlxExecutionBoundary::new(pool.clone())
                .admit_once(&candidate, permit(&candidate, None, None)),
        )
        .await
        .expect("application deadline and cleanup exceeded outer watchdog")
        .expect_err("delayed cumulative writes must exceed application deadline");
        let elapsed = started.elapsed();
        assert_eq!(result.cause, TransactionCause::ApplicationDeadline);
        assert_eq!(result.phase, TransactionPhase::LocalityPersistence);
        assert_eq!(result.outcome, TransactionOutcome::RolledBack);
        assert!(elapsed >= std::time::Duration::from_secs(85));
        assert!(elapsed < std::time::Duration::from_secs(125));
        assert_eq!(state(&pool).await, before);
        let mut fresh = pool.acquire().await.unwrap();
        let _: i32 = sqlx::query_scalar("SELECT 1")
            .fetch_one(&mut *fresh)
            .await
            .unwrap();
        fresh.close().await.unwrap();
        eprintln!(
            "T00912_GROUP=real_application_deadline PASS elapsed_ms={}",
            elapsed.as_millis()
        );
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_overlapping_identical_candidates_are_one_admission_one_noop() {
        let (pool, admin, name) = isolated_database().await;
        let baseline = approved_candidate();
        super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&baseline, permit(&baseline, None, None))
            .await
            .unwrap();
        let mut control = pool.acquire().await.unwrap();
        sqlx::query("BEGIN").execute(&mut *control).await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(super::GEOREF_ADVISORY_LOCK_KEY)
            .execute(&mut *control)
            .await
            .unwrap();
        let pool_a = pool.clone();
        let candidate_a = baseline.clone();
        let task_a = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new(pool_a.clone())
                .admit_once(
                    &candidate_a,
                    permit(
                        &candidate_a,
                        Some(&candidate_a.manifest().snapshot_id),
                        Some(1),
                    ),
                )
                .await
        });
        let pool_b = pool.clone();
        let candidate_b = baseline.clone();
        let task_b = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new(pool_b.clone())
                .admit_once(
                    &candidate_b,
                    permit(
                        &candidate_b,
                        Some(&candidate_b.manifest().snapshot_id),
                        Some(1),
                    ),
                )
                .await
        });
        let pids = wait_for_activity_pids(&pool, "%pg_advisory_xact_lock%", 2).await;
        assert!(
            pids.len() >= 2,
            "two transaction PIDs were not observed: {pids:?}"
        );
        sqlx::query("COMMIT").execute(&mut *control).await.unwrap();
        drop(control);
        let (result_a, result_b) =
            tokio::time::timeout(std::time::Duration::from_secs(15), async {
                (task_a.await.unwrap(), task_b.await.unwrap())
            })
            .await
            .unwrap();
        for result in [result_a, result_b] {
            let result = result.unwrap();
            match result {
                AdmissionResult::Confirmed(result) => {
                    assert_eq!(result.admission_sequence, None);
                    assert_eq!(result.counters, Default::default());
                    assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
                }
            }
        }
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1
        );
        eprintln!("T00912_GROUP=overlap_identical_one_admission_one_noop PASS pids={pids:?}");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_overlapping_candidates_are_one_admission_one_stale_cas() {
        let (pool, admin, name) = isolated_database().await;
        let baseline = approved_candidate();
        super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&baseline, permit(&baseline, None, None))
            .await
            .unwrap();
        let candidate_a = candidate_variant("t00912-overlap-a", |_, localities| {
            localities[0]["name"] = serde_json::Value::String("overlap A".into());
        });
        let candidate_b = candidate_variant("t00912-overlap-b", |_, localities| {
            localities[1]["name"] = serde_json::Value::String("overlap B".into());
        });
        let expected_active = baseline.manifest().snapshot_id.clone();
        let mut control = pool.acquire().await.unwrap();
        sqlx::query("BEGIN").execute(&mut *control).await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(super::GEOREF_ADVISORY_LOCK_KEY)
            .execute(&mut *control)
            .await
            .unwrap();
        let pool_a = pool.clone();
        let expected_active_a = expected_active.clone();
        let task_a = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new(pool_a.clone())
                .admit_once(
                    &candidate_a,
                    permit(&candidate_a, Some(&expected_active_a), Some(1)),
                )
                .await
        });
        let pool_b = pool.clone();
        let expected_active_b = expected_active;
        let task_b = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new(pool_b.clone())
                .admit_once(
                    &candidate_b,
                    permit(&candidate_b, Some(&expected_active_b), Some(1)),
                )
                .await
        });
        let pids = wait_for_activity_pids(&pool, "%pg_advisory_xact_lock%", 2).await;
        assert!(
            pids.len() >= 2,
            "two transaction PIDs were not observed: {pids:?}"
        );
        sqlx::query("COMMIT").execute(&mut *control).await.unwrap();
        drop(control);
        let (result_a, result_b) =
            tokio::time::timeout(std::time::Duration::from_secs(15), async {
                (task_a.await.unwrap(), task_b.await.unwrap())
            })
            .await
            .unwrap();
        let mut confirmed = 0;
        let mut stale = 0;
        for result in [result_a, result_b] {
            match result {
                Ok(AdmissionResult::Confirmed(result)) => {
                    confirmed += 1;
                    assert_eq!(result.admission_sequence, Some(2));
                    assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
                }
                Err(error) => {
                    stale += 1;
                    assert_eq!(error.cause, TransactionCause::StaleCas);
                    assert_eq!(error.outcome, TransactionOutcome::RolledBack);
                }
            }
        }
        assert_eq!((confirmed, stale), (1, 1));
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap(),
            2
        );
        eprintln!("T00912_GROUP=overlap_conflict_one_admission_one_stale PASS pids={pids:?}");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00912_postgres_singleton_row_lock_contention_is_classified() {
        let (pool, admin, name) = isolated_database().await;
        let candidate = approved_candidate();
        let mut control = pool.acquire().await.unwrap();
        sqlx::query("BEGIN").execute(&mut *control).await.unwrap();
        sqlx::query("SELECT singleton FROM georef_catalog_state WHERE singleton=TRUE FOR UPDATE")
            .fetch_one(&mut *control)
            .await
            .unwrap();
        let started = Instant::now();
        let pool_task = pool.clone();
        let task = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new(pool_task.clone())
                .admit_once(&candidate, permit(&candidate, None, None))
                .await
        });
        let pids = wait_for_activity_pids(&pool, "%georef_catalog_state%FOR UPDATE%", 1).await;
        assert_eq!(
            pids.len(),
            1,
            "singleton lock waiter was not observed: {pids:?}"
        );
        let blocked: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_locks WHERE NOT granted")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(blocked >= 1, "no PostgreSQL lock wait was observed");
        let error = tokio::time::timeout(std::time::Duration::from_secs(10), task)
            .await
            .unwrap()
            .unwrap()
            .expect_err("singleton row lock must time out");
        let elapsed = started.elapsed();
        assert!(elapsed >= std::time::Duration::from_secs(4));
        assert_eq!(error.cause, TransactionCause::LockTimeout);
        assert_eq!(error.phase, TransactionPhase::SingletonRowLock);
        assert_eq!(
            error.sqlstate.as_ref().map(|state| state.code()),
            Some("55P03")
        );
        assert_eq!(error.outcome, TransactionOutcome::RolledBack);
        sqlx::query("ROLLBACK")
            .execute(&mut *control)
            .await
            .unwrap();
        drop(control);
        eprintln!(
            "T00912_GROUP=singleton_row_lock_timeout PASS elapsed_ms={} pid={:?}",
            elapsed.as_millis(),
            pids
        );
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t009_postgres_rolls_back_after_snapshot_write_begins() {
        let (pool, admin, name) = isolated_database().await;
        let candidate = approved_candidate();
        sqlx::query(
            "CREATE FUNCTION t009_fail_geography() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 't009 controlled rollback' USING ERRCODE = '23514'; END; $$",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "CREATE TRIGGER t009_fail_geography_trigger BEFORE INSERT ON geographic_provinces FOR EACH ROW EXECUTE FUNCTION t009_fail_geography()",
        )
        .execute(&pool)
        .await
        .unwrap();
        let permit = authorization_test_support::issue_test_dispatch_permit_with_catalog_state(
            &candidate,
            None,
            "georef-test",
            None,
            "test-geographic-state",
        );
        let error = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate, permit)
            .await
            .expect_err("controlled province trigger must fail the admission");
        assert_eq!(error.cause, TransactionCause::ConstraintViolation);
        assert_eq!(error.outcome, TransactionOutcome::RolledBack);
        assert_eq!(
            error.sqlstate.as_ref().map(|state| state.code()),
            Some("23514")
        );
        let snapshot_count: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_snapshots")
            .fetch_one(&pool)
            .await
            .unwrap();
        let province_count: i64 = sqlx::query_scalar("SELECT count(*) FROM geographic_provinces")
            .fetch_one(&pool)
            .await
            .unwrap();
        let locality_count: i64 = sqlx::query_scalar("SELECT count(*) FROM geographic_localities")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(snapshot_count, 0);
        assert_eq!(province_count, 0);
        assert_eq!(locality_count, 0);
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t009_postgres_lock_timeout_is_classified_and_rolled_back() {
        let (pool, admin, name) = isolated_database().await;
        let candidate = approved_candidate();
        let mut control = pool.acquire().await.unwrap();
        sqlx::query("BEGIN").execute(&mut *control).await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(super::GEOREF_ADVISORY_LOCK_KEY)
            .execute(&mut *control)
            .await
            .unwrap();
        let permit = authorization_test_support::issue_test_dispatch_permit_with_catalog_state(
            &candidate,
            None,
            "georef-test",
            None,
            "test-geographic-state",
        );
        let error = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate, permit)
            .await
            .expect_err("the held advisory lock must time out");
        assert_eq!(error.cause, TransactionCause::LockTimeout);
        assert_eq!(
            error.phase,
            crate::georef_transaction::TransactionPhase::AdvisoryLock
        );
        assert_eq!(error.outcome, TransactionOutcome::RolledBack);
        assert_eq!(
            error.sqlstate.as_ref().map(|state| state.code()),
            Some("55P03")
        );
        sqlx::query("ROLLBACK")
            .execute(&mut *control)
            .await
            .unwrap();
        drop(control);
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t009_postgres_concurrent_identical_noops_preserve_one_snapshot() {
        let (pool, admin, name) = isolated_database().await;
        let candidate = approved_candidate();
        let initial_permit =
            authorization_test_support::issue_test_dispatch_permit_with_catalog_state(
                &candidate,
                None,
                "georef-test",
                None,
                "test-geographic-state",
            );
        super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate, initial_permit)
            .await
            .unwrap();
        let permit_a = authorization_test_support::issue_test_dispatch_permit_with_catalog_state(
            &candidate,
            Some(&candidate.manifest().snapshot_id),
            "georef-test",
            Some(1),
            "test-geographic-state",
        );
        let permit_b = authorization_test_support::issue_test_dispatch_permit_with_catalog_state(
            &candidate,
            Some(&candidate.manifest().snapshot_id),
            "georef-test",
            Some(1),
            "test-geographic-state",
        );
        let (result_a, result_b) = tokio::join!(
            super::SqlxExecutionBoundary::new(pool.clone()).admit_once(&candidate, permit_a),
            super::SqlxExecutionBoundary::new(pool.clone()).admit_once(&candidate, permit_b),
        );
        for result in [result_a, result_b] {
            match result.unwrap() {
                AdmissionResult::Confirmed(result) => {
                    assert_eq!(result.admission_sequence, None);
                    assert_eq!(result.counters, Default::default());
                    assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
                }
            }
        }
        let snapshot_count: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_snapshots")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(snapshot_count, 1);
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00913_postgres_uncertain_commit_and_read_only_reconciliation() {
        let (pool, admin, name) = isolated_database().await;
        seed_m6(&pool).await;
        let before = exact_state(&pool).await;
        sqlx::query("CREATE FUNCTION t00913_deferred_commit_fault() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_advisory_xact_lock(0x54494d454f5554); RAISE EXCEPTION 'T00913_CONTROLLED_CONFIRMATION_LOSS' USING ERRCODE='23514'; END; $$")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE CONSTRAINT TRIGGER t00913_deferred_commit_fault_trigger AFTER INSERT ON georef_snapshots DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION t00913_deferred_commit_fault()")
            .execute(&pool)
            .await
            .unwrap();
        let candidate = approved_candidate();
        let candidate_snapshot_id = candidate.manifest().snapshot_id.clone();
        let initial_permit = permit(&candidate, None, None);
        let capability_id = initial_permit.capability_id().as_str().to_owned();
        let attempt_id = initial_permit.attempt_id().to_owned();
        let evidence_id = initial_permit.evidence_id().to_owned();
        let cancellation = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancellation);
        let mut barrier = pool.acquire().await.unwrap();
        sqlx::query("BEGIN").execute(&mut *barrier).await.unwrap();
        let barrier_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *barrier)
            .await
            .unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(T00913_COMMIT_BARRIER_KEY)
            .execute(&mut *barrier)
            .await
            .unwrap();
        let started = Instant::now();
        let pool_task = pool.clone();
        let candidate_for_task = candidate.clone();
        let task = tokio::spawn(async move {
            super::SqlxExecutionBoundary::new_with_cancellation(pool_task, cancellation)
                .admit_once(&candidate_for_task, initial_permit)
                .await
        });
        let commit_pids = wait_for_activity_pids(&pool, "%COMMIT%", 1).await;
        let commit_observation = if let Some(pid) = commit_pids.first() {
            activity_snapshot(&pool, *pid).await
        } else {
            "no COMMIT activity observed".to_owned()
        };
        eprintln!(
            "T00913_PHASE=commit_wait elapsed_ms={} barrier_pid={} commit_pids={commit_pids:?} observation={commit_observation}",
            started.elapsed().as_millis(),
            barrier_pid,
        );
        assert_eq!(
            commit_pids.len(),
            1,
            "COMMIT phase was not observed: pids={commit_pids:?} barrier_pid={barrier_pid} observation={commit_observation}"
        );
        let commit_pid = commit_pids[0];
        let blocking_pids: Vec<i32> = sqlx::query_scalar("SELECT pg_blocking_pids($1)::int[]")
            .bind(commit_pid)
            .fetch_one(&pool)
            .await
            .unwrap();
        eprintln!(
            "T00913_PHASE=commit_blocked elapsed_ms={} commit_pid={} barrier_pid={} blocking_pids={blocking_pids:?}",
            started.elapsed().as_millis(),
            commit_pid,
            barrier_pid,
        );
        assert!(
            blocking_pids.contains(&barrier_pid),
            "COMMIT was not blocked by the test-owned barrier: commit_pid={commit_pid} barrier_pid={barrier_pid} blocking_pids={blocking_pids:?} observation={commit_observation}"
        );
        signal.store(true, Ordering::Release);
        eprintln!(
            "T00913_PHASE=cancellation_signaled elapsed_ms={} commit_pid={} barrier_pid={barrier_pid}",
            started.elapsed().as_millis(),
            commit_pid,
        );
        sqlx::query("COMMIT").execute(&mut *barrier).await.unwrap();
        drop(barrier);
        let error = tokio::time::timeout(std::time::Duration::from_secs(15), task)
            .await
            .unwrap()
            .unwrap()
            .expect_err("controlled confirmation loss must be uncertain");
        assert_eq!(error.cause, TransactionCause::UncertainCommit);
        assert_eq!(error.phase, TransactionPhase::CommitDispatch);
        assert_eq!(error.outcome, TransactionOutcome::Uncertain);
        assert!(error.uncertain_commit.is_some());
        assert!(matches!(error.cleanup, CleanupOutcome::Succeeded));
        let context = error.reconciliation_context().expect("attempt context");
        assert_eq!(context.capability_id(), capability_id);
        assert_eq!(context.attempt_id(), attempt_id);
        assert_eq!(context.evidence_id(), evidence_id);
        assert_eq!(
            context.evidence().candidate_identity.snapshot_id(),
            candidate_snapshot_id
        );
        let backend_pid = commit_pid;
        eprintln!(
            "T00913_PHASE=uncertain_result elapsed_ms={} commit_pid={} cause={:?} phase={:?} outcome={:?} cleanup={:?}",
            started.elapsed().as_millis(),
            backend_pid,
            error.cause,
            error.phase,
            error.outcome,
            error.cleanup,
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM pg_stat_activity WHERE pid=$1")
                .bind(backend_pid)
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        let mut fresh = pool.acquire().await.unwrap();
        let fresh_value: i32 = sqlx::query_scalar("SELECT 1")
            .fetch_one(&mut *fresh)
            .await
            .unwrap();
        assert_eq!(fresh_value, 1);
        fresh.close().await.unwrap();
        assert_eq!(exact_state(&pool).await, before);

        let absent = super::SqlxExecutionBoundary::new(pool.clone())
            .reconcile_once(context.evidence())
            .await
            .unwrap();
        assert_eq!(
            absent,
            crate::georef_transaction::ReconciliationResult::CandidateAbsentExpectedStateUnchanged
        );
        assert_eq!(exact_state(&pool).await, before);

        // The original attempt context is now used to observe the remaining
        // classifications against actual persisted SQLx state. The trigger is
        // removed before the controlled post-attempt fixture admissions.
        sqlx::query("DROP TRIGGER t00913_deferred_commit_fault_trigger ON georef_snapshots")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DROP FUNCTION t00913_deferred_commit_fault()")
            .execute(&pool)
            .await
            .unwrap();
        let active_admission = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate, permit(&candidate, None, None))
            .await
            .unwrap();
        match active_admission {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.admission_sequence, Some(1));
                assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
            }
        }
        let active_state = exact_state(&pool).await;
        let active = super::SqlxExecutionBoundary::new(pool.clone())
            .reconcile_once(context.evidence())
            .await
            .unwrap();
        assert_eq!(
            active,
            crate::georef_transaction::ReconciliationResult::ExactCandidateActive
        );
        assert_eq!(exact_state(&pool).await, active_state);

        let historical_candidate = candidate_variant("t00913-historical", |_, localities| {
            localities[0]["name"] = serde_json::Value::String("T009.13 historical change".into());
        });
        let historical_admission = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &historical_candidate,
                permit(
                    &historical_candidate,
                    Some(candidate.manifest().snapshot_id.as_str()),
                    Some(1),
                ),
            )
            .await
            .unwrap();
        match historical_admission {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.admission_sequence, Some(2));
                assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
            }
        }
        let historical_state = exact_state(&pool).await;
        let historical = super::SqlxExecutionBoundary::new(pool.clone())
            .reconcile_once(context.evidence())
            .await
            .unwrap();
        assert_eq!(
            historical,
            crate::georef_transaction::ReconciliationResult::ExactCandidateHistorical
        );
        assert_eq!(exact_state(&pool).await, historical_state);

        sqlx::query("CREATE FUNCTION t00913_second_deferred_fault() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'T00913_CONTROLLED_ABSENT_CHANGED' USING ERRCODE='23514'; END; $$")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE CONSTRAINT TRIGGER t00913_second_deferred_fault_trigger AFTER INSERT ON georef_snapshots DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION t00913_second_deferred_fault()")
            .execute(&pool)
            .await
            .unwrap();
        let absent_changed_candidate =
            candidate_variant("t00913-absent-changed", |_, localities| {
                localities[1]["name"] = serde_json::Value::String("T009.13 absent changed".into());
            });
        let absent_changed_error = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &absent_changed_candidate,
                permit(
                    &absent_changed_candidate,
                    Some(historical_candidate.manifest().snapshot_id.as_str()),
                    Some(2),
                ),
            )
            .await
            .expect_err("controlled absent-changed attempt must lose confirmation");
        assert_eq!(
            absent_changed_error.cause,
            TransactionCause::UncertainCommit
        );
        let absent_changed_context = absent_changed_error
            .reconciliation_context()
            .expect("absent-changed attempt context");
        sqlx::query("DROP TRIGGER t00913_second_deferred_fault_trigger ON georef_snapshots")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DROP FUNCTION t00913_second_deferred_fault()")
            .execute(&pool)
            .await
            .unwrap();
        let state_changer = candidate_variant("t00913-state-changer", |_, localities| {
            localities[2]["name"] = serde_json::Value::String("T009.13 state changed".into());
        });
        super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &state_changer,
                permit(
                    &state_changer,
                    Some(historical_candidate.manifest().snapshot_id.as_str()),
                    Some(2),
                ),
            )
            .await
            .unwrap();
        let absent_changed_state = exact_state(&pool).await;
        let absent_changed = super::SqlxExecutionBoundary::new(pool.clone())
            .reconcile_once(absent_changed_context.evidence())
            .await
            .unwrap();
        assert_eq!(
            absent_changed,
            crate::georef_transaction::ReconciliationResult::CandidateAbsentExpectedStateChanged
        );
        assert_eq!(exact_state(&pool).await, absent_changed_state);

        let mut lock = pool.acquire().await.unwrap();
        sqlx::query("BEGIN").execute(&mut *lock).await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(super::GEOREF_ADVISORY_LOCK_KEY)
            .execute(&mut *lock)
            .await
            .unwrap();
        let reconciliation_started = Instant::now();
        let unavailable = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            super::SqlxExecutionBoundary::new(pool.clone()).reconcile_once(context.evidence()),
        )
        .await
        .unwrap()
        .unwrap();
        let reconciliation_elapsed = reconciliation_started.elapsed();
        assert!(reconciliation_elapsed < std::time::Duration::from_secs(10));
        match unavailable {
            crate::georef_transaction::ReconciliationResult::Unavailable { error } => {
                match error.cause {
                    TransactionCause::LockTimeout => {
                        assert_eq!(
                            error.sqlstate.as_ref().map(|state| state.code()),
                            Some("55P03")
                        );
                    }
                    TransactionCause::ApplicationDeadline => {
                        assert!(error.sqlstate.is_none());
                    }
                    other => panic!("unexpected unavailable reconciliation cause: {other:?}"),
                }
                assert_eq!(error.phase, TransactionPhase::Reconciliation);
                assert_eq!(error.outcome, TransactionOutcome::Uncertain);
            }
            other => panic!("expected unavailable reconciliation, got {other:?}"),
        }
        sqlx::query("ROLLBACK").execute(&mut *lock).await.unwrap();
        drop(lock);
        assert_eq!(exact_state(&pool).await, absent_changed_state);
        eprintln!("T00913_GROUP=uncertain_commit_disposal_reconciliation PASS pid={backend_pid}");
        cleanup_database(pool, admin, name).await;
    }

    #[tokio::test]
    async fn t00913_postgres_reconciliation_identity_conflict_against_later_admission() {
        let (pool, admin, name) = isolated_database().await;
        seed_m6(&pool).await;
        let baseline = approved_candidate();
        super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&baseline, permit(&baseline, None, None))
            .await
            .unwrap();

        let candidate_a = candidate_variant("t00913-identity-conflict", |_, localities| {
            localities[0]["name"] = serde_json::Value::String("T009.13 candidate A".into());
        });
        sqlx::query("CREATE FUNCTION t00913_identity_conflict_fault() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'T00913_CONTROLLED_IDENTITY_CONFLICT_LOSS' USING ERRCODE='23514'; END; $$")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE CONSTRAINT TRIGGER t00913_identity_conflict_fault_trigger AFTER INSERT ON georef_snapshots DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION t00913_identity_conflict_fault()")
            .execute(&pool)
            .await
            .unwrap();
        let permit_a = permit(
            &candidate_a,
            Some(baseline.manifest().snapshot_id.as_str()),
            Some(1),
        );
        let attempt_id = permit_a.attempt_id().to_owned();
        let evidence_id = permit_a.evidence_id().to_owned();
        let capability_id = permit_a.capability_id().as_str().to_owned();
        let uncertain = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(&candidate_a, permit_a)
            .await
            .expect_err("candidate A must lose confirmation in the controlled fixture");
        assert_eq!(uncertain.cause, TransactionCause::UncertainCommit);
        let context = uncertain
            .reconciliation_context()
            .expect("candidate A reconciliation context");
        assert_eq!(context.attempt_id(), attempt_id);
        assert_eq!(context.evidence_id(), evidence_id);
        assert_eq!(context.capability_id(), capability_id);
        assert_eq!(
            context.evidence().candidate_identity.snapshot_id(),
            candidate_a.manifest().snapshot_id
        );
        let absent_a: i64 =
            sqlx::query_scalar("SELECT count(*) FROM georef_snapshots WHERE snapshot_id=$1")
                .bind(candidate_a.manifest().snapshot_id.as_str())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(absent_a, 0);
        sqlx::query("DROP TRIGGER t00913_identity_conflict_fault_trigger ON georef_snapshots")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DROP FUNCTION t00913_identity_conflict_fault()")
            .execute(&pool)
            .await
            .unwrap();

        let candidate_b = candidate_variant(
            candidate_a.manifest().snapshot_id.as_str(),
            |_, localities| {
                localities[1]["name"] = serde_json::Value::String("T009.13 candidate B".into());
            },
        );
        assert_eq!(
            candidate_a.manifest().snapshot_id,
            candidate_b.manifest().snapshot_id
        );
        assert_ne!(
            candidate_a.manifest().normalized_sha256.localities_json,
            candidate_b.manifest().normalized_sha256.localities_json
        );
        let admitted_b = super::SqlxExecutionBoundary::new(pool.clone())
            .admit_once(
                &candidate_b,
                permit(
                    &candidate_b,
                    Some(baseline.manifest().snapshot_id.as_str()),
                    Some(1),
                ),
            )
            .await
            .unwrap();
        match admitted_b {
            AdmissionResult::Confirmed(result) => {
                assert_eq!(result.snapshot_id, candidate_b.manifest().snapshot_id);
                assert_eq!(result.admission_sequence, Some(2));
                assert_eq!(result.transaction_outcome, TransactionOutcome::Committed);
            }
        }
        let before_reconciliation = exact_state(&pool).await;
        let classification = super::SqlxExecutionBoundary::new(pool.clone())
            .reconcile_once(context.evidence())
            .await
            .unwrap();
        assert_eq!(
            classification,
            crate::georef_transaction::ReconciliationResult::IdentityConflict
        );
        assert_eq!(exact_state(&pool).await, before_reconciliation);
        eprintln!(
            "T00913_GROUP=identity_conflict_against_later_admission PASS snapshot_id={} sequence=2",
            candidate_b.manifest().snapshot_id
        );
        cleanup_database(pool, admin, name).await;
    }
}
