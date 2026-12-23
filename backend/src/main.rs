use std::sync::Arc;

use bookflow_backend::{
    administrative_bootstrap,
    auth::AuthConfig,
    clinic_application::ClinicApplicationService,
    clinic_persistence::{
        PostgresClinicMembershipRepository, PostgresClinicRepository,
        PostgresGuardedMembershipMutationAdapter,
    },
    config::Config,
    identity::PostgresIdentityRepository,
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
    professional_account_persistence::GuardedProfessionalAccountService,
    professional_persistence::GuardedProfessionalService,
    professional_service_persistence::GuardedProfessionalServiceAssociationService,
    schedule_persistence::GuardedScheduleService,
    service_persistence::GuardedServiceService,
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
    administrative_bootstrap::run(&pool, &config.auth_issuer, &config.administrative_bootstrap)
        .await?;
    let provider = bookflow_backend::auth::JwksProvider::new(
        config.auth_discovery_url.clone(),
        config.auth_issuer.clone(),
        config.auth_allow_http,
        config.auth_allowed_jwks_origin.clone(),
    )?;
    let clinic_service = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    let app = bookflow_backend::http::router_with_platform_and_professionals_and_services_and_associations_and_schedule(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        AuthConfig {
            keys: Arc::new(std::collections::HashMap::new()),
            discovery_url: config.auth_discovery_url,
            auth_allow_http: config.auth_allow_http,
            auth_allowed_jwks_origin: config.auth_allowed_jwks_origin,
            provider: Some(Arc::new(provider)),
            issuer: config.auth_issuer.clone(),
            audience: config.auth_audience.clone(),
        },
        clinic_service,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
        Arc::new(GuardedProfessionalService::new(pool.clone())),
        Arc::new(GuardedServiceService::new(pool.clone())),
        Arc::new(GuardedProfessionalServiceAssociationService::new(pool.clone())),
        Arc::new(GuardedScheduleService::new(pool.clone())),
        Arc::new(GuardedProfessionalAccountService::new(pool.clone())),
    );
    let listener = tokio::net::TcpListener::bind(config.bind_address).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
