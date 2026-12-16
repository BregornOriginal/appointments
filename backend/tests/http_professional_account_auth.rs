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
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");
const ISSUER: &str = "bookflow-tests";
const AUDIENCE: &str = "bookflow-api";

#[derive(Clone, Copy)]
enum Mode {
    Linked,
    Unlinked,
    Failure,
}

impl IdentityRepository for Mode {
    fn find_user_id<'a>(
        &'a self,
        _: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>> {
        Box::pin(async move {
            match self {
                Mode::Linked => Ok(Some(UserId::new(Uuid::from_u128(2)))),
                Mode::Unlinked => Ok(None),
                Mode::Failure => Err(IdentityError::Persistence),
            }
        })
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
    encode(&header, &json!({"sub":"account-auth","iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}), &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}

fn app(mode: Mode, provider: Option<Arc<JwksProvider>>) -> Router {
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
        Arc::new(mode),
        auth(provider),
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

async fn call(
    app: Router,
    method: Method,
    uri: &str,
    auth: Option<String>,
    body: Option<&str>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(auth) = auth {
        request = request.header("authorization", auth);
    }
    if body.is_some() {
        request = request.header("content-type", "application/json");
    }
    let response = app
        .oneshot(
            request
                .body(Body::from(body.unwrap_or_default().to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn linkage_routes_authenticate_before_paths_and_bodies() {
    let paths = [
        (
            Method::GET,
            "/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/account",
            None,
        ),
        (
            Method::PUT,
            "/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/account",
            Some("{bad"),
        ),
        (
            Method::DELETE,
            "/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/account",
            Some("{bad"),
        ),
    ];
    for (method, path, body) in paths {
        assert_eq!(
            call(app(Mode::Linked, None), method, path, None, body)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    let (status, body) = call(
        app(Mode::Unlinked, None),
        Method::GET,
        "/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/account",
        Some(format!("Bearer {}", token("bookflow-static"))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
    let (status, body) = call(
        app(Mode::Failure, None),
        Method::GET,
        "/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/account",
        Some(format!("Bearer {}", token("bookflow-static"))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"]["code"], "internal_error");
    assert!(!body.to_string().to_lowercase().contains("sql"));
}

#[tokio::test]
async fn linkage_routes_map_provider_unavailability_safely() {
    let provider = Arc::new(
        JwksProvider::new("http://127.0.0.1:1".into(), ISSUER.into(), true, None).unwrap(),
    );
    for method in [Method::GET, Method::PUT, Method::DELETE] {
        let (status, body) = call(app(Mode::Linked, Some(provider.clone())), method, "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/professionals/00000000-0000-0000-0000-000000000002/account", Some(format!("Bearer {}", token("unknown-kid"))), Some("{}" )).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"]["code"], "authentication_unavailable");
        assert!(!body.to_string().contains("127.0.0.1:1"));
    }
}
