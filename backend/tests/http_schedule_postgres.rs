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
    professional: Uuid,
    service: Uuid,
    owner: Uuid,
    secretary: Uuid,
    owner_subject: String,
    secretary_subject: String,
    professional_subject: String,
    unlinked_subject: String,
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_http_schedule_{}", Uuid::new_v4().simple());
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
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let other_service = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let secretary = Uuid::new_v4();
    let professional_user = Uuid::new_v4();
    let unlinked = Uuid::new_v4();
    let owner_subject = format!("schedule-owner-{owner}");
    let secretary_subject = format!("schedule-secretary-{secretary}");
    let professional_subject = format!("schedule-professional-{professional_user}");
    let unlinked_subject = format!("schedule-unlinked-{unlinked}");
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2),($3,$4),($5,$6),($7,$8)")
        .bind(owner)
        .bind(&owner_subject)
        .bind(secretary)
        .bind(&secretary_subject)
        .bind(unlinked)
        .bind(&unlinked_subject)
        .bind(professional_user)
        .bind(&professional_subject)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES($1,$2,$3),($1,$4,$5),($1,$6,$7)",
    )
    .bind(ISSUER)
    .bind(&owner_subject)
    .bind(owner)
    .bind(&secretary_subject)
    .bind(secretary)
        .bind(&professional_subject)
        .bind(professional_user)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'HTTP Schedule Clinic','UTC','draft')")
        .bind(clinic).bind(format!("http-schedule-{}", clinic.simple())).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'HTTP Schedule Professional',true)")
        .bind(professional).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active'),($1,$3,'active'),($1,$4,'active')")
        .bind(clinic).bind(owner).bind(secretary).bind(professional_user).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner'),($1,$3,'secretary'),($1,$4,'professional')")
        .bind(clinic).bind(owner).bind(secretary).bind(professional_user).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)")
        .bind(clinic).bind(professional).bind(professional_user).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$3,'Own HTTP Service',30,100,true),($2,$3,'Other HTTP Service',30,100,true)")
        .bind(service).bind(other_service).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(&pool)
    .await
    .unwrap();
    let retained = Uuid::new_v4();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'09:00:00.123456','10:00:00.123456')")
        .bind(retained).bind(professional).execute(&pool).await.unwrap();
    Db {
        pool,
        admin,
        name,
        clinic,
        professional,
        service,
        owner,
        secretary,
        owner_subject,
        secretary_subject,
        professional_subject,
        unlinked_subject,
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
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    }
}

fn token(subject: &str) -> String {
    let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some("bookflow-static".into());
    encode(
        &header,
        &json!({"sub":subject,"iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}),
        &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap(),
    )
    .unwrap()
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

async fn call(
    app: Router,
    method: Method,
    uri: &str,
    subject: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(subject) = subject {
        request = request.header("authorization", format!("Bearer {}", token(subject)));
    }
    if body.is_some() {
        request = request.header("content-type", "application/json");
    }
    let response = app
        .oneshot(
            request
                .body(Body::from(
                    body.map_or_else(String::new, |value| value.to_string()),
                ))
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

fn path(db: &Db) -> String {
    format!(
        "/api/v1/management/clinics/{}/professionals/{}/schedule",
        db.clinic, db.professional
    )
}

#[tokio::test]
async fn own_professional_http_discovery_is_trusted_and_role_bound() {
    let db = db().await;
    let uri = format!("/api/v1/me/memberships/{}/professional", db.clinic);
    let unlinked_user = Uuid::new_v4();
    let unlinked_subject = format!("schedule-unlinked-professional-{unlinked_user}");
    let inactive_user = Uuid::new_v4();
    let inactive_subject = format!("schedule-inactive-{inactive_user}");
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2),($3,$4)")
        .bind(unlinked_user)
        .bind(&unlinked_subject)
        .bind(inactive_user)
        .bind(&inactive_subject)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES($1,$2,$3),($1,$4,$5)",
    )
    .bind(ISSUER)
    .bind(&unlinked_subject)
    .bind(unlinked_user)
    .bind(&inactive_subject)
    .bind(inactive_user)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active'),($1,$3,'inactive')")
        .bind(db.clinic).bind(unlinked_user).bind(inactive_user)
        .execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'professional'),($1,$3,'professional'),($1,$4,'professional')")
        .bind(db.clinic).bind(unlinked_user).bind(db.owner).bind(db.secretary)
        .execute(&db.pool).await.unwrap();
    let other_clinic = Uuid::new_v4();
    let other_professional = Uuid::new_v4();
    let professional_user: Uuid = sqlx::query_scalar(
        "SELECT user_id FROM user_auth_identities WHERE issuer=$1 AND subject=$2",
    )
    .bind(ISSUER)
    .bind(&db.professional_subject)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Second HTTP Schedule Clinic','UTC','draft')")
        .bind(other_clinic).bind(format!("other-http-schedule-{}", other_clinic.simple()))
        .execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Second Schedule Professional',true)")
        .bind(other_professional).bind(other_clinic).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(other_clinic)
        .bind(professional_user)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'professional')",
    )
    .bind(other_clinic)
    .bind(professional_user)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)")
        .bind(other_clinic).bind(other_professional).bind(professional_user).execute(&db.pool).await.unwrap();
    let (status, _) = call(app(&db), Method::GET, &uri, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = call(
        app(&db),
        Method::GET,
        &uri,
        Some(&db.professional_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["clinic_id"], db.clinic.to_string());
    assert_eq!(body["professional_id"], db.professional.to_string());
    assert_eq!(body["professional_name"], "HTTP Schedule Professional");
    let own_services_uri = format!(
        "/api/v1/me/memberships/{}/professional/services?limit=1",
        db.clinic
    );
    let (status, body) = call(
        app(&db),
        Method::GET,
        &own_services_uri,
        Some(&db.professional_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"].as_array().unwrap().len(), 1);
    assert_eq!(body["items"][0]["service_id"], db.service.to_string());
    assert_eq!(body["items"][0]["name"], "Own HTTP Service");
    let general_services_uri = format!("/api/v1/management/clinics/{}/services", db.clinic);
    let (status, body) = call(
        app(&db),
        Method::GET,
        &general_services_uri,
        Some(&db.professional_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
    let substitution_uri = format!(
        "/api/v1/management/clinics/{}/services/{}",
        db.clinic,
        Uuid::new_v4()
    );
    let (status, _) = call(
        app(&db),
        Method::GET,
        &substitution_uri,
        Some(&db.professional_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let other_uri = format!("/api/v1/me/memberships/{other_clinic}/professional");
    let (status, body) = call(
        app(&db),
        Method::GET,
        &other_uri,
        Some(&db.professional_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["professional_id"], other_professional.to_string());

    let (status, body) = call(
        app(&db),
        Method::GET,
        &uri,
        Some(&db.secretary_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["professional_id"].is_null());
    let (status, body) = call(app(&db), Method::GET, &uri, Some(&db.owner_subject), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["professional_id"].is_null());
    let (status, body) = call(app(&db), Method::GET, &uri, Some(&unlinked_subject), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["professional_id"].is_null());
    let (status, body) = call(app(&db), Method::GET, &uri, Some(&inactive_subject), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");

    let (status, body) = call(
        app(&db),
        Method::GET,
        "/api/v1/me/memberships/not-a-uuid/professional",
        Some(&db.professional_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_request");
    let (status, body) = call(
        app(&db),
        Method::GET,
        &uri,
        Some(&db.unlinked_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
    sqlx::query("DELETE FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=(SELECT user_id FROM user_auth_identities WHERE issuer=$2 AND subject=$3)")
        .bind(db.clinic).bind(ISSUER).bind(&db.professional_subject)
        .execute(&db.pool).await.unwrap();
    sqlx::query("UPDATE clinic_memberships SET status='inactive' WHERE clinic_id=$1 AND user_id=(SELECT user_id FROM user_auth_identities WHERE issuer=$2 AND subject=$3)")
        .bind(db.clinic).bind(ISSUER).bind(&db.professional_subject)
        .execute(&db.pool).await.unwrap();
    let (status, body) = call(
        app(&db),
        Method::GET,
        &uri,
        Some(&db.professional_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
    cleanup(db).await;
}

#[tokio::test]
async fn schedule_http_authorization_validation_normalization_and_persistence() {
    let db = db().await;
    let uri = path(&db);
    let (status, _) = call(app(&db), Method::GET, &uri, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = call(
        app(&db),
        Method::GET,
        &uri,
        Some(&db.unlinked_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
    let (status, body) = call(
        app(&db),
        Method::GET,
        &uri,
        Some(&db.professional_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["professional_id"], db.professional.to_string());

    let replacement = json!({"intervals":[
        {"day_of_week":2,"start_time":"12:00:00.000001","end_time":"13:00:00.000001"},
        {"day_of_week":1,"start_time":"09:00:00.123456","end_time":"10:00:00.123456"},
        {"day_of_week":2,"start_time":"13:00:00.000001","end_time":"14:00:00.000001"}
    ]});
    let (status, body) = call(
        app(&db),
        Method::PUT,
        &uri,
        Some(&db.professional_subject),
        Some(replacement.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
    let (status, body) = call(
        app(&db),
        Method::PUT,
        &uri,
        Some(&db.owner_subject),
        Some(replacement.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["intervals"][0]["day_of_week"], 1);
    assert_eq!(body["intervals"][1]["start_time"], "12:00:00.000001");
    assert_eq!(body["intervals"][2]["start_time"], "13:00:00.000001");
    let retained: Uuid = sqlx::query_scalar(
        "SELECT id FROM professional_schedules WHERE professional_id=$1 AND day_of_week=1",
    )
    .bind(db.professional)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let audit_count: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace'").fetch_one(&db.pool).await.unwrap();
    assert_eq!(audit_count, 1);

    let (status, _) = call(
        app(&db),
        Method::PUT,
        &uri,
        Some(&db.owner_subject),
        Some(replacement),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace'").fetch_one(&db.pool).await.unwrap(), 1);
    assert_eq!(
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM professional_schedules WHERE professional_id=$1 AND day_of_week=1"
        )
        .bind(db.professional)
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        retained
    );

    let (status, _) = call(
        app(&db),
        Method::GET,
        &uri,
        Some(&db.secretary_subject),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        app(&db),
        Method::PUT,
        &uri,
        Some(&db.secretary_subject),
        Some(json!({"intervals":[]})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");

    let (status, _) = call(
        app(&db),
        Method::PUT,
        &uri,
        Some(&db.owner_subject),
        Some(json!({"intervals":[]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(app(&db), Method::GET, &uri, Some(&db.owner_subject), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["intervals"], json!([]));
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace'").fetch_one(&db.pool).await.unwrap(), 2);

    let (status, body) = call(
        app(&db),
        Method::PUT,
        &uri,
        Some(&db.owner_subject),
        Some(
            json!({"intervals":[{"day_of_week":7,"start_time":"09:00:00","end_time":"10:00:00"}]}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_request");
    cleanup(db).await;
}
