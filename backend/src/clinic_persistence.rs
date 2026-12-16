use std::{future::Future, pin::Pin};

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    clinic::{
        Clinic, ClinicId, ClinicMembership, ClinicName, ClinicPublicationStatus, ClinicRole,
        ClinicSlug, ClinicTimezone, MembershipStatus,
    },
    clinic_application::{ClinicApplicationError, GuardedMembershipMutationPort},
    clinic_authorization::{Permission, authorize_membership_change, authorize_permission},
    identity::UserId,
    professional_account_persistence::{insert_membership_audit, unlink_for_membership_change},
};

pub type RepositoryFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ClinicPersistenceError>> + Send + 'a>>;

#[derive(Debug, Error)]
pub enum ClinicPersistenceError {
    #[error("aggregate not found")]
    NotFound,
    #[error("invalid persisted clinic or membership data: {0}")]
    Integrity(String),
    #[error("the last active owner cannot be removed")]
    LastActiveOwner,
    #[error("serialization or deadlock conflict (constraint: {constraint:?})")]
    Concurrency {
        #[source]
        source: sqlx::Error,
        constraint: Option<String>,
    },
    #[error("foreign-key integrity violation (constraint: {constraint:?})")]
    ForeignKeyViolation {
        #[source]
        source: sqlx::Error,
        constraint: Option<String>,
    },
    #[error("unique constraint violation (constraint: {constraint:?})")]
    UniqueConflict {
        #[source]
        source: sqlx::Error,
        constraint: Option<String>,
    },
    #[error("check constraint violation (constraint: {constraint:?})")]
    ConstraintViolation {
        #[source]
        source: sqlx::Error,
        constraint: Option<String>,
    },
    #[error("database persistence failure")]
    Database(#[source] sqlx::Error),
}

pub(crate) fn classify_sqlx_error(source: sqlx::Error) -> ClinicPersistenceError {
    let code = source.as_database_error().and_then(|error| error.code());
    let constraint = source
        .as_database_error()
        .and_then(|error| error.constraint())
        .map(str::to_owned);
    match code.as_deref() {
        Some("40001") | Some("40P01") => ClinicPersistenceError::Concurrency { source, constraint },
        Some("23503") => ClinicPersistenceError::ForeignKeyViolation { source, constraint },
        Some("23505") => ClinicPersistenceError::UniqueConflict { source, constraint },
        Some("23514") => ClinicPersistenceError::ConstraintViolation { source, constraint },
        _ => ClinicPersistenceError::Database(source),
    }
}

pub trait ClinicRepository: Send + Sync {
    fn get_by_id<'a>(&'a self, id: ClinicId) -> RepositoryFuture<'a, Option<Clinic>>;
    fn get_by_slug<'a>(&'a self, slug: &'a str) -> RepositoryFuture<'a, Option<Clinic>>;
    fn save<'a>(&'a self, clinic: &'a Clinic) -> RepositoryFuture<'a, Clinic>;
}

pub trait ClinicMembershipRepository: Send + Sync {
    fn get<'a>(
        &'a self,
        clinic_id: ClinicId,
        user_id: UserId,
    ) -> RepositoryFuture<'a, Option<ClinicMembership>>;
    fn list_for_clinic<'a>(
        &'a self,
        clinic_id: ClinicId,
    ) -> RepositoryFuture<'a, Vec<ClinicMembership>>;
    fn list_for_user<'a>(&'a self, user_id: UserId) -> RepositoryFuture<'a, Vec<ClinicMembership>>;
    fn save<'a>(&'a self, membership: &'a ClinicMembership) -> RepositoryFuture<'a, ()>;
}

#[derive(Clone)]
pub struct PostgresClinicRepository {
    pool: PgPool,
}
impl PostgresClinicRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(Clone)]
pub struct PostgresClinicMembershipRepository {
    pool: PgPool,
}
impl PostgresClinicMembershipRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(Clone)]
pub struct PostgresGuardedMembershipMutationAdapter {
    pool: PgPool,
}

impl PostgresGuardedMembershipMutationAdapter {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl GuardedMembershipMutationPort for PostgresGuardedMembershipMutationAdapter {
    fn change<'a>(
        &'a self,
        actor_user_id: UserId,
        proposed: &'a ClinicMembership,
    ) -> RepositoryApplicationFuture<'a> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(map_application_error)?;
            sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
                .execute(&mut *tx)
                .await
                .map_err(map_application_error)?;
            sqlx::query("SELECT id FROM clinics WHERE id = $1 FOR UPDATE")
                .bind(proposed.clinic_id().as_uuid())
                .fetch_optional(&mut *tx)
                .await
                .map_err(map_application_error)?
                .ok_or(ClinicApplicationError::NotFound)?;
            let actor = read_memberships_in_transaction(
                &mut tx,
                Some(proposed.clinic_id().as_uuid()),
                Some(actor_user_id.as_uuid()),
            )
            .await
            .map_err(ClinicApplicationError::from)?
            .into_iter()
            .next();
            authorize_permission(
                actor_user_id,
                proposed.clinic_id(),
                actor.as_ref(),
                Permission::ReadClinic,
            )
            .map_err(|_| ClinicApplicationError::NotFound)?;
            authorize_permission(
                actor_user_id,
                proposed.clinic_id(),
                actor.as_ref(),
                Permission::ManageMemberships,
            )
            .map_err(|_| ClinicApplicationError::Forbidden)?;
            let current = read_memberships_in_transaction(
                &mut tx,
                Some(proposed.clinic_id().as_uuid()),
                Some(proposed.user_id().as_uuid()),
            )
            .await
            .map_err(ClinicApplicationError::from)?
            .into_iter()
            .next();
            authorize_membership_change(
                actor_user_id,
                proposed.clinic_id(),
                actor.as_ref(),
                current.as_ref(),
                proposed,
            )
            .map_err(|_| ClinicApplicationError::Forbidden)?;
            let effective = current.as_ref() != Some(proposed);
            persist_membership_in_transaction(&mut tx, proposed)
                .await
                .map_err(ClinicApplicationError::from)?;
            if effective {
                unlink_for_membership_change(
                    &mut tx,
                    actor_user_id,
                    proposed.clinic_id(),
                    current.as_ref(),
                    proposed,
                )
                .await
                .map_err(ClinicApplicationError::from)?;
                insert_membership_audit(&mut tx, actor_user_id, proposed, current.as_ref())
                    .await
                    .map_err(ClinicApplicationError::from)?;
            }
            tx.commit().await.map_err(map_application_error)?;
            Ok(proposed.clone())
        })
    }
}

type RepositoryApplicationFuture<'a> = std::pin::Pin<
    Box<
        dyn std::future::Future<Output = Result<ClinicMembership, ClinicApplicationError>>
            + Send
            + 'a,
    >,
>;

fn map_application_error(source: sqlx::Error) -> ClinicApplicationError {
    ClinicApplicationError::from(classify_sqlx_error(source))
}

pub(crate) fn clinic_from_row(
    row: &sqlx::postgres::PgRow,
) -> Result<Clinic, ClinicPersistenceError> {
    let id: Uuid = row
        .try_get("id")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let name: String = row
        .try_get("name")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let slug: String = row
        .try_get("slug")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let timezone: String = row
        .try_get("timezone")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let status: String = row
        .try_get("publication_status")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let created_at: DateTime<Utc> = row
        .try_get("created_at")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let publication_status = match status.as_str() {
        "draft" => ClinicPublicationStatus::Draft,
        "published" => ClinicPublicationStatus::Published,
        _ => {
            return Err(ClinicPersistenceError::Integrity(format!(
                "unknown publication status {status}"
            )));
        }
    };
    let name = ClinicName::try_from(name.as_str())
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let slug = ClinicSlug::try_from(slug.as_str())
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let timezone = ClinicTimezone::try_from(timezone.as_str())
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    Ok(Clinic::rehydrate(
        ClinicId::new(id),
        name,
        slug,
        timezone,
        publication_status,
        created_at,
    ))
}

impl ClinicRepository for PostgresClinicRepository {
    fn get_by_id<'a>(&'a self, id: ClinicId) -> RepositoryFuture<'a, Option<Clinic>> {
        Box::pin(async move {
            let row = sqlx::query("SELECT id, name, slug, timezone, publication_status::text, created_at FROM clinics WHERE id = $1")
                .bind(id.as_uuid()).fetch_optional(&self.pool).await.map_err(classify_sqlx_error)?;
            row.as_ref().map(clinic_from_row).transpose()
        })
    }
    fn get_by_slug<'a>(&'a self, slug: &'a str) -> RepositoryFuture<'a, Option<Clinic>> {
        Box::pin(async move {
            let row = sqlx::query("SELECT id, name, slug, timezone, publication_status::text, created_at FROM clinics WHERE slug = $1")
                .bind(slug).fetch_optional(&self.pool).await.map_err(classify_sqlx_error)?;
            row.as_ref().map(clinic_from_row).transpose()
        })
    }
    fn save<'a>(&'a self, clinic: &'a Clinic) -> RepositoryFuture<'a, Clinic> {
        Box::pin(async move {
            let status = match clinic.publication_status() {
                ClinicPublicationStatus::Draft => "draft",
                ClinicPublicationStatus::Published => "published",
            };
            let row = if clinic.created_at().is_some() {
                sqlx::query(
                    "UPDATE clinics SET name=$2, slug=$3, timezone=$4, publication_status=$5::clinic_publication_status WHERE id=$1 RETURNING id, name, slug, timezone, publication_status::text, created_at",
                )
                .bind(clinic.id().as_uuid())
                .bind(clinic.name().as_str())
                .bind(clinic.slug().as_str())
                .bind(clinic.timezone().as_str())
                .bind(status)
                .fetch_optional(&self.pool)
                .await
                .map_err(classify_sqlx_error)?
                .ok_or(ClinicPersistenceError::NotFound)?
            } else {
                sqlx::query(
                    "INSERT INTO clinics (id, name, slug, timezone, publication_status) VALUES ($1,$2,$3,$4,$5::clinic_publication_status) RETURNING id, name, slug, timezone, publication_status::text, created_at",
                )
                .bind(clinic.id().as_uuid())
                .bind(clinic.name().as_str())
                .bind(clinic.slug().as_str())
                .bind(clinic.timezone().as_str())
                .bind(status)
                .fetch_one(&self.pool)
                .await
                .map_err(classify_sqlx_error)?
            };
            clinic_from_row(&row)
        })
    }
}

fn role_text(role: ClinicRole) -> &'static str {
    match role {
        ClinicRole::Owner => "owner",
        ClinicRole::Secretary => "secretary",
        ClinicRole::Professional => "professional",
    }
}
fn role_value(value: &str) -> Result<ClinicRole, ClinicPersistenceError> {
    match value {
        "owner" => Ok(ClinicRole::Owner),
        "secretary" => Ok(ClinicRole::Secretary),
        "professional" => Ok(ClinicRole::Professional),
        _ => Err(ClinicPersistenceError::Integrity(format!(
            "unknown membership role {value}"
        ))),
    }
}
fn status_value(value: &str) -> Result<MembershipStatus, ClinicPersistenceError> {
    match value {
        "active" => Ok(MembershipStatus::Active),
        "inactive" => Ok(MembershipStatus::Inactive),
        _ => Err(ClinicPersistenceError::Integrity(format!(
            "unknown membership status {value}"
        ))),
    }
}

fn membership_query_text(clinic_id: Option<Uuid>, user_id: Option<Uuid>) -> String {
    let mut predicates = Vec::new();
    if clinic_id.is_some() {
        predicates.push("m.clinic_id = $1");
    }
    if user_id.is_some() {
        predicates.push(if clinic_id.is_some() {
            "m.user_id = $2"
        } else {
            "m.user_id = $1"
        });
    }
    format!(
        "SELECT m.clinic_id, m.user_id, m.status::text, r.role::text FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE {} ORDER BY m.clinic_id, m.user_id, r.role::text",
        predicates.join(" AND ")
    )
}

fn hydrate_memberships(
    rows: Vec<sqlx::postgres::PgRow>,
) -> Result<Vec<ClinicMembership>, ClinicPersistenceError> {
    let mut grouped: Vec<(Uuid, Uuid, MembershipStatus, Vec<ClinicRole>)> = Vec::new();
    for row in rows {
        let clinic_id: Uuid = row
            .try_get("clinic_id")
            .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
        let user_id: Uuid = row
            .try_get("user_id")
            .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
        let status = status_value(
            row.try_get::<String, _>("status")
                .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?
                .as_str(),
        )?;
        let role: Option<String> = row
            .try_get("role")
            .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
        if grouped.last().map(|m| (m.0, m.1)) != Some((clinic_id, user_id)) {
            grouped.push((clinic_id, user_id, status, Vec::new()));
        }
        if let Some(role) = role {
            grouped.last_mut().unwrap().3.push(role_value(&role)?);
        }
    }
    grouped
        .into_iter()
        .map(|(clinic_id, user_id, status, roles)| {
            ClinicMembership::new(
                ClinicId::new(clinic_id),
                UserId::new(user_id),
                roles,
                status,
            )
            .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))
        })
        .collect()
}

async fn read_memberships(
    pool: &PgPool,
    clinic_id: Option<Uuid>,
    user_id: Option<Uuid>,
) -> Result<Vec<ClinicMembership>, ClinicPersistenceError> {
    let query_text = membership_query_text(clinic_id, user_id);
    let mut query = sqlx::query(&query_text);
    if let Some(clinic_id) = clinic_id {
        query = query.bind(clinic_id);
    }
    if let Some(user_id) = user_id {
        query = query.bind(user_id);
    }
    let rows = query.fetch_all(pool).await.map_err(classify_sqlx_error)?;
    hydrate_memberships(rows)
}

pub(crate) async fn read_memberships_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    clinic_id: Option<Uuid>,
    user_id: Option<Uuid>,
) -> Result<Vec<ClinicMembership>, ClinicPersistenceError> {
    let query_text = membership_query_text(clinic_id, user_id);
    let mut query = sqlx::query(&query_text);
    if let Some(value) = clinic_id {
        query = query.bind(value);
    }
    if let Some(value) = user_id {
        query = query.bind(value);
    }
    let rows = query
        .fetch_all(&mut **tx)
        .await
        .map_err(classify_sqlx_error)?;
    hydrate_memberships(rows)
}

pub(crate) async fn persist_membership_in_transaction(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    membership: &ClinicMembership,
) -> Result<(), ClinicPersistenceError> {
    let owner_count: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.status='active' AND r.role='owner'").bind(membership.clinic_id().as_uuid()).fetch_one(&mut **tx).await.map_err(classify_sqlx_error)?;
    let current_owner: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2 AND m.status='active' AND r.role='owner')").bind(membership.clinic_id().as_uuid()).bind(membership.user_id().as_uuid()).fetch_one(&mut **tx).await.map_err(classify_sqlx_error)?;
    let proposed_owner = membership.status() == MembershipStatus::Active
        && membership.roles().contains(&ClinicRole::Owner);
    if owner_count == 1 && current_owner && !proposed_owner {
        return Err(ClinicPersistenceError::LastActiveOwner);
    }
    if membership.status() == MembershipStatus::Active && membership.roles().is_empty() {
        return Err(ClinicPersistenceError::Integrity(
            "active membership without roles".into(),
        ));
    }
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,status) VALUES ($1,$2,$3::clinic_membership_status) ON CONFLICT (clinic_id,user_id) DO UPDATE SET status=EXCLUDED.status").bind(membership.clinic_id().as_uuid()).bind(membership.user_id().as_uuid()).bind(match membership.status() { MembershipStatus::Active => "active", MembershipStatus::Inactive => "inactive" }).execute(&mut **tx).await.map_err(classify_sqlx_error)?;
    sqlx::query("DELETE FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2")
        .bind(membership.clinic_id().as_uuid())
        .bind(membership.user_id().as_uuid())
        .execute(&mut **tx)
        .await
        .map_err(classify_sqlx_error)?;
    if membership.status() == MembershipStatus::Active {
        for role in membership.roles() {
            sqlx::query("INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,$3::clinic_membership_role)").bind(membership.clinic_id().as_uuid()).bind(membership.user_id().as_uuid()).bind(role_text(*role)).execute(&mut **tx).await.map_err(classify_sqlx_error)?;
        }
    }
    Ok(())
}

impl ClinicMembershipRepository for PostgresClinicMembershipRepository {
    fn get<'a>(
        &'a self,
        clinic_id: ClinicId,
        user_id: UserId,
    ) -> RepositoryFuture<'a, Option<ClinicMembership>> {
        Box::pin(async move {
            let rows = read_memberships(
                &self.pool,
                Some(clinic_id.as_uuid()),
                Some(user_id.as_uuid()),
            )
            .await?;
            Ok(rows.into_iter().next())
        })
    }
    fn list_for_clinic<'a>(
        &'a self,
        clinic_id: ClinicId,
    ) -> RepositoryFuture<'a, Vec<ClinicMembership>> {
        Box::pin(async move { read_memberships(&self.pool, Some(clinic_id.as_uuid()), None).await })
    }
    fn list_for_user<'a>(&'a self, user_id: UserId) -> RepositoryFuture<'a, Vec<ClinicMembership>> {
        Box::pin(async move { read_memberships(&self.pool, None, Some(user_id.as_uuid())).await })
    }
    fn save<'a>(&'a self, membership: &'a ClinicMembership) -> RepositoryFuture<'a, ()> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(classify_sqlx_error)?;
            sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
                .execute(&mut *tx)
                .await
                .map_err(classify_sqlx_error)?;
            sqlx::query("SELECT id FROM clinics WHERE id = $1 FOR UPDATE")
                .bind(membership.clinic_id().as_uuid())
                .fetch_optional(&mut *tx)
                .await
                .map_err(classify_sqlx_error)?
                .ok_or(ClinicPersistenceError::NotFound)?;
            ensure_raw_save_preserves_linkage(&mut tx, membership).await?;
            persist_membership_in_transaction(&mut tx, membership).await?;
            tx.commit().await.map_err(classify_sqlx_error)
        })
    }
}

async fn ensure_raw_save_preserves_linkage(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    proposed: &ClinicMembership,
) -> Result<(), ClinicPersistenceError> {
    let removes_professional_eligibility = proposed.status() != MembershipStatus::Active
        || !proposed.roles().contains(&ClinicRole::Professional);
    if !removes_professional_eligibility {
        return Ok(());
    }
    let linked: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM professional_account_links WHERE clinic_id=$1 AND user_id=$2)",
    )
    .bind(proposed.clinic_id().as_uuid())
    .bind(proposed.user_id().as_uuid())
    .fetch_one(&mut **tx)
    .await
    .map_err(classify_sqlx_error)?;
    if linked {
        return Err(ClinicPersistenceError::Integrity(
            "raw membership persistence cannot revoke Professional eligibility for a linked account; use the guarded mutation path".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{borrow::Cow, error::Error, fmt};

    #[derive(Debug)]
    struct FakeDatabaseError {
        code: Option<&'static str>,
        constraint: Option<&'static str>,
    }
    impl fmt::Display for FakeDatabaseError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "fake database error")
        }
    }
    impl Error for FakeDatabaseError {}
    impl sqlx::error::DatabaseError for FakeDatabaseError {
        fn message(&self) -> &str {
            "fake database error"
        }
        fn code(&self) -> Option<Cow<'_, str>> {
            self.code.map(Cow::Borrowed)
        }
        fn as_error(&self) -> &(dyn Error + Send + Sync + 'static) {
            self
        }
        fn as_error_mut(&mut self) -> &mut (dyn Error + Send + Sync + 'static) {
            self
        }
        fn into_error(self: Box<Self>) -> Box<dyn Error + Send + Sync + 'static> {
            self
        }
        fn constraint(&self) -> Option<&str> {
            self.constraint
        }
        fn kind(&self) -> sqlx::error::ErrorKind {
            sqlx::error::ErrorKind::Other
        }
    }
    fn database_error(code: Option<&'static str>, constraint: Option<&'static str>) -> sqlx::Error {
        sqlx::Error::Database(Box::new(FakeDatabaseError { code, constraint }))
    }

    #[test]
    fn classifies_serialization_and_deadlock_as_concurrency() {
        assert!(matches!(
            classify_sqlx_error(database_error(Some("40001"), None)),
            ClinicPersistenceError::Concurrency { .. }
        ));
        assert!(matches!(
            classify_sqlx_error(database_error(Some("40P01"), None)),
            ClinicPersistenceError::Concurrency { .. }
        ));
    }
    #[test]
    fn classifies_integrity_sqlstates_and_preserves_constraint() {
        let cases = [
            ("23503", "fk_name"),
            ("23505", "unique_name"),
            ("23514", "check_name"),
        ];
        for (code, constraint) in cases {
            let error = classify_sqlx_error(database_error(Some(code), Some(constraint)));
            let actual = match error {
                ClinicPersistenceError::ForeignKeyViolation { constraint, .. }
                | ClinicPersistenceError::UniqueConflict { constraint, .. }
                | ClinicPersistenceError::ConstraintViolation { constraint, .. } => constraint,
                other => panic!("unexpected error: {other:?}"),
            };
            assert_eq!(actual.as_deref(), Some(constraint));
        }
    }
    #[test]
    fn unknown_sqlstate_falls_back_to_database() {
        assert!(matches!(
            classify_sqlx_error(database_error(Some("99999"), None)),
            ClinicPersistenceError::Database(_)
        ));
    }
    #[test]
    fn non_database_sqlx_error_falls_back_to_database() {
        assert!(matches!(
            classify_sqlx_error(sqlx::Error::RowNotFound),
            ClinicPersistenceError::Database(_)
        ));
    }
    #[test]
    fn classification_preserves_original_source() {
        let error = classify_sqlx_error(database_error(Some("23505"), Some("unique_name")));
        match error {
            ClinicPersistenceError::UniqueConflict { source, constraint } => {
                assert_eq!(constraint.as_deref(), Some("unique_name"));
                assert!(source.as_database_error().is_some());
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }
}
