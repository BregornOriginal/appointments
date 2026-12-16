use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    clinic::{ClinicId, Professional, ProfessionalId, ProfessionalName, ProfessionalTransition},
    clinic_application::ClinicApplicationError,
    clinic_authorization::{Permission, authorize_permission},
    clinic_persistence::{
        ClinicPersistenceError, classify_sqlx_error, read_memberships_in_transaction,
    },
    identity::UserId,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfessionalCursor {
    pub name: String,
    pub id: ProfessionalId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfessionalPage {
    pub items: Vec<Professional>,
    pub next_cursor: Option<ProfessionalCursor>,
}

#[derive(Debug, Error)]
pub enum ProfessionalPersistenceError {
    #[error("professional persistence failure")]
    Persistence(#[source] ClinicPersistenceError),
    #[error("invalid professional cursor")]
    InvalidCursor,
    #[error("professional page limit must be between 1 and 100")]
    InvalidLimit,
}

impl From<ClinicPersistenceError> for ProfessionalPersistenceError {
    fn from(error: ClinicPersistenceError) -> Self {
        Self::Persistence(error)
    }
}

pub trait ProfessionalRepository: Send + Sync {
    fn get<'a>(
        &'a self,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<Option<Professional>, ProfessionalPersistenceError>,
                > + Send
                + 'a,
        >,
    >;
    fn list<'a>(
        &'a self,
        clinic_id: ClinicId,
        limit: u32,
        cursor: Option<ProfessionalCursor>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<ProfessionalPage, ProfessionalPersistenceError>>
                + Send
                + 'a,
        >,
    >;
}

#[derive(Clone)]
pub struct PostgresProfessionalRepository {
    pool: PgPool,
}

impl PostgresProfessionalRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn professional_from_row(
    row: &sqlx::postgres::PgRow,
) -> Result<Professional, ClinicPersistenceError> {
    let id: Uuid = row
        .try_get("id")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let clinic_id: Uuid = row
        .try_get("clinic_id")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let name: String = row
        .try_get("display_name")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let active: bool = row
        .try_get("active")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let name = ProfessionalName::from_persisted(name.as_str())
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    Ok(Professional::rehydrate(
        ProfessionalId::new(id),
        ClinicId::new(clinic_id),
        name,
        active,
    ))
}

impl ProfessionalRepository for PostgresProfessionalRepository {
    fn get<'a>(
        &'a self,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<Option<Professional>, ProfessionalPersistenceError>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            let row = sqlx::query("SELECT id, clinic_id, display_name, active FROM professionals WHERE id=$1 AND clinic_id=$2")
                .bind(professional_id.as_uuid()).bind(clinic_id.as_uuid()).fetch_optional(&self.pool).await.map_err(classify_sqlx_error)?;
            row.as_ref()
                .map(professional_from_row)
                .transpose()
                .map_err(Into::into)
        })
    }

    fn list<'a>(
        &'a self,
        clinic_id: ClinicId,
        limit: u32,
        cursor: Option<ProfessionalCursor>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<ProfessionalPage, ProfessionalPersistenceError>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            if !(1..=100).contains(&limit) {
                return Err(ProfessionalPersistenceError::InvalidLimit);
            }
            if cursor.as_ref().is_some_and(|value| {
                value.id.as_uuid().is_nil()
                    || ProfessionalName::from_persisted(value.name.as_str()).is_err()
            }) {
                return Err(ProfessionalPersistenceError::InvalidCursor);
            }
            let rows = if let Some(cursor) = cursor {
                sqlx::query("SELECT id, clinic_id, display_name, active FROM professionals WHERE clinic_id=$1 AND (display_name, id) > ($2, $3) ORDER BY display_name ASC, id ASC LIMIT $4")
                    .bind(clinic_id.as_uuid()).bind(cursor.name).bind(cursor.id.as_uuid()).bind(i64::from(limit) + 1).fetch_all(&self.pool).await.map_err(classify_sqlx_error)?
            } else {
                sqlx::query("SELECT id, clinic_id, display_name, active FROM professionals WHERE clinic_id=$1 ORDER BY display_name ASC, id ASC LIMIT $2")
                    .bind(clinic_id.as_uuid()).bind(i64::from(limit) + 1).fetch_all(&self.pool).await.map_err(classify_sqlx_error)?
            };
            let has_more = rows.len() > limit as usize;
            let items = rows
                .into_iter()
                .take(limit as usize)
                .map(|row| professional_from_row(&row))
                .collect::<Result<Vec<_>, _>>()?;
            let next_cursor = has_more
                .then(|| {
                    items.last().map(|item| ProfessionalCursor {
                        name: item.name().as_str().to_owned(),
                        id: item.id(),
                    })
                })
                .flatten();
            Ok(ProfessionalPage { items, next_cursor })
        })
    }
}

pub struct GuardedProfessionalService {
    pool: PgPool,
}

impl GuardedProfessionalService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn read(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> Result<Professional, ClinicApplicationError> {
        let mut tx = self
            .begin_guarded(actor, clinic_id, Permission::ReadProfessionals)
            .await?;
        let row = sqlx::query("SELECT id, clinic_id, display_name, active FROM professionals WHERE id=$1 AND clinic_id=$2")
            .bind(professional_id.as_uuid()).bind(clinic_id.as_uuid()).fetch_optional(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?
            .ok_or(ClinicApplicationError::NotFound)?;
        let result = professional_from_row(&row).map_err(ClinicApplicationError::from)?;
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(result)
    }

    pub async fn list(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        limit: u32,
        cursor: Option<ProfessionalCursor>,
    ) -> Result<ProfessionalPage, ClinicApplicationError> {
        if !(1..=100).contains(&limit) {
            return Err(ClinicApplicationError::Validation(
                "professional page limit must be between 1 and 100".into(),
            ));
        }
        if cursor.as_ref().is_some_and(|value| {
            value.id.as_uuid().is_nil()
                || ProfessionalName::from_persisted(value.name.as_str()).is_err()
        }) {
            return Err(ClinicApplicationError::Validation(
                "invalid professional cursor".into(),
            ));
        }
        let mut tx = self
            .begin_guarded(actor, clinic_id, Permission::ReadProfessionals)
            .await?;
        let rows = if let Some(cursor) = cursor {
            sqlx::query("SELECT id, clinic_id, display_name, active FROM professionals WHERE clinic_id=$1 AND (display_name, id) > ($2, $3) ORDER BY display_name ASC, id ASC LIMIT $4")
                .bind(clinic_id.as_uuid()).bind(cursor.name).bind(cursor.id.as_uuid()).bind(i64::from(limit) + 1).fetch_all(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?
        } else {
            sqlx::query("SELECT id, clinic_id, display_name, active FROM professionals WHERE clinic_id=$1 ORDER BY display_name ASC, id ASC LIMIT $2")
                .bind(clinic_id.as_uuid()).bind(i64::from(limit) + 1).fetch_all(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?
        };
        let has_more = rows.len() > limit as usize;
        let items = rows
            .into_iter()
            .take(limit as usize)
            .map(|row| professional_from_row(&row))
            .collect::<Result<Vec<_>, _>>()
            .map_err(ClinicApplicationError::from)?;
        let next_cursor = has_more
            .then(|| {
                items.last().map(|item| ProfessionalCursor {
                    name: item.name().as_str().to_owned(),
                    id: item.id(),
                })
            })
            .flatten();
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(ProfessionalPage { items, next_cursor })
    }

    pub async fn create(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        name: ProfessionalName,
    ) -> Result<Professional, ClinicApplicationError> {
        let mut tx = self
            .begin_guarded(actor, clinic_id, Permission::CreateProfessional)
            .await?;
        let (professional, _) =
            Professional::new(ProfessionalId::new(Uuid::new_v4()), clinic_id, name);
        sqlx::query("INSERT INTO professionals (id, clinic_id, display_name, active) VALUES ($1,$2,$3,true)")
            .bind(professional.id().as_uuid()).bind(clinic_id.as_uuid()).bind(professional.name().as_str()).execute(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        insert_audit(&mut tx, actor, &professional, "professional_create", None).await?;
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(professional)
    }

    pub async fn rename(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
        name: ProfessionalName,
    ) -> Result<Professional, ClinicApplicationError> {
        self.transition(
            actor,
            clinic_id,
            professional_id,
            Permission::UpdateProfessional,
            |p| p.rename(name),
            "professional_rename",
        )
        .await
    }

    pub async fn deactivate(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> Result<Professional, ClinicApplicationError> {
        self.transition(
            actor,
            clinic_id,
            professional_id,
            Permission::DeactivateProfessional,
            |p| p.deactivate(),
            "professional_deactivate",
        )
        .await
    }

    pub async fn reactivate(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> Result<Professional, ClinicApplicationError> {
        self.transition(
            actor,
            clinic_id,
            professional_id,
            Permission::ReactivateProfessional,
            |p| p.reactivate(),
            "professional_reactivate",
        )
        .await
    }

    async fn transition<F>(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        id: ProfessionalId,
        permission: Permission,
        change: F,
        operation: &str,
    ) -> Result<Professional, ClinicApplicationError>
    where
        F: FnOnce(&mut Professional) -> ProfessionalTransition,
    {
        let mut tx = self.begin_guarded(actor, clinic_id, permission).await?;
        let row = sqlx::query("SELECT id, clinic_id, display_name, active FROM professionals WHERE id=$1 AND clinic_id=$2 FOR UPDATE")
            .bind(id.as_uuid()).bind(clinic_id.as_uuid()).fetch_optional(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?.ok_or(ClinicApplicationError::NotFound)?;
        let mut current = professional_from_row(&row).map_err(ClinicApplicationError::from)?;
        let previous = current.clone();
        let transition = change(&mut current);
        if transition != ProfessionalTransition::NoOp {
            sqlx::query(
                "UPDATE professionals SET display_name=$1, active=$2 WHERE id=$3 AND clinic_id=$4",
            )
            .bind(current.name().as_str())
            .bind(current.is_active())
            .bind(id.as_uuid())
            .bind(clinic_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
            insert_audit(&mut tx, actor, &current, operation, Some(&previous)).await?;
        }
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(current)
    }

    async fn begin_guarded(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        permission: Permission,
    ) -> Result<Transaction<'_, Postgres>, ClinicApplicationError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
            .bind(clinic_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?
            .ok_or(ClinicApplicationError::NotFound)?;
        let membership = read_memberships_in_transaction(
            &mut tx,
            Some(clinic_id.as_uuid()),
            Some(actor.as_uuid()),
        )
        .await
        .map_err(ClinicApplicationError::from)?
        .into_iter()
        .next();
        authorize_permission(
            actor,
            clinic_id,
            membership.as_ref(),
            Permission::ReadClinic,
        )
        .map_err(|_| ClinicApplicationError::NotFound)?;
        authorize_permission(actor, clinic_id, membership.as_ref(), permission)
            .map_err(|_| ClinicApplicationError::Forbidden)?;
        Ok(tx)
    }
}

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: UserId,
    current: &Professional,
    operation: &str,
    previous: Option<&Professional>,
) -> Result<(), ClinicApplicationError> {
    let previous_state =
        previous.map(|p| serde_json::json!({"name": p.name().as_str(), "active": p.is_active()}));
    let resulting_state =
        serde_json::json!({"name": current.name().as_str(), "active": current.is_active()});
    sqlx::query("INSERT INTO clinic_operational_audit (actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1,$2,$3::clinic_operational_audit_operation,'professional',$4,$5,$6)")
        .bind(actor.as_uuid()).bind(current.clinic_id().as_uuid()).bind(operation).bind(current.id().as_uuid()).bind(previous_state).bind(resulting_state).execute(&mut **tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e))).map(|_| ())
}

impl From<ProfessionalPersistenceError> for ClinicApplicationError {
    fn from(error: ProfessionalPersistenceError) -> Self {
        match error {
            ProfessionalPersistenceError::InvalidCursor => {
                Self::Validation("invalid cursor".into())
            }
            ProfessionalPersistenceError::InvalidLimit => {
                Self::Validation("professional page limit must be between 1 and 100".into())
            }
            ProfessionalPersistenceError::Persistence(error) => Self::from(error),
        }
    }
}
