use std::{collections::HashMap, future::Future, pin::Pin, sync::Arc};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use bookflow_backend::{
    auth::AuthConfig,
    clinic_application::ClinicApplicationService,
    clinic_persistence::{
        PostgresClinicMembershipRepository, PostgresClinicRepository,
        PostgresGuardedMembershipMutationAdapter,
    },
    global_authority_application::GlobalAuthorityApplicationService,
    http::router_with_platform,
    identity::{ExternalIdentity, IdentityError, IdentityRepository, ProvisionedIdentity, UserId},
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
};
use jsonwebtoken::{EncodingKey, Header, encode};
use serde_json::json;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");

#[derive(Clone)]
struct IdentityMode {
    user: Option<UserId>,
    failure: bool,
}
impl IdentityRepository for IdentityMode {
    fn find_user_id<'a>(
        &'a self,
        _: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>> {
        let result = if self.failure {
            Err(IdentityError::Persistence)
        } else {
            Ok(self.user)
        };
        Box::pin(async move { result })
    }
    fn provision_identity<'a>(
        &'a self,
        _: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<ProvisionedIdentity, IdentityError>> + Send + 'a>> {
        Box::pin(async { Err(IdentityError::Persistence) })
    }
}

async fn build_app(pool: PgPool, identity: IdentityMode) -> axum::Router {
    sqlx::migrate!().run(&pool).await.unwrap();
    let auth = AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: "bookflow-tests".into(),
        audience: "bookflow-api".into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider: None,
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    };
    let clinics = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    router_with_platform(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(identity),
        auth,
        clinics,
        Arc::new(PlatformAdministrationService::new(pool)),
    )
}

fn token() -> String {
    let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some("bookflow-static".into());
    encode(&header, &json!({"sub":"subject","iss":"bookflow-tests","aud":"bookflow-api","exp":4_000_000_000u64,"typ":"Bearer"}), &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}
async fn pool() -> PgPool {
    PgPoolOptions::new()
        .max_connections(8)
        .connect(&std::env::var("TEST_DATABASE_URL").unwrap())
        .await
        .unwrap()
}
async fn request(app: axum::Router, uri: &str, auth: Option<&str>) -> StatusCode {
    let mut request = Request::builder().uri(uri).body(Body::empty()).unwrap();
    if let Some(auth) = auth {
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {auth}").parse().unwrap());
    }
    let response = app.oneshot(request).await.unwrap();
    response.status()
}

async fn request_bytes(
    app: axum::Router,
    method: axum::http::Method,
    uri: &str,
    auth: Option<&str>,
    body: Vec<u8>,
) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::from(body))
        .unwrap();
    if let Some(auth) = auth {
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {auth}").parse().unwrap());
    }
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap()
        .to_vec();
    (status, body)
}

#[tokio::test]
async fn admin_routes_reject_missing_and_invalid_authentication() {
    let pool = pool().await;
    let app = build_app(
        pool.clone(),
        IdentityMode {
            user: None,
            failure: false,
        },
    )
    .await;
    assert_eq!(
        request(app.clone(), "/api/v1/admin/me", None).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(app, "/api/v1/admin/clinics", Some("invalid")).await,
        StatusCode::UNAUTHORIZED
    );
}
#[tokio::test]
async fn admin_routes_reject_unlinked_and_unauthorized_users() {
    let pool = pool().await;
    let app = build_app(
        pool.clone(),
        IdentityMode {
            user: None,
            failure: false,
        },
    )
    .await;
    assert_eq!(
        request(app, "/api/v1/admin/me", Some(&token())).await,
        StatusCode::FORBIDDEN
    );
    let user = UserId::new(Uuid::new_v4());
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(user.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('issuer',$1,$1)")
        .bind(user.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let app = build_app(
        pool.clone(),
        IdentityMode {
            user: Some(user),
            failure: false,
        },
    )
    .await;
    assert_eq!(
        request(app, "/api/v1/admin/me", Some(&token())).await,
        StatusCode::FORBIDDEN
    );
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(user, "test")
        .await
        .unwrap();
    let app = build_app(
        pool,
        IdentityMode {
            user: Some(user),
            failure: false,
        },
    )
    .await;
    assert_eq!(
        request(app.clone(), "/api/v1/admin/me", Some(&token())).await,
        StatusCode::OK
    );
    assert_eq!(
        request(app, "/api/v1/admin/clinics?limit=0", Some(&token())).await,
        StatusCode::BAD_REQUEST
    );
}
#[tokio::test]
async fn admin_identity_persistence_failure_is_internal() {
    let pool = pool().await;
    let app = build_app(
        pool,
        IdentityMode {
            user: None,
            failure: true,
        },
    )
    .await;
    assert_eq!(
        request(app, "/api/v1/admin/me", Some(&token())).await,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[tokio::test]
async fn platform_authorization_precedes_malformed_administrative_requests() {
    let pool = pool().await;
    sqlx::migrate!().run(&pool).await.unwrap();
    let ordinary = UserId::new(Uuid::new_v4());
    let inactive = UserId::new(Uuid::new_v4());
    let active = UserId::new(Uuid::new_v4());
    for user in [ordinary, inactive, active] {
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
            .bind(user.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('bookflow-tests',$1,$1)")
            .bind(user.as_uuid()).execute(&pool).await.unwrap();
    }
    let authority = GlobalAuthorityApplicationService::new(pool.clone());
    authority.grant(inactive, "test").await.unwrap();
    authority.grant(active, "test").await.unwrap();
    authority.revoke(inactive, "test").await.unwrap();

    let app = build_app(
        pool.clone(),
        IdentityMode {
            user: None,
            failure: false,
        },
    )
    .await;
    assert_eq!(
        request_bytes(
            app,
            axum::http::Method::GET,
            "/api/v1/admin/clinics/not-a-uuid",
            None,
            vec![]
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );

    let app = build_app(
        pool.clone(),
        IdentityMode {
            user: Some(ordinary),
            failure: false,
        },
    )
    .await;
    assert_eq!(
        request_bytes(
            app.clone(),
            axum::http::Method::GET,
            "/api/v1/admin/clinics/not-a-uuid",
            Some(&token()),
            vec![]
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request_bytes(
            app.clone(),
            axum::http::Method::POST,
            "/api/v1/admin/clinics",
            Some(&token()),
            b"{".to_vec()
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request_bytes(
            app,
            axum::http::Method::POST,
            "/api/v1/admin/clinics/00000000-0000-0000-0000-000000000000/publish",
            Some(&token()),
            vec![0xff]
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    let app = build_app(
        pool.clone(),
        IdentityMode {
            user: Some(inactive),
            failure: false,
        },
    )
    .await;
    assert_eq!(
        request_bytes(
            app,
            axum::http::Method::POST,
            "/api/v1/admin/clinics/00000000-0000-0000-0000-000000000000/publish",
            Some(&token()),
            b"{".to_vec()
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    let app = build_app(
        pool,
        IdentityMode {
            user: Some(active),
            failure: false,
        },
    )
    .await;
    assert_eq!(
        request_bytes(
            app.clone(),
            axum::http::Method::GET,
            "/api/v1/admin/clinics/not-a-uuid",
            Some(&token()),
            vec![]
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        request_bytes(
            app.clone(),
            axum::http::Method::POST,
            "/api/v1/admin/clinics",
            Some(&token()),
            b"{".to_vec()
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        request_bytes(
            app,
            axum::http::Method::POST,
            "/api/v1/admin/clinics/00000000-0000-0000-0000-000000000000/publish",
            Some(&token()),
            vec![0xff]
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
}
