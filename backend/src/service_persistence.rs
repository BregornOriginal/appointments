use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    clinic::{ClinicId, Service, ServiceId, ServiceName, ServiceTransition, ServiceValueError},
    clinic_application::ClinicApplicationError,
    clinic_authorization::{Permission, authorize_permission},
    clinic_persistence::{
        ClinicPersistenceError, classify_sqlx_error, read_memberships_in_transaction,
    },
    identity::UserId,
    professional_account_persistence::{
        ProfessionalAccountError, resolve_linked_professional_for_schedule,
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceCursor {
    pub name: String,
    pub id: ServiceId,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServicePage {
    pub items: Vec<Service>,
    pub next_cursor: Option<ServiceCursor>,
}

#[derive(Debug, Error)]
pub enum ServicePersistenceError {
    #[error("service persistence failure")]
    Persistence(#[source] ClinicPersistenceError),
    #[error("invalid service cursor")]
    InvalidCursor,
    #[error("service page limit must be between 1 and 100")]
    InvalidLimit,
}
impl From<ClinicPersistenceError> for ServicePersistenceError {
    fn from(value: ClinicPersistenceError) -> Self {
        Self::Persistence(value)
    }
}

fn service_from_row(row: &sqlx::postgres::PgRow) -> Result<Service, ClinicPersistenceError> {
    let id: Uuid = row
        .try_get("id")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let clinic_id: Uuid = row
        .try_get("clinic_id")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let name: String = row
        .try_get("name")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let duration: i32 = row
        .try_get("duration_minutes")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let price: i32 = row
        .try_get("price_cents")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let active: bool = row
        .try_get("active")
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    let name = ServiceName::from_persisted(&name)
        .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))?;
    Service::rehydrate(
        ServiceId::new(id),
        ClinicId::new(clinic_id),
        name,
        duration,
        price,
        active,
    )
    .map_err(|e| ClinicPersistenceError::Integrity(e.to_string()))
}

#[derive(Clone)]
pub struct PostgresServiceRepository {
    pool: PgPool,
}
impl PostgresServiceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl PostgresServiceRepository {
    pub async fn get(
        &self,
        clinic_id: ClinicId,
        service_id: ServiceId,
    ) -> Result<Option<Service>, ServicePersistenceError> {
        let row = sqlx::query("SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE id=$1 AND clinic_id=$2")
            .bind(service_id.as_uuid()).bind(clinic_id.as_uuid()).fetch_optional(&self.pool).await.map_err(classify_sqlx_error)?;
        row.as_ref()
            .map(service_from_row)
            .transpose()
            .map_err(Into::into)
    }
    pub async fn list(
        &self,
        clinic_id: ClinicId,
        limit: u32,
        cursor: Option<ServiceCursor>,
    ) -> Result<ServicePage, ServicePersistenceError> {
        if !(1..=100).contains(&limit) {
            return Err(ServicePersistenceError::InvalidLimit);
        }
        if cursor.as_ref().is_some_and(|c| {
            c.id.as_uuid().is_nil() || ServiceName::from_persisted(&c.name).is_err()
        }) {
            return Err(ServicePersistenceError::InvalidCursor);
        }
        let rows = if let Some(c) = cursor {
            sqlx::query("SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE clinic_id=$1 AND (name,id)>($2,$3) ORDER BY name,id LIMIT $4")
                .bind(clinic_id.as_uuid()).bind(c.name).bind(c.id.as_uuid()).bind(i64::from(limit)+1).fetch_all(&self.pool).await.map_err(classify_sqlx_error)?
        } else {
            sqlx::query("SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE clinic_id=$1 ORDER BY name,id LIMIT $2")
                .bind(clinic_id.as_uuid()).bind(i64::from(limit)+1).fetch_all(&self.pool).await.map_err(classify_sqlx_error)?
        };
        let more = rows.len() > limit as usize;
        let items = rows
            .into_iter()
            .take(limit as usize)
            .map(|r| service_from_row(&r))
            .collect::<Result<Vec<_>, _>>()?;
        let next_cursor = more
            .then(|| {
                items.last().map(|s| ServiceCursor {
                    name: s.name().as_str().to_owned(),
                    id: s.id(),
                })
            })
            .flatten();
        Ok(ServicePage { items, next_cursor })
    }
}

fn service_linkage_error(error: ProfessionalAccountError) -> ClinicApplicationError {
    match error {
        ProfessionalAccountError::Persistence(error) => ClinicApplicationError::from(error),
        ProfessionalAccountError::Integrity(message) => {
            ClinicApplicationError::from(ClinicPersistenceError::Integrity(message))
        }
        ProfessionalAccountError::NotFound => ClinicApplicationError::NotFound,
        ProfessionalAccountError::Forbidden => ClinicApplicationError::Forbidden,
        ProfessionalAccountError::Validation(error) => {
            ClinicApplicationError::Validation(error.to_string())
        }
        ProfessionalAccountError::Conflict => ClinicApplicationError::BusinessConflict,
    }
}

pub struct GuardedServiceService {
    pool: PgPool,
}
impl GuardedServiceService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl GuardedServiceService {
    pub async fn read(
        &self,
        actor: UserId,
        clinic: ClinicId,
        id: ServiceId,
    ) -> Result<Service, ClinicApplicationError> {
        let mut tx = self
            .begin_guarded(actor, clinic, Permission::ReadServices)
            .await?;
        let row = sqlx::query("SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE id=$1 AND clinic_id=$2").bind(id.as_uuid()).bind(clinic.as_uuid()).fetch_optional(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?.ok_or(ClinicApplicationError::NotFound)?;
        let value = service_from_row(&row).map_err(ClinicApplicationError::from)?;
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(value)
    }

    pub async fn list(
        &self,
        actor: UserId,
        clinic: ClinicId,
        limit: u32,
        cursor: Option<ServiceCursor>,
    ) -> Result<ServicePage, ClinicApplicationError> {
        if !(1..=100).contains(&limit) {
            return Err(ClinicApplicationError::Validation(
                "service page limit must be between 1 and 100".into(),
            ));
        }
        if cursor.as_ref().is_some_and(|c| {
            c.id.as_uuid().is_nil() || ServiceName::from_persisted(&c.name).is_err()
        }) {
            return Err(ClinicApplicationError::Validation(
                "invalid service cursor".into(),
            ));
        }
        let mut tx = self
            .begin_guarded(actor, clinic, Permission::ReadServices)
            .await?;
        let rows = if let Some(c) = cursor { sqlx::query("SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE clinic_id=$1 AND (name,id)>($2,$3) ORDER BY name,id LIMIT $4").bind(clinic.as_uuid()).bind(c.name).bind(c.id.as_uuid()).bind(i64::from(limit)+1).fetch_all(&mut *tx).await } else { sqlx::query("SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE clinic_id=$1 ORDER BY name,id LIMIT $2").bind(clinic.as_uuid()).bind(i64::from(limit)+1).fetch_all(&mut *tx).await }.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        let more = rows.len() > limit as usize;
        let items = rows
            .into_iter()
            .take(limit as usize)
            .map(|r| service_from_row(&r))
            .collect::<Result<Vec<_>, _>>()
            .map_err(ClinicApplicationError::from)?;
        let next_cursor = more
            .then(|| {
                items.last().map(|s| ServiceCursor {
                    name: s.name().as_str().to_owned(),
                    id: s.id(),
                })
            })
            .flatten();
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(ServicePage { items, next_cursor })
    }

    pub async fn list_own(
        &self,
        actor: UserId,
        clinic: ClinicId,
        limit: u32,
        cursor: Option<ServiceCursor>,
    ) -> Result<ServicePage, ClinicApplicationError> {
        if !(1..=100).contains(&limit) {
            return Err(ClinicApplicationError::Validation(
                "service page limit must be between 1 and 100".into(),
            ));
        }
        if cursor.as_ref().is_some_and(|c| {
            c.id.as_uuid().is_nil() || ServiceName::from_persisted(&c.name).is_err()
        }) {
            return Err(ClinicApplicationError::Validation(
                "invalid service cursor".into(),
            ));
        }
        let mut tx = self
            .begin_guarded(actor, clinic, Permission::ReadOwnProfessionalServices)
            .await?;
        let professional_id = resolve_linked_professional_for_schedule(&mut tx, clinic, actor)
            .await
            .map_err(service_linkage_error)?
            .ok_or(ClinicApplicationError::NotFound)?;
        let rows = if let Some(c) = cursor {
            sqlx::query("SELECT s.id,s.clinic_id,s.name,s.duration_minutes,s.price_cents,s.active FROM services s JOIN professional_services ps ON ps.service_id=s.id AND ps.clinic_id=s.clinic_id WHERE s.clinic_id=$1 AND ps.professional_id=$2 AND (s.name,s.id)>($3,$4) ORDER BY s.name,s.id LIMIT $5")
                .bind(clinic.as_uuid())
                .bind(professional_id.as_uuid())
                .bind(c.name)
                .bind(c.id.as_uuid())
                .bind(i64::from(limit) + 1)
                .fetch_all(&mut *tx)
                .await
        } else {
            sqlx::query("SELECT s.id,s.clinic_id,s.name,s.duration_minutes,s.price_cents,s.active FROM services s JOIN professional_services ps ON ps.service_id=s.id AND ps.clinic_id=s.clinic_id WHERE s.clinic_id=$1 AND ps.professional_id=$2 ORDER BY s.name,s.id LIMIT $3")
                .bind(clinic.as_uuid())
                .bind(professional_id.as_uuid())
                .bind(i64::from(limit) + 1)
                .fetch_all(&mut *tx)
                .await
        }
        .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        let more = rows.len() > limit as usize;
        let items = rows
            .into_iter()
            .take(limit as usize)
            .map(|r| service_from_row(&r))
            .collect::<Result<Vec<_>, _>>()
            .map_err(ClinicApplicationError::from)?;
        let next_cursor = more
            .then(|| {
                items.last().map(|s| ServiceCursor {
                    name: s.name().as_str().to_owned(),
                    id: s.id(),
                })
            })
            .flatten();
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(ServicePage { items, next_cursor })
    }

    pub async fn create(
        &self,
        actor: UserId,
        clinic: ClinicId,
        name: ServiceName,
        duration: i32,
        price: i32,
    ) -> Result<Service, ClinicApplicationError> {
        let mut tx = self
            .begin_guarded(actor, clinic, Permission::CreateService)
            .await?;
        let (service, _) = Service::new(
            ServiceId::new(Uuid::new_v4()),
            clinic,
            name,
            duration,
            price,
        )
        .map_err(|e| ClinicApplicationError::Validation(e.to_string()))?;
        sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,$3,$4,$5,true)").bind(service.id().as_uuid()).bind(clinic.as_uuid()).bind(service.name().as_str()).bind(duration).bind(price).execute(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        insert_audit(&mut tx, actor, &service, "service_create", None).await?;
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(service)
    }

    pub async fn update(
        &self,
        actor: UserId,
        clinic: ClinicId,
        id: ServiceId,
        name: ServiceName,
        duration: i32,
        price: i32,
    ) -> Result<Service, ClinicApplicationError> {
        self.transition(
            actor,
            clinic,
            id,
            Permission::UpdateService,
            move |s| s.update_details(name, duration, price),
            "service_update",
        )
        .await
    }
    pub async fn deactivate(
        &self,
        actor: UserId,
        clinic: ClinicId,
        id: ServiceId,
    ) -> Result<Service, ClinicApplicationError> {
        self.transition(
            actor,
            clinic,
            id,
            Permission::DeactivateService,
            |s| Ok(s.deactivate()),
            "service_deactivate",
        )
        .await
    }
    pub async fn reactivate(
        &self,
        actor: UserId,
        clinic: ClinicId,
        id: ServiceId,
    ) -> Result<Service, ClinicApplicationError> {
        self.transition(
            actor,
            clinic,
            id,
            Permission::ReactivateService,
            |s| Ok(s.reactivate()),
            "service_reactivate",
        )
        .await
    }

    async fn transition<F>(
        &self,
        actor: UserId,
        clinic: ClinicId,
        id: ServiceId,
        permission: Permission,
        change: F,
        operation: &str,
    ) -> Result<Service, ClinicApplicationError>
    where
        F: FnOnce(&mut Service) -> Result<ServiceTransition, ServiceValueError>,
    {
        let mut tx = self.begin_guarded(actor, clinic, permission).await?;
        let row = sqlx::query("SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE id=$1 AND clinic_id=$2 FOR UPDATE").bind(id.as_uuid()).bind(clinic.as_uuid()).fetch_optional(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?.ok_or(ClinicApplicationError::NotFound)?;
        let mut current = service_from_row(&row).map_err(ClinicApplicationError::from)?;
        let previous = current.clone();
        let change =
            change(&mut current).map_err(|e| ClinicApplicationError::Validation(e.to_string()))?;
        if change != ServiceTransition::NoOp {
            sqlx::query("UPDATE services SET name=$1,duration_minutes=$2,price_cents=$3,active=$4 WHERE id=$5 AND clinic_id=$6").bind(current.name().as_str()).bind(current.duration_minutes()).bind(current.price_cents()).bind(current.is_active()).bind(id.as_uuid()).bind(clinic.as_uuid()).execute(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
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
        clinic: ClinicId,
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
            .bind(clinic.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?
            .ok_or(ClinicApplicationError::NotFound)?;
        let membership =
            read_memberships_in_transaction(&mut tx, Some(clinic.as_uuid()), Some(actor.as_uuid()))
                .await
                .map_err(ClinicApplicationError::from)?
                .into_iter()
                .next();
        authorize_permission(actor, clinic, membership.as_ref(), Permission::ReadClinic)
            .map_err(|_| ClinicApplicationError::NotFound)?;
        authorize_permission(actor, clinic, membership.as_ref(), permission)
            .map_err(|_| ClinicApplicationError::Forbidden)?;
        Ok(tx)
    }
}

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: UserId,
    current: &Service,
    operation: &str,
    previous: Option<&Service>,
) -> Result<(), ClinicApplicationError> {
    let state = |s: &Service| serde_json::json!({"name":s.name().as_str(),"duration_minutes":s.duration_minutes(),"price_cents":s.price_cents(),"active":s.is_active()});
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,$3::clinic_operational_audit_operation,'service',$4,$5,$6)").bind(actor.as_uuid()).bind(current.clinic_id().as_uuid()).bind(operation).bind(current.id().as_uuid()).bind(previous.map(state)).bind(state(current)).execute(&mut **tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e))).map(|_| ())
}
