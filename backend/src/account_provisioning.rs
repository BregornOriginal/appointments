use reqwest::Client;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::time::Duration;
use thiserror::Error;
use uuid::Uuid;

use crate::{
    clinic::{ClinicId, ClinicMembership, ClinicRole, MembershipStatus},
    clinic_persistence::persist_membership_in_transaction,
    identity::{ExternalIdentity, IdentityIssuer, IdentitySubject, UserId},
};

#[derive(Clone)]
pub struct KeycloakAdminClient {
    client: Client,
    base_url: String,
    admin_username: String,
    admin_password: String,
}

#[derive(Debug, Error)]
pub enum ProvisioningError {
    #[error("forbidden")]
    Forbidden,
    #[error("invalid request")]
    Invalid,
    #[error("duplicate account")]
    Duplicate,
    #[error("local persistence failed")]
    Persistence,
    #[error("identity provider failed")]
    IdentityProvider,
    #[error("compensation failed")]
    CompensationFailed,
    #[error("local commit outcome is ambiguous")]
    CommitAmbiguous,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NewAccountType {
    ClinicOwner,
    Professional,
    Secretary,
}

impl NewAccountType {
    fn db(self) -> &'static str {
        match self {
            Self::ClinicOwner => "clinic_owner",
            Self::Professional => "professional",
            Self::Secretary => "secretary",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateAccountInput {
    pub username: String,
    pub email: String,
    pub first_name: String,
    pub last_name: String,
    pub temporary_password: String,
    pub account_type: NewAccountType,
    pub clinic_id: Option<Uuid>,
}
#[derive(Serialize)]
pub struct CreatedAccount {
    pub user_id: Uuid,
    pub subject: String,
    pub account_type: NewAccountType,
    pub clinic_id: Option<Uuid>,
}

#[derive(Serialize)]
struct KcUser<'a> {
    username: &'a str,
    email: &'a str,
    #[serde(rename = "firstName")]
    first_name: &'a str,
    #[serde(rename = "lastName")]
    last_name: &'a str,
    enabled: bool,
    credentials: Vec<KcCredential<'a>>,
    #[serde(rename = "requiredActions")]
    required_actions: Vec<&'a str>,
}
#[derive(Serialize)]
struct KcCredential<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    value: &'a str,
    temporary: bool,
}
#[derive(Deserialize)]
struct Token {
    access_token: String,
}

impl KeycloakAdminClient {
    pub fn new(base_url: String, admin_username: String, admin_password: String) -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .expect("valid HTTP client"),
            base_url,
            admin_username,
            admin_password,
        }
    }
    async fn token(&self) -> Result<String, ProvisioningError> {
        self.client
            .post(format!(
                "{}/realms/master/protocol/openid-connect/token",
                self.base_url
            ))
            .form(&[
                ("grant_type", "password"),
                ("client_id", "admin-cli"),
                ("username", self.admin_username.as_str()),
                ("password", self.admin_password.as_str()),
            ])
            .send()
            .await
            .map_err(|_| ProvisioningError::IdentityProvider)?
            .error_for_status()
            .map_err(|_| ProvisioningError::IdentityProvider)?
            .json::<Token>()
            .await
            .map(|v| v.access_token)
            .map_err(|_| ProvisioningError::IdentityProvider)
    }
    async fn create(&self, input: &CreateAccountInput) -> Result<String, ProvisioningError> {
        let token = self.token().await?;
        let response = self
            .client
            .post(format!(
                "{}/admin/realms/bookflow-local/users",
                self.base_url
            ))
            .bearer_auth(token)
            .json(&KcUser {
                username: &input.username,
                email: &input.email,
                first_name: &input.first_name,
                last_name: &input.last_name,
                enabled: true,
                credentials: vec![KcCredential {
                    kind: "password",
                    value: &input.temporary_password,
                    temporary: true,
                }],
                required_actions: vec!["UPDATE_PASSWORD"],
            })
            .send()
            .await
            .map_err(|_| ProvisioningError::IdentityProvider)?;
        if response.status() == reqwest::StatusCode::CONFLICT {
            return Err(ProvisioningError::Duplicate);
        }
        if !response.status().is_success() {
            return Err(ProvisioningError::IdentityProvider);
        }
        let subject = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .map(str::to_owned)
            .ok_or(ProvisioningError::IdentityProvider)?;
        Uuid::parse_str(&subject).map_err(|_| ProvisioningError::IdentityProvider)?;
        Ok(subject)
    }
    async fn delete(&self, subject: &str) -> Result<(), ProvisioningError> {
        let token = self.token().await?;
        self.client
            .delete(format!(
                "{}/admin/realms/bookflow-local/users/{}",
                self.base_url, subject
            ))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| ProvisioningError::CompensationFailed)?
            .error_for_status()
            .map(|_| ())
            .map_err(|_| ProvisioningError::CompensationFailed)
    }
}

#[derive(Clone)]
pub struct AccountProvisioningService {
    pool: PgPool,
    keycloak: KeycloakAdminClient,
    issuer: String,
}
impl AccountProvisioningService {
    pub fn new(pool: PgPool, keycloak: KeycloakAdminClient, issuer: String) -> Self {
        Self {
            pool,
            keycloak,
            issuer,
        }
    }
    pub async fn create(
        &self,
        actor: UserId,
        input: CreateAccountInput,
    ) -> Result<CreatedAccount, ProvisioningError> {
        if input.username.trim().is_empty()
            || input.email.trim().is_empty()
            || input.first_name.trim().is_empty()
            || input.last_name.trim().is_empty()
            || input.temporary_password.len() < 8
        {
            return Err(ProvisioningError::Invalid);
        }
        if (matches!(
            input.account_type,
            NewAccountType::Professional | NewAccountType::Secretary
        ) && input.clinic_id.is_none())
            || (matches!(input.account_type, NewAccountType::ClinicOwner)
                && input.clinic_id.is_some())
        {
            return Err(ProvisioningError::Invalid);
        }
        self.preauthorize(actor, input.clinic_id, input.account_type)
            .await?;
        let subject = self.keycloak.create(&input).await?;
        let result = self.persist(actor, &input, &subject).await;
        match result {
            Ok(user_id) => Ok(CreatedAccount {
                user_id,
                subject,
                account_type: input.account_type,
                clinic_id: input.clinic_id,
            }),
            Err(error) => {
                if matches!(error, ProvisioningError::CommitAmbiguous) {
                    tracing::warn!(subject = %subject, "account provisioning commit outcome is ambiguous; manual recovery review required");
                    return Err(error);
                }
                if self.keycloak.delete(&subject).await.is_err() {
                    tracing::error!(subject = %subject, "account provisioning compensation failed; manual recovery review required");
                    return Err(ProvisioningError::CompensationFailed);
                }
                Err(error)
            }
        }
    }
    async fn preauthorize(
        &self,
        actor: UserId,
        clinic: Option<Uuid>,
        target: NewAccountType,
    ) -> Result<(), ProvisioningError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|_| ProvisioningError::Persistence)?;
        sqlx::query("LOCK TABLE platform_authority_coordination IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *tx)
            .await
            .map_err(|_| ProvisioningError::Persistence)?;
        let global: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM global_administrators WHERE user_id=$1 AND status='active')").bind(actor.as_uuid()).fetch_one(&mut *tx).await.map_err(|_| ProvisioningError::Persistence)?;
        let owner = if let Some(clinic) = clinic {
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM clinic_membership_roles r JOIN clinic_memberships m USING(clinic_id,user_id) WHERE r.clinic_id=$1 AND r.user_id=$2 AND r.role='owner' AND m.status='active')").bind(clinic).bind(actor.as_uuid()).fetch_one(&mut *tx).await.map_err(|_| ProvisioningError::Persistence)?
        } else {
            false
        };
        let allowed = capability_allows(global, owner, target);
        tx.commit()
            .await
            .map_err(|_| ProvisioningError::Persistence)?;
        if allowed {
            Ok(())
        } else {
            Err(ProvisioningError::Forbidden)
        }
    }
    async fn persist(
        &self,
        actor: UserId,
        input: &CreateAccountInput,
        subject: &str,
    ) -> Result<Uuid, ProvisioningError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|_| ProvisioningError::Persistence)?;
        sqlx::query("LOCK TABLE platform_authority_coordination IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *tx)
            .await
            .map_err(|_| ProvisioningError::Persistence)?;
        if let Some(clinic) = input.clinic_id {
            sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR SHARE")
                .bind(clinic)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| ProvisioningError::Persistence)?
                .ok_or(ProvisioningError::Invalid)?;
        }
        let global: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM global_administrators WHERE user_id=$1 AND status='active')")
            .bind(actor.as_uuid()).fetch_one(&mut *tx).await.map_err(|_| ProvisioningError::Persistence)?;
        let owner = if let Some(clinic) = input.clinic_id {
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM clinic_membership_roles r JOIN clinic_memberships m USING(clinic_id,user_id) WHERE r.clinic_id=$1 AND r.user_id=$2 AND r.role='owner' AND m.status='active')")
                .bind(clinic).bind(actor.as_uuid()).fetch_one(&mut *tx).await.map_err(|_| ProvisioningError::Persistence)?
        } else {
            false
        };
        if !capability_allows(global, owner, input.account_type) {
            return Err(ProvisioningError::Forbidden);
        }
        let external = ExternalIdentity::new(
            IdentityIssuer::try_from(self.issuer.as_str())
                .map_err(|_| ProvisioningError::Invalid)?,
            IdentitySubject::try_from(subject).map_err(|_| ProvisioningError::Invalid)?,
        );
        let provisioned =
            crate::identity::persistence::provision_identity_in_transaction(&mut tx, &external)
                .await
                .map_err(|_| ProvisioningError::Persistence)?;
        if !provisioned.created {
            return Err(ProvisioningError::Duplicate);
        }
        let user_id = provisioned.user_id.as_uuid();
        if let Some(clinic) = input.clinic_id {
            let role = match input.account_type {
                NewAccountType::Professional => ClinicRole::Professional,
                NewAccountType::Secretary => ClinicRole::Secretary,
                NewAccountType::ClinicOwner => return Err(ProvisioningError::Invalid),
            };
            let membership = ClinicMembership::new(
                ClinicId::new(clinic),
                UserId::new(user_id),
                vec![role],
                MembershipStatus::Active,
            )
            .map_err(|_| ProvisioningError::Persistence)?;
            persist_membership_in_transaction(&mut tx, &membership)
                .await
                .map_err(|_| ProvisioningError::Persistence)?;
        }
        sqlx::query("INSERT INTO account_creation_audit(actor_user_id,target_user_id,account_type,clinic_id,external_subject) VALUES ($1,$2,$3::account_creation_type,$4,$5)").bind(actor.as_uuid()).bind(user_id).bind(input.account_type.db()).bind(input.clinic_id).bind(subject).execute(&mut *tx).await.map_err(|_| ProvisioningError::Persistence)?;
        tx.commit()
            .await
            .map_err(|_| ProvisioningError::CommitAmbiguous)?;
        Ok(user_id)
    }
}

fn capability_allows(global_admin: bool, clinic_owner: bool, target: NewAccountType) -> bool {
    match target {
        NewAccountType::ClinicOwner => global_admin,
        NewAccountType::Professional | NewAccountType::Secretary => clinic_owner,
    }
}

#[cfg(test)]
mod regression_tests {
    use super::*;
    #[test]
    fn combined_capabilities_keep_both_permissions() {
        assert!(capability_allows(true, true, NewAccountType::ClinicOwner));
        assert!(capability_allows(true, true, NewAccountType::Professional));
    }
    #[test]
    fn global_admin_without_clinic_ownership_cannot_create_staff() {
        assert!(!capability_allows(true, false, NewAccountType::Secretary));
    }
    #[test]
    fn clinic_owner_without_global_authority_can_create_staff() {
        assert!(capability_allows(false, true, NewAccountType::Professional));
        assert!(!capability_allows(false, true, NewAccountType::ClinicOwner));
    }
    #[test]
    fn unauthorized_actor_cannot_create_any_account() {
        assert!(!capability_allows(
            false,
            false,
            NewAccountType::ClinicOwner
        ));
        assert!(!capability_allows(
            false,
            false,
            NewAccountType::Professional
        ));
    }
}
