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
    identity::PostgresIdentityRepository,
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
    professional_persistence::GuardedProfessionalService,
    professional_service_persistence::GuardedProfessionalServiceAssociationService,
    service_persistence::GuardedServiceService,
};
use jsonwebtoken::{EncodingKey, Header, encode};
use serde_json::{Value, json};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use std::{collections::HashMap, sync::Arc};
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
    let name = format!("bookflow_http_assoc_{}", Uuid::new_v4().simple());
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
async fn owner(pool: &PgPool, clinic: Uuid, id: Uuid, role: &str) {
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,$3::clinic_membership_role)").bind(clinic).bind(id).bind(role).execute(pool).await.unwrap();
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
    encode(&h,&json!({"sub":"assoc-owner","iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}),&EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}
fn app(pool: &PgPool) -> Router {
    let clinics = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    router_with_platform_and_professionals_and_services_and_associations(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth(),
        clinics,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
        Arc::new(GuardedProfessionalService::new(pool.clone())),
        Arc::new(GuardedServiceService::new(pool.clone())),
        Arc::new(GuardedProfessionalServiceAssociationService::new(
            pool.clone(),
        )),
    )
}
async fn call(app: Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut b = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {}", token()));
    if body.is_some() {
        b = b.header("content-type", "application/json");
    }
    let r = app
        .oneshot(
            b.body(Body::from(body.map(|v| v.to_string()).unwrap_or_default()))
                .unwrap(),
        )
        .await
        .unwrap();
    let s = r.status();
    let bytes = axum::body::to_bytes(r.into_body(), 65536).await.unwrap();
    (s, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn association_http_persists_idempotent_mutations_and_uuid_pagination() {
    let db = db().await;
    let clinic = Uuid::new_v4();
    let owner_id = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let professional_two = Uuid::new_v4();
    let service = Uuid::new_v4();
    let service_two = Uuid::new_v4();
    user(&db.pool, owner_id, "assoc-owner").await;
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,'Association Clinic',$2,'UTC','draft')").bind(clinic).bind(format!("assoc-{}",clinic.simple())).execute(&db.pool).await.unwrap();
    owner(&db.pool, clinic, owner_id, "owner").await;
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$3,'A',true),($2,$3,'B',true)").bind(professional).bind(professional_two).bind(clinic).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$3,'A',30,1,true),($2,$3,'B',30,1,true)").bind(service).bind(service_two).bind(clinic).execute(&db.pool).await.unwrap();
    let base = format!("/api/v1/management/clinics/{clinic}");
    let pair = format!("{base}/professionals/{professional}/services/{service}");
    assert_eq!(
        call(app(&db.pool), Method::PUT, &pair, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(app(&db.pool), Method::PUT, &pair, Some(json!({})))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let second_pair = format!("{base}/professionals/{professional}/services/{service_two}");
    assert_eq!(
        call(app(&db.pool), Method::PUT, &second_pair, None).await.0,
        StatusCode::NO_CONTENT
    );
    let list = format!("{base}/professionals/{professional}/services?limit=1");
    let (s1, p1) = call(app(&db.pool), Method::GET, &list, None).await;
    assert_eq!(s1, StatusCode::OK);
    assert_eq!(p1["items"].as_array().unwrap().len(), 1);
    let cursor = p1["next_cursor"].as_str().unwrap();
    let (s2, p2) = call(
        app(&db.pool),
        Method::GET,
        &format!("{list}&cursor={cursor}"),
        None,
    )
    .await;
    assert_eq!(s2, StatusCode::OK);
    assert_eq!(p2["items"].as_array().unwrap().len(), 1);
    let reverse = format!("{base}/services/{service}/professionals");
    let (s3, p3) = call(app(&db.pool), Method::GET, &reverse, None).await;
    assert_eq!(s3, StatusCode::OK);
    assert_eq!(p3["items"][0], professional.to_string());
    assert_eq!(
        call(app(&db.pool), Method::DELETE, &pair, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(app(&db.pool), Method::DELETE, &pair, Some(json!({})))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM clinic_operational_audit WHERE target_type::text='professional_service'").fetch_one(&db.pool).await.unwrap(),3);
    assert_eq!(
        call(
            app(&db.pool),
            Method::PUT,
            &pair,
            Some(json!({"unexpected":true}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    cleanup(db).await;
}
