use std::{env, net::SocketAddr};

pub struct Config {
    pub bind_address: SocketAddr,
    pub database_url: String,
    pub auth_discovery_url: String,
    pub auth_allow_http: bool,
    pub auth_allowed_jwks_origin: Option<String>,
    pub auth_issuer: String,
    pub auth_audience: String,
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
        Ok(Self {
            bind_address,
            database_url,
            auth_discovery_url,
            auth_allow_http,
            auth_allowed_jwks_origin,
            auth_issuer,
            auth_audience,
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
