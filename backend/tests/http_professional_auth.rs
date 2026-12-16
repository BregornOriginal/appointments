use std::{collections::HashMap, future::Future, pin::Pin, sync::Arc};

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode},
};
use bookflow_backend::{
    auth::AuthConfig,
    clinic_application::ClinicApplicationService,
    clinic_persistence::{
        PostgresClinicMembershipRepository, PostgresClinicRepository,
        PostgresGuardedMembershipMutationAdapter,
    },
    http::router_with_professionals,
    identity::{ExternalIdentity, IdentityError, IdentityRepository, ProvisionedIdentity, UserId},
    persistence::PostgresAppointmentRepository,
    professional_persistence::GuardedProfessionalService,
};
use jsonwebtoken::{EncodingKey, Header, encode};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");
const ISSUER: &str = "bookflow-tests";
const AUDIENCE: &str = "bookflow-api";

#[derive(Clone, Copy)]
enum IdentityMode {
    Linked,
    Unlinked,
    Failure,
}

#[derive(Clone, Copy)]
struct IdentityFixture {
    mode: IdentityMode,
}

impl IdentityRepository for IdentityFixture {
    fn find_user_id<'a>(
        &'a self,
        _: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>> {
        match self.mode {
            IdentityMode::Linked => Box::pin(async { Ok(Some(UserId::new(Uuid::from_u128(2)))) }),
            IdentityMode::Unlinked => Box::pin(async { Ok(None) }),
            IdentityMode::Failure => Box::pin(async { Err(IdentityError::Persistence) }),
        }
    }

    fn provision_identity<'a>(
        &'a self,
        _: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<ProvisionedIdentity, IdentityError>> + Send + 'a>> {
        Box::pin(async { Err(IdentityError::Persistence) })
    }
}

fn auth(provider: Option<Arc<bookflow_backend::auth::JwksProvider>>) -> AuthConfig {
    AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: ISSUER.into(),
        audience: AUDIENCE.into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider,
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    }
}

fn token(subject: &str, kid: &str) -> String {
    let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some(kid.into());
    encode(
        &header,
        &serde_json::json!({"sub":subject,"iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}),
        &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap(),
    )
    .unwrap()
}

fn app(mode: IdentityMode, provider: Option<Arc<bookflow_backend::auth::JwksProvider>>) -> Router {
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://bookflow:bookflow@127.0.0.1:59999/bookflow")
        .unwrap();
    let clinics = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    router_with_professionals(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(IdentityFixture { mode }),
        auth(provider),
        clinics,
        Arc::new(GuardedProfessionalService::new(pool)),
    )
}

async fn request(
    app: Router,
    method: Method,
    uri: &str,
    authorization: Option<&str>,
    body: Option<&str>,
) -> StatusCode {
    request_with_body(app, method, uri, authorization, body)
        .await
        .0
}

async fn request_with_body(
    app: Router,
    method: Method,
    uri: &str,
    authorization: Option<&str>,
    body: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder().method(method).uri(uri);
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
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

fn paths() -> [(&'static str, Method, Option<&'static str>); 6] {
    [
        (
            "/api/v1/management/clinics/not-a-uuid/professionals",
            Method::GET,
            None,
        ),
        (
            "/api/v1/management/clinics/not-a-uuid/professionals/also-invalid",
            Method::GET,
            None,
        ),
        (
            "/api/v1/management/clinics/not-a-uuid/professionals",
            Method::POST,
            Some("{bad"),
        ),
        (
            "/api/v1/management/clinics/not-a-uuid/professionals/also-invalid",
            Method::PATCH,
            Some("{bad"),
        ),
        (
            "/api/v1/management/clinics/not-a-uuid/professionals/also-invalid/deactivate",
            Method::POST,
            Some("{}"),
        ),
        (
            "/api/v1/management/clinics/not-a-uuid/professionals/also-invalid/reactivate",
            Method::POST,
            Some("{}"),
        ),
    ]
}

#[tokio::test]
async fn professional_routes_require_authentication_before_path_or_body_validation() {
    for (path, method, body) in paths() {
        assert_eq!(
            request(app(IdentityMode::Linked, None), method, path, None, body).await,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        request(
            app(IdentityMode::Linked, None),
            Method::GET,
            paths()[0].0,
            Some("Bearer malformed"),
            None,
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn professional_routes_map_identity_failures_safely() {
    let subject = format!("Bearer {}", token("subject", "bookflow-static"));
    let (status, unlinked_error) = request_with_body(
        app(IdentityMode::Unlinked, None),
        Method::GET,
        "/api/v1/management/clinics/not-a-uuid/professionals",
        Some(&subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(unlinked_error["error"]["code"], "forbidden");
    let (status, identity_error) = request_with_body(
        app(IdentityMode::Failure, None),
        Method::GET,
        "/api/v1/management/clinics/not-a-uuid/professionals",
        Some(&subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(identity_error["error"]["code"], "internal_error");
    assert!(!identity_error.to_string().to_lowercase().contains("sql"));
}

#[tokio::test]
async fn professional_routes_map_identity_provider_unavailability_to_503() {
    let provider = Arc::new(
        bookflow_backend::auth::JwksProvider::new(
            "http://127.0.0.1:1".into(),
            ISSUER.into(),
            true,
            None,
        )
        .unwrap(),
    );
    let (status, provider_error) = request_with_body(
        app(IdentityMode::Linked, Some(provider)),
        Method::GET,
        "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/professionals",
        Some(&format!("Bearer {}", token("subject", "unknown-kid"))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        provider_error["error"]["code"],
        "authentication_unavailable"
    );
    assert!(
        !provider_error
            .to_string()
            .to_lowercase()
            .contains("127.0.0.1:1")
    );
}
