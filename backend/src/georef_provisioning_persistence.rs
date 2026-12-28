//! Durable authorization foundation. This module cannot dispatch geography.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, Row};
use uuid::Uuid;

use crate::{
    georef_academic_evidence::{ApprovedAcademicBaselineEvidence, MANIFEST_SHA256, OPERATION},
    georef_admission::LocalityInventory,
    georef_authorization::LocalAcademicAuthorization,
    georef_transaction::{CandidateIdentity, GeographicState},
    georef_validation::{INITIAL_LOCALITIES_SHA256, INITIAL_PROVINCES_SHA256, INITIAL_SNAPSHOT_ID},
    identity::{ExternalIdentity, UserId},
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
        if self.alias != "bookflow-demo" || self.compose_project != "bookflow-demo" {
            return Err(ProvisioningError::Target);
        }
        let row = sqlx::query("SELECT current_database() AS db, current_user AS db_user, inet_server_port() AS db_port")
            .fetch_one(pool).await.map_err(|_| ProvisioningError::Database)?;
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
            .fetch_one(pool).await.map_err(|_| ProvisioningError::Database)?;
        let bootstrap: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM administrative_bootstrap_state WHERE singleton_key='global' AND status='completed')")
            .fetch_one(pool).await.map_err(|_| ProvisioningError::Database)?;
        let singleton: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM georef_catalog_state WHERE singleton=TRUE)",
        )
        .fetch_one(pool)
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
pub(crate) struct ValidatedAttemptContext {
    attempt_id: Uuid,
    witness: StateWitness,
    exact_active_noop: bool,
}
impl ValidatedAttemptContext {
    pub(crate) fn attempt_id(&self) -> Uuid {
        self.attempt_id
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
    let row = sqlx::query("SELECT capability_id,actor_user_id,operation,environment,target_descriptor,evidence_class,approval_reference,snapshot_id,schema_version,manifest_sha256,provinces_sha256,localities_sha256,province_count,locality_count,witness_version,pre_state,expected_post_state,exact_active_noop,state FROM georef_provisioning_attempts WHERE attempt_id=$1 FOR UPDATE")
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
    let (database, user, port): (String, String, i32) =
        sqlx::query_as("SELECT current_database(), current_user, inet_server_port()")
            .fetch_one(&mut *connection)
            .await
            .map_err(|_| ProvisioningError::Database)?;
    if descriptor
        != serde_json::json!({"alias": target.alias, "compose_project": target.compose_project, "host": target.database_host, "database": database, "user": user, "port": port})
    {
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
    let exact_active_noop: bool = row
        .try_get("exact_active_noop")
        .map_err(|_| ProvisioningError::Database)?;
    if witness.exact_active_noop != exact_active_noop {
        return Err(ProvisioningError::Witness);
    }
    Ok(ValidatedAttemptContext {
        attempt_id: consumed.attempt_id,
        witness,
        exact_active_noop,
    })
}

impl ConsumedAttempt {
    pub fn attempt_id(&self) -> Uuid {
        self.attempt_id
    }
}

/// A read-only restart view; it cannot authorize dispatch or reconciliation.
pub(crate) struct RecoveredAttempt {
    attempt_id: Uuid,
    state: String,
    witness: StateWitness,
}

#[allow(dead_code)] // M7-R3-B consumes this read-only recovery context.
impl RecoveredAttempt {
    pub fn attempt_id(&self) -> Uuid {
        self.attempt_id
    }
    pub fn state(&self) -> &str {
        &self.state
    }
    pub fn witness(&self) -> &StateWitness {
        &self.witness
    }
}

#[allow(dead_code)] // M7-R3-B performs the authenticated reconciliation call.
pub(crate) async fn load_for_recovery(
    pool: &PgPool,
    attempt_id: Uuid,
    actor: UserId,
    evidence: &ApprovedAcademicBaselineEvidence,
    target: &LocalTarget,
) -> Result<RecoveredAttempt, ProvisioningError> {
    let descriptor = target.verify(pool).await?;
    let approval = LocalAcademicAuthorization::from_verified_evidence(evidence);
    if approval.target() != target.alias {
        return Err(ProvisioningError::Target);
    }
    let row = sqlx::query("SELECT actor_user_id,operation,environment,target_descriptor,evidence_class,approval_reference,snapshot_id,schema_version,manifest_sha256,provinces_sha256,localities_sha256,province_count,locality_count,witness_version,pre_state,expected_post_state,exact_active_noop,state FROM georef_provisioning_attempts WHERE attempt_id=$1")
        .bind(attempt_id).fetch_optional(pool).await.map_err(|_| ProvisioningError::Database)?
        .ok_or(ProvisioningError::Unavailable)?;
    let actor_id: Uuid = row
        .try_get("actor_user_id")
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
    if actor_id != actor.as_uuid()
        || operation != OPERATION
        || environment != target.alias
        || stored_target != descriptor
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
    if witness.exact_active_noop != no_op {
        return Err(ProvisioningError::Witness);
    }
    Ok(RecoveredAttempt {
        attempt_id,
        state: row
            .try_get("state")
            .map_err(|_| ProvisioningError::Database)?,
        witness,
    })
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
            candidate,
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
        let state: String = sqlx::query_scalar(
            "SELECT state FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(state, "consumed");
        let recovered = load_for_recovery(&pool, id, actor, &evidence, &target)
            .await
            .unwrap();
        assert_eq!(recovered.state(), "consumed");
        assert_eq!(recovered.witness(), &witness);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_audit WHERE attempt_id=$1 AND event_type='consumed'")
            .bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
        let commit_before_marker = sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'commit_confirmed',$2,(SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1),'approved_academic_baseline','{}'::jsonb)")
            .bind(id).bind(actor.as_uuid()).execute(&pool).await;
        assert!(commit_before_marker.is_err());
        sqlx::query("UPDATE georef_provisioning_attempts SET state='confirmed_committed',terminal_at=clock_timestamp() WHERE attempt_id=$1")
            .bind(id).execute(&pool).await.unwrap();
        let preserved: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
            "SELECT consumed_at FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'commit_confirmed',$2,(SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1),'approved_academic_baseline','{}'::jsonb)")
            .bind(id).bind(actor.as_uuid()).execute(&pool).await.is_ok());
        assert!(sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'commit_confirmed',$2,(SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1),'approved_academic_baseline','{}'::jsonb)")
            .bind(id).bind(actor.as_uuid()).execute(&pool).await.is_err());
        let immutable = sqlx::query("UPDATE georef_provisioning_attempts SET consumed_at=issued_at + interval '1 second' WHERE attempt_id=$1")
            .bind(id).execute(&pool).await.expect_err("consumed_at mutation must fail");
        assert!(
            matches!(immutable, sqlx::Error::Database(ref db) if db.message().contains("consumption timestamp is immutable"))
        );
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
        assert!(sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'noop_confirmed',$2,(SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1),'approved_academic_baseline','{}'::jsonb)")
            .bind(id).bind(actor.as_uuid()).execute(&pool).await.is_err());
        let noop = issue(&pool, actor, &external, &evidence, &target, &witness)
            .await
            .unwrap();
        let mut noop_tx = pool.begin().await.unwrap();
        sqlx::query("UPDATE georef_provisioning_attempts SET state='confirmed_noop',terminal_at=clock_timestamp() WHERE attempt_id=$1 AND state='issued'")
            .bind(noop.attempt_id()).execute(&mut *noop_tx).await.unwrap();
        let noop_correlation: Uuid = sqlx::query_scalar(
            "SELECT correlation_id FROM georef_provisioning_attempts WHERE attempt_id=$1",
        )
        .bind(noop.attempt_id())
        .fetch_one(&mut *noop_tx)
        .await
        .unwrap();
        sqlx::query("INSERT INTO georef_provisioning_audit(attempt_id,event_type,actor_user_id,correlation_id,evidence_class,event_data) VALUES ($1,'noop_confirmed',$2,$3,'approved_academic_baseline',$4)")
            .bind(noop.attempt_id()).bind(actor.as_uuid()).bind(noop_correlation).bind(serde_json::json!({"witness": witness})).execute(&mut *noop_tx).await.unwrap();
        noop_tx.commit().await.unwrap();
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
    }
}
