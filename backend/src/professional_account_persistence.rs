use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    clinic::{
        ClinicId, ClinicMembership, ClinicRole, Professional, ProfessionalId, ProfessionalName,
    },
    clinic_authorization::{Permission, authorize_permission},
    clinic_persistence::{
        ClinicPersistenceError, classify_sqlx_error, read_memberships_in_transaction,
    },
    identity::UserId,
    professional_account::{LinkageError, LinkageTransition, ProfessionalAccountLinkage},
};

#[derive(Debug, Error)]
pub enum ProfessionalAccountError {
    #[error("resource not found")]
    NotFound,
    #[error("operation forbidden")]
    Forbidden,
    #[error("invalid account linkage: {0}")]
    Validation(#[from] LinkageError),
    #[error("account linkage conflicts with an existing link")]
    Conflict,
    #[error("invalid persisted account linkage: {0}")]
    Integrity(String),
    #[error("account linkage persistence failure")]
    Persistence(#[source] ClinicPersistenceError),
}

impl From<ClinicPersistenceError> for ProfessionalAccountError {
    fn from(value: ClinicPersistenceError) -> Self {
        Self::Persistence(value)
    }
}

#[derive(Clone)]
pub struct GuardedProfessionalAccountService {
    pool: PgPool,
}

impl GuardedProfessionalAccountService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn read(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> Result<ProfessionalAccountLinkage, ProfessionalAccountError> {
        let mut tx = self
            .begin_guarded(actor, clinic_id, Permission::ReadProfessionalAccountLinkage)
            .await?;
        let professional = load_professional(&mut tx, clinic_id, professional_id, false).await?;
        let linkage = load_linkage(&mut tx, clinic_id, professional_id, false).await?;
        let linkage =
            linkage.unwrap_or_else(|| ProfessionalAccountLinkage::unlinked(&professional));
        validate_hydrated_link(&mut tx, &linkage).await?;
        tx.commit()
            .await
            .map_err(|error| ProfessionalAccountError::from(classify_sqlx_error(error)))?;
        Ok(linkage)
    }

    pub async fn link(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
        target_user_id: UserId,
    ) -> Result<ProfessionalAccountLinkage, ProfessionalAccountError> {
        let mut tx = self
            .begin_guarded(
                actor,
                clinic_id,
                Permission::ManageProfessionalAccountLinkage,
            )
            .await?;
        let professional = load_professional(&mut tx, clinic_id, professional_id, true).await?;
        let target_membership = read_memberships_in_transaction(
            &mut tx,
            Some(clinic_id.as_uuid()),
            Some(target_user_id.as_uuid()),
        )
        .await?
        .into_iter()
        .next()
        .ok_or(ProfessionalAccountError::Validation(
            LinkageError::MembershipRequired,
        ))?;
        let mut linkage = load_linkage(&mut tx, clinic_id, professional_id, true)
            .await?
            .unwrap_or_else(|| ProfessionalAccountLinkage::unlinked(&professional));
        validate_hydrated_link(&mut tx, &linkage).await?;
        let transition = linkage
            .link(&professional, target_user_id, &target_membership)
            .map_err(|error| match error {
                LinkageError::DifferentAccountAlreadyLinked => ProfessionalAccountError::Conflict,
                other => ProfessionalAccountError::Validation(other),
            })?;
        if transition == LinkageTransition::NoOp {
            tx.commit()
                .await
                .map_err(|error| ProfessionalAccountError::from(classify_sqlx_error(error)))?;
            return Ok(linkage);
        }
        sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)")
            .bind(clinic_id.as_uuid()).bind(professional_id.as_uuid()).bind(target_user_id.as_uuid())
            .execute(&mut *tx).await.map_err(map_sql)?;
        insert_link_audit(
            &mut tx,
            actor,
            clinic_id,
            professional_id,
            "professional_account_link",
            None,
            Some(target_user_id),
        )
        .await?;
        tx.commit()
            .await
            .map_err(|error| ProfessionalAccountError::from(classify_sqlx_error(error)))?;
        Ok(linkage)
    }

    pub async fn unlink(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> Result<ProfessionalAccountLinkage, ProfessionalAccountError> {
        let mut tx = self
            .begin_guarded(
                actor,
                clinic_id,
                Permission::ManageProfessionalAccountLinkage,
            )
            .await?;
        let professional = load_professional(&mut tx, clinic_id, professional_id, true).await?;
        let Some(linkage) = load_linkage(&mut tx, clinic_id, professional_id, true).await? else {
            tx.commit()
                .await
                .map_err(|error| ProfessionalAccountError::from(classify_sqlx_error(error)))?;
            return Ok(ProfessionalAccountLinkage::unlinked(&professional));
        };
        validate_hydrated_link(&mut tx, &linkage).await?;
        let previous_user = linkage.linked_user_id();
        sqlx::query(
            "DELETE FROM professional_account_links WHERE clinic_id=$1 AND professional_id=$2",
        )
        .bind(clinic_id.as_uuid())
        .bind(professional_id.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(map_sql)?;
        insert_link_audit(
            &mut tx,
            actor,
            clinic_id,
            professional_id,
            "professional_account_unlink",
            previous_user,
            None,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|error| ProfessionalAccountError::from(classify_sqlx_error(error)))?;
        Ok(ProfessionalAccountLinkage::unlinked(&professional))
    }

    async fn begin_guarded(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        permission: Permission,
    ) -> Result<Transaction<'_, Postgres>, ProfessionalAccountError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| ProfessionalAccountError::from(classify_sqlx_error(error)))?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(|error| ProfessionalAccountError::from(classify_sqlx_error(error)))?;
        sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
            .bind(clinic_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ProfessionalAccountError::from(classify_sqlx_error(error)))?
            .ok_or(ProfessionalAccountError::NotFound)?;
        let membership = read_memberships_in_transaction(
            &mut tx,
            Some(clinic_id.as_uuid()),
            Some(actor.as_uuid()),
        )
        .await?
        .into_iter()
        .next();
        authorize_permission(
            actor,
            clinic_id,
            membership.as_ref(),
            Permission::ReadClinic,
        )
        .map_err(|_| ProfessionalAccountError::NotFound)?;
        authorize_permission(actor, clinic_id, membership.as_ref(), permission)
            .map_err(|_| ProfessionalAccountError::Forbidden)?;
        Ok(tx)
    }
}

pub(crate) async fn resolve_linked_professional_for_schedule(
    tx: &mut Transaction<'_, Postgres>,
    clinic_id: ClinicId,
    user_id: UserId,
) -> Result<Option<ProfessionalId>, ProfessionalAccountError> {
    let row = sqlx::query(
        "SELECT clinic_id, professional_id, user_id FROM professional_account_links WHERE clinic_id=$1 AND user_id=$2 FOR UPDATE",
    )
    .bind(clinic_id.as_uuid())
    .bind(user_id.as_uuid())
    .fetch_optional(&mut **tx)
    .await
    .map_err(map_sql)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let stored_clinic: Uuid = row
        .try_get("clinic_id")
        .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
    let stored_professional: Uuid = row
        .try_get("professional_id")
        .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
    let stored_user: Uuid = row
        .try_get("user_id")
        .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
    if stored_clinic != clinic_id.as_uuid() || stored_user != user_id.as_uuid() {
        return Err(ProfessionalAccountError::Integrity(
            "persisted account linkage identity does not match the authorization context".into(),
        ));
    }
    let linkage = ProfessionalAccountLinkage::rehydrate(
        clinic_id,
        ProfessionalId::new(stored_professional),
        Some(user_id),
    );
    validate_hydrated_link(tx, &linkage).await?;
    let professional_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM professionals WHERE id=$1 AND clinic_id=$2)",
    )
    .bind(stored_professional)
    .bind(clinic_id.as_uuid())
    .fetch_one(&mut **tx)
    .await
    .map_err(map_sql)?;
    if !professional_exists {
        return Err(ProfessionalAccountError::Integrity(
            "persisted account linkage targets a professional outside its clinic".into(),
        ));
    }
    Ok(Some(ProfessionalId::new(stored_professional)))
}

async fn load_professional(
    tx: &mut Transaction<'_, Postgres>,
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    for_update: bool,
) -> Result<Professional, ProfessionalAccountError> {
    let suffix = if for_update { " FOR UPDATE" } else { "" };
    let row = sqlx::query(&format!("SELECT id,clinic_id,display_name,active FROM professionals WHERE id=$1 AND clinic_id=$2{suffix}"))
        .bind(professional_id.as_uuid()).bind(clinic_id.as_uuid()).fetch_optional(&mut **tx).await.map_err(map_sql)?
        .ok_or(ProfessionalAccountError::NotFound)?;
    let id: Uuid = row
        .try_get("id")
        .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
    let clinic: Uuid = row
        .try_get("clinic_id")
        .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
    let name: String = row
        .try_get("display_name")
        .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
    let active: bool = row
        .try_get("active")
        .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
    let name = ProfessionalName::from_persisted(&name)
        .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
    Ok(Professional::rehydrate(
        ProfessionalId::new(id),
        ClinicId::new(clinic),
        name,
        active,
    ))
}

async fn load_linkage(
    tx: &mut Transaction<'_, Postgres>,
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    for_update: bool,
) -> Result<Option<ProfessionalAccountLinkage>, ProfessionalAccountError> {
    let suffix = if for_update { " FOR UPDATE" } else { "" };
    let row = sqlx::query(&format!("SELECT clinic_id,professional_id,user_id FROM professional_account_links WHERE clinic_id=$1 AND professional_id=$2{suffix}"))
        .bind(clinic_id.as_uuid()).bind(professional_id.as_uuid()).fetch_optional(&mut **tx).await.map_err(map_sql)?;
    row.map(|row| {
        let clinic: Uuid = row
            .try_get("clinic_id")
            .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
        let professional: Uuid = row
            .try_get("professional_id")
            .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
        let user: Uuid = row
            .try_get("user_id")
            .map_err(|error| ProfessionalAccountError::Integrity(error.to_string()))?;
        Ok(ProfessionalAccountLinkage::rehydrate(
            ClinicId::new(clinic),
            ProfessionalId::new(professional),
            Some(UserId::new(user)),
        ))
    })
    .transpose()
}

async fn validate_hydrated_link(
    tx: &mut Transaction<'_, Postgres>,
    linkage: &ProfessionalAccountLinkage,
) -> Result<(), ProfessionalAccountError> {
    let Some(user_id) = linkage.linked_user_id() else {
        return Ok(());
    };
    let membership = read_memberships_in_transaction(
        tx,
        Some(linkage.clinic_id().as_uuid()),
        Some(user_id.as_uuid()),
    )
    .await?
    .into_iter()
    .next();
    let Some(membership) = membership else {
        return Err(ProfessionalAccountError::Integrity(
            "linked user membership is missing".into(),
        ));
    };
    if membership.status() != crate::clinic::MembershipStatus::Active
        || !membership.roles().contains(&ClinicRole::Professional)
    {
        return Err(ProfessionalAccountError::Integrity(
            "linked user membership is not Professional-eligible".into(),
        ));
    }
    Ok(())
}

async fn insert_link_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: UserId,
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    operation: &str,
    previous: Option<UserId>,
    resulting: Option<UserId>,
) -> Result<(), ProfessionalAccountError> {
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,$3::clinic_operational_audit_operation,'professional_account',$4,$5,$6)")
        .bind(actor.as_uuid()).bind(clinic_id.as_uuid()).bind(operation).bind(professional_id.as_uuid())
        .bind(previous.map(|value| serde_json::json!({"user_id": value.as_uuid()})))
        .bind(resulting.map(|value| serde_json::json!({"user_id": value.as_uuid()})).unwrap_or(serde_json::Value::Null))
        .execute(&mut **tx).await.map_err(map_sql).map(|_| ())
}

pub(crate) async fn unlink_for_membership_change(
    tx: &mut Transaction<'_, Postgres>,
    actor: UserId,
    clinic_id: ClinicId,
    current: Option<&ClinicMembership>,
    proposed: &ClinicMembership,
) -> Result<(), ClinicPersistenceError> {
    let Some(current) = current else {
        return Ok(());
    };
    if current.status() != crate::clinic::MembershipStatus::Active
        || !current.roles().contains(&ClinicRole::Professional)
        || proposed.status() == crate::clinic::MembershipStatus::Active
            && proposed.roles().contains(&ClinicRole::Professional)
    {
        return Ok(());
    }
    let row = sqlx::query("SELECT professional_id,user_id FROM professional_account_links WHERE clinic_id=$1 AND user_id=$2 FOR UPDATE")
        .bind(clinic_id.as_uuid()).bind(current.user_id().as_uuid()).fetch_optional(&mut **tx).await.map_err(classify_sqlx_error)?;
    let Some(row) = row else {
        return Ok(());
    };
    let professional_id: Uuid = row
        .try_get("professional_id")
        .map_err(|error| ClinicPersistenceError::Integrity(error.to_string()))?;
    sqlx::query("DELETE FROM professional_account_links WHERE clinic_id=$1 AND professional_id=$2")
        .bind(clinic_id.as_uuid())
        .bind(professional_id)
        .execute(&mut **tx)
        .await
        .map_err(classify_sqlx_error)?;
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'professional_account_membership_unlink'::clinic_operational_audit_operation,'professional_account',$3,$4,'null')")
        .bind(actor.as_uuid()).bind(clinic_id.as_uuid()).bind(professional_id)
        .bind(serde_json::json!({"user_id": current.user_id().as_uuid()})).execute(&mut **tx).await.map_err(classify_sqlx_error)?;
    Ok(())
}

pub(crate) async fn insert_membership_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: UserId,
    proposed: &ClinicMembership,
    previous: Option<&ClinicMembership>,
) -> Result<(), ClinicPersistenceError> {
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'clinic_membership_change'::clinic_operational_audit_operation,'clinic_membership',$3,$4,$5)")
        .bind(actor.as_uuid()).bind(proposed.clinic_id().as_uuid()).bind(proposed.user_id().as_uuid())
        .bind(previous.map(membership_state).unwrap_or(serde_json::Value::Null)).bind(membership_state(proposed))
        .execute(&mut **tx).await.map_err(classify_sqlx_error).map(|_| ())
}

fn membership_state(membership: &ClinicMembership) -> serde_json::Value {
    serde_json::json!({
        "user_id": membership.user_id().as_uuid(),
        "status": if membership.status() == crate::clinic::MembershipStatus::Active { "active" } else { "inactive" },
        "roles": membership.roles().iter().map(|role| match role { ClinicRole::Owner => "owner", ClinicRole::Secretary => "secretary", ClinicRole::Professional => "professional" }).collect::<Vec<_>>()
    })
}

fn map_sql(error: sqlx::Error) -> ProfessionalAccountError {
    let constraint = error
        .as_database_error()
        .and_then(|value| value.constraint());
    if error
        .as_database_error()
        .and_then(|value| value.code())
        .as_deref()
        == Some("23505")
        && matches!(
            constraint,
            Some(
                "professional_account_links_professional_uidx"
                    | "professional_account_links_clinic_user_uidx"
            )
        )
    {
        ProfessionalAccountError::Conflict
    } else {
        ProfessionalAccountError::Persistence(classify_sqlx_error(error))
    }
}
