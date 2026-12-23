use sqlx::PgPool;
use thiserror::Error;

use crate::{
    global_authority::GlobalAdministrator,
    global_authority_persistence::{
        GlobalAuthorityPersistenceError, GlobalAuthorityRepository,
        PostgresGlobalAuthorityRepository,
    },
    identity::UserId,
};

#[derive(Debug, Error)]
pub enum GlobalAuthorityApplicationError {
    #[error("target user does not exist")]
    UserNotFound,
    #[error("target user has no linked authentication identity")]
    UserNotLinked,
    #[error("operator attribution must not be empty")]
    InvalidOperator,
    #[error("the last active global administrator cannot be revoked")]
    LastAdministrator,
    #[error("persistence failure: {0}")]
    Persistence(#[from] GlobalAuthorityPersistenceError),
}

#[derive(Clone)]
pub struct GlobalAuthorityApplicationService {
    pool: PgPool,
}

impl GlobalAuthorityApplicationService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn grant(
        &self,
        target: UserId,
        operator_id: &str,
    ) -> Result<Option<GlobalAdministrator>, GlobalAuthorityApplicationError> {
        if operator_id.trim().is_empty() {
            return Err(GlobalAuthorityApplicationError::InvalidOperator);
        }
        let mut tx =
            PostgresGlobalAuthorityRepository::begin_locked_transaction(&self.pool).await?;
        let linked: Option<bool> = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM user_auth_identities AS i WHERE i.user_id = u.id) FROM users AS u WHERE u.id=$1",
        )
        .bind(target.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db)?;
        match linked {
            None => return Err(GlobalAuthorityApplicationError::UserNotFound),
            Some(false) => return Err(GlobalAuthorityApplicationError::UserNotLinked),
            Some(true) => {}
        }
        let current =
            PostgresGlobalAuthorityRepository::get_in_transaction(&mut tx, target).await?;
        if current.as_ref().is_some_and(GlobalAdministrator::is_active) {
            tx.commit().await.map_err(map_db)?;
            return Ok(None);
        }
        let previous = state_json(current.as_ref());
        match current {
            None => {
                let result = sqlx::query(
                    "INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')",
                )
                .bind(target.as_uuid())
                .execute(&mut *tx)
                .await
                .map_err(map_db)?;
                if result.rows_affected() != 1 {
                    return Err(GlobalAuthorityApplicationError::Persistence(
                        GlobalAuthorityPersistenceError::Integrity(
                            "authority creation affected an unexpected number of rows".into(),
                        ),
                    ));
                }
            }
            Some(value) => {
                if value.is_active() {
                    tx.commit().await.map_err(map_db)?;
                    return Ok(None);
                }
                let result = sqlx::query("UPDATE global_administrators SET status='active', revoked_at=NULL WHERE user_id=$1 AND status='inactive'")
                    .bind(target.as_uuid()).execute(&mut *tx).await.map_err(map_db)?;
                if result.rows_affected() != 1 {
                    return Err(GlobalAuthorityApplicationError::Persistence(
                        GlobalAuthorityPersistenceError::Integrity(
                            "authority reactivation affected an unexpected number of rows".into(),
                        ),
                    ));
                }
            }
        }
        let persisted = PostgresGlobalAuthorityRepository::get_in_transaction(&mut tx, target)
            .await?
            .ok_or(GlobalAuthorityPersistenceError::NotFound)?;
        insert_audit(
            &mut tx,
            operator_id,
            "grant",
            target,
            previous,
            state_json(Some(&persisted)),
        )
        .await?;
        tx.commit().await.map_err(map_db)?;
        Ok(Some(persisted))
    }

    pub async fn revoke(
        &self,
        target: UserId,
        operator_id: &str,
    ) -> Result<Option<GlobalAdministrator>, GlobalAuthorityApplicationError> {
        if operator_id.trim().is_empty() {
            return Err(GlobalAuthorityApplicationError::InvalidOperator);
        }
        let mut tx =
            PostgresGlobalAuthorityRepository::begin_locked_transaction(&self.pool).await?;
        let current =
            PostgresGlobalAuthorityRepository::get_in_transaction(&mut tx, target).await?;
        let Some(current) = current else {
            tx.commit().await.map_err(map_db)?;
            return Ok(None);
        };
        if !current.is_active() {
            tx.commit().await.map_err(map_db)?;
            return Ok(None);
        }
        if PostgresGlobalAuthorityRepository::count_active_in_transaction(&mut tx).await? <= 1 {
            return Err(GlobalAuthorityApplicationError::LastAdministrator);
        }
        let previous = state_json(Some(&current));
        sqlx::query(
            "UPDATE global_administrators SET status='inactive', revoked_at=now() WHERE user_id=$1",
        )
        .bind(target.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(map_db)?;
        let persisted = PostgresGlobalAuthorityRepository::get_in_transaction(&mut tx, target)
            .await?
            .ok_or(GlobalAuthorityPersistenceError::NotFound)?;
        insert_audit(
            &mut tx,
            operator_id,
            "revoke",
            target,
            previous,
            state_json(Some(&persisted)),
        )
        .await?;
        tx.commit().await.map_err(map_db)?;
        Ok(Some(persisted))
    }

    pub async fn list(&self) -> Result<Vec<GlobalAdministrator>, GlobalAuthorityApplicationError> {
        Ok(PostgresGlobalAuthorityRepository::new(self.pool.clone())
            .list()
            .await?)
    }
}

fn map_db(error: sqlx::Error) -> GlobalAuthorityApplicationError {
    GlobalAuthorityApplicationError::Persistence(
        match error.as_database_error().and_then(|e| e.code()).as_deref() {
            Some("23503") => GlobalAuthorityPersistenceError::ForeignKey(error),
            Some("23505") => GlobalAuthorityPersistenceError::Unique(error),
            Some("23514") => GlobalAuthorityPersistenceError::Constraint(error),
            Some("40001") | Some("40P01") => GlobalAuthorityPersistenceError::Concurrency(error),
            _ => GlobalAuthorityPersistenceError::Database(error),
        },
    )
}

fn state_json(value: Option<&GlobalAdministrator>) -> serde_json::Value {
    value
        .map(|authority| {
            serde_json::json!({
                "user_id": authority.user_id().as_uuid(),
                "status": if authority.is_active() { "active" } else { "inactive" },
                "created_at": authority.created_at(),
                "revoked_at": authority.revoked_at()
            })
        })
        .unwrap_or(serde_json::Value::Null)
}

async fn insert_audit(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    operator_id: &str,
    operation: &str,
    target: UserId,
    previous: serde_json::Value,
    resulting: serde_json::Value,
) -> Result<(), GlobalAuthorityApplicationError> {
    sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,operation_type,target_user_id,previous_state,resulting_state) VALUES ('operator',$1,$2,$3,$4,$5)")
        .bind(operator_id)
        .bind(operation)
        .bind(target.as_uuid())
        .bind(previous)
        .bind(resulting)
        .execute(&mut **tx)
        .await
        .map_err(map_db)?;
    Ok(())
}

pub(crate) async fn bootstrap_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    target: UserId,
    operator_id: &str,
) -> Result<(), GlobalAuthorityApplicationError> {
    if operator_id.trim().is_empty() {
        return Err(GlobalAuthorityApplicationError::InvalidOperator);
    }
    let linked: Option<bool> =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user_auth_identities WHERE user_id=$1)")
            .bind(target.as_uuid())
            .fetch_optional(&mut **tx)
            .await
            .map_err(map_db)?;
    if linked != Some(true) {
        return Err(if linked.is_none() {
            GlobalAuthorityApplicationError::UserNotFound
        } else {
            GlobalAuthorityApplicationError::UserNotLinked
        });
    }
    if PostgresGlobalAuthorityRepository::get_in_transaction(tx, target)
        .await?
        .is_some()
    {
        return Err(GlobalAuthorityApplicationError::Persistence(
            GlobalAuthorityPersistenceError::Integrity(
                "bootstrap target already has historical authority".into(),
            ),
        ));
    }
    let result =
        sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
            .bind(target.as_uuid())
            .execute(&mut **tx)
            .await
            .map_err(map_db)?;
    if result.rows_affected() != 1 {
        return Err(GlobalAuthorityApplicationError::Persistence(
            GlobalAuthorityPersistenceError::Integrity(
                "bootstrap authority insert affected an unexpected number of rows".into(),
            ),
        ));
    }
    let persisted = PostgresGlobalAuthorityRepository::get_in_transaction(tx, target)
        .await?
        .ok_or(GlobalAuthorityPersistenceError::NotFound)?;
    insert_audit(
        tx,
        operator_id,
        "grant",
        target,
        serde_json::Value::Null,
        state_json(Some(&persisted)),
    )
    .await
}
