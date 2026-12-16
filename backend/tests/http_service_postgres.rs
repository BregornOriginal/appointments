use std::{collections::HashMap, sync::Arc};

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
    http::router_with_platform_and_professionals_and_services,
    identity::PostgresIdentityRepository,
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
    professional_persistence::GuardedProfessionalService,
    service_persistence::GuardedServiceService,
};
use jsonwebtoken::{EncodingKey, Header, encode};
use serde_json::{Value, json};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");
const ISSUER: &str = "bookflow-tests";
const AUDIENCE: &str = "bookflow-api";
static MIGRATOR: Migrator = sqlx::migrate!();
struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}
async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_http_service_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(12)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    Db { pool, admin, name }
}
async fn cleanup(db: Db) {
    db.pool.close().await;
    sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", db.name))
        .execute(&db.admin)
        .await
        .unwrap();
    db.admin.close().await;
}
async fn user(pool: &PgPool, id: Uuid, subject: &str) {
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2)")
        .bind(id)
        .bind(subject)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES($1,$2,$3)")
        .bind(ISSUER)
        .bind(subject)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}
async fn owner(pool: &PgPool, clinic: Uuid, user: Uuid) {
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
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
    let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some("bookflow-static".into());
    encode(
        &header,
        &json!({"sub":"service-owner","iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}),
        &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap(),
    )
    .unwrap()
}
fn app(pool: &PgPool) -> Router {
    let clinics = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    router_with_platform_and_professionals_and_services(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth(),
        clinics,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
        Arc::new(GuardedProfessionalService::new(pool.clone())),
        Arc::new(GuardedServiceService::new(pool.clone())),
    )
}
async fn call(app: Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {}", token()));
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    let response = app
        .oneshot(
            builder
                .body(Body::from(body.map(|v| v.to_string()).unwrap_or_default()))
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
fn encode_component(value: &str) -> String {
    value.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
        out
    })
}

#[tokio::test]
async fn service_management_http_persists_lifecycle_pagination_and_safe_validation() {
    let db = db().await;
    let clinic = Uuid::new_v4();
    let owner_id = Uuid::new_v4();
    user(&db.pool, owner_id, "service-owner").await;
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,'Service Clinic',$2,'UTC','draft')").bind(clinic).bind(format!("service-{}", clinic.simple())).execute(&db.pool).await.unwrap();
    owner(&db.pool, clinic, owner_id).await;
    let app = app(&db.pool);
    let base = format!("/api/v1/management/clinics/{clinic}/services");
    let (status, created) = call(
        app.clone(),
        Method::POST,
        &base,
        Some(json!({"name":"A|Á?&% Service","duration_minutes":30,"price_cents":0})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let service_id: Uuid = created["service_id"].as_str().unwrap().parse().unwrap();
    assert_eq!(created["active"], true);
    assert_eq!(created["price_cents"], 0);
    let (status, read) = call(
        app.clone(),
        Method::GET,
        &format!("{base}/{service_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read["name"], "A|Á?&% Service");
    for name in ["B Service", "B Service"] {
        assert_eq!(
            call(
                app.clone(),
                Method::POST,
                &base,
                Some(json!({"name":name,"duration_minutes":30,"price_cents":150}))
            )
            .await
            .0,
            StatusCode::CREATED
        );
    }
    let (status, page) = call(app.clone(), Method::GET, &format!("{base}?limit=1"), None).await;
    assert_eq!(status, StatusCode::OK);
    let cursor = page["next_cursor"].as_str().unwrap();
    let (status, next) = call(
        app.clone(),
        Method::GET,
        &format!("{base}?limit=1&cursor={}", encode_component(cursor)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(
        page["items"][0]["service_id"],
        next["items"][0]["service_id"]
    );
    let update = json!({"name":"Updated Service","duration_minutes":45,"price_cents":150});
    assert_eq!(
        call(
            app.clone(),
            Method::PATCH,
            &format!("{base}/{service_id}"),
            Some(update.clone())
        )
        .await
        .0,
        StatusCode::OK
    );
    let audit_count: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE target_type::text='service' AND target_id=$1").bind(service_id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(audit_count, 2);
    assert_eq!(
        call(
            app.clone(),
            Method::PATCH,
            &format!("{base}/{service_id}"),
            Some(update)
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE target_type::text='service' AND target_id=$1").bind(service_id).fetch_one(&db.pool).await.unwrap(), 2);
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &format!("{base}/{service_id}/deactivate"),
            Some(json!({}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &format!("{base}/{service_id}/deactivate"),
            Some(json!({}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &format!("{base}/{service_id}/reactivate"),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &format!("{base}/{service_id}/reactivate"),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE target_type::text='service' AND target_id=$1").bind(service_id).fetch_one(&db.pool).await.unwrap(), 4);
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &base,
            Some(json!({"name":" ","duration_minutes":0,"price_cents":-1}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            app,
            Method::PATCH,
            &format!("{base}/{service_id}"),
            Some(json!({"name":"x","duration_minutes":30}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    cleanup(db).await;
}
