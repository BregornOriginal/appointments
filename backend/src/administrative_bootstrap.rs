use crate::{
    config::{AdministrativeBootstrapConfig, TrustedIdentityConfig},
    global_authority_application::bootstrap_in_transaction,
    global_authority_persistence::PostgresGlobalAuthorityRepository,
    identity::{
        ExternalIdentity, IdentityIssuer, IdentitySubject, provision_identity_in_transaction,
    },
};
use reqwest::Client;
use serde::Deserialize;
use sqlx::PgPool;
use thiserror::Error;

const MARKER_ATTRIBUTE: &str = "bookflow_bootstrap_marker";
const OPERATOR: &str = "system:administrative-bootstrap";

#[derive(Debug, Error)]
pub enum BootstrapError {
    #[error("configuration: {0}")]
    Configuration(&'static str),
    #[error("keycloak stage failed: {0}")]
    Keycloak(&'static str),
    #[error("database stage failed: {0}")]
    Database(&'static str),
    #[error("trusted bootstrap identity is missing, disabled, or conflicting")]
    InvalidIdentity,
}

#[derive(Deserialize)]
struct User {
    id: String,
    username: String,
    email: Option<String>,
    enabled: bool,
    #[serde(default)]
    attributes: std::collections::HashMap<String, Vec<String>>,
}
#[derive(Deserialize)]
struct Token {
    access_token: String,
}

pub async fn run(
    pool: &PgPool,
    issuer: &str,
    cfg: &AdministrativeBootstrapConfig,
) -> Result<(), BootstrapError> {
    if !cfg.enabled || is_fully_completed(pool).await? {
        return Ok(());
    }
    if cfg.operational.len() != 3
        || cfg
            .operational
            .iter()
            .any(|account| account.subject.trim().is_empty())
        || cfg.operational.iter().enumerate().any(|(index, account)| {
            cfg.operational[..index]
                .iter()
                .any(|previous| previous.subject == account.subject)
        })
    {
        return Err(BootstrapError::Configuration(
            "exactly three unique operational identities are required",
        ));
    }
    let (client, token) = resolve_client(cfg).await?;
    let admin_subject = resolve_subject(
        &client,
        &token,
        cfg.admin_base_url.as_str(),
        &TrustedIdentityConfig {
            username: cfg.username.clone(),
            email: cfg.email.clone(),
            subject: cfg.subject.clone(),
            marker: cfg.marker.clone(),
        },
    )
    .await?;
    let mut operational_subjects = Vec::new();
    for account in &cfg.operational {
        operational_subjects
            .push(resolve_subject(&client, &token, cfg.admin_base_url.as_str(), account).await?);
    }
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| BootstrapError::Database("begin bootstrap transaction"))?;
    PostgresGlobalAuthorityRepository::lock_coordination_in_transaction(&mut tx)
        .await
        .map_err(|_| BootstrapError::Database("lock authority coordination"))?;
    let (state, operational_done): (String, bool) = sqlx::query_as("SELECT status::text, operational_identities_completed FROM administrative_bootstrap_state WHERE singleton_key='global' FOR UPDATE").fetch_one(&mut *tx).await.map_err(|_| BootstrapError::Database("read bootstrap state"))?;
    if state == "completed" && operational_done {
        tx.commit()
            .await
            .map_err(|_| BootstrapError::Database("commit"))?;
        return Ok(());
    }
    if state != "completed"
        && sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM global_administrators)")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| BootstrapError::Database("read authority history"))?
    {
        return Err(BootstrapError::Database(
            "bootstrap state is pending but authority already exists",
        ));
    }
    let identity = ExternalIdentity::new(
        IdentityIssuer::try_from(issuer).map_err(|_| BootstrapError::Database("invalid issuer"))?,
        IdentitySubject::try_from(admin_subject.as_str())
            .map_err(|_| BootstrapError::Keycloak("invalid subject"))?,
    );
    let provisioned = provision_identity_in_transaction(&mut tx, &identity)
        .await
        .map_err(|_| BootstrapError::Database("provision identity"))?;
    if state != "completed" {
        bootstrap_in_transaction(&mut tx, provisioned.user_id, OPERATOR)
            .await
            .map_err(|_| BootstrapError::Database("grant authority and audit"))?;
        sqlx::query("UPDATE administrative_bootstrap_state SET status='completed', user_id=$1, issuer=$2, subject=$3, completed_at=now() WHERE singleton_key='global'").bind(provisioned.user_id.as_uuid()).bind(issuer).bind(admin_subject.as_str()).execute(&mut *tx).await.map_err(|_| BootstrapError::Database("complete bootstrap state"))?;
    }
    for subject in operational_subjects {
        let identity = ExternalIdentity::new(
            IdentityIssuer::try_from(issuer)
                .map_err(|_| BootstrapError::Database("invalid issuer"))?,
            IdentitySubject::try_from(subject.as_str())
                .map_err(|_| BootstrapError::Keycloak("invalid subject"))?,
        );
        provision_identity_in_transaction(&mut tx, &identity)
            .await
            .map_err(|_| BootstrapError::Database("provision operational identity"))?;
    }
    sqlx::query("UPDATE administrative_bootstrap_state SET operational_identities_completed=true WHERE singleton_key='global'").execute(&mut *tx).await.map_err(|_| BootstrapError::Database("complete operational bootstrap"))?;
    tx.commit()
        .await
        .map_err(|_| BootstrapError::Database("commit bootstrap"))
}

async fn is_fully_completed(pool: &PgPool) -> Result<bool, BootstrapError> {
    sqlx::query_scalar("SELECT status='completed' AND operational_identities_completed FROM administrative_bootstrap_state WHERE singleton_key='global'").fetch_one(pool).await.map_err(|_| BootstrapError::Database("read bootstrap state"))
}

async fn resolve_client(
    cfg: &AdministrativeBootstrapConfig,
) -> Result<(Client, String), BootstrapError> {
    let admin_user = cfg
        .admin_username
        .as_deref()
        .ok_or(BootstrapError::Configuration(
            "missing Keycloak admin username",
        ))?;
    let admin_password = cfg
        .admin_password
        .as_deref()
        .ok_or(BootstrapError::Configuration(
            "missing Keycloak admin password",
        ))?;
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| BootstrapError::Keycloak("client setup"))?;
    let token: Token = client
        .post(format!(
            "{}/realms/master/protocol/openid-connect/token",
            cfg.admin_base_url.trim_end_matches('/')
        ))
        .form(&[
            ("grant_type", "password"),
            ("client_id", "admin-cli"),
            ("username", admin_user),
            ("password", admin_password),
        ])
        .send()
        .await
        .map_err(|_| BootstrapError::Keycloak("admin token request"))?
        .error_for_status()
        .map_err(|_| BootstrapError::Keycloak("admin token rejected"))?
        .json()
        .await
        .map_err(|_| BootstrapError::Keycloak("invalid admin token response"))?;
    Ok((client, token.access_token))
}

async fn resolve_subject(
    client: &Client,
    token: &str,
    base_url: &str,
    cfg: &TrustedIdentityConfig,
) -> Result<String, BootstrapError> {
    let user: User = client
        .get(format!(
            "{}/admin/realms/bookflow-local/users/{}",
            base_url.trim_end_matches('/'),
            cfg.subject
        ))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|_| BootstrapError::Keycloak("bootstrap user lookup"))?
        .error_for_status()
        .map_err(|_| BootstrapError::Keycloak("bootstrap user lookup rejected"))?
        .json()
        .await
        .map_err(|_| BootstrapError::Keycloak("invalid bootstrap user response"))?;
    if user.id != cfg.subject
        || user.username != cfg.username
        || user.email.as_deref() != Some(cfg.email.as_str())
        || !user.enabled
        || user
            .attributes
            .get(MARKER_ATTRIBUTE)
            .and_then(|v| v.first())
            .map(String::as_str)
            != Some(cfg.marker.as_str())
    {
        return Err(BootstrapError::InvalidIdentity);
    }
    Ok(user.id)
}
