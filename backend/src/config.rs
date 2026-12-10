use std::{env, net::SocketAddr};

pub struct Config {
    pub bind_address: SocketAddr,
    pub database_url: String,
    pub auth_public_key_pem: String,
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
        let auth_public_key_pem = env::var("BOOKFLOW_AUTH_PUBLIC_KEY_PEM")
            .map_err(|_| "BOOKFLOW_AUTH_PUBLIC_KEY_PEM must be set".to_owned())?;
        let auth_issuer = env::var("BOOKFLOW_AUTH_ISSUER")
            .map_err(|_| "BOOKFLOW_AUTH_ISSUER must be set".to_owned())?;
        let auth_audience = env::var("BOOKFLOW_AUTH_AUDIENCE")
            .map_err(|_| "BOOKFLOW_AUTH_AUDIENCE must be set".to_owned())?;
        Ok(Self {
            bind_address,
            database_url,
            auth_public_key_pem: auth_public_key_pem.replace("\\n", "\n"),
            auth_issuer,
            auth_audience,
        })
    }
}
