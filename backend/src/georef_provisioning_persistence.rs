//! Durable authorization foundation. This module cannot dispatch geography.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, Row};
use uuid::Uuid;

use crate::{
    auth::AuthConfig,
    georef_academic_evidence::{ApprovedAcademicBaselineEvidence, MANIFEST_SHA256, OPERATION},
    georef_admission::LocalityInventory,
    georef_authorization::LocalAcademicAuthorization,
    georef_cli_auth::{self, CliAuthError},
    georef_transaction::{
        AcademicSuccessOutcome, CandidateIdentity, GeographicState, LockedPersistedState,
    },
    georef_validation::{INITIAL_LOCALITIES_SHA256, INITIAL_PROVINCES_SHA256, INITIAL_SNAPSHOT_ID},
    identity::{ExternalIdentity, IdentityRepository, UserId},
};

#[derive(Debug, thiserror::Error)]
pub enum ProvisioningError {
    #[error("provisioning target is not the approved local environment")]
    Target,
    #[error("operator is not an active global administrator")]
    Forbidden,
    #[error("capability is not available for consumption")]
    Unavailable,
    #[error("provisioning database operation failed or has an uncertain outcome")]
    Database,
    #[error("reconciliation witness is invalid")]
    Witness,
}

/// Only CLI authentication can construct this recovery identity. Its database
/// authority and mapping are checked again while holding M5 coordination locks.
pub(crate) struct RecoveryExecutor {
    user_id: UserId,
    external: ExternalIdentity,
}

pub(crate) async fn authenticate_recovery_executor(
    config: &AuthConfig,
    identities: &dyn IdentityRepository,
    display_authorization_url: impl FnOnce(&str),
) -> Result<RecoveryExecutor, CliAuthError> {
    let (identity, user_id) =
        georef_cli_auth::authenticate(config, identities, display_authorization_url).await?;
    Ok(RecoveryExecutor {
        user_id,
        external: identity.external,
    })
}

pub(crate) async fn lock_recovery_executor(
    connection: &mut PgConnection,
    executor: &RecoveryExecutor,
) -> Result<(), ProvisioningError> {
    let coordinated: Option<String> = sqlx::query_scalar("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .fetch_optional(&mut *connection).await.map_err(|_| ProvisioningError::Database)?;
    if coordinated.is_none() {
        return Err(ProvisioningError::Database);
    }
    let linked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_auth_identities WHERE user_id=$1 AND issuer=$2 AND subject=$3)")
        .bind(executor.user_id.as_uuid())
        .bind(executor.external.issuer().as_str())
        .bind(executor.external.subject().as_str())
        .fetch_one(&mut *connection).await.map_err(|_| ProvisioningError::Database)?;
    if !linked {
        return Err(ProvisioningError::Forbidden);
    }
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status::text FROM global_administrators WHERE user_id=$1 FOR UPDATE",
    )
    .bind(executor.user_id.as_uuid())
    .fetch_optional(&mut *connection)
    .await
    .map_err(|_| ProvisioningError::Database)?;
    if status.as_deref() != Some("active") {
        return Err(ProvisioningError::Forbidden);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateWitness {
    candidate: CandidateIdentity,
    pre_active_snapshot_id: Option<String>,
    pre_max_sequence: Option<i64>,
    pre_inventory: LocalityInventory,
    pre_geography: GeographicState,
    expected_post_inventory: LocalityInventory,
    expected_post_geography: GeographicState,
    exact_active_noop: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedPreState {
    candidate: CandidateIdentity,
    active_snapshot_id: Option<String>,
    max_sequence: Option<i64>,
    inventory: LocalityInventory,
    geography: GeographicState,
    exact_active_noop: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedPostState {
    inventory: LocalityInventory,
    geography: GeographicState,
}

impl StateWitness {
    /// Compare only with a consistent observation loaded under the catalog lock.
    pub(crate) fn matches_pre_state(&self, state: &LockedPersistedState) -> bool {
        self.pre_active_snapshot_id.as_deref() == state.catalog().active_snapshot_id()
            && self.pre_max_sequence == state.max_admission_sequence()
            && self.pre_inventory == *state.catalog().inventory()
            && self.pre_geography == *state.geographic_state()
    }

    /// The expected active identity and sequence are checked alongside this projection.
    pub(crate) fn matches_expected_post_state(
        &self,
        inventory: &LocalityInventory,
        geography: &GeographicState,
    ) -> bool {
        self.expected_post_inventory == *inventory && self.expected_post_geography == *geography
    }

    pub(crate) fn matches_actual_post_state(&self, state: &LockedPersistedState) -> bool {
        self.matches_expected_post_state(state.catalog().inventory(), state.geographic_state())
    }

    pub(crate) fn expected_active_snapshot_id(&self) -> Option<&str> {
        self.pre_active_snapshot_id.as_deref()
    }

    /// Construct only from the geographic boundary's consistent locked observation.
    #[allow(dead_code)] // Connected to T-007 in M7-R3-B.
    #[allow(clippy::too_many_arguments)] // The versioned witness binds each independent T-007 field.
    pub(crate) fn from_locked_observation(
        candidate: CandidateIdentity,
        pre_active_snapshot_id: Option<String>,
        pre_max_sequence: Option<i64>,
        pre_inventory: LocalityInventory,
        pre_geography: GeographicState,
        expected_post_inventory: LocalityInventory,
        expected_post_geography: GeographicState,
        exact_active_noop: bool,
    ) -> Result<Self, ProvisioningError> {
        if exact_active_noop && pre_active_snapshot_id.as_deref() != Some(candidate.snapshot_id()) {
            return Err(ProvisioningError::Witness);
        }
        Ok(Self {
            candidate,
            pre_active_snapshot_id,
            pre_max_sequence,
            pre_inventory,
            pre_geography,
            expected_post_inventory,
            expected_post_geography,
            exact_active_noop,
        })
    }

    fn validate(&self, candidate: &CandidateIdentity) -> Result<(), ProvisioningError> {
        if &self.candidate != candidate
            || self.exact_active_noop
                && (self.pre_active_snapshot_id.as_deref() != Some(candidate.snapshot_id())
                    || self.pre_inventory != self.expected_post_inventory
                    || self.pre_geography != self.expected_post_geography)
        {
            return Err(ProvisioningError::Witness);
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<serde_json::Value, ProvisioningError> {
        serde_json::to_value(self).map_err(|_| ProvisioningError::Witness)
    }

    fn encode_parts(&self) -> Result<(serde_json::Value, serde_json::Value), ProvisioningError> {
        let pre = PersistedPreState {
            candidate: self.candidate.clone(),
            active_snapshot_id: self.pre_active_snapshot_id.clone(),
            max_sequence: self.pre_max_sequence,
            inventory: self.pre_inventory.clone(),
            geography: self.pre_geography.clone(),
            exact_active_noop: self.exact_active_noop,
        };
        let post = PersistedPostState {
            inventory: self.expected_post_inventory.clone(),
            geography: self.expected_post_geography.clone(),
        };
        Ok((
            serde_json::to_value(pre).map_err(|_| ProvisioningError::Witness)?,
            serde_json::to_value(post).map_err(|_| ProvisioningError::Witness)?,
        ))
    }

    #[allow(dead_code)] // Used by restart reconciliation in M7-R3-B.
    pub(crate) fn decode_parts_bound(
        pre: serde_json::Value,
        post: serde_json::Value,
        candidate: &CandidateIdentity,
    ) -> Result<Self, ProvisioningError> {
        let pre: PersistedPreState =
            serde_json::from_value(pre).map_err(|_| ProvisioningError::Witness)?;
        let post: PersistedPostState =
            serde_json::from_value(post).map_err(|_| ProvisioningError::Witness)?;
        let witness = Self::from_locked_observation(
            pre.candidate,
            pre.active_snapshot_id,
            pre.max_sequence,
            pre.inventory,
            pre.geography,
            post.inventory,
            post.geography,
            pre.exact_active_noop,
        )?;
        witness.validate(candidate)?;
        Ok(witness)
    }

    /// Decoding is never authority by itself; the row and candidate must be bound first.
    #[allow(dead_code)]
    pub(crate) fn decode_bound(
        value: serde_json::Value,
        candidate: &CandidateIdentity,
    ) -> Result<Self, ProvisioningError> {
        let witness: Self =
            serde_json::from_value(value).map_err(|_| ProvisioningError::Witness)?;
        witness.validate(candidate)?;
        Ok(witness)
    }
}

#[derive(Debug, Clone)]
pub struct LocalTarget {
    alias: String,
    compose_project: String,
    database_host: String,
    database_name: String,
    database_user: String,
}

impl LocalTarget {
    pub fn from_configuration(
        alias: &str,
        compose_project: &str,
        database_url: &str,
    ) -> Result<Self, ProvisioningError> {
        let url = reqwest::Url::parse(database_url).map_err(|_| ProvisioningError::Target)?;
        let target = Self {
            alias: alias.to_owned(),
            compose_project: compose_project.to_owned(),
            database_host: url.host_str().unwrap_or_default().to_owned(),
            database_name: url.path().trim_start_matches('/').to_owned(),
            database_user: url.username().to_owned(),
        };
        if url.scheme() != "postgres"
            || url.query().is_some()
            || url.fragment().is_some()
            || url.port().unwrap_or(5432) != 5432
            || target.alias != "bookflow-demo"
            || target.compose_project != "bookflow-demo"
            || target.database_host != "database"
            || target.database_name != "bookflow"
            || target.database_user != "bookflow"
        {
            return Err(ProvisioningError::Target);
        }
        Ok(target)
    }

    pub async fn verify(&self, pool: &PgPool) -> Result<serde_json::Value, ProvisioningError> {
        let mut connection = pool
            .acquire()
            .await
            .map_err(|_| ProvisioningError::Database)?;
        self.verify_connection(&mut connection).await
    }

    /// Uses the caller's connection, including when T-007 already owns a transaction.
    pub(crate) async fn verify_connection(
        &self,
        connection: &mut PgConnection,
    ) -> Result<serde_json::Value, ProvisioningError> {
        if self.alias != "bookflow-demo" || self.compose_project != "bookflow-demo" {
            return Err(ProvisioningError::Target);
        }
        let row = sqlx::query("SELECT current_database() AS db, current_user AS db_user, inet_server_port() AS db_port")
            .fetch_one(&mut *connection).await.map_err(|_| ProvisioningError::Database)?;
        let db: String = row.try_get("db").map_err(|_| ProvisioningError::Database)?;
        let db_user: String = row
            .try_get("db_user")
            .map_err(|_| ProvisioningError::Database)?;
        let port: Option<i32> = row
            .try_get("db_port")
            .map_err(|_| ProvisioningError::Database)?;
        if db != self.database_name || db_user != self.database_user || port != Some(5432) {
            return Err(ProvisioningError::Target);
        }
        let migrated: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM _sqlx_migrations WHERE version=20 AND success) AND NOT EXISTS (SELECT 1 FROM _sqlx_migrations WHERE NOT success)")
            .fetch_one(&mut *connection).await.map_err(|_| ProvisioningError::Database)?;
        let bootstrap: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM administrative_bootstrap_state WHERE singleton_key='global' AND status='completed')")
            .fetch_one(&mut *connection).await.map_err(|_| ProvisioningError::Database)?;
        let singleton: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM georef_catalog_state WHERE singleton=TRUE)",
        )
        .fetch_one(&mut *connection)
        .await
        .map_err(|_| ProvisioningError::Database)?;
        if !(migrated && bootstrap && singleton) {
            return Err(ProvisioningError::Target);
        }
        Ok(serde_json::json!({
            "alias": self.alias, "compose_project": self.compose_project,
            "host": self.database_host, "database": db, "user": db_user, "port": port
        }))
    }
}

/// An issuance result is not a geographic dispatch permit.
pub struct IssuedAttempt {
    attempt_id: Uuid,
    capability_id: Uuid,
    actor: UserId,
}

impl IssuedAttempt {
    pub fn attempt_id(&self) -> Uuid {
        self.attempt_id
    }
}

/// Consumption is durable but cannot dispatch until M7-R3-B adds locked T-007 validation.
pub struct ConsumedAttempt {
    attempt_id: Uuid,
    capability_id: Uuid,
    actor: UserId,
}

/// Restricted, row-locked authorization context for the later T-007 boundary.
/// The caller owns the transaction and must already hold the geographic
/// advisory lock. This type cannot execute or authorize geographic writes.
#[derive(Debug)]
pub struct ValidatedAttemptContext {
    attempt_id: Uuid,
    capability_id: Uuid,
    actor_user_id: Uuid,
    correlation_id: Uuid,
    evidence_class: String,
    evidence_id: String,
    witness: StateWitness,
    exact_active_noop: bool,
}
impl ValidatedAttemptContext {
    pub(crate) fn attempt_id(&self) -> Uuid {
        self.attempt_id
    }
    pub(crate) fn capability_id(&self) -> Uuid {
        self.capability_id
    }
    pub(crate) fn evidence_id(&self) -> &str {
        &self.evidence_id
    }
    pub(crate) fn witness(&self) -> &StateWitness {
        &self.witness
    }
    pub(crate) fn exact_active_noop(&self) -> bool {
        self.exact_active_noop
    }
}

/// Loads and validates a consumed attempt on the caller-owned T-007 connection.
/// The attempt row remains locked until the caller commits or rolls back.
pub(crate) async fn validate_consumed_attempt(
    connection: &mut PgConnection,
    consumed: &ConsumedAttempt,
    candidate: &CandidateIdentity,
    target: &LocalTarget,
    evidence: &ApprovedAcademicBaselineEvidence,
) -> Result<ValidatedAttemptContext, ProvisioningError> {
    let row = sqlx::query("SELECT capability_id,actor_user_id,correlation_id,operation,environment,target_descriptor,evidence_class,approval_reference,snapshot_id,schema_version,manifest_sha256,provinces_sha256,localities_sha256,province_count,locality_count,expected_active_snapshot_id,expected_max_sequence,witness_version,pre_state,expected_post_state,exact_active_noop,state FROM georef_provisioning_attempts WHERE attempt_id=$1 FOR UPDATE")
        .bind(consumed.attempt_id).fetch_optional(&mut *connection).await.map_err(|_| ProvisioningError::Database)?
        .ok_or(ProvisioningError::Unavailable)?;
    let state: String = row
        .try_get("state")
        .map_err(|_| ProvisioningError::Database)?;
    if state != "consumed" {
        return Err(ProvisioningError::Unavailable);
    }
    let capability_id: Uuid = row
        .try_get("capability_id")
        .map_err(|_| ProvisioningError::Database)?;
    if capability_id != consumed.capability_id {
        return Err(ProvisioningError::Unavailable);
    }
    let actor_id: Uuid = row
        .try_get("actor_user_id")
        .map_err(|_| ProvisioningError::Database)?;
    if actor_id != consumed.actor.as_uuid() {
        return Err(ProvisioningError::Forbidden);
    }
    let operation: String = row
        .try_get("operation")
        .map_err(|_| ProvisioningError::Database)?;
    let environment: String = row
        .try_get("environment")
        .map_err(|_| ProvisioningError::Database)?;
    if operation != OPERATION || environment != "bookflow-demo" {
        return Err(ProvisioningError::Target);
    }
    let descriptor: serde_json::Value = row
        .try_get("target_descriptor")
        .map_err(|_| ProvisioningError::Database)?;
    if evidence.target() != target.alias {
        return Err(ProvisioningError::Target);
    }
    if descriptor != target.verify_connection(connection).await? {
        return Err(ProvisioningError::Target);
    }
    let evidence_class: String = row
        .try_get("evidence_class")
        .map_err(|_| ProvisioningError::Database)?;
    let approval_reference: String = row
        .try_get("approval_reference")
        .map_err(|_| ProvisioningError::Database)?;
    if evidence_class != evidence.evidence_class()
        || approval_reference != evidence.approval_reference()
    {
        return Err(ProvisioningError::Witness);
    }
    let snapshot: String = row
        .try_get("snapshot_id")
        .map_err(|_| ProvisioningError::Database)?;
    let schema: i32 = row
        .try_get("schema_version")
        .map_err(|_| ProvisioningError::Database)?;
    let manifest: String = row
        .try_get("manifest_sha256")
        .map_err(|_| ProvisioningError::Database)?;
    let provinces: String = row
        .try_get("provinces_sha256")
        .map_err(|_| ProvisioningError::Database)?;
    let localities: String = row
        .try_get("localities_sha256")
        .map_err(|_| ProvisioningError::Database)?;
    let province_count: i32 = row
        .try_get("province_count")
        .map_err(|_| ProvisioningError::Database)?;
    let locality_count: i32 = row
        .try_get("locality_count")
        .map_err(|_| ProvisioningError::Database)?;
    if manifest != MANIFEST_SHA256
        || snapshot != candidate.snapshot_id()
        || schema != candidate.schema_version() as i32
        || provinces != candidate.provinces_sha256()
        || localities != candidate.localities_sha256()
        || candidate != &CandidateIdentity::from_candidate(evidence.candidate())
        || province_count as usize != evidence.candidate().manifest().record_counts.provinces
        || locality_count as usize != evidence.candidate().manifest().record_counts.localities
    {
        return Err(ProvisioningError::Witness);
    }
    let version: i32 = row
        .try_get("witness_version")
        .map_err(|_| ProvisioningError::Database)?;
    if version != 1 {
        return Err(ProvisioningError::Witness);
    }
    let witness = StateWitness::decode_parts_bound(
        row.try_get("pre_state")
            .map_err(|_| ProvisioningError::Database)?,
        row.try_get("expected_post_state")
            .map_err(|_| ProvisioningError::Database)?,
        candidate,
    )?;
    let expected_active: Option<String> = row
        .try_get("expected_active_snapshot_id")
        .map_err(|_| ProvisioningError::Database)?;
    let expected_max: Option<i64> = row
        .try_get("expected_max_sequence")
        .map_err(|_| ProvisioningError::Database)?;
    if expected_active != witness.pre_active_snapshot_id || expected_max != witness.pre_max_sequence
    {
        return Err(ProvisioningError::Witness);
    }
    let exact_active_noop: bool = row
        .try_get("exact_active_noop")
        .map_err(|_| ProvisioningError::Database)?;
    if witness.exact_active_noop != exact_active_noop {
        return Err(ProvisioningError::Witness);
    }
    let correlation_id: Uuid = row
        .try_get("correlation_id")
        .map_err(|_| ProvisioningError::Database)?;
    let evidence_id = LocalAcademicAuthorization::from_verified_evidence(evidence)
        .evidence_id()
        .to_owned();
    Ok(ValidatedAttemptContext {
        attempt_id: consumed.attempt_id,
        capability_id,
        actor_user_id: actor_id,
        correlation_id,
        evidence_class,
        evidence_id,
        witness,
        exact_active_noop,
    })
}

/// Persists the matched terminal result on the T-007 connection. The caller
/// retains the attempt row lock and owns commit or rollback of the transaction.
pub(crate) async fn persist_academic_outcome(
    connection: &mut PgConnection,
    context: &ValidatedAttemptContext,
    outcome: AcademicSuccessOutcome,
) -> Result<(), ProvisioningError> {
    let (state, event_type) = match outcome {
        AcademicSuccessOutcome::Committed => ("confirmed_committed", "commit_confirmed"),
        AcademicSuccessOutcome::NoOp => ("confirmed_noop", "noop_confirmed"),
    };
    if (outcome == AcademicSuccessOutcome::NoOp) != context.exact_active_noop {
        return Err(ProvisioningError::Witness);
    }
    let updated = sqlx::query("UPDATE georef_provisioning_attempts SET state=$1,terminal_at=clock_timestamp() WHERE attempt_id=$2 AND capability_id=$3 AND actor_user_id=$4 AND correlation_id=$5 AND evidence_class=$6 AND state='consumed'")
        .bind(state)
        .bind(context.attempt_id)
        .bind(context.capability_id)
        .bind(context.actor_user_id)
        .bind(context.correlation_id)
        .bind(&context.evidence_class)
        .execute(&mut *connection)
        .await
        .map_err(|_| ProvisioningError::Database)?;
    if updated.rows_affected() != 1 {
        return Err(ProvisioningError::Unavailable);
    }
    sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(context.attempt_id)
        .bind(event_type)
        .bind(context.actor_user_id)
        .bind(context.correlation_id)
        .bind(&context.evidence_class)
        .bind(serde_json::json!({"evidence_id": context.evidence_id}))
        .execute(&mut *connection)
        .await
        .map_err(|_| ProvisioningError::Database)?;
    Ok(())
}

impl ConsumedAttempt {
    pub fn attempt_id(&self) -> Uuid {
        self.attempt_id
    }
}

/// A read-only restart view; it cannot authorize dispatch or reconciliation.
pub(crate) struct RecoveredAttempt {
    attempt_id: Uuid,
    capability_id: Uuid,
    original_actor: Uuid,
    correlation_id: Uuid,
    evidence_class: String,
    evidence_id: String,
    state: String,
    witness: StateWitness,
}

impl RecoveredAttempt {
    pub fn state(&self) -> &str {
        &self.state
    }
    pub fn witness(&self) -> &StateWitness {
        &self.witness
    }
    fn evidence_id(&self) -> &str {
        &self.evidence_id
    }
}

pub(crate) async fn load_for_recovery(
    connection: &mut PgConnection,
    attempt_id: Uuid,
    evidence: &ApprovedAcademicBaselineEvidence,
    target: &LocalTarget,
) -> Result<RecoveredAttempt, ProvisioningError> {
    let approval = LocalAcademicAuthorization::from_verified_evidence(evidence);
    if approval.target() != target.alias {
        return Err(ProvisioningError::Target);
    }
    let row = sqlx::query("SELECT capability_id,actor_user_id,external_issuer,external_subject,correlation_id,operation,environment,target_descriptor,evidence_class,approval_reference,snapshot_id,schema_version,manifest_sha256,provinces_sha256,localities_sha256,province_count,locality_count,expected_active_snapshot_id,expected_max_sequence,witness_version,pre_state,expected_post_state,exact_active_noop,state FROM georef_provisioning_attempts WHERE attempt_id=$1 FOR UPDATE")
        .bind(attempt_id).fetch_optional(&mut *connection).await.map_err(|_| ProvisioningError::Database)?
        .ok_or(ProvisioningError::Unavailable)?;
    let descriptor = target.verify_connection(connection).await?;
    let capability_id: Uuid = row
        .try_get("capability_id")
        .map_err(|_| ProvisioningError::Database)?;
    let actor_id: Uuid = row
        .try_get("actor_user_id")
        .map_err(|_| ProvisioningError::Database)?;
    let correlation_id: Uuid = row
        .try_get("correlation_id")
        .map_err(|_| ProvisioningError::Database)?;
    let issuer: String = row
        .try_get("external_issuer")
        .map_err(|_| ProvisioningError::Database)?;
    let subject: String = row
        .try_get("external_subject")
        .map_err(|_| ProvisioningError::Database)?;
    let operation: String = row
        .try_get("operation")
        .map_err(|_| ProvisioningError::Database)?;
    let environment: String = row
        .try_get("environment")
        .map_err(|_| ProvisioningError::Database)?;
    let stored_target: serde_json::Value = row
        .try_get("target_descriptor")
        .map_err(|_| ProvisioningError::Database)?;
    let evidence_class: String = row
        .try_get("evidence_class")
        .map_err(|_| ProvisioningError::Database)?;
    let reference: String = row
        .try_get("approval_reference")
        .map_err(|_| ProvisioningError::Database)?;
    let snapshot: String = row
        .try_get("snapshot_id")
        .map_err(|_| ProvisioningError::Database)?;
    let schema: i32 = row
        .try_get("schema_version")
        .map_err(|_| ProvisioningError::Database)?;
    let manifest: String = row
        .try_get("manifest_sha256")
        .map_err(|_| ProvisioningError::Database)?;
    let provinces: String = row
        .try_get("provinces_sha256")
        .map_err(|_| ProvisioningError::Database)?;
    let localities: String = row
        .try_get("localities_sha256")
        .map_err(|_| ProvisioningError::Database)?;
    let province_count: i32 = row
        .try_get("province_count")
        .map_err(|_| ProvisioningError::Database)?;
    let locality_count: i32 = row
        .try_get("locality_count")
        .map_err(|_| ProvisioningError::Database)?;
    let version: i32 = row
        .try_get("witness_version")
        .map_err(|_| ProvisioningError::Database)?;
    let no_op: bool = row
        .try_get("exact_active_noop")
        .map_err(|_| ProvisioningError::Database)?;
    if operation != OPERATION || environment != target.alias || stored_target != descriptor {
        return Err(ProvisioningError::Target);
    }
    if capability_id.is_nil()
        || correlation_id.is_nil()
        || actor_id.is_nil()
        || issuer.trim().is_empty()
        || subject.trim().is_empty()
        || evidence_class != evidence.evidence_class()
        || reference != evidence.approval_reference()
        || snapshot != INITIAL_SNAPSHOT_ID
        || schema != 1
        || manifest != MANIFEST_SHA256
        || provinces != INITIAL_PROVINCES_SHA256
        || localities != INITIAL_LOCALITIES_SHA256
        || province_count != 24
        || locality_count != 4028
        || version != 1
    {
        return Err(ProvisioningError::Witness);
    }
    let pre: serde_json::Value = row
        .try_get("pre_state")
        .map_err(|_| ProvisioningError::Database)?;
    let post: serde_json::Value = row
        .try_get("expected_post_state")
        .map_err(|_| ProvisioningError::Database)?;
    let witness = StateWitness::decode_parts_bound(pre, post, approval.candidate())?;
    let expected_active: Option<String> = row
        .try_get("expected_active_snapshot_id")
        .map_err(|_| ProvisioningError::Database)?;
    let expected_max: Option<i64> = row
        .try_get("expected_max_sequence")
        .map_err(|_| ProvisioningError::Database)?;
    if witness.exact_active_noop != no_op
        || witness.pre_active_snapshot_id != expected_active
        || witness.pre_max_sequence != expected_max
    {
        return Err(ProvisioningError::Witness);
    }
    let state: String = row
        .try_get("state")
        .map_err(|_| ProvisioningError::Database)?;
    if !matches!(
        state.as_str(),
        "consumed"
            | "reconciliation_required"
            | "inconclusive"
            | "confirmed_committed"
            | "confirmed_noop"
            | "confirmed_not_committed"
            | "reconciled_committed"
            | "reconciled_not_committed"
    ) {
        return Err(ProvisioningError::Unavailable);
    }
    Ok(RecoveredAttempt {
        attempt_id,
        capability_id,
        original_actor: actor_id,
        correlation_id,
        evidence_class,
        evidence_id: approval.evidence_id().to_owned(),
        state,
        witness,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecoveryClassification {
    ConfirmedCommit,
    ConfirmedNoOp,
    ConfirmedNotCommitted,
    Inconclusive,
}

/// Observe correlated immutable audit rows on the same locked connection.
pub(crate) async fn recovery_success_marker(
    connection: &mut PgConnection,
    attempt: &RecoveredAttempt,
) -> Result<Option<String>, ProvisioningError> {
    let rows = sqlx::query("SELECT event_type,actor_user_id,correlation_id,evidence_class,event_data FROM georef_provisioning_audit WHERE attempt_id=$1 ORDER BY event_id")
        .bind(attempt.attempt_id).fetch_all(&mut *connection).await.map_err(|_| ProvisioningError::Database)?;
    let mut issued = 0;
    let mut consumed = 0;
    let mut marker = None;
    for row in rows {
        let kind: String = row
            .try_get("event_type")
            .map_err(|_| ProvisioningError::Database)?;
        let actor: Option<Uuid> = row
            .try_get("actor_user_id")
            .map_err(|_| ProvisioningError::Database)?;
        let correlation: Uuid = row
            .try_get("correlation_id")
            .map_err(|_| ProvisioningError::Database)?;
        let evidence_class: String = row
            .try_get("evidence_class")
            .map_err(|_| ProvisioningError::Database)?;
        let data: serde_json::Value = row
            .try_get("event_data")
            .map_err(|_| ProvisioningError::Database)?;
        if actor != Some(attempt.original_actor)
            || correlation != attempt.correlation_id
            || evidence_class != attempt.evidence_class
        {
            return Err(ProvisioningError::Witness);
        }
        match kind.as_str() {
            "issued" => {
                issued += 1;
                if data.get("evidence_id").and_then(serde_json::Value::as_str)
                    != Some(attempt.evidence_id())
                {
                    return Err(ProvisioningError::Witness);
                }
            }
            "consumed" => consumed += 1,
            "commit_confirmed" | "noop_confirmed" => {
                if marker.is_some()
                    || data.get("evidence_id").and_then(serde_json::Value::as_str)
                        != Some(attempt.evidence_id())
                {
                    return Err(ProvisioningError::Witness);
                }
                marker = Some(kind);
            }
            _ => {}
        }
    }
    if issued != 1 || consumed != 1 {
        return Err(ProvisioningError::Witness);
    }
    Ok(marker)
}

pub(crate) fn classify_recovery(
    attempt: &RecoveredAttempt,
    marker: Option<&str>,
    state: &LockedPersistedState,
) -> RecoveryClassification {
    let marker_consistent = match attempt.state() {
        "confirmed_committed" => marker == Some("commit_confirmed"),
        "confirmed_noop" => marker == Some("noop_confirmed"),
        "consumed"
        | "reconciliation_required"
        | "inconclusive"
        | "confirmed_not_committed"
        | "reconciled_not_committed" => marker.is_none(),
        _ => false,
    };
    if !marker_consistent {
        return RecoveryClassification::Inconclusive;
    }
    let witness = attempt.witness();
    let candidate = &witness.candidate;
    let exact_active = state.catalog().accepted().iter().any(|snapshot| {
        snapshot.active
            && snapshot.snapshot_id == candidate.snapshot_id()
            && snapshot.schema_version == candidate.schema_version()
            && snapshot.provinces_sha256 == candidate.provinces_sha256()
            && snapshot.localities_sha256 == candidate.localities_sha256()
    });
    let pre_matches = witness.matches_pre_state(state);
    let expected_sequence = witness
        .pre_max_sequence
        .and_then(|value| value.checked_add(1))
        .or_else(|| {
            if witness.pre_max_sequence.is_none() {
                Some(1)
            } else {
                None
            }
        });
    match marker {
        Some("commit_confirmed")
            if !witness.exact_active_noop
                && exact_active
                && state.catalog().active_snapshot_id() == Some(candidate.snapshot_id())
                && state.max_admission_sequence() == expected_sequence
                && witness.matches_actual_post_state(state) =>
        {
            RecoveryClassification::ConfirmedCommit
        }
        Some("noop_confirmed") if witness.exact_active_noop && exact_active && pre_matches => {
            RecoveryClassification::ConfirmedNoOp
        }
        None if pre_matches => RecoveryClassification::ConfirmedNotCommitted,
        _ => RecoveryClassification::Inconclusive,
    }
}

/// Transition and audit are one unit of work on the caller-owned transaction.
/// The metadata is constructed solely from the authenticated executor context.
pub(crate) async fn persist_recovery_observation(
    connection: &mut PgConnection,
    attempt: &RecoveredAttempt,
    executor: &RecoveryExecutor,
    classification: RecoveryClassification,
) -> Result<(), ProvisioningError> {
    let executor_id = executor.user_id.as_uuid();
    if executor_id.is_nil() {
        return Err(ProvisioningError::Forbidden);
    }
    let next = match (attempt.state(), classification) {
        ("consumed", RecoveryClassification::ConfirmedNotCommitted) => {
            Some("confirmed_not_committed")
        }
        (
            "reconciliation_required" | "inconclusive",
            RecoveryClassification::ConfirmedNotCommitted,
        ) => Some("reconciled_not_committed"),
        ("consumed" | "reconciliation_required", RecoveryClassification::Inconclusive) => {
            Some("inconclusive")
        }
        ("confirmed_committed", RecoveryClassification::ConfirmedCommit)
        | ("confirmed_noop", RecoveryClassification::ConfirmedNoOp)
        | (
            "confirmed_not_committed" | "reconciled_not_committed",
            RecoveryClassification::ConfirmedNotCommitted,
        )
        | (
            "confirmed_committed"
            | "confirmed_noop"
            | "confirmed_not_committed"
            | "reconciled_committed"
            | "reconciled_not_committed",
            RecoveryClassification::Inconclusive,
        )
        | ("inconclusive", RecoveryClassification::Inconclusive) => None,
        _ => return Err(ProvisioningError::Witness),
    };
    let Some(next) = next else {
        return Ok(());
    };
    let terminal = matches!(
        classification,
        RecoveryClassification::ConfirmedNotCommitted
    );
    let updated = sqlx::query("UPDATE georef_provisioning_attempts SET state=$1,terminal_at=CASE WHEN $2 THEN clock_timestamp() ELSE NULL END WHERE attempt_id=$3 AND capability_id=$4 AND state=$5")
        .bind(next).bind(terminal).bind(attempt.attempt_id).bind(attempt.capability_id).bind(attempt.state())
        .execute(&mut *connection).await.map_err(|_| ProvisioningError::Database)?;
    if updated.rows_affected() != 1 {
        return Err(ProvisioningError::Unavailable);
    }
    let event = if terminal {
        "reconciliation_observed"
    } else {
        "reconciliation_failed"
    };
    let data = serde_json::json!({
        "recovery_executor_user_id": executor_id,
        "capability_id": attempt.capability_id,
        "evidence_id": attempt.evidence_id,
        "classification": format!("{classification:?}")
    });
    sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(attempt.attempt_id).bind(event).bind(attempt.original_actor)
        .bind(attempt.correlation_id).bind(&attempt.evidence_class).bind(data)
        .execute(&mut *connection).await.map_err(|_| ProvisioningError::Database)?;
    Ok(())
}

/// Monotonic cancellation of an unconsumed capability. No dispatch authority is returned.
pub async fn revoke(pool: &PgPool, issued: IssuedAttempt) -> Result<(), ProvisioningError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProvisioningError::Database)?;
    let coordinated: Option<String> = sqlx::query_scalar("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .fetch_optional(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    if coordinated.is_none() {
        return Err(ProvisioningError::Database);
    }
    let row = sqlx::query("SELECT state,capability_id,actor_user_id,correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1 FOR UPDATE")
        .bind(issued.attempt_id).fetch_optional(&mut *tx).await.map_err(|_| ProvisioningError::Database)?
        .ok_or(ProvisioningError::Unavailable)?;
    let state: String = row
        .try_get("state")
        .map_err(|_| ProvisioningError::Database)?;
    let capability: Uuid = row
        .try_get("capability_id")
        .map_err(|_| ProvisioningError::Database)?;
    let actor: Uuid = row
        .try_get("actor_user_id")
        .map_err(|_| ProvisioningError::Database)?;
    let correlation: Uuid = row
        .try_get("correlation_id")
        .map_err(|_| ProvisioningError::Database)?;
    if state != "issued" || capability != issued.capability_id || actor != issued.actor.as_uuid() {
        return Err(ProvisioningError::Unavailable);
    }
    sqlx::query("UPDATE georef_provisioning_attempts SET state='revoked',terminal_at=clock_timestamp() WHERE attempt_id=$1")
        .bind(issued.attempt_id).execute(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'revoked',$2,$3,'approved_academic_baseline','{}'::jsonb)")
        .bind(issued.attempt_id).bind(issued.actor.as_uuid()).bind(correlation)
        .execute(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    tx.commit().await.map_err(|_| ProvisioningError::Database)?;
    Ok(())
}

async fn lock_active_authority(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: UserId,
) -> Result<(), ProvisioningError> {
    let coordinated: Option<String> = sqlx::query_scalar("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .fetch_optional(&mut **tx).await.map_err(|_| ProvisioningError::Database)?;
    if coordinated.is_none() {
        return Err(ProvisioningError::Database);
    }
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status::text FROM global_administrators WHERE user_id=$1 FOR UPDATE",
    )
    .bind(actor.as_uuid())
    .fetch_optional(&mut **tx)
    .await
    .map_err(|_| ProvisioningError::Database)?;
    if status.as_deref() != Some("active") {
        return Err(ProvisioningError::Forbidden);
    }
    Ok(())
}

/// Preliminary CLI check; issuance and consumption repeat this coordinated
/// authority decision in their own transactions.
pub(crate) async fn verify_active_operator(
    pool: &PgPool,
    actor: UserId,
    external: &ExternalIdentity,
) -> Result<(), ProvisioningError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProvisioningError::Database)?;
    lock_active_authority(&mut tx, actor).await?;
    let linked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_auth_identities WHERE user_id=$1 AND issuer=$2 AND subject=$3)")
        .bind(actor.as_uuid()).bind(external.issuer().as_str()).bind(external.subject().as_str())
        .fetch_one(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    if !linked {
        return Err(ProvisioningError::Forbidden);
    }
    tx.rollback().await.map_err(|_| ProvisioningError::Database)
}

pub async fn issue(
    pool: &PgPool,
    actor: UserId,
    external: &ExternalIdentity,
    evidence: &ApprovedAcademicBaselineEvidence,
    target: &LocalTarget,
    witness: &StateWitness,
) -> Result<IssuedAttempt, ProvisioningError> {
    let descriptor = target.verify(pool).await?;
    if evidence.target() != target.alias {
        return Err(ProvisioningError::Target);
    }
    let approval = LocalAcademicAuthorization::from_verified_evidence(evidence);
    if approval.target() != target.alias {
        return Err(ProvisioningError::Target);
    }
    witness.validate(approval.candidate())?;
    let (pre_json, post_json) = witness.encode_parts()?;
    let attempt_id = Uuid::new_v4();
    let capability_id = Uuid::new_v4();
    let correlation_id = Uuid::new_v4();
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProvisioningError::Database)?;
    lock_active_authority(&mut tx, actor).await?;
    let linked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_auth_identities WHERE user_id=$1 AND issuer=$2 AND subject=$3)")
        .bind(actor.as_uuid()).bind(external.issuer().as_str()).bind(external.subject().as_str())
        .fetch_one(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    if !linked {
        return Err(ProvisioningError::Forbidden);
    }
    let issued_at: DateTime<Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| ProvisioningError::Database)?;
    sqlx::query("INSERT INTO georef_provisioning_attempts (attempt_id,capability_id,actor_user_id,external_issuer,external_subject,operation,environment,target_descriptor,evidence_class,approval_reference,snapshot_id,schema_version,manifest_sha256,provinces_sha256,localities_sha256,province_count,locality_count,expected_active_snapshot_id,expected_max_sequence,witness_version,pre_state,expected_post_state,exact_active_noop,issued_at,expires_at,correlation_id) VALUES ($1,$2,$3,$4,$5,$6,'bookflow-demo',$7,'approved_academic_baseline','M7-R-D04',$8,1,$9,$10,$11,24,4028,$12,$13,1,$14,$15,$16,$17,$17 + INTERVAL '5 minutes',$18)")
        .bind(attempt_id).bind(capability_id).bind(actor.as_uuid())
        .bind(external.issuer().as_str()).bind(external.subject().as_str())
        .bind(OPERATION).bind(descriptor).bind(INITIAL_SNAPSHOT_ID)
        .bind(MANIFEST_SHA256).bind(INITIAL_PROVINCES_SHA256).bind(INITIAL_LOCALITIES_SHA256)
        .bind(&witness.pre_active_snapshot_id).bind(witness.pre_max_sequence)
        .bind(&pre_json).bind(&post_json).bind(witness.exact_active_noop)
        .bind(issued_at).bind(correlation_id)
        .execute(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'issued',$2,$3,'approved_academic_baseline',$4)")
        .bind(attempt_id).bind(actor.as_uuid()).bind(correlation_id)
        .bind(serde_json::json!({"approval":"M7-R-D04","evidence_id":approval.evidence_id()}))
        .execute(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    tx.commit().await.map_err(|_| ProvisioningError::Database)?;
    Ok(IssuedAttempt {
        attempt_id,
        capability_id,
        actor,
    })
}

pub async fn consume(
    pool: &PgPool,
    issued: IssuedAttempt,
) -> Result<ConsumedAttempt, ProvisioningError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| ProvisioningError::Database)?;
    lock_active_authority(&mut tx, issued.actor).await?;
    let row = sqlx::query("SELECT state,capability_id,actor_user_id,correlation_id,expires_at,clock_timestamp() AS checked_at FROM georef_provisioning_attempts WHERE attempt_id=$1 FOR UPDATE")
        .bind(issued.attempt_id).fetch_optional(&mut *tx).await.map_err(|_| ProvisioningError::Database)?
        .ok_or(ProvisioningError::Unavailable)?;
    let state: String = row
        .try_get("state")
        .map_err(|_| ProvisioningError::Database)?;
    let capability: Uuid = row
        .try_get("capability_id")
        .map_err(|_| ProvisioningError::Database)?;
    let actor: Uuid = row
        .try_get("actor_user_id")
        .map_err(|_| ProvisioningError::Database)?;
    let correlation: Uuid = row
        .try_get("correlation_id")
        .map_err(|_| ProvisioningError::Database)?;
    let expires: DateTime<Utc> = row
        .try_get("expires_at")
        .map_err(|_| ProvisioningError::Database)?;
    let now: DateTime<Utc> = row
        .try_get("checked_at")
        .map_err(|_| ProvisioningError::Database)?;
    if state != "issued" || capability != issued.capability_id || actor != issued.actor.as_uuid() {
        return Err(ProvisioningError::Unavailable);
    }
    if now >= expires {
        sqlx::query("UPDATE georef_provisioning_attempts SET state='expired',terminal_at=$2 WHERE attempt_id=$1")
            .bind(issued.attempt_id).bind(now).execute(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
        sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'expired',$2,$3,'approved_academic_baseline','{}'::jsonb)")
            .bind(issued.attempt_id).bind(issued.actor.as_uuid()).bind(correlation)
            .execute(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
        tx.commit().await.map_err(|_| ProvisioningError::Database)?;
        return Err(ProvisioningError::Unavailable);
    }
    sqlx::query("UPDATE georef_provisioning_attempts SET state='consumed',consumed_at=$2 WHERE attempt_id=$1 AND state='issued'")
        .bind(issued.attempt_id).bind(now).execute(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'consumed',$2,$3,'approved_academic_baseline','{}'::jsonb)")
        .bind(issued.attempt_id).bind(issued.actor.as_uuid()).bind(correlation)
        .execute(&mut *tx).await.map_err(|_| ProvisioningError::Database)?;
    tx.commit().await.map_err(|_| ProvisioningError::Database)?;
    Ok(ConsumedAttempt {
        attempt_id: issued.attempt_id,
        capability_id: issued.capability_id,
        actor: issued.actor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::georef_admission::{AcceptedSnapshot, CatalogState};
    use crate::georef_lifecycle::PersistedCatalog;
    use std::collections::BTreeMap;

    async fn protected_state(pool: &PgPool) -> (Vec<i64>, Option<String>) {
        let mut counts = Vec::new();
        for table in [
            "georef_snapshots",
            "geographic_provinces",
            "geographic_localities",
            "clinics",
            "appointments",
            "clinic_memberships",
        ] {
            counts.push(
                sqlx::query_scalar::<_, i64>(&format!("SELECT count(*) FROM {table}"))
                    .fetch_one(pool)
                    .await
                    .unwrap(),
            );
        }
        let active = sqlx::query_scalar(
            "SELECT active_snapshot_id FROM georef_catalog_state WHERE singleton=TRUE",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        (counts, active)
    }

    fn recovery_fixture(no_op: bool) -> (RecoveredAttempt, LockedPersistedState) {
        let evidence = crate::georef_academic_evidence::verify_approved_local_baseline(
            std::path::Path::new("data/georef"),
            "bookflow-demo",
        )
        .unwrap();
        let candidate = CandidateIdentity::from_candidate(evidence.candidate());
        let accepted = if no_op {
            Some(AcceptedSnapshot {
                snapshot_id: candidate.snapshot_id().to_owned(),
                schema_version: candidate.schema_version(),
                provinces_sha256: candidate.provinces_sha256().to_owned(),
                localities_sha256: candidate.localities_sha256().to_owned(),
                active: true,
            })
        } else {
            None
        };
        let active = accepted
            .as_ref()
            .map(|snapshot| snapshot.snapshot_id.clone());
        let max = accepted.as_ref().map(|_| 1);
        let witness = StateWitness::from_locked_observation(
            candidate,
            active.clone(),
            max,
            LocalityInventory::default(),
            GeographicState::default(),
            LocalityInventory::default(),
            GeographicState::default(),
            no_op,
        )
        .unwrap();
        let accepted_vec = accepted.clone().into_iter().collect();
        let catalog =
            CatalogState::try_new(active, accepted_vec, LocalityInventory::default()).unwrap();
        let persisted = PersistedCatalog::try_new(accepted.clone(), vec![]).unwrap();
        let sequences = accepted
            .into_iter()
            .map(|snapshot| (snapshot.snapshot_id, 1))
            .collect::<BTreeMap<_, _>>();
        let state = LockedPersistedState::try_new(
            catalog,
            persisted,
            max,
            max.map(|_| Utc::now()),
            sequences,
        )
        .unwrap();
        let attempt = RecoveredAttempt {
            attempt_id: Uuid::new_v4(),
            capability_id: Uuid::new_v4(),
            original_actor: Uuid::new_v4(),
            correlation_id: Uuid::new_v4(),
            evidence_class: evidence.evidence_class().to_owned(),
            evidence_id: LocalAcademicAuthorization::from_verified_evidence(&evidence)
                .evidence_id()
                .to_owned(),
            state: "consumed".into(),
            witness,
        };
        (attempt, state)
    }

    #[test]
    fn recovery_requires_complete_pre_state_without_a_marker() {
        let (mut attempt, state) = recovery_fixture(false);
        assert_eq!(
            classify_recovery(&attempt, None, &state),
            RecoveryClassification::ConfirmedNotCommitted
        );
        assert_eq!(
            classify_recovery(&attempt, Some("commit_confirmed"), &state),
            RecoveryClassification::Inconclusive
        );
        let (mut no_op, active_state) = recovery_fixture(true);
        attempt.state = "confirmed_committed".into();
        assert_eq!(
            classify_recovery(&attempt, Some("commit_confirmed"), &active_state),
            RecoveryClassification::ConfirmedCommit
        );
        assert_eq!(
            classify_recovery(&no_op, None, &active_state),
            RecoveryClassification::ConfirmedNotCommitted
        );
        no_op.state = "confirmed_noop".into();
        assert_eq!(
            classify_recovery(&no_op, Some("noop_confirmed"), &active_state),
            RecoveryClassification::ConfirmedNoOp
        );
        assert_eq!(
            classify_recovery(&no_op, Some("commit_confirmed"), &active_state),
            RecoveryClassification::Inconclusive
        );
    }
    #[test]
    fn witness_round_trip_is_lossless_and_bound() {
        let candidate = CandidateIdentity::from_candidate(
            crate::georef_academic_evidence::verify_approved_local_baseline(
                std::path::Path::new("data/georef"),
                "bookflow-demo",
            )
            .unwrap()
            .candidate(),
        );
        let witness = StateWitness::from_locked_observation(
            candidate.clone(),
            None,
            None,
            LocalityInventory::default(),
            GeographicState::default(),
            LocalityInventory::default(),
            GeographicState::default(),
            false,
        )
        .unwrap();
        let decoded = StateWitness::decode_bound(witness.encode().unwrap(), &candidate).unwrap();
        assert_eq!(decoded, witness);
        let (pre, post) = witness.encode_parts().unwrap();
        assert_eq!(
            StateWitness::decode_parts_bound(pre, post, &candidate).unwrap(),
            witness
        );
        let (mut malformed_pre, post) = witness.encode_parts().unwrap();
        malformed_pre["exact_active_noop"] = serde_json::json!(true);
        assert!(matches!(
            StateWitness::decode_parts_bound(malformed_pre, post, &candidate),
            Err(ProvisioningError::Witness)
        ));
    }

    #[test]
    fn target_parser_rejects_other_database_or_host() {
        assert!(
            LocalTarget::from_configuration(
                "bookflow-demo",
                "bookflow-demo",
                "postgres://bookflow:secret@database:5432/bookflow"
            )
            .is_ok()
        );
        assert!(
            LocalTarget::from_configuration(
                "bookflow-demo",
                "bookflow-demo",
                "postgres://bookflow:secret@quality-database:5432/bookflow"
            )
            .is_err()
        );
        assert!(
            LocalTarget::from_configuration(
                "bookflow-demo",
                "bookflow-demo",
                "postgres://bookflow:secret@database:5432/other"
            )
            .is_err()
        );
    }

    #[tokio::test]
    #[ignore = "requires an explicitly provisioned disposable PostgreSQL database"]
    async fn disposable_postgres_issues_and_consumes_once_across_connections() {
        let url = std::env::var("M7_R3_DISPOSABLE_DATABASE_URL")
            .expect("M7_R3_DISPOSABLE_DATABASE_URL must be set for this ignored test");
        assert!(
            url.contains("/bookflow_r3_disposable"),
            "disposable database required"
        );
        let pool = PgPool::connect(&url).await.unwrap();
        let database: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(database, "bookflow_r3_disposable");
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let actor = UserId::new(Uuid::new_v4());
        let issuer = "http://issuer.disposable.invalid";
        let subject = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO users(id) VALUES ($1)")
            .bind(actor.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ($1,$2,$3)")
            .bind(issuer)
            .bind(&subject)
            .bind(actor.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
            .bind(actor.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE administrative_bootstrap_state SET status='completed',user_id=$1,issuer=$2,subject=$3,completed_at=clock_timestamp() WHERE singleton_key='global'")
            .bind(actor.as_uuid()).bind(issuer).bind(&subject).execute(&pool).await.unwrap();
        let external = ExternalIdentity::new(
            issuer.try_into().unwrap(),
            subject.as_str().try_into().unwrap(),
        );
        let evidence = crate::georef_academic_evidence::verify_approved_local_baseline(
            std::path::Path::new("data/georef"),
            "bookflow-demo",
        )
        .unwrap();
        let candidate = CandidateIdentity::from_candidate(evidence.candidate());
        let witness = StateWitness::from_locked_observation(
            candidate.clone(),
            None,
            None,
            LocalityInventory::default(),
            GeographicState::default(),
            LocalityInventory::default(),
            GeographicState::default(),
            false,
        )
        .unwrap();
        let target = LocalTarget {
            alias: "bookflow-demo".into(),
            compose_project: "bookflow-demo".into(),
            database_host: "127.0.0.1".into(),
            database_name: database,
            database_user: "bookflow_test".into(),
        };
        let issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let id = issued.attempt_id();
        let duplicate = IssuedAttempt {
            attempt_id: id,
            capability_id: issued.capability_id,
            actor,
        };
        let (first, second) = tokio::join!(consume(&pool, issued), consume(&pool, duplicate));
        assert_ne!(first.is_ok(), second.is_ok());
        let consumed = first.ok().or_else(|| second.ok()).unwrap();
        let state: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(state, "consumed");
        let original_executor = RecoveryExecutor {
            user_id: actor,
            external: external.clone(),
        };
        let mut same_user_authority = pool.begin().await.unwrap();
        lock_recovery_executor(&mut same_user_authority, &original_executor)
            .await
            .unwrap();
        same_user_authority.rollback().await.unwrap();
        let mut validation = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *validation)
            .await
            .unwrap();
        let valid =
            validate_consumed_attempt(&mut validation, &consumed, &candidate, &target, &evidence)
                .await
                .unwrap();
        assert_eq!(valid.attempt_id(), id);
        assert_eq!(valid.witness(), &witness);
        let wrong_capability = ConsumedAttempt {
            attempt_id: id,
            capability_id: Uuid::new_v4(),
            actor,
        };
        assert!(matches!(
            validate_consumed_attempt(
                &mut validation,
                &wrong_capability,
                &candidate,
                &target,
                &evidence,
            )
            .await,
            Err(ProvisioningError::Unavailable)
        ));
        let wrong_actor = ConsumedAttempt {
            attempt_id: id,
            capability_id: consumed.capability_id,
            actor: UserId::new(Uuid::new_v4()),
        };
        assert!(matches!(
            validate_consumed_attempt(
                &mut validation,
                &wrong_actor,
                &candidate,
                &target,
                &evidence,
            )
            .await,
            Err(ProvisioningError::Forbidden)
        ));
        let mut wrong_target = target.clone();
        wrong_target.database_host = "other-host".into();
        assert!(matches!(
            validate_consumed_attempt(
                &mut validation,
                &consumed,
                &candidate,
                &wrong_target,
                &evidence,
            )
            .await,
            Err(ProvisioningError::Target)
        ));
        let mut candidate_value = serde_json::to_value(&candidate).unwrap();
        candidate_value["snapshot_id"] = serde_json::json!("wrong-candidate");
        let wrong_candidate: CandidateIdentity = serde_json::from_value(candidate_value).unwrap();
        assert!(matches!(
            validate_consumed_attempt(
                &mut validation,
                &consumed,
                &wrong_candidate,
                &target,
                &evidence,
            )
            .await,
            Err(ProvisioningError::Witness)
        ));
        validation.rollback().await.unwrap();
        let non_consumed = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let not_yet_consumed = ConsumedAttempt {
            attempt_id: non_consumed.attempt_id,
            capability_id: non_consumed.capability_id,
            actor,
        };
        let mut non_consumed_connection = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *non_consumed_connection)
            .await
            .unwrap();
        assert!(matches!(
            validate_consumed_attempt(
                &mut non_consumed_connection,
                &not_yet_consumed,
                &candidate,
                &target,
                &evidence,
            )
            .await,
            Err(ProvisioningError::Unavailable)
        ));
        non_consumed_connection.rollback().await.unwrap();
        let mut recovery_connection = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *recovery_connection)
            .await
            .unwrap();
        let recovered = load_for_recovery(&mut recovery_connection, id, &evidence, &target)
            .await
            .unwrap();
        assert_eq!(recovered.state(), "consumed");
        assert_eq!(recovered.witness(), &witness);
        let mut wrong_recovery_target = target.clone();
        wrong_recovery_target.database_host = "wrong-host".into();
        assert!(matches!(
            load_for_recovery(
                &mut recovery_connection,
                id,
                &evidence,
                &wrong_recovery_target
            )
            .await,
            Err(ProvisioningError::Target)
        ));
        recovery_connection.rollback().await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_audit WHERE attempt_id=$1 AND event_type='consumed'")
            .bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
        let commit_before_marker = sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'commit_confirmed',$2,(SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1),'approved_academic_baseline','{}'::jsonb)")
            .bind(id).bind(actor.as_uuid()).execute(&pool).await;
        assert!(
            matches!(commit_before_marker, Err(sqlx::Error::Database(ref db)) if db.message().contains("commit marker requires confirmed_committed"))
        );
        let noop_before_marker = sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'noop_confirmed',$2,(SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1),'approved_academic_baseline','{}'::jsonb)")
            .bind(id).bind(actor.as_uuid()).execute(&pool).await;
        assert!(
            matches!(noop_before_marker, Err(sqlx::Error::Database(ref db)) if db.message().contains("no-op marker requires confirmed_noop"))
        );
        let preserved: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
            "SELECT consumed_at FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let mut commit_tx = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *commit_tx)
            .await
            .unwrap();
        let commit_context =
            validate_consumed_attempt(&mut commit_tx, &consumed, &candidate, &target, &evidence)
                .await
                .unwrap();
        persist_academic_outcome(
            &mut commit_tx,
            &commit_context,
            AcademicSuccessOutcome::Committed,
        )
        .await
        .unwrap();
        commit_tx.commit().await.unwrap();
        let mut closed_connection = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *closed_connection)
            .await
            .unwrap();
        assert!(matches!(
            validate_consumed_attempt(
                &mut closed_connection,
                &consumed,
                &candidate,
                &target,
                &evidence,
            )
            .await,
            Err(ProvisioningError::Unavailable)
        ));
        closed_connection.rollback().await.unwrap();
        let duplicate_marker = sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'commit_confirmed',$2,(SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1),'approved_academic_baseline','{}'::jsonb)")
            .bind(id).bind(actor.as_uuid()).execute(&pool).await;
        assert!(
            matches!(duplicate_marker, Err(sqlx::Error::Database(ref db)) if db.constraint() == Some("georef_one_success_marker"))
        );
        let mismatch_issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let mismatch = consume(&pool, mismatch_issued).await.unwrap();
        sqlx::query("UPDATE georef_provisioning_attempts SET state='confirmed_committed',terminal_at=clock_timestamp() WHERE attempt_id=$1 AND state='consumed'")
            .bind(mismatch.attempt_id()).execute(&pool).await.unwrap();
        let wrong_marker = sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'noop_confirmed',$2,(SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1),'approved_academic_baseline','{}'::jsonb)")
            .bind(mismatch.attempt_id()).bind(actor.as_uuid()).execute(&pool).await;
        assert!(
            matches!(wrong_marker, Err(sqlx::Error::Database(ref db)) if db.message().contains("no-op marker requires confirmed_noop"))
        );
        let immutable_issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let immutable_attempt = consume(&pool, immutable_issued).await.unwrap();
        let immutable_before: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
            "SELECT consumed_at FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(immutable_attempt.attempt_id())
        .fetch_one(&pool)
        .await
        .unwrap();
        let immutable = sqlx::query("UPDATE georef_provisioning_attempts SET state='confirmed_committed',terminal_at=clock_timestamp(),consumed_at=consumed_at + interval '1 microsecond' WHERE attempt_id=$1")
            .bind(immutable_attempt.attempt_id()).execute(&pool).await.expect_err("consumed_at mutation must fail");
        assert!(
            matches!(immutable, sqlx::Error::Database(ref db) if db.message().contains("consumption timestamp is immutable"))
        );
        let immutable_after: (String, chrono::DateTime<chrono::Utc>) = sqlx::query_as(
            "SELECT state,consumed_at FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(immutable_attempt.attempt_id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(immutable_after.0, "consumed");
        assert_eq!(immutable_after.1, immutable_before);
        let temporal_id = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap()
            .attempt_id();
        let temporal_capability = sqlx::query_scalar(
            "SELECT capability_id FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(temporal_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        consume(
            &pool,
            IssuedAttempt {
                attempt_id: temporal_id,
                capability_id: temporal_capability,
                actor,
            },
        )
        .await
        .unwrap();
        let temporal = sqlx::query("UPDATE georef_provisioning_attempts SET state='confirmed_committed',terminal_at=consumed_at - interval '1 second' WHERE attempt_id=$1")
            .bind(temporal_id).execute(&pool).await.expect_err("terminal ordering must fail");
        assert!(
            matches!(temporal, sqlx::Error::Database(ref db) if db.constraint() == Some("georef_attempt_time_order"))
        );
        let temporal_state: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(temporal_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(temporal_state, "consumed");
        let after: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
            "SELECT consumed_at FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(after, preserved);
        let noop_witness = StateWitness::from_locked_observation(
            CandidateIdentity::from_candidate(evidence.candidate()),
            Some(INITIAL_SNAPSHOT_ID.to_owned()),
            Some(1),
            LocalityInventory::default(),
            GeographicState::default(),
            LocalityInventory::default(),
            GeographicState::default(),
            true,
        )
        .unwrap();
        let noop = issue(&pool, actor, &external, &evidence, &target, &noop_witness)
            .await
            .unwrap();
        let noop = consume(&pool, noop).await.unwrap();
        let mut noop_tx = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *noop_tx)
            .await
            .unwrap();
        let noop_context = validate_consumed_attempt(
            &mut noop_tx,
            &noop,
            &CandidateIdentity::from_candidate(evidence.candidate()),
            &target,
            &evidence,
        )
        .await
        .unwrap();
        assert!(noop_context.exact_active_noop());
        persist_academic_outcome(&mut noop_tx, &noop_context, AcademicSuccessOutcome::NoOp)
            .await
            .unwrap();
        noop_tx.commit().await.unwrap();
        let failed_outcome_issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let failed_outcome = consume(&pool, failed_outcome_issued).await.unwrap();
        sqlx::query("CREATE FUNCTION m7_disposable_success_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.event_type='commit_confirmed' THEN RAISE EXCEPTION 'disposable success marker failure'; END IF; RETURN NEW; END $$")
            .execute(&pool).await.unwrap();
        sqlx::query("CREATE TRIGGER m7_disposable_success_failure BEFORE INSERT ON georef_provisioning_audit FOR EACH ROW EXECUTE FUNCTION m7_disposable_success_failure()")
            .execute(&pool).await.unwrap();
        let mut failed_outcome_tx = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *failed_outcome_tx)
            .await
            .unwrap();
        let failed_context = validate_consumed_attempt(
            &mut failed_outcome_tx,
            &failed_outcome,
            &candidate,
            &target,
            &evidence,
        )
        .await
        .unwrap();
        assert!(matches!(
            persist_academic_outcome(
                &mut failed_outcome_tx,
                &failed_context,
                AcademicSuccessOutcome::Committed,
            )
            .await,
            Err(ProvisioningError::Database)
        ));
        failed_outcome_tx.rollback().await.unwrap();
        sqlx::query("DROP TRIGGER m7_disposable_success_failure ON georef_provisioning_audit")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DROP FUNCTION m7_disposable_success_failure()")
            .execute(&pool)
            .await
            .unwrap();
        let failed_outcome_state: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(failed_outcome.attempt_id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(failed_outcome_state, "consumed");
        let false_marker_count: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_audit WHERE attempt_id=$1 AND event_type='commit_confirmed'")
            .bind(failed_outcome.attempt_id()).fetch_one(&pool).await.unwrap();
        assert_eq!(false_marker_count, 0);

        let stale_witness = StateWitness::from_locked_observation(
            candidate.clone(),
            Some("stale-active".into()),
            None,
            LocalityInventory::default(),
            GeographicState::default(),
            LocalityInventory::default(),
            GeographicState::default(),
            false,
        )
        .unwrap();
        let stale_issued = issue(&pool, actor, &external, &evidence, &target, &stale_witness)
            .await
            .unwrap();
        let stale_consumed = consume(&pool, stale_issued).await.unwrap();
        let snapshot_count_before: i64 =
            sqlx::query_scalar("SELECT count(*) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap();
        let stale_result = crate::georef_transaction_sqlx::SqlxExecutionBoundary::new(pool.clone())
            .admit_academic_once(stale_consumed, &evidence, &target)
            .await;
        assert!(
            matches!(stale_result, Err(ref error) if error.cause == crate::georef_transaction::TransactionCause::InvalidPersistedState)
        );
        let snapshot_count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_snapshots")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(snapshot_count_after, snapshot_count_before);

        let closed_issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let closed = consume(&pool, closed_issued).await.unwrap();
        sqlx::query("UPDATE georef_provisioning_attempts SET state='confirmed_not_committed',terminal_at=clock_timestamp() WHERE attempt_id=$1 AND state='consumed'")
            .bind(closed.attempt_id()).execute(&pool).await.unwrap();
        let closed_result =
            crate::georef_transaction_sqlx::SqlxExecutionBoundary::new(pool.clone())
                .admit_academic_once(closed, &evidence, &target)
                .await;
        assert!(
            matches!(closed_result, Err(ref error) if error.cause == crate::georef_transaction::TransactionCause::AuthorizationMismatch)
        );
        let closed_snapshot_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(closed_snapshot_count, snapshot_count_before);
        assert!(sqlx::query("UPDATE georef_provisioning_attempts SET state='issued',consumed_at=NULL,terminal_at=NULL WHERE attempt_id=$1")
            .bind(id).execute(&pool).await.is_err());
        assert!(sqlx::query("UPDATE georef_provisioning_attempts SET state='issued',consumed_at=NULL WHERE attempt_id=$1")
            .bind(id).execute(&pool).await.is_err());
        assert!(sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'reconciliation_observed',$2,$3,'approved_academic_baseline','{}'::jsonb)")
            .bind(id).bind(actor.as_uuid()).bind(Uuid::new_v4()).execute(&pool).await.is_err());

        // Copy only into this disposable database to exercise PostgreSQL-time expiry.
        let expired_id = Uuid::new_v4();
        let expired_capability = Uuid::new_v4();
        sqlx::query("INSERT INTO georef_provisioning_attempts SELECT (jsonb_populate_record(NULL::georef_provisioning_attempts,to_jsonb(a) || jsonb_build_object('attempt_id',$2,'capability_id',$3,'correlation_id',$4,'issued_at',a.issued_at - interval '6 minutes','expires_at',a.expires_at - interval '6 minutes','state','issued','consumed_at',NULL,'terminal_at',NULL))).* FROM georef_provisioning_attempts a WHERE attempt_id=$1")
            .bind(id).bind(expired_id).bind(expired_capability).bind(Uuid::new_v4())
            .execute(&pool).await.unwrap();
        assert!(matches!(
            consume(
                &pool,
                IssuedAttempt {
                    attempt_id: expired_id,
                    capability_id: expired_capability,
                    actor
                }
            )
            .await,
            Err(ProvisioningError::Unavailable)
        ));
        let expired_state: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(expired_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(expired_state, "expired");

        let failed_audit = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let failed_id = failed_audit.attempt_id();
        sqlx::query("CREATE FUNCTION m7_disposable_audit_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.event_type='consumed' THEN RAISE EXCEPTION 'disposable audit failure'; END IF; RETURN NEW; END $$")
            .execute(&pool).await.unwrap();
        sqlx::query("CREATE TRIGGER m7_disposable_audit_failure BEFORE INSERT ON georef_provisioning_audit FOR EACH ROW EXECUTE FUNCTION m7_disposable_audit_failure()")
            .execute(&pool).await.unwrap();
        assert!(matches!(
            consume(
                &pool,
                IssuedAttempt {
                    attempt_id: failed_id,
                    capability_id: failed_audit.capability_id,
                    actor
                }
            )
            .await,
            Err(ProvisioningError::Database)
        ));
        sqlx::query("DROP TRIGGER m7_disposable_audit_failure ON georef_provisioning_audit")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DROP FUNCTION m7_disposable_audit_failure()")
            .execute(&pool)
            .await
            .unwrap();
        let unchanged: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(failed_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(unchanged, "issued");

        let revoke_issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let revoked_id = revoke_issued.attempt_id();
        revoke(&pool, revoke_issued).await.unwrap();
        let revoked_state: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(revoked_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(revoked_state, "revoked");

        // These consumed attempts survive loss of their in-memory consumption
        // contexts and are recovered by a different administrator below.
        let recovery_issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let recovery_id = recovery_issued.attempt_id();
        consume(&pool, recovery_issued).await.unwrap();
        let failed_recovery_issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let failed_recovery_id = failed_recovery_issued.attempt_id();
        let failed_recovery_consumed = consume(&pool, failed_recovery_issued).await.unwrap();

        let second_issued = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let mut revocation = pool.begin().await.unwrap();
        sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
            .fetch_one(&mut *revocation).await.unwrap();
        let contender_pool = pool.clone();
        let mut contender =
            tokio::spawn(async move { consume(&contender_pool, second_issued).await });
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(100), &mut contender)
                .await
                .is_err()
        );
        sqlx::query("UPDATE global_administrators SET status='inactive',revoked_at=clock_timestamp() WHERE user_id=$1")
            .bind(actor.as_uuid()).execute(&mut *revocation).await.unwrap();
        revocation.commit().await.unwrap();
        assert!(matches!(
            contender.await.unwrap(),
            Err(ProvisioningError::Forbidden)
        ));
        let still_terminal: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(still_terminal, "confirmed_committed");

        let executor_id = UserId::new(Uuid::new_v4());
        let executor_subject = Uuid::new_v4().to_string();
        let executor = RecoveryExecutor {
            user_id: executor_id,
            external: ExternalIdentity::new(
                issuer.try_into().unwrap(),
                executor_subject.as_str().try_into().unwrap(),
            ),
        };
        sqlx::query("INSERT INTO users(id) VALUES ($1)")
            .bind(executor_id.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        let mut denied = pool.begin().await.unwrap();
        assert!(matches!(
            lock_recovery_executor(&mut denied, &executor).await,
            Err(ProvisioningError::Forbidden)
        ));
        denied.rollback().await.unwrap();
        sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ($1,$2,$3)")
            .bind(issuer)
            .bind(&executor_subject)
            .bind(executor_id.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        let mut denied = pool.begin().await.unwrap();
        assert!(matches!(
            lock_recovery_executor(&mut denied, &executor).await,
            Err(ProvisioningError::Forbidden)
        ));
        denied.rollback().await.unwrap();
        sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
            .bind(executor_id.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        let protected_before = protected_state(&pool).await;
        let (_, empty_state) = recovery_fixture(false);
        let mut recovery_tx = pool.begin().await.unwrap();
        lock_recovery_executor(&mut recovery_tx, &executor)
            .await
            .unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *recovery_tx)
            .await
            .unwrap();
        let recovered = load_for_recovery(&mut recovery_tx, recovery_id, &evidence, &target)
            .await
            .unwrap();
        assert_eq!(recovered.original_actor, actor.as_uuid());
        assert_eq!(
            recovery_success_marker(&mut recovery_tx, &recovered)
                .await
                .unwrap(),
            None
        );
        let classified = classify_recovery(&recovered, None, &empty_state);
        assert_eq!(classified, RecoveryClassification::ConfirmedNotCommitted);
        persist_recovery_observation(&mut recovery_tx, &recovered, &executor, classified)
            .await
            .unwrap();
        recovery_tx.commit().await.unwrap();
        let row = sqlx::query("SELECT a.state,a.actor_user_id AS attempt_actor,g.actor_user_id AS audit_actor,g.event_data FROM georef_provisioning_attempts a JOIN georef_provisioning_audit g USING (attempt_id) WHERE a.attempt_id=$1 AND g.event_type='reconciliation_observed'")
            .bind(recovery_id).fetch_one(&pool).await.unwrap();
        assert_eq!(
            row.try_get::<String, _>("state").unwrap(),
            "confirmed_not_committed"
        );
        assert_eq!(
            row.try_get::<Uuid, _>("attempt_actor").unwrap(),
            actor.as_uuid()
        );
        assert_eq!(
            row.try_get::<Uuid, _>("audit_actor").unwrap(),
            actor.as_uuid()
        );
        let data: serde_json::Value = row.try_get("event_data").unwrap();
        assert_eq!(
            data["recovery_executor_user_id"],
            serde_json::json!(executor_id.as_uuid())
        );
        let mut audit_failure_tx = pool.begin().await.unwrap();
        lock_recovery_executor(&mut audit_failure_tx, &executor)
            .await
            .unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *audit_failure_tx)
            .await
            .unwrap();
        let failed_attempt = load_for_recovery(
            &mut audit_failure_tx,
            failed_recovery_id,
            &evidence,
            &target,
        )
        .await
        .unwrap();
        let invalid_executor = RecoveryExecutor {
            user_id: UserId::new(Uuid::nil()),
            external: executor.external.clone(),
        };
        assert!(matches!(
            persist_recovery_observation(
                &mut audit_failure_tx,
                &failed_attempt,
                &invalid_executor,
                RecoveryClassification::ConfirmedNotCommitted
            )
            .await,
            Err(ProvisioningError::Forbidden)
        ));
        sqlx::query("CREATE FUNCTION m7_recovery_audit_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.event_type='reconciliation_observed' THEN RAISE EXCEPTION 'disposable recovery audit failure'; END IF; RETURN NEW; END $$")
            .execute(&mut *audit_failure_tx).await.unwrap();
        sqlx::query("CREATE TRIGGER m7_recovery_audit_failure BEFORE INSERT ON georef_provisioning_audit FOR EACH ROW EXECUTE FUNCTION m7_recovery_audit_failure()")
            .execute(&mut *audit_failure_tx).await.unwrap();
        assert!(matches!(
            persist_recovery_observation(
                &mut audit_failure_tx,
                &failed_attempt,
                &executor,
                RecoveryClassification::ConfirmedNotCommitted
            )
            .await,
            Err(ProvisioningError::Database)
        ));
        audit_failure_tx.rollback().await.unwrap();
        let unchanged: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(failed_recovery_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(unchanged, "consumed");

        let mut in_flight = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *in_flight)
            .await
            .unwrap();
        validate_consumed_attempt(
            &mut in_flight,
            &failed_recovery_consumed,
            &candidate,
            &target,
            &evidence,
        )
        .await
        .unwrap();
        let mut recovery = Box::pin(
            crate::georef_transaction_sqlx::SqlxTechnicalDriver::new(pool.clone())
                .reconcile_academic(failed_recovery_id, &evidence, &target, &executor),
        );
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(100), &mut recovery)
                .await
                .is_err()
        );
        in_flight.rollback().await.unwrap();
        assert_eq!(
            recovery.await.unwrap(),
            RecoveryClassification::ConfirmedNotCommitted
        );
        let mut stale_dispatch = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(0x4745_4f52_4546_i64)
            .execute(&mut *stale_dispatch)
            .await
            .unwrap();
        assert!(matches!(
            validate_consumed_attempt(
                &mut stale_dispatch,
                &failed_recovery_consumed,
                &candidate,
                &target,
                &evidence
            )
            .await,
            Err(ProvisioningError::Unavailable)
        ));
        stale_dispatch.rollback().await.unwrap();
        let prior_events: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_audit WHERE attempt_id=$1 AND event_type='reconciliation_observed'")
            .bind(failed_recovery_id).fetch_one(&pool).await.unwrap();
        assert_eq!(prior_events, 1);
        assert_eq!(
            crate::georef_transaction_sqlx::SqlxTechnicalDriver::new(pool.clone())
                .reconcile_academic(failed_recovery_id, &evidence, &target, &executor)
                .await
                .unwrap(),
            RecoveryClassification::ConfirmedNotCommitted
        );
        let events_after: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_audit WHERE attempt_id=$1 AND event_type='reconciliation_observed'")
            .bind(failed_recovery_id).fetch_one(&pool).await.unwrap();
        assert_eq!(events_after, prior_events);
        sqlx::query("UPDATE global_administrators SET status='inactive',revoked_at=clock_timestamp() WHERE user_id=$1")
            .bind(executor_id.as_uuid()).execute(&pool).await.unwrap();
        let mut revoked_executor = pool.begin().await.unwrap();
        assert!(matches!(
            lock_recovery_executor(&mut revoked_executor, &executor).await,
            Err(ProvisioningError::Forbidden)
        ));
        revoked_executor.rollback().await.unwrap();
        assert_eq!(protected_state(&pool).await, protected_before);
    }

    #[tokio::test]
    #[ignore = "requires the isolated bookflow_r3_disposable PostgreSQL target"]
    async fn disposable_academic_admission_and_exact_active_noop() {
        let url = std::env::var("M7_R3_DISPOSABLE_DATABASE_URL").unwrap();
        let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
        let pool = PgPool::connect_with(options).await.unwrap();
        let db: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(&pool)
            .await
            .unwrap();
        let role: String = sqlx::query_scalar("SELECT current_user")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(db, "bookflow_r3_disposable");
        assert_eq!(role, "bookflow_test");
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let actor = UserId::new(Uuid::new_v4());
        let issuer = "http://issuer.disposable.invalid";
        let subject = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO users(id) VALUES ($1)")
            .bind(actor.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ($1,$2,$3)")
            .bind(issuer)
            .bind(&subject)
            .bind(actor.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
            .bind(actor.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE administrative_bootstrap_state SET status='completed',user_id=$1,issuer=$2,subject=$3,completed_at=clock_timestamp() WHERE singleton_key='global'")
            .bind(actor.as_uuid()).bind(issuer).bind(&subject).execute(&pool).await.unwrap();
        let external = ExternalIdentity::new(
            issuer.try_into().unwrap(),
            subject.as_str().try_into().unwrap(),
        );
        let evidence = crate::georef_academic_evidence::verify_approved_local_baseline(
            std::path::Path::new("data/georef"),
            "bookflow-demo",
        )
        .unwrap();
        let target = LocalTarget {
            alias: "bookflow-demo".into(),
            compose_project: "bookflow-demo".into(),
            database_host: "127.0.0.1".into(),
            database_name: db,
            database_user: role,
        };
        let prior_sequence: Option<i64> =
            sqlx::query_scalar("SELECT max(admission_sequence) FROM georef_snapshots")
                .fetch_one(&pool)
                .await
                .unwrap();
        let before =
            crate::georef_transaction_sqlx::capture_academic_witness(pool.clone(), &evidence)
                .await
                .unwrap();
        let first = issue(&pool, actor, &external, &evidence, &target, &before)
            .await
            .unwrap();
        let first_id = first.attempt_id();
        let consumed = consume(&pool, first).await.unwrap();
        let result = crate::georef_transaction_sqlx::SqlxExecutionBoundary::new(pool.clone())
            .admit_academic_once(consumed, &evidence, &target)
            .await
            .unwrap();
        assert!(matches!(
            result,
            crate::georef_transaction::AdmissionResult::Confirmed(_)
        ));
        let first_state: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(first_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(first_state, "confirmed_committed");
        let binding: (String, String, String, i64) = sqlx::query_as(
            "SELECT snapshot_id,trim(provinces_sha256),trim(localities_sha256),admission_sequence FROM georef_snapshots WHERE snapshot_id=$1",
        )
        .bind(INITIAL_SNAPSHOT_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(binding.0, INITIAL_SNAPSHOT_ID);
        assert_eq!(binding.1, INITIAL_PROVINCES_SHA256);
        assert_eq!(binding.2, INITIAL_LOCALITIES_SHA256);
        assert_eq!(binding.3, prior_sequence.unwrap_or(0) + 1);
        let committed_markers: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_audit WHERE attempt_id=$1 AND event_type='commit_confirmed'")
            .bind(first_id).fetch_one(&pool).await.unwrap();
        assert_eq!(committed_markers, 1);
        let provinces: i64 = sqlx::query_scalar("SELECT count(*) FROM geographic_provinces")
            .fetch_one(&pool)
            .await
            .unwrap();
        let localities: i64 = sqlx::query_scalar("SELECT count(*) FROM geographic_localities")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((provinces, localities), (24, 4028));
        let active: Option<String> = sqlx::query_scalar(
            "SELECT active_snapshot_id FROM georef_catalog_state WHERE singleton=TRUE",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(active.as_deref(), Some(INITIAL_SNAPSHOT_ID));
        let snapshot_before: serde_json::Value = sqlx::query_scalar("SELECT COALESCE(jsonb_agg(to_jsonb(s) ORDER BY admission_sequence),'[]'::jsonb) FROM georef_snapshots s")
            .fetch_one(&pool).await.unwrap();
        let geography_before: serde_json::Value = sqlx::query_scalar("SELECT jsonb_build_object('provinces',(SELECT COALESCE(jsonb_agg(to_jsonb(p) ORDER BY id),'[]'::jsonb) FROM geographic_provinces p),'localities',(SELECT COALESCE(jsonb_agg(to_jsonb(l) ORDER BY id),'[]'::jsonb) FROM geographic_localities l))")
            .fetch_one(&pool).await.unwrap();
        let noop_witness =
            crate::georef_transaction_sqlx::capture_academic_witness(pool.clone(), &evidence)
                .await
                .unwrap();
        let second = issue(&pool, actor, &external, &evidence, &target, &noop_witness)
            .await
            .unwrap();
        let second_id = second.attempt_id();
        let consumed = consume(&pool, second).await.unwrap();
        crate::georef_transaction_sqlx::SqlxExecutionBoundary::new(pool.clone())
            .admit_academic_once(consumed, &evidence, &target)
            .await
            .unwrap();
        let noop_state: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(second_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(noop_state, "confirmed_noop");
        let noop_markers: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_audit WHERE attempt_id=$1 AND event_type='noop_confirmed'")
            .bind(second_id).fetch_one(&pool).await.unwrap();
        assert_eq!(noop_markers, 1);
        let snapshot_after: serde_json::Value = sqlx::query_scalar("SELECT COALESCE(jsonb_agg(to_jsonb(s) ORDER BY admission_sequence),'[]'::jsonb) FROM georef_snapshots s")
            .fetch_one(&pool).await.unwrap();
        let geography_after: serde_json::Value = sqlx::query_scalar("SELECT jsonb_build_object('provinces',(SELECT COALESCE(jsonb_agg(to_jsonb(p) ORDER BY id),'[]'::jsonb) FROM geographic_provinces p),'localities',(SELECT COALESCE(jsonb_agg(to_jsonb(l) ORDER BY id),'[]'::jsonb) FROM geographic_localities l))")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(snapshot_after, snapshot_before);
        assert_eq!(geography_after, geography_before);
    }
}
