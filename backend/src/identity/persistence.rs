use std::{future::Future, pin::Pin};

use sqlx::PgPool;

use super::{ExternalIdentity, IdentityError, IdentityIssuer, IdentityRepository, UserId};

#[derive(Clone)]
pub struct PostgresIdentityRepository {
    pool: PgPool,
}

impl PostgresIdentityRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl IdentityRepository for PostgresIdentityRepository {
    fn find_user_id<'a>(
        &'a self,
        identity: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>> {
        Box::pin(async move {
            sqlx::query_scalar::<_, uuid::Uuid>(
                "SELECT user_id FROM user_auth_identities WHERE issuer = $1 AND subject = $2",
            )
            .bind(identity.issuer().as_str())
            .bind(identity.subject().as_str())
            .fetch_optional(&self.pool)
            .await
            .map(|id| id.map(UserId::new))
            .map_err(|_| IdentityError::Persistence)
        })
    }
}

pub struct BackfillPolicy {
    issuer: IdentityIssuer,
}

impl BackfillPolicy {
    pub fn operator_confirmed(issuer: IdentityIssuer) -> Self {
        Self { issuer }
    }
}

pub async fn backfill_existing_users(
    pool: &PgPool,
    policy: &BackfillPolicy,
) -> Result<u64, IdentityError> {
    let mut transaction = pool.begin().await.map_err(|_| IdentityError::Persistence)?;

    sqlx::query("LOCK TABLE users, user_auth_identities IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *transaction)
        .await
        .map_err(|_| IdentityError::Persistence)?;

    if let Some((issuer, subject)) = sqlx::query_as::<_, (String, String)>(
        "SELECT i.issuer, i.subject
         FROM user_auth_identities i
         JOIN users u ON u.external_subject = i.subject
         WHERE i.issuer = $1 AND i.user_id <> u.id
         LIMIT 1",
    )
    .bind(policy.issuer.as_str())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| IdentityError::Persistence)?
    {
        return Err(IdentityError::IncompatibleBackfill { issuer, subject });
    }

    let result = sqlx::query(
        "INSERT INTO user_auth_identities (issuer, subject, user_id)
         SELECT $1, external_subject, id FROM users
         ON CONFLICT (issuer, subject) DO NOTHING",
    )
    .bind(policy.issuer.as_str())
    .execute(&mut *transaction)
    .await
    .map_err(|_| IdentityError::Persistence)?;

    transaction
        .commit()
        .await
        .map_err(|_| IdentityError::Persistence)?;
    Ok(result.rows_affected())
}
