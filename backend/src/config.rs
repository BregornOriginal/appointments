use std::{env, net::SocketAddr};

pub struct Config {
    pub bind_address: SocketAddr,
    pub database_url: String,
    pub auth_secret: String,
    pub auth_issuer: String,
    pub auth_audience: String,
    pub auth_ttl_seconds: u64,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let bind_address = env::var("BIND_ADDRESS")
            .unwrap_or_else(|_| "0.0.0.0:8080".to_owned())
            .parse()
            .map_err(|error| format!("Invalid BIND_ADDRESS: {error}"))?;
        let database_url =
            env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set".to_owned())?;
        let auth_secret = env::var("BOOKFLOW_AUTH_SECRET")
            .map_err(|_| "BOOKFLOW_AUTH_SECRET must be set".to_owned())?;
        if auth_secret.len() < 32 {
            return Err("BOOKFLOW_AUTH_SECRET must be at least 32 bytes".to_owned());
        }
        let auth_issuer = env::var("BOOKFLOW_AUTH_ISSUER")
            .map_err(|_| "BOOKFLOW_AUTH_ISSUER must be set".to_owned())?;
        let auth_audience = env::var("BOOKFLOW_AUTH_AUDIENCE")
            .map_err(|_| "BOOKFLOW_AUTH_AUDIENCE must be set".to_owned())?;
        let auth_ttl_seconds = env::var("BOOKFLOW_AUTH_TTL_SECONDS")
            .map_err(|_| "BOOKFLOW_AUTH_TTL_SECONDS must be set".to_owned())?
            .parse()
            .map_err(|_| "BOOKFLOW_AUTH_TTL_SECONDS must be a positive integer".to_owned())?;
        if auth_ttl_seconds == 0 {
            return Err("BOOKFLOW_AUTH_TTL_SECONDS must be positive".to_owned());
        }
        Ok(Self {
            bind_address,
            database_url,
            auth_secret,
            auth_issuer,
            auth_audience,
            auth_ttl_seconds,
        })
    }
}
