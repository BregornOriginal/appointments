use std::{collections::HashMap, future::Future, pin::Pin, sync::Arc};

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode},
};
use bookflow_backend::{
    auth::{AuthConfig, JwksProvider},
    clinic_application::ClinicApplicationService,
    clinic_persistence::{
        PostgresClinicMembershipRepository, PostgresClinicRepository,
        PostgresGuardedMembershipMutationAdapter,
    },
    http::router_with_platform_and_professionals_and_services_and_associations_and_schedule,
    identity::{ExternalIdentity, IdentityError, IdentityRepository, ProvisionedIdentity, UserId},
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
    professional_account_persistence::GuardedProfessionalAccountService,
    professional_persistence::GuardedProfessionalService,
    professional_service_persistence::GuardedProfessionalServiceAssociationService,
    schedule_persistence::GuardedScheduleService,
    service_persistence::GuardedServiceService,
};
use jsonwebtoken::{EncodingKey, Header, encode};
use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");
const ISSUER: &str = "bookflow-tests";
const AUDIENCE: &str = "bookflow-api";

#[derive(Clone, Copy)]
struct Unlinked;

impl IdentityRepository for Unlinked {
    fn find_user_id<'a>(
        &'a self,
        _: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>> {
        Box::pin(async { Ok(None) })
    }

    fn provision_identity<'a>(
        &'a self,
        _: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<ProvisionedIdentity, IdentityError>> + Send + 'a>> {
        Box::pin(async { Err(IdentityError::Persistence) })
    }
}

fn auth(provider: Option<Arc<JwksProvider>>) -> AuthConfig {
    AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: ISSUER.into(),
        audience: AUDIENCE.into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider,
        auth_allow_http: true,
        auth_allowed_jwks_origin: None,
    }
}

fn token(kid: &str) -> String {
    let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some(kid.into());
    encode(&header, &json!({"sub":"schedule-auth-user","iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}), &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}

fn app(config: AuthConfig) -> Router {
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://bookflow:bookflow@127.0.0.1:59999/bookflow")
        .unwrap();
    let clinics = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    router_with_platform_and_professionals_and_services_and_associations_and_schedule(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(Unlinked),
        config,
        clinics,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
        Arc::new(GuardedProfessionalService::new(pool.clone())),
        Arc::new(GuardedServiceService::new(pool.clone())),
        Arc::new(GuardedProfessionalServiceAssociationService::new(
            pool.clone(),
        )),
        Arc::new(GuardedScheduleService::new(pool.clone())),
        Arc::new(GuardedProfessionalAccountService::new(pool)),
    )
}

async fn request(
    app: Router,
    authorization: Option<String>,
    body: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder()
        .method(Method::PUT)
        .uri("/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/schedule");
    if let Some(value) = authorization {
        builder = builder.header("authorization", value);
    }
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    let response = app
        .oneshot(
            builder
                .body(Body::from(body.unwrap_or_default().to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

#[tokio::test]
async fn schedule_authentication_precedes_path_and_body_and_unlinked_is_forbidden() {
    let (status, body) = request(app(auth(None)), None, Some("not-json")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "authentication_required");
    let (status, body) = request(
        app(auth(None)),
        Some(format!("Bearer {}", token("bookflow-static"))),
        Some("not-json"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
}

#[tokio::test]
async fn schedule_identity_provider_failure_is_safe_and_unavailable() {
    let provider = Arc::new(
        JwksProvider::new("http://127.0.0.1:1".into(), ISSUER.into(), true, None).unwrap(),
    );
    let (status, body) = request(
        app(auth(Some(provider))),
        Some(format!("Bearer {}", token("unknown-kid"))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "authentication_unavailable");
    assert!(!body.to_string().contains("127.0.0.1:1"));
}
