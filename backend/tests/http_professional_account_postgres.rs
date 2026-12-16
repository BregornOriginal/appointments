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
    http::router_with_platform_and_professionals_and_services_and_associations_and_schedule,
    identity::PostgresIdentityRepository,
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
    clinic: Uuid,
    other_clinic: Uuid,
    owner: Uuid,
    owner2: Uuid,
    professional_user: Uuid,
    secretary: Uuid,
    professional: Uuid,
    second_professional: Uuid,
    other_professional: Uuid,
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_http_account_{}", Uuid::new_v4().simple());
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
        .max_connections(16)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    let clinic = Uuid::new_v4();
    let other_clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let owner2 = Uuid::new_v4();
    let professional_user = Uuid::new_v4();
    let secretary = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let second_professional = Uuid::new_v4();
    let other_professional = Uuid::new_v4();
    for user in [owner, owner2, professional_user, secretary] {
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2)")
            .bind(user)
            .bind(user.to_string())
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES($1,$2,$3),($1,$4,$5),($1,$6,$7),($1,$8,$9)").bind(ISSUER).bind(owner.to_string()).bind(owner).bind(owner2.to_string()).bind(owner2).bind(professional_user.to_string()).bind(professional_user).bind(secretary.to_string()).bind(secretary).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'HTTP Account Clinic','UTC','draft'),($3,$4,'Other HTTP Account Clinic','UTC','draft')").bind(clinic).bind(format!("account-http-{}",clinic.simple())).bind(other_clinic).bind(format!("other-account-http-{}",other_clinic.simple())).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$3,'HTTP Account Professional',true),($2,$3,'Second HTTP Professional',true),($4,$5,'Other HTTP Professional',true)").bind(professional).bind(second_professional).bind(clinic).bind(other_professional).bind(other_clinic).execute(&pool).await.unwrap();
    membership(&pool, clinic, owner, "active", &["owner", "professional"]).await;
    membership(
        &pool,
        clinic,
        professional_user,
        "active",
        &["professional"],
    )
    .await;
    membership(&pool, clinic, secretary, "active", &["secretary"]).await;
    membership(&pool, other_clinic, owner2, "active", &["owner"]).await;
    membership(
        &pool,
        other_clinic,
        professional_user,
        "active",
        &["professional"],
    )
    .await;
    Db {
        pool,
        admin,
        name,
        clinic,
        other_clinic,
        owner,
        owner2,
        professional_user,
        secretary,
        professional,
        second_professional,
        other_professional,
    }
}

async fn membership(pool: &PgPool, clinic: Uuid, user: Uuid, status: &str, roles: &[&str]) {
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,$3::clinic_membership_status)").bind(clinic).bind(user).bind(status).execute(pool).await.unwrap();
    for role in roles {
        sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,$3::clinic_membership_role)").bind(clinic).bind(user).bind(role).execute(pool).await.unwrap();
    }
}
async fn cleanup(db: Db) {
    db.pool.close().await;
    sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", db.name))
        .execute(&db.admin)
        .await
        .unwrap();
    db.admin.close().await;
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
        auth_allow_http: true,
        auth_allowed_jwks_origin: None,
    }
}
fn token(user: Uuid) -> String {
    let mut h = Header::new(jsonwebtoken::Algorithm::RS256);
    h.kid = Some("bookflow-static".into());
    encode(&h,&json!({"sub":user.to_string(),"iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}),&EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}
fn app(db: &Db) -> Router {
    let clinics = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(db.pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(db.pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(
            db.pool.clone(),
        )),
    ));
    router_with_platform_and_professionals_and_services_and_associations_and_schedule(
        Arc::new(PostgresAppointmentRepository::new(db.pool.clone())),
        Arc::new(PostgresIdentityRepository::new(db.pool.clone())),
        auth(),
        clinics,
        Arc::new(PlatformAdministrationService::new(db.pool.clone())),
        Arc::new(GuardedProfessionalService::new(db.pool.clone())),
        Arc::new(GuardedServiceService::new(db.pool.clone())),
        Arc::new(GuardedProfessionalServiceAssociationService::new(
            db.pool.clone(),
        )),
        Arc::new(GuardedScheduleService::new(db.pool.clone())),
        Arc::new(GuardedProfessionalAccountService::new(db.pool.clone())),
    )
}
fn path(clinic: Uuid, professional: Uuid) -> String {
    format!("/api/v1/management/clinics/{clinic}/professionals/{professional}/account")
}
async fn call(
    db: &Db,
    method: Method,
    uri: String,
    user: Uuid,
    body: Option<&str>,
) -> (StatusCode, Vec<u8>, Value) {
    let mut b = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {}", token(user)));
    if body.is_some() {
        b = b.header("content-type", "application/json");
    }
    let r = app(db)
        .oneshot(
            b.body(Body::from(body.unwrap_or_default().to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = r.status();
    let bytes = axum::body::to_bytes(r.into_body(), 64 * 1024)
        .await
        .unwrap()
        .to_vec();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, bytes, value)
}

#[tokio::test]
async fn professional_account_http_persists_authorization_conflicts_and_empty_deletes() {
    let db = db().await;
    let uri = path(db.clinic, db.professional);
    let (status, _, body) = call(&db, Method::GET, uri.clone(), db.owner, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["user_id"].is_null());
    let (status, _, body) = call(
        &db,
        Method::PUT,
        uri.clone(),
        db.owner,
        Some(&format!(r#"{{"user_id":"{}"}}"#, db.professional_user)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["user_id"], db.professional_user.to_string());
    let audits:i64=sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_account_link'").fetch_one(&db.pool).await.unwrap();
    let (status, _, repeat) = call(
        &db,
        Method::PUT,
        uri.clone(),
        db.owner,
        Some(&format!(r#"{{"user_id":"{}"}}"#, db.professional_user)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(repeat, body);
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_account_link'").fetch_one(&db.pool).await.unwrap(),audits);
    let (status, _, _replacement_body) = call(
        &db,
        Method::PUT,
        uri.clone(),
        db.owner,
        Some(&format!(r#"{{"user_id":"{}"}}"#, db.owner)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let second_uri = path(db.clinic, db.second_professional);
    let (status, _, _) = call(
        &db,
        Method::PUT,
        second_uri,
        db.owner,
        Some(&format!(r#"{{"user_id":"{}"}}"#, db.professional_user)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, bytes, _) = call(&db, Method::DELETE, uri.clone(), db.owner, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(bytes.is_empty());
    let (status, bytes, _) = call(&db, Method::DELETE, uri.clone(), db.owner, Some("{}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(bytes.is_empty());
    let self_uri = path(db.clinic, db.second_professional);
    let (status, _, self_link) = call(
        &db,
        Method::PUT,
        self_uri.clone(),
        db.owner,
        Some(&format!(r#"{{"user_id":"{}"}}"#, db.owner)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(self_link["user_id"], db.owner.to_string());
    let (status, bytes, _) = call(&db, Method::DELETE, self_uri, db.owner, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(bytes.is_empty());
    let (status, _, _) = call(&db, Method::GET, uri.clone(), db.secretary, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = call(
        &db,
        Method::PUT,
        uri.clone(),
        db.professional_user,
        Some(&format!(r#"{{"user_id":"{}"}}"#, db.professional_user)),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = call(&db, Method::PUT, uri.clone(), db.owner, Some("{}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = call(
        &db,
        Method::PUT,
        uri.clone(),
        db.owner,
        Some(r#"{"user_id":null}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = call(
        &db,
        Method::PUT,
        uri.clone(),
        db.owner,
        Some(r#"{"user_id":"not-uuid","extra":1}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let other_uri = path(db.other_clinic, db.other_professional);
    let (status, _, body) = call(
        &db,
        Method::PUT,
        other_uri,
        db.owner2,
        Some(&format!(r#"{{"user_id":"{}"}}"#, db.professional_user)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["user_id"], db.professional_user.to_string());
    sqlx::query("UPDATE professionals SET active=false WHERE id=$1")
        .bind(db.professional)
        .execute(&db.pool)
        .await
        .unwrap();
    let (status, _, _) = call(
        &db,
        Method::PUT,
        uri.clone(),
        db.owner,
        Some(&format!(r#"{{"user_id":"{}"}}"#, db.professional_user)),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)").bind(db.clinic).bind(db.professional).bind(db.professional_user).execute(&db.pool).await.unwrap();
    sqlx::query(
        "UPDATE clinic_memberships SET status='inactive' WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(db.clinic)
    .bind(db.professional_user)
    .execute(&db.pool)
    .await
    .unwrap();
    let (status, _, body) = call(&db, Method::GET, uri, db.owner, None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"]["code"], "internal_error");
    cleanup(db).await;
}
