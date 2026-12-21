use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use bookflow_backend::{
    application::AppointmentRepository,
    auth::AuthConfig,
    clinic::{ClinicId, ClinicMembership, ClinicRole, MembershipStatus},
    clinic_application::{
        ClinicApplicationError, ClinicApplicationService, GuardedMembershipMutationPort,
    },
    clinic_persistence::{
        ClinicMembershipRepository, ClinicPersistenceError, ClinicRepository, RepositoryFuture,
    },
    domain::{Appointment, Availability, BookingRequest, ClinicDetail, ClinicSummary, DomainError},
    http::{router, router_with_clinics},
    identity::{ExternalIdentity, IdentityError, IdentityRepository, ProvisionedIdentity, UserId},
};
use chrono::{DateTime, Utc};
use jsonwebtoken::{EncodingKey, Header, encode};
use serde_json::json;
use tower::ServiceExt;
use uuid::Uuid;

const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");
const ISSUER: &str = "bookflow-tests";
const AUDIENCE: &str = "bookflow-api";

fn token(subject: &str) -> String {
    let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some("bookflow-static".into());
    encode(&header, &json!({"sub": subject, "iss": ISSUER, "aud": AUDIENCE, "exp": 4_000_000_000u64, "typ": "Bearer"}), &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}

#[derive(Clone, Copy)]
enum IdentityMode {
    Linked,
    Unlinked,
    Failure,
}
#[derive(Clone, Copy)]
struct Identity {
    mode: IdentityMode,
}
impl IdentityRepository for Identity {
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

#[derive(Clone)]
struct AppRepo;
impl AppointmentRepository for AppRepo {
    fn list_appointments_for_user<'a>(
        &'a self,
        _: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Appointment>, DomainError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn list_clinics<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ClinicSummary>, DomainError>> + Send + 'a>> {
        Box::pin(async {
            Ok(vec![ClinicSummary {
                id: Uuid::nil(),
                slug: "public".into(),
                name: "Public".into(),
                timezone: "UTC".into(),
            }])
        })
    }
    fn clinic_detail<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<ClinicDetail, DomainError>> + Send + 'a>> {
        Box::pin(async { Err(DomainError::NotFound) })
    }
    fn availability<'a>(
        &'a self,
        _: &'a str,
        _: Uuid,
        _: Uuid,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Availability, DomainError>> + Send + 'a>> {
        Box::pin(async { Err(DomainError::NotFound) })
    }
    fn service_duration_and_offering<'a>(
        &'a self,
        _: &'a BookingRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Option<i32>, DomainError>> + Send + 'a>> {
        Box::pin(async { Ok(None) })
    }
    fn create<'a>(
        &'a self,
        _: BookingRequest,
        _: DateTime<Utc>,
    ) -> Pin<Box<dyn Future<Output = Result<Appointment, DomainError>> + Send + 'a>> {
        Box::pin(async { Err(DomainError::Internal) })
    }
}

struct Memberships;
impl ClinicMembershipRepository for Memberships {
    fn get<'a>(
        &'a self,
        clinic: ClinicId,
        user: UserId,
    ) -> RepositoryFuture<'a, Option<ClinicMembership>> {
        Box::pin(async move {
            if clinic == ClinicId::new(Uuid::from_u128(1))
                && user == UserId::new(Uuid::from_u128(2))
            {
                Ok(Some(
                    ClinicMembership::new(
                        clinic,
                        user,
                        vec![ClinicRole::Owner],
                        MembershipStatus::Active,
                    )
                    .unwrap(),
                ))
            } else {
                Ok(None)
            }
        })
    }
    fn list_for_clinic<'a>(&'a self, _: ClinicId) -> RepositoryFuture<'a, Vec<ClinicMembership>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn list_for_user<'a>(&'a self, user: UserId) -> RepositoryFuture<'a, Vec<ClinicMembership>> {
        Box::pin(async move {
            Ok(vec![
                ClinicMembership::new(
                    ClinicId::new(Uuid::from_u128(1)),
                    user,
                    vec![ClinicRole::Owner],
                    MembershipStatus::Active,
                )
                .unwrap(),
            ])
        })
    }
    fn save<'a>(&'a self, _: &'a ClinicMembership) -> RepositoryFuture<'a, ()> {
        Box::pin(async { Err(ClinicPersistenceError::Database(sqlx::Error::RowNotFound)) })
    }
}

struct Clinics;
impl ClinicRepository for Clinics {
    fn get_by_id<'a>(
        &'a self,
        _: ClinicId,
    ) -> RepositoryFuture<'a, Option<bookflow_backend::clinic::Clinic>> {
        Box::pin(async { Ok(None) })
    }
    fn get_by_slug<'a>(
        &'a self,
        _: &'a str,
    ) -> RepositoryFuture<'a, Option<bookflow_backend::clinic::Clinic>> {
        Box::pin(async { Ok(None) })
    }
    fn save<'a>(
        &'a self,
        _: &'a bookflow_backend::clinic::Clinic,
    ) -> RepositoryFuture<'a, bookflow_backend::clinic::Clinic> {
        Box::pin(async { Err(ClinicPersistenceError::Database(sqlx::Error::RowNotFound)) })
    }
}

#[derive(Clone, Copy)]
enum PortResult {
    NotFound,
    Forbidden,
    BusinessConflict,
    Concurrency,
    Persistence,
}
#[derive(Clone)]
struct Port {
    calls: Arc<Mutex<Vec<(UserId, ClinicMembership)>>>,
    result: Option<PortResult>,
}
impl GuardedMembershipMutationPort for Port {
    fn change<'a>(
        &'a self,
        actor: UserId,
        proposed: &'a ClinicMembership,
    ) -> Pin<Box<dyn Future<Output = Result<ClinicMembership, ClinicApplicationError>> + Send + 'a>>
    {
        let calls = self.calls.clone();
        let result = self.result;
        let proposed = proposed.clone();
        Box::pin(async move {
            calls.lock().unwrap().push((actor, proposed.clone()));
            if let Some(error) = result {
                Err(match error {
                    PortResult::NotFound => ClinicApplicationError::NotFound,
                    PortResult::Forbidden => ClinicApplicationError::Forbidden,
                    PortResult::BusinessConflict => ClinicApplicationError::BusinessConflict,
                    PortResult::Concurrency => {
                        ClinicApplicationError::Concurrency(ClinicPersistenceError::Concurrency {
                            source: sqlx::Error::RowNotFound,
                            constraint: None,
                        })
                    }
                    PortResult::Persistence => ClinicApplicationError::Persistence(
                        ClinicPersistenceError::Database(sqlx::Error::RowNotFound),
                    ),
                })
            } else {
                Ok(proposed)
            }
        })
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
fn app_with(identity: Identity, port: Port) -> Router {
    router_with_clinics(
        Arc::new(AppRepo),
        Arc::new(identity),
        auth(),
        Arc::new(ClinicApplicationService::new(
            Arc::new(Clinics),
            Arc::new(Memberships),
            Arc::new(port),
        )),
    )
}
fn app() -> Router {
    app_with(
        Identity {
            mode: IdentityMode::Linked,
        },
        Port {
            calls: Arc::new(Mutex::new(Vec::new())),
            result: None,
        },
    )
}
fn old_app() -> Router {
    router(
        Arc::new(AppRepo),
        Arc::new(Identity {
            mode: IdentityMode::Linked,
        }),
        auth(),
    )
}

async fn request(
    app: Router,
    method: &str,
    uri: &str,
    body: Option<String>,
    bearer: Option<String>,
) -> axum::response::Response {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = bearer {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    app.oneshot(builder.body(Body::from(body.unwrap_or_default())).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn original_router_does_not_expose_clinic_management_routes() {
    for (method, path, body) in [
        ("GET", "/api/v1/me/memberships", None),
        (
            "GET",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001",
            None,
        ),
        (
            "GET",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships",
            None,
        ),
        (
            "PUT",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/00000000-0000-0000-0000-000000000003",
            Some(json!({"status":"active","roles":["secretary"]}).to_string()),
        ),
    ] {
        assert_eq!(
            request(old_app(), method, path, body, None).await.status(),
            StatusCode::NOT_FOUND
        );
    }
}
#[tokio::test]
async fn clinic_router_me_memberships_requires_authentication() {
    assert_eq!(
        request(app(), "GET", "/api/v1/me/memberships", None, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}
#[tokio::test]
async fn clinic_router_read_clinic_requires_authentication() {
    assert_eq!(
        request(
            app(),
            "GET",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001",
            None,
            None
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
}
#[tokio::test]
async fn clinic_router_list_memberships_requires_authentication() {
    assert_eq!(
        request(
            app(),
            "GET",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships",
            None,
            None
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
}
#[tokio::test]
async fn clinic_router_change_membership_requires_authentication() {
    assert_eq!(request(app(), "PUT", "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/00000000-0000-0000-0000-000000000003", Some(json!({"status":"active","roles":["secretary"]}).to_string()), None).await.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn t003_directory_profile_get_requires_authentication() {
    assert_eq!(
        request(
            app(),
            "GET",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/directory-profile",
            None,
            None,
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
}
#[tokio::test]
async fn clinic_router_linked_identity_can_list_own_memberships() {
    let response = request(
        app(),
        "GET",
        "/api/v1/me/memberships",
        None,
        Some(token("linked")),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "application/json");
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        json!([{"clinic_id":Uuid::from_u128(1),"user_id":Uuid::from_u128(2),"status":"active","roles":["owner"]}])
    );
}

#[tokio::test]
async fn invalid_token_returns_401() {
    assert_eq!(
        request(
            app(),
            "GET",
            "/api/v1/me/memberships",
            None,
            Some("invalid".into())
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn identity_failures_preserve_safe_statuses() {
    for (mode, expected) in [
        (IdentityMode::Unlinked, StatusCode::FORBIDDEN),
        (IdentityMode::Failure, StatusCode::INTERNAL_SERVER_ERROR),
    ] {
        for path in [
            "/api/v1/me/memberships",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/00000000-0000-0000-0000-000000000003",
        ] {
            assert_eq!(
                request(
                    app_with(
                        Identity { mode },
                        Port {
                            calls: Arc::new(Mutex::new(Vec::new())),
                            result: None
                        }
                    ),
                    if path.contains("memberships/") {
                        "PUT"
                    } else {
                        "GET"
                    },
                    path,
                    if path.contains("memberships/") {
                        Some(json!({"status":"active","roles":["secretary"]}).to_string())
                    } else {
                        None
                    },
                    Some(token("linked"))
                )
                .await
                .status(),
                expected
            );
        }
    }
}

#[tokio::test]
async fn validation_failures_are_400_and_do_not_call_mutation_port() {
    let cases = [
        ("{}", "missing fields"),
        (
            "{\"status\":\"broken\",\"roles\":[\"secretary\"]}",
            "invalid status",
        ),
        (
            "{\"status\":\"active\",\"roles\":[\"broken\"]}",
            "invalid role",
        ),
        (
            "{\"status\":\"active\",\"roles\":[\"secretary\",\"secretary\"]}",
            "duplicate roles",
        ),
        (
            "{\"status\":\"active\",\"roles\":[]}",
            "active without roles",
        ),
        (
            "{\"status\":\"inactive\",\"roles\":[\"secretary\"]}",
            "inactive with roles",
        ),
        (
            "{\"status\":\"active\",\"roles\":[\"secretary\"],\"actor_user_id\":\"00000000-0000-0000-0000-000000000009\"}",
            "unknown actor field",
        ),
        (
            "{\"status\":\"active\",\"roles\":[\"secretary\"],\"clinic_id\":\"00000000-0000-0000-0000-000000000001\"}",
            "client clinic field",
        ),
        (
            "{\"status\":\"active\",\"roles\":[\"secretary\"],\"user_id\":\"00000000-0000-0000-0000-000000000003\"}",
            "client user field",
        ),
        (
            "{\"status\":\"active\",\"roles\":[\"secretary\"],\"actor_roles\":[\"owner\"]}",
            "client actor roles field",
        ),
        (
            "{\"status\":\"active\",\"roles\":[\"secretary\"],\"authorization_grant\":\"owner\"}",
            "client authorization grant field",
        ),
    ];
    for (body, _) in cases {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let response = request(app_with(Identity { mode: IdentityMode::Linked }, Port { calls: calls.clone(), result: None }), "PUT", "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/00000000-0000-0000-0000-000000000003", Some(body.into()), Some(token("linked"))).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response.headers()["content-type"], "application/json");
        assert!(calls.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn guarded_application_errors_use_safe_http_contracts() {
    for (result, status, code, message) in [
        (
            PortResult::NotFound,
            StatusCode::NOT_FOUND,
            "not_found",
            "The requested resource was not found.",
        ),
        (
            PortResult::Forbidden,
            StatusCode::FORBIDDEN,
            "forbidden",
            "The operation is forbidden.",
        ),
        (
            PortResult::BusinessConflict,
            StatusCode::CONFLICT,
            "business_conflict",
            "The requested operation could not be completed.",
        ),
        (
            PortResult::Concurrency,
            StatusCode::CONFLICT,
            "concurrency_conflict",
            "The requested operation could not be completed.",
        ),
        (
            PortResult::Persistence,
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            "An internal error occurred.",
        ),
    ] {
        let response = request(app_with(Identity { mode: IdentityMode::Linked }, Port { calls: Arc::new(Mutex::new(Vec::new())), result: Some(result) }), "PUT", "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/00000000-0000-0000-0000-000000000003", Some(json!({"status":"active","roles":["secretary"]}).to_string()), Some(token("linked"))).await;
        assert_eq!(response.status(), status);
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["error"]["code"], code);
        assert_eq!(value["error"]["message"], message);
        assert!(!value.to_string().contains("23514"));
        assert!(!value.to_string().contains("constraint"));
    }
}

#[tokio::test]
async fn remaining_path_and_body_validation_has_exact_contracts() {
    let cases = [
        (
            "GET",
            "/api/v1/management/clinics/not-a-uuid",
            None,
            StatusCode::BAD_REQUEST,
        ),
        (
            "GET",
            "/api/v1/management/clinics/not-a-uuid/memberships",
            None,
            StatusCode::BAD_REQUEST,
        ),
        (
            "PUT",
            "/api/v1/management/clinics/not-a-uuid/memberships/00000000-0000-0000-0000-000000000003",
            Some(r#"{"status":"active","roles":["secretary"]}"#.into()),
            StatusCode::BAD_REQUEST,
        ),
        (
            "PUT",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/not-a-uuid",
            Some(r#"{"status":"active","roles":["secretary"]}"#.into()),
            StatusCode::BAD_REQUEST,
        ),
        (
            "PUT",
            "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/00000000-0000-0000-0000-000000000003",
            Some("{not-json".into()),
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (method, path, body, expected) in cases {
        let response = request(app(), method, path, body, Some(token("linked"))).await;
        assert_eq!(response.status(), expected);
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            value,
            json!({"error":{"code":"invalid_request","message":"The request is invalid."}})
        );
    }
    assert_eq!(
        request(
            app(),
            "GET",
            "/api/v1/management/clinics/not-a-uuid",
            None,
            None
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(request(app(), "PUT", "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/00000000-0000-0000-0000-000000000003", Some("{not-json".into()), None).await.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn valid_put_delegates_once_to_guarded_port() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let response = request(app_with(Identity { mode: IdentityMode::Linked }, Port { calls: calls.clone(), result: None }), "PUT", "/api/v1/management/clinics/00000000-0000-0000-0000-000000000001/memberships/00000000-0000-0000-0000-000000000003", Some(json!({"status":"active","roles":["secretary"]}).to_string()), Some(token("linked"))).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        json!({"clinic_id":"00000000-0000-0000-0000-000000000001","user_id":"00000000-0000-0000-0000-000000000003","status":"active","roles":["secretary"]})
    );
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, UserId::new(Uuid::from_u128(2)));
    assert_eq!(calls[0].1.clinic_id(), ClinicId::new(Uuid::from_u128(1)));
    assert_eq!(calls[0].1.user_id(), UserId::new(Uuid::from_u128(3)));
    assert_eq!(calls[0].1.status(), MembershipStatus::Active);
    assert_eq!(calls[0].1.roles(), &[ClinicRole::Secretary]);
}
#[tokio::test]
async fn clinic_router_preserves_existing_health_endpoint() {
    assert_eq!(
        request(app(), "GET", "/health", None, None).await.status(),
        StatusCode::OK
    );
}
#[tokio::test]
async fn clinic_router_preserves_existing_public_catalog() {
    assert_eq!(
        request(app(), "GET", "/api/v1/clinics", None, None)
            .await
            .status(),
        StatusCode::OK
    );
}
