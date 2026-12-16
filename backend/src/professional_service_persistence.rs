use sqlx::{PgPool, Postgres, Transaction};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    clinic::{ClinicId, ProfessionalId, ServiceId},
    clinic_application::ClinicApplicationError,
    clinic_authorization::{Permission, authorize_permission},
    clinic_persistence::{classify_sqlx_error, read_memberships_in_transaction},
    identity::UserId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssociationCursor {
    pub id: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssociationPage<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<AssociationCursor>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfessionalServiceAssociation {
    pub professional_id: ProfessionalId,
    pub service_id: ServiceId,
}

#[derive(Debug, Error)]
pub enum AssociationPersistenceError {
    #[error("invalid association page limit")]
    InvalidLimit,
    #[error("invalid association cursor")]
    InvalidCursor,
    #[error("association persistence failure")]
    Persistence(#[source] crate::clinic_persistence::ClinicPersistenceError),
}

pub struct GuardedProfessionalServiceAssociationService {
    pool: PgPool,
}
impl GuardedProfessionalServiceAssociationService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl GuardedProfessionalServiceAssociationService {
    pub async fn list_services(
        &self,
        actor: UserId,
        clinic: ClinicId,
        professional: ProfessionalId,
        limit: u32,
        cursor: Option<AssociationCursor>,
    ) -> Result<AssociationPage<Uuid>, ClinicApplicationError> {
        self.list(actor, clinic, professional.as_uuid(), true, limit, cursor)
            .await
    }
    pub async fn list_professionals(
        &self,
        actor: UserId,
        clinic: ClinicId,
        service: ServiceId,
        limit: u32,
        cursor: Option<AssociationCursor>,
    ) -> Result<AssociationPage<Uuid>, ClinicApplicationError> {
        self.list(actor, clinic, service.as_uuid(), false, limit, cursor)
            .await
    }
    async fn list(
        &self,
        actor: UserId,
        clinic: ClinicId,
        resource: impl Into<Uuid>,
        services: bool,
        limit: u32,
        cursor: Option<AssociationCursor>,
    ) -> Result<AssociationPage<Uuid>, ClinicApplicationError> {
        if !(1..=100).contains(&limit) {
            return Err(ClinicApplicationError::Validation(
                "association page limit must be between 1 and 100".into(),
            ));
        }
        if cursor.is_some_and(|c| c.id.is_nil()) {
            return Err(ClinicApplicationError::Validation(
                "invalid association cursor".into(),
            ));
        }
        let resource = resource.into();
        let mut tx = self
            .begin_guarded(
                actor,
                clinic,
                Permission::ReadProfessionalServiceAssociations,
            )
            .await?;
        if services {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM professionals WHERE id=$1 AND clinic_id=$2)",
            )
            .bind(resource)
            .bind(clinic.as_uuid())
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
            if !exists {
                return Err(ClinicApplicationError::NotFound);
            }
            let start = cursor.map(|c| c.id).unwrap_or(Uuid::nil());
            let ids: Vec<Uuid> = sqlx::query_scalar("SELECT service_id FROM professional_services WHERE professional_id=$1 AND clinic_id=$2 AND service_id>$3 ORDER BY service_id LIMIT $4").bind(resource).bind(clinic.as_uuid()).bind(start).bind(i64::from(limit)+1).fetch_all(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
            let more = ids.len() > limit as usize;
            let items = ids.into_iter().take(limit as usize).collect::<Vec<_>>();
            let next = more
                .then(|| items.last().map(|id| AssociationCursor { id: *id }))
                .flatten();
            tx.commit()
                .await
                .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
            Ok(AssociationPage {
                items,
                next_cursor: next,
            })
        } else {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM services WHERE id=$1 AND clinic_id=$2)",
            )
            .bind(resource)
            .bind(clinic.as_uuid())
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
            if !exists {
                return Err(ClinicApplicationError::NotFound);
            }
            let start = cursor.map(|c| c.id).unwrap_or(Uuid::nil());
            let ids: Vec<Uuid> = sqlx::query_scalar("SELECT professional_id FROM professional_services WHERE service_id=$1 AND clinic_id=$2 AND professional_id>$3 ORDER BY professional_id LIMIT $4").bind(resource).bind(clinic.as_uuid()).bind(start).bind(i64::from(limit)+1).fetch_all(&mut *tx).await.map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
            let more = ids.len() > limit as usize;
            let items = ids.into_iter().take(limit as usize).collect::<Vec<_>>();
            let next = more
                .then(|| items.last().map(|id| AssociationCursor { id: *id }))
                .flatten();
            tx.commit()
                .await
                .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
            Ok(AssociationPage {
                items,
                next_cursor: next,
            })
        }
    }
    pub async fn assign(
        &self,
        actor: UserId,
        clinic: ClinicId,
        professional: ProfessionalId,
        service: ServiceId,
    ) -> Result<(), ClinicApplicationError> {
        self.change(actor, clinic, professional, service, true)
            .await
    }
    pub async fn remove(
        &self,
        actor: UserId,
        clinic: ClinicId,
        professional: ProfessionalId,
        service: ServiceId,
    ) -> Result<(), ClinicApplicationError> {
        self.change(actor, clinic, professional, service, false)
            .await
    }
    async fn change(
        &self,
        actor: UserId,
        clinic: ClinicId,
        professional: ProfessionalId,
        service: ServiceId,
        assign: bool,
    ) -> Result<(), ClinicApplicationError> {
        let mut tx = self
            .begin_guarded(
                actor,
                clinic,
                Permission::ManageProfessionalServiceAssociations,
            )
            .await?;
        let resources: Option<(bool,bool)>=sqlx::query_as("SELECT p.active,s.active FROM professionals p JOIN services s ON s.clinic_id=p.clinic_id WHERE p.id=$1 AND s.id=$2 AND p.clinic_id=$3").bind(professional.as_uuid()).bind(service.as_uuid()).bind(clinic.as_uuid()).fetch_optional(&mut *tx).await.map_err(|e|ClinicApplicationError::from(classify_sqlx_error(e)))?;
        let (professional_active, service_active) =
            resources.ok_or(ClinicApplicationError::NotFound)?;
        let exists: bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM professional_services WHERE professional_id=$1 AND service_id=$2 AND clinic_id=$3)").bind(professional.as_uuid()).bind(service.as_uuid()).bind(clinic.as_uuid()).fetch_one(&mut *tx).await.map_err(|e|ClinicApplicationError::from(classify_sqlx_error(e)))?;
        if assign && !exists && (!professional_active || !service_active) {
            return Err(ClinicApplicationError::BusinessConflict);
        }
        let effective = if assign { !exists } else { exists };
        if effective {
            if assign {
                sqlx::query("INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)").bind(professional.as_uuid()).bind(clinic.as_uuid()).bind(service.as_uuid()).execute(&mut *tx).await.map_err(|e|ClinicApplicationError::from(classify_sqlx_error(e)))?;
            } else {
                sqlx::query("DELETE FROM professional_services WHERE professional_id=$1 AND clinic_id=$2 AND service_id=$3").bind(professional.as_uuid()).bind(clinic.as_uuid()).bind(service.as_uuid()).execute(&mut *tx).await.map_err(|e|ClinicApplicationError::from(classify_sqlx_error(e)))?;
            }
            insert_audit(&mut tx, actor, clinic, professional, service, assign).await?;
        }
        tx.commit()
            .await
            .map_err(|e| ClinicApplicationError::from(classify_sqlx_error(e)))?;
        Ok(())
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
    clinic: ClinicId,
    professional: ProfessionalId,
    service: ServiceId,
    assign: bool,
) -> Result<(), ClinicApplicationError> {
    let op = if assign {
        "professional_service_assign"
    } else {
        "professional_service_remove"
    };
    let previous = if assign {
        serde_json::Value::Null
    } else {
        serde_json::json!({"professional_id":professional.as_uuid(),"service_id":service.as_uuid(),"associated":true})
    };
    let resulting = if assign {
        serde_json::json!({"professional_id":professional.as_uuid(),"service_id":service.as_uuid(),"associated":true})
    } else {
        serde_json::json!({"professional_id":professional.as_uuid(),"service_id":service.as_uuid(),"associated":false})
    };
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,association_service_id,previous_state,resulting_state) VALUES($1,$2,$3::clinic_operational_audit_operation,'professional_service',$4,$5,$6,$7)").bind(actor.as_uuid()).bind(clinic.as_uuid()).bind(op).bind(professional.as_uuid()).bind(service.as_uuid()).bind(if assign{None::<serde_json::Value>}else{Some(previous.clone())}).bind(resulting).execute(&mut **tx).await.map_err(|e|ClinicApplicationError::from(classify_sqlx_error(e))).map(|_|())
}
