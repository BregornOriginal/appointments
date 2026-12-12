use crate::{
    global_authority::{GlobalAdministrator, GlobalAdministratorStatus},
    identity::UserId,
};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Row, Transaction};
use std::{future::Future, pin::Pin};
use thiserror::Error;

pub type AuthorityFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, GlobalAuthorityPersistenceError>> + Send + 'a>>;

#[derive(Debug, Error)]
pub enum GlobalAuthorityPersistenceError {
    #[error("global authority record not found")]
    NotFound,
    #[error("global authority persistence integrity failure: {0}")]
    Integrity(String),
    #[error("foreign-key integrity violation")]
    ForeignKey(#[source] sqlx::Error),
    #[error("unique constraint violation")]
    Unique(#[source] sqlx::Error),
    #[error("check constraint violation")]
    Constraint(#[source] sqlx::Error),
    #[error("serialization or deadlock conflict")]
    Concurrency(#[source] sqlx::Error),
    #[error("database persistence failure")]
    Database(#[source] sqlx::Error),
}

fn classify(source: sqlx::Error) -> GlobalAuthorityPersistenceError {
    let code = source.as_database_error().and_then(|e| e.code());
    match code.as_deref() {
        Some("40001") | Some("40P01") => GlobalAuthorityPersistenceError::Concurrency(source),
        Some("23503") => GlobalAuthorityPersistenceError::ForeignKey(source),
        Some("23505") => GlobalAuthorityPersistenceError::Unique(source),
        Some("23514") => GlobalAuthorityPersistenceError::Constraint(source),
        _ => GlobalAuthorityPersistenceError::Database(source),
    }
}

fn authority_from_row(
    row: &sqlx::postgres::PgRow,
) -> Result<GlobalAdministrator, GlobalAuthorityPersistenceError> {
    let user_id: uuid::Uuid = row
        .try_get("user_id")
        .map_err(|e| GlobalAuthorityPersistenceError::Integrity(e.to_string()))?;
    let status: String = row
        .try_get("status")
        .map_err(|e| GlobalAuthorityPersistenceError::Integrity(e.to_string()))?;
    let created_at: DateTime<Utc> = row
        .try_get("created_at")
        .map_err(|e| GlobalAuthorityPersistenceError::Integrity(e.to_string()))?;
    let revoked_at: Option<DateTime<Utc>> = row
        .try_get("revoked_at")
        .map_err(|e| GlobalAuthorityPersistenceError::Integrity(e.to_string()))?;
    let status = match status.as_str() {
        "active" => GlobalAdministratorStatus::Active,
        "inactive" => GlobalAdministratorStatus::Inactive,
        _ => {
            return Err(GlobalAuthorityPersistenceError::Integrity(
                "invalid authority status".into(),
            ));
        }
    };
    GlobalAdministrator::rehydrate(UserId::new(user_id), status, created_at, revoked_at)
        .map_err(|e| GlobalAuthorityPersistenceError::Integrity(e.to_string()))
}

pub trait GlobalAuthorityRepository: Send + Sync {
    fn get<'a>(&'a self, user_id: UserId) -> AuthorityFuture<'a, Option<GlobalAdministrator>>;
    fn list<'a>(&'a self) -> AuthorityFuture<'a, Vec<GlobalAdministrator>>;
}

#[derive(Clone)]
pub struct PostgresGlobalAuthorityRepository {
    pool: PgPool,
}

#[allow(dead_code)]
impl PostgresGlobalAuthorityRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub(crate) async fn get_in_transaction(
        tx: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> Result<Option<GlobalAdministrator>, GlobalAuthorityPersistenceError> {
        let row = sqlx::query("SELECT user_id,status::text,created_at,revoked_at FROM global_administrators WHERE user_id=$1")
            .bind(user_id.as_uuid()).fetch_optional(&mut **tx).await.map_err(classify)?;
        row.as_ref().map(authority_from_row).transpose()
    }

    pub(crate) async fn list_in_transaction(
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<Vec<GlobalAdministrator>, GlobalAuthorityPersistenceError> {
        let rows = sqlx::query("SELECT user_id,status::text,created_at,revoked_at FROM global_administrators ORDER BY user_id")
            .fetch_all(&mut **tx).await.map_err(classify)?;
        rows.iter().map(authority_from_row).collect()
    }

    pub(crate) async fn count_active_in_transaction(
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<i64, GlobalAuthorityPersistenceError> {
        sqlx::query_scalar("SELECT count(*) FROM global_administrators WHERE status='active'")
            .fetch_one(&mut **tx)
            .await
            .map_err(classify)
    }

    pub(crate) async fn lock_coordination_in_transaction(
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<(), GlobalAuthorityPersistenceError> {
        let found: Option<String> = sqlx::query_scalar("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
            .fetch_optional(&mut **tx).await.map_err(classify)?;
        found.map(|_| ()).ok_or_else(|| {
            GlobalAuthorityPersistenceError::Integrity("missing global coordination row".into())
        })
    }

    #[allow(dead_code)]
    pub(crate) async fn begin_locked_transaction(
        pool: &PgPool,
    ) -> Result<Transaction<'_, Postgres>, GlobalAuthorityPersistenceError> {
        let mut tx = pool.begin().await.map_err(classify)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(classify)?;
        Self::lock_coordination_in_transaction(&mut tx).await?;
        Ok(tx)
    }
}

impl GlobalAuthorityRepository for PostgresGlobalAuthorityRepository {
    fn get<'a>(&'a self, user_id: UserId) -> AuthorityFuture<'a, Option<GlobalAdministrator>> {
        Box::pin(async move {
            let row = sqlx::query("SELECT user_id,status::text,created_at,revoked_at FROM global_administrators WHERE user_id=$1")
                .bind(user_id.as_uuid())
                .fetch_optional(&self.pool)
                .await
                .map_err(classify)?;
            row.as_ref().map(authority_from_row).transpose()
        })
    }
    fn list<'a>(&'a self) -> AuthorityFuture<'a, Vec<GlobalAdministrator>> {
        Box::pin(async move {
            let rows = sqlx::query("SELECT user_id,status::text,created_at,revoked_at FROM global_administrators ORDER BY user_id")
                .fetch_all(&self.pool)
                .await
                .map_err(classify)?;
            rows.iter().map(authority_from_row).collect()
        })
    }
}
