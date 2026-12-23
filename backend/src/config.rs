use std::{env, net::SocketAddr};

pub struct Config {
    pub bind_address: SocketAddr,
    pub database_url: String,
    pub auth_discovery_url: String,
    pub auth_allow_http: bool,
    pub auth_allowed_jwks_origin: Option<String>,
    pub auth_issuer: String,
    pub auth_audience: String,
    pub administrative_bootstrap: AdministrativeBootstrapConfig,
}

#[derive(Clone)]
pub struct AdministrativeBootstrapConfig {
    pub enabled: bool,
    pub admin_base_url: String,
    pub admin_username: Option<String>,
    pub admin_password: Option<String>,
    pub username: String,
    pub email: String,
    pub subject: String,
    pub marker: String,
    pub operational: Vec<TrustedIdentityConfig>,
}

#[derive(Clone)]
pub struct TrustedIdentityConfig {
    pub username: String,
    pub email: String,
    pub subject: String,
    pub marker: String,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let bind_address = env::var("BIND_ADDRESS")
            .unwrap_or_else(|_| "0.0.0.0:8080".to_owned())
            .parse()
            .map_err(|error| format!("Invalid BIND_ADDRESS: {error}"))?;
        let database_url =
            env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set".to_owned())?;
        let auth_discovery_url = env::var("BOOKFLOW_AUTH_DISCOVERY_URL")
            .map_err(|_| "BOOKFLOW_AUTH_DISCOVERY_URL must be set".to_owned())?;
        let auth_allow_http = env::var("BOOKFLOW_AUTH_ALLOW_HTTP")
            .map(|value| value == "true")
            .unwrap_or(false);
        let auth_allowed_jwks_origin =
            optional_non_empty(env::var("BOOKFLOW_AUTH_ALLOWED_JWKS_ORIGIN").ok());
        let auth_issuer = env::var("BOOKFLOW_AUTH_ISSUER")
            .map_err(|_| "BOOKFLOW_AUTH_ISSUER must be set".to_owned())?;
        let auth_audience = env::var("BOOKFLOW_AUTH_AUDIENCE")
            .map_err(|_| "BOOKFLOW_AUTH_AUDIENCE must be set".to_owned())?;
        let enabled = env::var("BOOKFLOW_ADMIN_BOOTSTRAP_ENABLED")
            .map(|value| value != "false")
            .unwrap_or(true);
        let bootstrap = AdministrativeBootstrapConfig {
            enabled,
            admin_base_url: env::var("BOOKFLOW_ADMIN_BOOTSTRAP_KEYCLOAK_URL")
                .unwrap_or_else(|_| "http://keycloak:8080".to_owned()),
            admin_username: env::var("BOOKFLOW_ADMIN_BOOTSTRAP_KEYCLOAK_USERNAME").ok(),
            admin_password: env::var("BOOKFLOW_ADMIN_BOOTSTRAP_KEYCLOAK_PASSWORD").ok(),
            username: env::var("BOOKFLOW_ADMIN_BOOTSTRAP_USERNAME")
                .unwrap_or_else(|_| "global-admin".to_owned()),
            email: env::var("BOOKFLOW_ADMIN_BOOTSTRAP_EMAIL")
                .unwrap_or_else(|_| "global-admin@bookflow.local.invalid".to_owned()),
            subject: env::var("BOOKFLOW_ADMIN_BOOTSTRAP_SUBJECT")
                .unwrap_or_else(|_| "10000000-0000-4000-8000-000000000002".to_owned()),
            marker: env::var("BOOKFLOW_ADMIN_BOOTSTRAP_MARKER")
                .unwrap_or_else(|_| "bookflow-administrative-bootstrap-v1".to_owned()),
            operational: vec![
                TrustedIdentityConfig {
                    username: "clinic-owner".into(),
                    email: "clinic-owner@bookflow.local.invalid".into(),
                    subject: "10000000-0000-4000-8000-000000000003".into(),
                    marker: "bookflow-operational-clinic-owner-v1".into(),
                },
                TrustedIdentityConfig {
                    username: "secretary".into(),
                    email: "secretary@bookflow.local.invalid".into(),
                    subject: "10000000-0000-4000-8000-000000000004".into(),
                    marker: "bookflow-operational-secretary-v1".into(),
                },
                TrustedIdentityConfig {
                    username: "professional".into(),
                    email: "professional@bookflow.local.invalid".into(),
                    subject: "10000000-0000-4000-8000-000000000005".into(),
                    marker: "bookflow-operational-professional-v1".into(),
                },
            ],
        };
        Ok(Self {
            bind_address,
            database_url,
            auth_discovery_url,
            auth_allow_http,
            auth_allowed_jwks_origin,
            auth_issuer,
            auth_audience,
            administrative_bootstrap: bootstrap,
        })
    }
}

fn optional_non_empty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::optional_non_empty;

    #[test]
    fn blank_jwks_origin_is_not_configured() {
        assert_eq!(optional_non_empty(Some("  \t".into())), None);
        assert_eq!(
            optional_non_empty(Some("https://identity.internal/".into())),
            Some("https://identity.internal/".into())
        );
    }
}
