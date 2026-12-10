use std::{future::Future, pin::Pin};

use sqlx::PgPool;

use super::{
    ExternalIdentity, IdentityError, IdentityIssuer, IdentityRepository, ProvisionedIdentity,
    UserId,
};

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

    fn provision_identity<'a>(
        &'a self,
        identity: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<ProvisionedIdentity, IdentityError>> + Send + 'a>> {
        Box::pin(async move {
            let mut transaction = self
                .pool
                .begin()
                .await
                .map_err(|_| IdentityError::Persistence)?;

            if let Some(user_id) = sqlx::query_scalar::<_, uuid::Uuid>(
                "SELECT user_id FROM user_auth_identities WHERE issuer = $1 AND subject = $2",
            )
            .bind(identity.issuer().as_str())
            .bind(identity.subject().as_str())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|_| IdentityError::Persistence)?
            {
                transaction
                    .rollback()
                    .await
                    .map_err(|_| IdentityError::Persistence)?;
                return Ok(ProvisionedIdentity {
                    user_id: UserId::new(user_id),
                    created: false,
                });
            }

            if let Some((subject,)) = sqlx::query_as::<_, (String,)>(
                "SELECT external_subject FROM users
                 WHERE external_subject IS NOT NULL
                   AND NOT EXISTS (
                       SELECT 1 FROM user_auth_identities i
                       WHERE i.subject = users.external_subject
                         AND i.user_id = users.id
                   )
                 LIMIT 1",
            )
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|_| IdentityError::Persistence)?
            {
                return Err(IdentityError::IncompatibleBackfill {
                    issuer: identity.issuer().as_str().to_owned(),
                    subject,
                });
            }

            let new_user_id = uuid::Uuid::new_v4();
            sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
                .bind(new_user_id)
                .execute(&mut *transaction)
                .await
                .map_err(|_| IdentityError::Persistence)?;

            let inserted = sqlx::query(
                "INSERT INTO user_auth_identities (issuer, subject, user_id)
                 VALUES ($1, $2, $3) ON CONFLICT (issuer, subject) DO NOTHING",
            )
            .bind(identity.issuer().as_str())
            .bind(identity.subject().as_str())
            .bind(new_user_id)
            .execute(&mut *transaction)
            .await
            .map_err(|_| IdentityError::Persistence)?
            .rows_affected();

            if inserted == 1 {
                transaction
                    .commit()
                    .await
                    .map_err(|_| IdentityError::Persistence)?;
                return Ok(ProvisionedIdentity {
                    user_id: UserId::new(new_user_id),
                    created: true,
                });
            }

            let winner = sqlx::query_scalar::<_, uuid::Uuid>(
                "SELECT user_id FROM user_auth_identities WHERE issuer = $1 AND subject = $2",
            )
            .bind(identity.issuer().as_str())
            .bind(identity.subject().as_str())
            .fetch_one(&mut *transaction)
            .await
            .map_err(|_| IdentityError::Persistence)?;
            transaction
                .rollback()
                .await
                .map_err(|_| IdentityError::Persistence)?;
            Ok(ProvisionedIdentity {
                user_id: UserId::new(winner),
                created: false,
            })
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
         WHERE external_subject IS NOT NULL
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
