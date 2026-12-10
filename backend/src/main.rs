use std::sync::Arc;

use bookflow_backend::{
    auth::AuthConfig, config::Config, http::router, identity::PostgresIdentityRepository,
    persistence::PostgresAppointmentRepository,
};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();
    let config = Config::from_env()?;
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    let app = router(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool)),
        AuthConfig {
            secret: Arc::from(config.auth_secret.clone().into_bytes()),
            issuer: config.auth_issuer.clone(),
            audience: config.auth_audience.clone(),
        },
    );
    let listener = tokio::net::TcpListener::bind(config.bind_address).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
