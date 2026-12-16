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
    http::router_with_platform_and_professionals_and_services_and_associations,
    identity::{ExternalIdentity, IdentityError, IdentityRepository, ProvisionedIdentity, UserId},
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
    professional_persistence::GuardedProfessionalService,
    professional_service_persistence::GuardedProfessionalServiceAssociationService,
    service_persistence::GuardedServiceService,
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
enum Mode {
    Linked,
    Unlinked,
    Failure,
}
struct Identities {
    mode: Mode,
}
impl IdentityRepository for Identities {
    fn find_user_id<'a>(
        &'a self,
        _: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>> {
        Box::pin(async move {
            match self.mode {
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
fn auth() -> AuthConfig {
    AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: ISSUER.into(),
        audience: AUDIENCE.into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider: None,
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    }
}
fn token() -> String {
    let mut h = Header::new(jsonwebtoken::Algorithm::RS256);
    h.kid = Some("bookflow-static".into());
    encode(&h, &serde_json::json!({"sub":"association-user","iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}), &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}
fn app(mode: Mode) -> Router {
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://bookflow:bookflow@127.0.0.1:59999/bookflow")
        .unwrap();
    let clinics = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    router_with_platform_and_professionals_and_services_and_associations(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(Identities { mode }),
        auth(),
        clinics,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
        Arc::new(GuardedProfessionalService::new(pool.clone())),
        Arc::new(GuardedServiceService::new(pool.clone())),
        Arc::new(GuardedProfessionalServiceAssociationService::new(pool)),
    )
}
async fn request(
    app: Router,
    method: Method,
    uri: &str,
    authz: Option<&str>,
    body: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let mut b = Request::builder().method(method).uri(uri);
    if let Some(value) = authz {
        b = b.header("authorization", value);
    }
    if body.is_some() {
        b = b.header("content-type", "application/json");
    }
    let response = app
        .oneshot(
            b.body(Body::from(body.unwrap_or_default().to_owned()))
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

#[tokio::test]
async fn association_routes_authenticate_before_path_or_body_validation() {
    let paths = [
        (
            Method::GET,
            "/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/services",
            None,
        ),
        (
            Method::GET,
            "/api/v1/management/clinics/not-a-uuid/services/not-a-uuid/professionals",
            None,
        ),
        (
            Method::PUT,
            "/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/services/not-a-uuid",
            Some("{bad"),
        ),
        (
            Method::DELETE,
            "/api/v1/management/clinics/not-a-uuid/professionals/not-a-uuid/services/not-a-uuid",
            Some("{}"),
        ),
    ];
    for (method, path, body) in &paths {
        assert_eq!(
            request(app(Mode::Linked), method.clone(), path, None, *body)
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
    }
    let bearer = format!("Bearer {}", token());
    let (status, error) = request(
        app(Mode::Unlinked),
        Method::GET,
        paths[0].1,
        Some(&bearer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error["error"]["code"], "forbidden");
    let (status, error) = request(
        app(Mode::Failure),
        Method::GET,
        paths[0].1,
        Some(&bearer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(error["error"]["code"], "internal_error");
}
