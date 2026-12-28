use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    clinic::{
        Clinic, ClinicId, ClinicMembership, ClinicName, ClinicPublicationStatus, ClinicRole,
        ClinicSlug, ClinicTimezone, MembershipStatus,
    },
    clinic_persistence::{
        ClinicPersistenceError, persist_membership_in_transaction, read_memberships_in_transaction,
    },
    global_authority_persistence::{
        GlobalAuthorityPersistenceError, PostgresGlobalAuthorityRepository,
    },
    identity::UserId,
};

#[derive(Debug, Error)]
pub enum PlatformAdministrationError {
    #[error("platform administration is forbidden")]
    Forbidden,
    #[error("administrative target was not found")]
    NotFound,
    #[error("invalid administrative request: {0}")]
    Validation(String),
    #[error("administrative state conflicts with the requested operation: {0}")]
    BusinessConflict(String),
    #[error("administrative operation concurrency conflict")]
    Concurrency,
    #[error("platform authority persistence failure: {0}")]
    AuthorityPersistence(#[from] GlobalAuthorityPersistenceError),
    #[error("platform administration persistence failure: {0}")]
    Persistence(#[source] PlatformPersistenceError),
}

#[derive(Debug, Error)]
pub enum PlatformPersistenceError {
    #[error("invalid persisted platform data: {0}")]
    Integrity(String),
    #[error("foreign-key integrity violation (constraint: {constraint:?})")]
    ForeignKey {
        #[source]
        source: sqlx::Error,
        constraint: Option<String>,
    },
    #[error("unique constraint violation (constraint: {constraint:?})")]
    Unique {
        #[source]
        source: sqlx::Error,
        constraint: Option<String>,
    },
    #[error("check constraint violation (constraint: {constraint:?})")]
    Constraint {
        #[source]
        source: sqlx::Error,
        constraint: Option<String>,
    },
    #[error("database persistence failure")]
    Database(#[source] sqlx::Error),
    #[error("clinic persistence failure: {0}")]
    Clinic(#[source] ClinicPersistenceError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClinicOwnerView {
    pub user_id: UserId,
    pub status: MembershipStatus,
    pub roles: Vec<ClinicRole>,
}

#[derive(Debug, Clone)]
pub struct ClinicPage {
    pub items: Vec<Clinic>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ClinicPageOwners {
    pub items: Vec<ClinicOwnerView>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EligibleOwnerPage {
    pub items: Vec<UserId>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlatformAdministrationService {
    pool: PgPool,
}

impl PlatformAdministrationService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn current_authority(
        &self,
        actor: UserId,
    ) -> Result<Option<crate::global_authority::GlobalAdministrator>, PlatformAdministrationError>
    {
        let mut tx =
            PostgresGlobalAuthorityRepository::begin_locked_transaction(&self.pool).await?;
        let authority =
            PostgresGlobalAuthorityRepository::get_in_transaction(&mut tx, actor).await?;
        tx.commit().await.map_err(map_sql)?;
        Ok(authority)
    }

    pub async fn list_eligible_owners_page(
        &self,
        actor: UserId,
        limit: i64,
        cursor: Option<&str>,
        prefix: Option<&str>,
    ) -> Result<EligibleOwnerPage, PlatformAdministrationError> {
        if !(1..=100).contains(&limit) {
            return Err(PlatformAdministrationError::Validation(
                "invalid limit".into(),
            ));
        }
        let parsed_cursor = cursor
            .map(|value| {
                Uuid::parse_str(value)
                    .map_err(|_| PlatformAdministrationError::Validation("invalid cursor".into()))
            })
            .transpose()?;
        if let Some(value) = prefix {
            if value.is_empty()
                || value.len() > 36
                || !value
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
            {
                return Err(PlatformAdministrationError::Validation(
                    "invalid user_id_prefix".into(),
                ));
            }
        }
        let mut tx = self.authorized(actor).await?;
        let rows = sqlx::query("SELECT u.id FROM users u WHERE EXISTS (SELECT 1 FROM user_auth_identities i WHERE i.user_id=u.id) AND ($1::uuid IS NULL OR u.id > $1) AND ($2::text IS NULL OR u.id::text LIKE $2 || '%') ORDER BY u.id LIMIT $3")
            .bind(parsed_cursor).bind(prefix).bind(limit + 1).fetch_all(&mut *tx).await.map_err(map_sql)?;
        let has_more = rows.len() > limit as usize;
        let ids: Vec<UserId> = rows
            .into_iter()
            .take(limit as usize)
            .map(|row| {
                row.try_get::<Uuid, _>("id").map(UserId::new).map_err(|e| {
                    PlatformAdministrationError::Persistence(PlatformPersistenceError::Integrity(
                        e.to_string(),
                    ))
                })
            })
            .collect::<Result<_, _>>()?;
        let next_cursor = if has_more {
            ids.last().map(|value| value.as_uuid().to_string())
        } else {
            None
        };
        tx.commit().await.map_err(map_sql)?;
        Ok(EligibleOwnerPage {
            items: ids,
            next_cursor,
        })
    }

    pub async fn list_clinics_page(
        &self,
        actor: UserId,
        limit: i64,
        cursor: Option<&str>,
    ) -> Result<ClinicPage, PlatformAdministrationError> {
        if !(1..=100).contains(&limit) {
            return Err(PlatformAdministrationError::Validation(
                "invalid limit".into(),
            ));
        }
        let parsed_cursor = cursor.map(parse_cursor).transpose()?;
        let mut tx = self.authorized(actor).await?;
        let rows = if let Some((name, id)) = parsed_cursor {
            sqlx::query("SELECT id,name,slug,timezone,publication_status::text,created_at FROM clinics WHERE (name,id) > ($1,$2) ORDER BY name,id LIMIT $3")
                .bind(name).bind(id).bind(limit + 1).fetch_all(&mut *tx).await.map_err(map_sql)?
        } else {
            sqlx::query("SELECT id,name,slug,timezone,publication_status::text,created_at FROM clinics ORDER BY name,id LIMIT $1")
                .bind(limit + 1).fetch_all(&mut *tx).await.map_err(map_sql)?
        };
        let has_more = rows.len() > limit as usize;
        let items = rows
            .iter()
            .take(limit as usize)
            .map(clinic_from_row)
            .collect::<Result<Vec<_>, _>>()?;
        let next_cursor = if has_more {
            let last = items.last().unwrap();
            Some(format!("{}|{}", last.name().as_str(), last.id().as_uuid()))
        } else {
            None
        };
        tx.commit().await.map_err(map_sql)?;
        Ok(ClinicPage { items, next_cursor })
    }

    pub async fn list_clinics(
        &self,
        actor: UserId,
    ) -> Result<Vec<Clinic>, PlatformAdministrationError> {
        let mut tx = self.authorized(actor).await?;
        let rows = sqlx::query("SELECT id,name,slug,timezone,publication_status::text,created_at FROM clinics ORDER BY name,id").fetch_all(&mut *tx).await.map_err(map_sql)?;
        let result = rows
            .iter()
            .map(clinic_from_row)
            .collect::<Result<Vec<_>, _>>()?;
        tx.commit().await.map_err(map_sql)?;
        Ok(result)
    }

    pub async fn read_clinic(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
    ) -> Result<Clinic, PlatformAdministrationError> {
        let mut tx = self.authorized(actor).await?;
        let clinic = read_clinic(&mut tx, clinic_id, false)
            .await?
            .ok_or(PlatformAdministrationError::NotFound)?;
        tx.commit().await.map_err(map_sql)?;
        Ok(clinic)
    }

    pub async fn list_owners(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
    ) -> Result<Vec<ClinicOwnerView>, PlatformAdministrationError> {
        let mut tx = self.authorized(actor).await?;
        if read_clinic(&mut tx, clinic_id, true).await?.is_none() {
            return Err(PlatformAdministrationError::NotFound);
        }
        let owners = read_memberships(&mut tx, clinic_id).await?;
        tx.commit().await.map_err(map_sql)?;
        Ok(owners
            .into_iter()
            .filter(|m| {
                m.status() == MembershipStatus::Active && m.roles().contains(&ClinicRole::Owner)
            })
            .map(|m| ClinicOwnerView {
                user_id: m.user_id(),
                status: m.status(),
                roles: m.roles().to_vec(),
            })
            .collect())
    }

    pub async fn list_owners_page(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        limit: i64,
        cursor: Option<&str>,
    ) -> Result<ClinicPageOwners, PlatformAdministrationError> {
        if !(1..=100).contains(&limit) {
            return Err(PlatformAdministrationError::Validation(
                "invalid limit".into(),
            ));
        }
        let cursor = cursor
            .map(|value| {
                Uuid::parse_str(value)
                    .map_err(|_| PlatformAdministrationError::Validation("invalid cursor".into()))
            })
            .transpose()?;
        let mut tx = self.authorized(actor).await?;
        if read_clinic(&mut tx, clinic_id, true).await?.is_none() {
            return Err(PlatformAdministrationError::NotFound);
        }
        let rows = sqlx::query("SELECT DISTINCT m.user_id FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.status='active' AND r.role='owner' AND ($2::uuid IS NULL OR m.user_id > $2) ORDER BY m.user_id LIMIT $3")
            .bind(clinic_id.as_uuid()).bind(cursor).bind(limit + 1).fetch_all(&mut *tx).await.map_err(map_sql)?;
        let has_more = rows.len() > limit as usize;
        let ids: Vec<Uuid> = rows
            .into_iter()
            .take(limit as usize)
            .map(|row| {
                row.try_get("user_id").map_err(|e| {
                    PlatformAdministrationError::Persistence(PlatformPersistenceError::Integrity(
                        e.to_string(),
                    ))
                })
            })
            .collect::<Result<_, _>>()?;
        let mut items = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(membership) = read_membership(&mut tx, clinic_id, UserId::new(id)).await? {
                items.push(owner_view(membership));
            }
        }
        let next_cursor = if has_more {
            items.last().map(|item| item.user_id.as_uuid().to_string())
        } else {
            None
        };
        tx.commit().await.map_err(map_sql)?;
        Ok(ClinicPageOwners { items, next_cursor })
    }

    pub async fn create_clinic(
        &self,
        actor: UserId,
        name: &str,
        slug: &str,
        timezone: &str,
        province_id: &str,
        locality_id: &str,
    ) -> Result<Clinic, PlatformAdministrationError> {
        let name = ClinicName::try_from(name)
            .map_err(|e| PlatformAdministrationError::Validation(e.to_string()))?;
        let slug = ClinicSlug::try_from(slug)
            .map_err(|e| PlatformAdministrationError::Validation(e.to_string()))?;
        let timezone = ClinicTimezone::try_from(timezone)
            .map_err(|e| PlatformAdministrationError::Validation(e.to_string()))?;
        let mut tx = self.authorized(actor).await?;
        sqlx::query("SELECT singleton FROM georef_catalog_state WHERE singleton=TRUE FOR SHARE")
            .fetch_one(&mut *tx)
            .await
            .map_err(map_sql)?;
        let valid: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM geographic_localities l JOIN geographic_provinces p ON p.id=l.province_id WHERE l.id=$1 AND p.id=$2 AND l.available=TRUE)")
            .bind(locality_id).bind(province_id).fetch_one(&mut *tx).await.map_err(map_sql)?;
        if !valid || province_id.trim().is_empty() || locality_id.trim().is_empty() {
            return Err(PlatformAdministrationError::Validation(
                "invalid geographic selection".into(),
            ));
        }
        let id = ClinicId::new(Uuid::new_v4());
        let row = sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES ($1,$2,$3,$4,'draft') RETURNING id,name,slug,timezone,publication_status::text,created_at")
            .bind(id.as_uuid()).bind(name.as_str()).bind(slug.as_str()).bind(timezone.as_str()).fetch_one(&mut *tx).await.map_err(map_sql)?;
        let clinic = clinic_from_row(&row)?;
        sqlx::query(
            "INSERT INTO clinic_directory_profiles (clinic_id, locality_id) VALUES ($1,$2)",
        )
        .bind(id.as_uuid())
        .bind(locality_id)
        .execute(&mut *tx)
        .await
        .map_err(map_sql)?;
        insert_audit(
            &mut tx,
            actor,
            "clinic_create",
            None,
            Some(id.as_uuid()),
            serde_json::json!(null),
            clinic_state(&clinic),
        )
        .await?;
        sqlx::query("INSERT INTO clinic_operational_audit (actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1,$2,'clinic_directory_profile_replace'::clinic_operational_audit_operation,'clinic_directory_profile',$2,NULL,$3)")
            .bind(actor.as_uuid()).bind(id.as_uuid())
            .bind(serde_json::json!({"locality_id":locality_id,"province_id":province_id,"address_line":null,"postal_code":null,"website_url":null,"short_description":null,"contact_changes":[]}))
            .execute(&mut *tx).await.map_err(map_sql)?;
        tx.commit().await.map_err(map_sql)?;
        Ok(clinic)
    }

    pub async fn publish_clinic(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
    ) -> Result<Option<Clinic>, PlatformAdministrationError> {
        Ok(self.change_publication(actor, clinic_id, true).await?.1)
    }
    pub async fn unpublish_clinic(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
    ) -> Result<Option<Clinic>, PlatformAdministrationError> {
        Ok(self.change_publication(actor, clinic_id, false).await?.1)
    }

    pub async fn publish_clinic_state(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
    ) -> Result<Clinic, PlatformAdministrationError> {
        self.change_publication(actor, clinic_id, true)
            .await
            .map(|(clinic, _)| clinic)
    }

    pub async fn unpublish_clinic_state(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
    ) -> Result<Clinic, PlatformAdministrationError> {
        self.change_publication(actor, clinic_id, false)
            .await
            .map(|(clinic, _)| clinic)
    }

    async fn change_publication(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        publish: bool,
    ) -> Result<(Clinic, Option<Clinic>), PlatformAdministrationError> {
        let mut tx = self.authorized(actor).await?;
        let mut clinic = read_clinic(&mut tx, clinic_id, true)
            .await?
            .ok_or(PlatformAdministrationError::NotFound)?;
        let already = (publish
            && clinic.publication_status() == ClinicPublicationStatus::Published)
            || (!publish && clinic.publication_status() == ClinicPublicationStatus::Draft);
        if already {
            tx.commit().await.map_err(map_sql)?;
            return Ok((clinic.clone(), None));
        }
        if publish {
            let owners: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.status='active' AND r.role='owner'").bind(clinic_id.as_uuid()).fetch_one(&mut *tx).await.map_err(map_sql)?;
            if owners == 0 {
                return Err(PlatformAdministrationError::BusinessConflict(
                    "publication requires an active owner".into(),
                ));
            }
            sqlx::query(
                "SELECT singleton FROM georef_catalog_state WHERE singleton=TRUE FOR SHARE",
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(map_sql)?;
            let geography_valid: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM clinic_directory_profiles p JOIN geographic_localities l ON l.id=p.locality_id WHERE p.clinic_id=$1 AND l.available=TRUE)")
                .bind(clinic_id.as_uuid()).fetch_one(&mut *tx).await.map_err(map_sql)?;
            if !geography_valid {
                return Err(PlatformAdministrationError::BusinessConflict(
                    "publication requires an available locality".into(),
                ));
            }
            clinic.publish();
        } else {
            clinic.unpublish();
        }
        let previous = clinic_state(&read_clinic(&mut tx, clinic_id, false).await?.unwrap());
        let updated = update_clinic(&mut tx, &clinic).await?;
        insert_audit(
            &mut tx,
            actor,
            if publish {
                "clinic_publish"
            } else {
                "clinic_unpublish"
            },
            None,
            Some(clinic_id.as_uuid()),
            previous,
            clinic_state(&updated),
        )
        .await?;
        tx.commit().await.map_err(map_sql)?;
        Ok((updated.clone(), Some(updated)))
    }

    pub async fn assign_owner(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        target: UserId,
    ) -> Result<Option<ClinicOwnerView>, PlatformAdministrationError> {
        let mut tx = self.authorized(actor).await?;
        if read_clinic(&mut tx, clinic_id, true).await?.is_none() {
            return Err(PlatformAdministrationError::NotFound);
        }
        let eligible: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users u JOIN user_auth_identities i ON i.user_id=u.id WHERE u.id=$1)").bind(target.as_uuid()).fetch_one(&mut *tx).await.map_err(map_sql)?;
        if !eligible {
            return Err(PlatformAdministrationError::NotFound);
        }
        let current = read_memberships(&mut tx, clinic_id)
            .await?
            .into_iter()
            .find(|m| m.user_id() == target);
        let Some(current) = current else {
            persist_membership(
                &mut tx,
                clinic_id,
                target,
                MembershipStatus::Active,
                vec![ClinicRole::Owner],
            )
            .await?;
            let result = owner_view(read_membership(&mut tx, clinic_id, target).await?.unwrap());
            insert_audit(
                &mut tx,
                actor,
                "owner_assign",
                Some(target.as_uuid()),
                Some(clinic_id.as_uuid()),
                serde_json::json!(null),
                membership_state(&result),
            )
            .await?;
            tx.commit().await.map_err(map_sql)?;
            return Ok(Some(result));
        };
        if current.status() == MembershipStatus::Active
            && current.roles().contains(&ClinicRole::Owner)
        {
            tx.commit().await.map_err(map_sql)?;
            return Ok(None);
        }
        let previous = membership_state(&owner_view(current.clone()));
        let roles = if current.status() == MembershipStatus::Inactive {
            vec![ClinicRole::Owner]
        } else {
            let mut roles = current.roles().to_vec();
            if !roles.contains(&ClinicRole::Owner) {
                roles.push(ClinicRole::Owner);
            }
            roles
        };
        persist_membership(&mut tx, clinic_id, target, MembershipStatus::Active, roles).await?;
        let result = owner_view(read_membership(&mut tx, clinic_id, target).await?.unwrap());
        insert_audit(
            &mut tx,
            actor,
            "owner_assign",
            Some(target.as_uuid()),
            Some(clinic_id.as_uuid()),
            previous,
            membership_state(&result),
        )
        .await?;
        tx.commit().await.map_err(map_sql)?;
        Ok(Some(result))
    }

    pub async fn assign_owner_state(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        target: UserId,
    ) -> Result<ClinicOwnerView, PlatformAdministrationError> {
        let mut tx = self.authorized(actor).await?;
        if read_clinic(&mut tx, clinic_id, true).await?.is_none() {
            return Err(PlatformAdministrationError::NotFound);
        }
        let eligible: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users u JOIN user_auth_identities i ON i.user_id=u.id WHERE u.id=$1)").bind(target.as_uuid()).fetch_one(&mut *tx).await.map_err(map_sql)?;
        if !eligible {
            return Err(PlatformAdministrationError::NotFound);
        }
        let current = read_membership(&mut tx, clinic_id, target).await?;
        let Some(current) = current else {
            persist_membership(
                &mut tx,
                clinic_id,
                target,
                MembershipStatus::Active,
                vec![ClinicRole::Owner],
            )
            .await?;
            let result = owner_view(read_membership(&mut tx, clinic_id, target).await?.unwrap());
            insert_audit(
                &mut tx,
                actor,
                "owner_assign",
                Some(target.as_uuid()),
                Some(clinic_id.as_uuid()),
                serde_json::json!(null),
                membership_state(&result),
            )
            .await?;
            tx.commit().await.map_err(map_sql)?;
            return Ok(result);
        };
        if current.status() == MembershipStatus::Active
            && current.roles().contains(&ClinicRole::Owner)
        {
            let result = owner_view(current);
            tx.commit().await.map_err(map_sql)?;
            return Ok(result);
        }
        let previous = membership_state(&owner_view(current.clone()));
        let roles = if current.status() == MembershipStatus::Inactive {
            vec![ClinicRole::Owner]
        } else {
            let mut roles = current.roles().to_vec();
            if !roles.contains(&ClinicRole::Owner) {
                roles.push(ClinicRole::Owner);
            }
            roles
        };
        persist_membership(&mut tx, clinic_id, target, MembershipStatus::Active, roles).await?;
        let result = owner_view(read_membership(&mut tx, clinic_id, target).await?.unwrap());
        insert_audit(
            &mut tx,
            actor,
            "owner_assign",
            Some(target.as_uuid()),
            Some(clinic_id.as_uuid()),
            previous,
            membership_state(&result),
        )
        .await?;
        tx.commit().await.map_err(map_sql)?;
        Ok(result)
    }

    pub async fn revoke_owner(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        target: UserId,
    ) -> Result<Option<ClinicOwnerView>, PlatformAdministrationError> {
        let mut tx = self.authorized(actor).await?;
        if read_clinic(&mut tx, clinic_id, true).await?.is_none() {
            return Err(PlatformAdministrationError::NotFound);
        }
        let Some(current) = read_membership(&mut tx, clinic_id, target).await? else {
            tx.commit().await.map_err(map_sql)?;
            return Ok(None);
        };
        if !current.roles().contains(&ClinicRole::Owner) {
            tx.commit().await.map_err(map_sql)?;
            return Ok(None);
        }
        let active_owners: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.status='active' AND r.role='owner'").bind(clinic_id.as_uuid()).fetch_one(&mut *tx).await.map_err(map_sql)?;
        if active_owners <= 1 {
            return Err(PlatformAdministrationError::BusinessConflict(
                "last active owner".into(),
            ));
        }
        let previous = membership_state(&owner_view(current.clone()));
        let roles: Vec<ClinicRole> = current
            .roles()
            .iter()
            .copied()
            .filter(|role| *role != ClinicRole::Owner)
            .collect();
        let status = if roles.is_empty() {
            MembershipStatus::Inactive
        } else {
            MembershipStatus::Active
        };
        persist_membership(&mut tx, clinic_id, target, status, roles).await?;
        let result = owner_view(read_membership(&mut tx, clinic_id, target).await?.unwrap());
        insert_audit(
            &mut tx,
            actor,
            "owner_revoke",
            Some(target.as_uuid()),
            Some(clinic_id.as_uuid()),
            previous,
            membership_state(&result),
        )
        .await?;
        tx.commit().await.map_err(map_sql)?;
        Ok(Some(result))
    }

    async fn authorized(
        &self,
        actor: UserId,
    ) -> Result<Transaction<'_, Postgres>, PlatformAdministrationError> {
        let mut tx =
            PostgresGlobalAuthorityRepository::begin_locked_transaction(&self.pool).await?;
        let active: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM global_administrators WHERE user_id=$1 AND status='active')").bind(actor.as_uuid()).fetch_one(&mut *tx).await.map_err(map_sql)?;
        if !active {
            return Err(PlatformAdministrationError::Forbidden);
        }
        Ok(tx)
    }
}

fn parse_cursor(value: &str) -> Result<(String, Uuid), PlatformAdministrationError> {
    let (name, id) = value
        .split_once('|')
        .ok_or_else(|| PlatformAdministrationError::Validation("invalid cursor".into()))?;
    if name.is_empty() {
        return Err(PlatformAdministrationError::Validation(
            "invalid cursor".into(),
        ));
    }
    Ok((
        name.to_owned(),
        Uuid::parse_str(id)
            .map_err(|_| PlatformAdministrationError::Validation("invalid cursor".into()))?,
    ))
}

async fn read_clinic(
    tx: &mut Transaction<'_, Postgres>,
    id: ClinicId,
    lock: bool,
) -> Result<Option<Clinic>, PlatformAdministrationError> {
    let sql = if lock {
        "SELECT id,name,slug,timezone,publication_status::text,created_at FROM clinics WHERE id=$1 FOR UPDATE"
    } else {
        "SELECT id,name,slug,timezone,publication_status::text,created_at FROM clinics WHERE id=$1"
    };
    sqlx::query(sql)
        .bind(id.as_uuid())
        .fetch_optional(&mut **tx)
        .await
        .map_err(map_sql)?
        .as_ref()
        .map(clinic_from_row)
        .transpose()
}

async fn update_clinic(
    tx: &mut Transaction<'_, Postgres>,
    clinic: &Clinic,
) -> Result<Clinic, PlatformAdministrationError> {
    let status = if clinic.publication_status() == ClinicPublicationStatus::Published {
        "published"
    } else {
        "draft"
    };
    let row = sqlx::query("UPDATE clinics SET publication_status=$2::clinic_publication_status WHERE id=$1 RETURNING id,name,slug,timezone,publication_status::text,created_at").bind(clinic.id().as_uuid()).bind(status).fetch_one(&mut **tx).await.map_err(map_sql)?;
    clinic_from_row(&row)
}

async fn read_memberships(
    tx: &mut Transaction<'_, Postgres>,
    clinic: ClinicId,
) -> Result<Vec<ClinicMembership>, PlatformAdministrationError> {
    read_memberships_in_transaction(tx, Some(clinic.as_uuid()), None)
        .await
        .map_err(map_clinic_error)
}

async fn read_membership(
    tx: &mut Transaction<'_, Postgres>,
    clinic: ClinicId,
    user: UserId,
) -> Result<Option<ClinicMembership>, PlatformAdministrationError> {
    Ok(read_memberships(tx, clinic)
        .await?
        .into_iter()
        .find(|m| m.user_id() == user))
}

async fn persist_membership(
    tx: &mut Transaction<'_, Postgres>,
    clinic: ClinicId,
    user: UserId,
    status: MembershipStatus,
    roles: Vec<ClinicRole>,
) -> Result<(), PlatformAdministrationError> {
    let membership = ClinicMembership::new(clinic, user, roles, status)
        .map_err(|error| PlatformAdministrationError::Validation(error.to_string()))?;
    persist_membership_in_transaction(tx, &membership)
        .await
        .map_err(map_clinic_error)
}

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: UserId,
    operation: &str,
    user: Option<Uuid>,
    clinic: Option<Uuid>,
    previous: serde_json::Value,
    resulting: serde_json::Value,
) -> Result<(), PlatformAdministrationError> {
    sqlx::query("INSERT INTO global_authority_audit(actor_type,actor_user_id,operation_type,target_user_id,target_clinic_id,previous_state,resulting_state) VALUES('authenticated_platform_administrator',$1,$2,$3,$4,$5,$6)").bind(actor.as_uuid()).bind(operation).bind(user).bind(clinic).bind(previous).bind(resulting).execute(&mut **tx).await.map_err(map_sql).map(|_| ())
}

fn map_sql(error: sqlx::Error) -> PlatformAdministrationError {
    match error.as_database_error().and_then(|e| e.code()).as_deref() {
        Some("23505")
            if error.as_database_error().and_then(|e| e.constraint())
                == Some("clinics_slug_uidx") =>
        {
            PlatformAdministrationError::BusinessConflict("clinic slug already exists".into())
        }
        Some("23505") => {
            PlatformAdministrationError::Persistence(PlatformPersistenceError::Unique {
                constraint: error
                    .as_database_error()
                    .and_then(|e| e.constraint())
                    .map(str::to_owned),
                source: error,
            })
        }
        Some("40001") | Some("40P01") => PlatformAdministrationError::Concurrency,
        Some("23503") => {
            PlatformAdministrationError::Persistence(PlatformPersistenceError::ForeignKey {
                constraint: error
                    .as_database_error()
                    .and_then(|e| e.constraint())
                    .map(str::to_owned),
                source: error,
            })
        }
        Some("23514") => {
            PlatformAdministrationError::Persistence(PlatformPersistenceError::Constraint {
                constraint: error
                    .as_database_error()
                    .and_then(|e| e.constraint())
                    .map(str::to_owned),
                source: error,
            })
        }
        _ => PlatformAdministrationError::Persistence(PlatformPersistenceError::Database(error)),
    }
}

fn map_clinic_error(error: ClinicPersistenceError) -> PlatformAdministrationError {
    match error {
        ClinicPersistenceError::LastActiveOwner => {
            PlatformAdministrationError::BusinessConflict("last active owner".into())
        }
        ClinicPersistenceError::Concurrency { .. } => PlatformAdministrationError::Concurrency,
        ClinicPersistenceError::UniqueConflict { .. } => {
            PlatformAdministrationError::BusinessConflict("unique value already exists".into())
        }
        ClinicPersistenceError::NotFound => PlatformAdministrationError::NotFound,
        other => PlatformAdministrationError::Persistence(PlatformPersistenceError::Clinic(other)),
    }
}
fn clinic_from_row(row: &sqlx::postgres::PgRow) -> Result<Clinic, PlatformAdministrationError> {
    let id: Uuid = row.try_get("id").map_err(|e| {
        PlatformAdministrationError::Persistence(PlatformPersistenceError::Integrity(e.to_string()))
    })?;
    let name: String = row.try_get("name").map_err(|e| {
        PlatformAdministrationError::Persistence(PlatformPersistenceError::Integrity(e.to_string()))
    })?;
    let slug: String = row.try_get("slug").map_err(|e| {
        PlatformAdministrationError::Persistence(PlatformPersistenceError::Integrity(e.to_string()))
    })?;
    let timezone: String = row.try_get("timezone").map_err(|e| {
        PlatformAdministrationError::Persistence(PlatformPersistenceError::Integrity(e.to_string()))
    })?;
    let status: String = row.try_get("publication_status").map_err(|e| {
        PlatformAdministrationError::Persistence(PlatformPersistenceError::Integrity(e.to_string()))
    })?;
    let created: DateTime<Utc> = row.try_get("created_at").map_err(|e| {
        PlatformAdministrationError::Persistence(PlatformPersistenceError::Integrity(e.to_string()))
    })?;
    let status = match status.as_str() {
        "draft" => ClinicPublicationStatus::Draft,
        "published" => ClinicPublicationStatus::Published,
        _ => {
            return Err(PlatformAdministrationError::Persistence(
                PlatformPersistenceError::Integrity("invalid publication status".into()),
            ));
        }
    };
    Ok(Clinic::rehydrate(
        ClinicId::new(id),
        ClinicName::try_from(name.as_str())
            .map_err(|e| PlatformAdministrationError::Validation(e.to_string()))?,
        ClinicSlug::try_from(slug.as_str())
            .map_err(|e| PlatformAdministrationError::Validation(e.to_string()))?,
        ClinicTimezone::try_from(timezone.as_str())
            .map_err(|e| PlatformAdministrationError::Validation(e.to_string()))?,
        status,
        created,
    ))
}
fn role_text(value: ClinicRole) -> &'static str {
    match value {
        ClinicRole::Owner => "owner",
        ClinicRole::Secretary => "secretary",
        ClinicRole::Professional => "professional",
    }
}
fn owner_view(membership: ClinicMembership) -> ClinicOwnerView {
    ClinicOwnerView {
        user_id: membership.user_id(),
        status: membership.status(),
        roles: membership.roles().to_vec(),
    }
}
fn clinic_state(clinic: &Clinic) -> serde_json::Value {
    serde_json::json!({"clinic_id":clinic.id().as_uuid(),"publication_status":if clinic.publication_status()==ClinicPublicationStatus::Published{"published"}else{"draft"},"slug":clinic.slug().as_str()})
}
fn membership_state(owner: &ClinicOwnerView) -> serde_json::Value {
    serde_json::json!({"user_id":owner.user_id.as_uuid(),"status":if owner.status==MembershipStatus::Active{"active"}else{"inactive"},"roles":owner.roles.iter().map(|r|role_text(*r)).collect::<Vec<_>>()})
}
