use std::collections::HashMap;
use std::sync::Arc;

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
    global_authority_application::GlobalAuthorityApplicationService,
    http::router_with_platform_and_professionals,
    identity::{PostgresIdentityRepository, UserId},
    persistence::PostgresAppointmentRepository,
    professional_persistence::GuardedProfessionalService,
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
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_http_professional_{}", Uuid::new_v4().simple());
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

async fn membership(pool: &PgPool, clinic: Uuid, user: Uuid, status: &str, role: &str) {
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,$3::clinic_membership_status)")
        .bind(clinic)
        .bind(user)
        .bind(status)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,$3::clinic_membership_role)")
        .bind(clinic)
        .bind(user)
        .bind(role)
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

fn app(pool: &PgPool) -> Router {
    let clinic_service = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    router_with_platform_and_professionals(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth(),
        clinic_service,
        Arc::new(
            bookflow_backend::platform_administration::PlatformAdministrationService::new(
                pool.clone(),
            ),
        ),
        Arc::new(GuardedProfessionalService::new(pool.clone())),
    )
}

async fn call(
    app: Router,
    method: Method,
    uri: &str,
    subject: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {}", token(subject)));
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

fn encode_query_component(value: &str) -> String {
    value.bytes().fold(String::new(), |mut encoded, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
        encoded
    })
}

#[tokio::test]
async fn professional_cursor_round_trip_accepts_separator_unicode_and_url_sensitive_name() {
    let db = db().await;
    let clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    user(&db.pool, owner, "cursor-owner").await;
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone) VALUES($1,'Cursor Clinic',$2,'UTC')")
        .bind(clinic)
        .bind(format!("cursor-{}", clinic.simple()))
        .execute(&db.pool)
        .await
        .unwrap();
    membership(&db.pool, clinic, owner, "active", "owner").await;

    let app = app(&db.pool);
    let base = format!("/api/v1/management/clinics/{clinic}/professionals");
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &base,
            "cursor-owner",
            Some(json!({"name":"A|Á?&% Professional"})),
        )
        .await
        .0,
        StatusCode::CREATED
    );
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &base,
            "cursor-owner",
            Some(json!({"name":"Zeta Professional"})),
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let (status, page) = call(
        app.clone(),
        Method::GET,
        &format!("{base}?limit=1"),
        "cursor-owner",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["name"], "A|Á?&% Professional");
    let cursor = page["next_cursor"].as_str().unwrap();
    let encoded_cursor = encode_query_component(cursor);
    let (status, next_page) = call(
        app,
        Method::GET,
        &format!("{base}?limit=1&cursor={encoded_cursor}"),
        "cursor-owner",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(next_page["items"].as_array().unwrap().len(), 1);
    assert_eq!(next_page["items"][0]["name"], "Zeta Professional");
    cleanup(db).await;
}

#[tokio::test]
async fn professional_management_http_preserves_authorization_pagination_and_audit() {
    let db = db().await;
    let clinic = Uuid::new_v4();
    let other_clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let secretary = Uuid::new_v4();
    let professional_user = Uuid::new_v4();
    let outsider = Uuid::new_v4();
    let global_outsider = Uuid::new_v4();
    let inactive = Uuid::new_v4();
    for (id, subject) in [
        (owner, "owner"),
        (secretary, "secretary"),
        (professional_user, "professional"),
        (outsider, "outsider"),
        (global_outsider, "global-outsider"),
        (inactive, "inactive"),
    ] {
        user(&db.pool, id, subject).await;
    }
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,'Draft Clinic',$2,'UTC','draft'),($3,'Other Clinic',$4,'UTC','draft')")
        .bind(clinic)
        .bind(format!("draft-{}", clinic.simple()))
        .bind(other_clinic)
        .bind(format!("other-{}", other_clinic.simple()))
        .execute(&db.pool)
        .await
        .unwrap();
    membership(&db.pool, clinic, owner, "active", "owner").await;
    membership(&db.pool, clinic, secretary, "active", "secretary").await;
    membership(
        &db.pool,
        clinic,
        professional_user,
        "active",
        "professional",
    )
    .await;
    sqlx::query(
        "INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'inactive')",
    )
    .bind(clinic)
    .bind(inactive)
    .execute(&db.pool)
    .await
    .unwrap();
    GlobalAuthorityApplicationService::new(db.pool.clone())
        .grant(UserId::new(owner), "http-professional-test")
        .await
        .unwrap();
    GlobalAuthorityApplicationService::new(db.pool.clone())
        .grant(UserId::new(global_outsider), "http-professional-test")
        .await
        .unwrap();
    let other_professional = Uuid::new_v4();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Other Professional',true)")
        .bind(other_professional)
        .bind(other_clinic)
        .execute(&db.pool)
        .await
        .unwrap();

    let app = app(&db.pool);
    let base = format!("/api/v1/management/clinics/{clinic}/professionals");
    let (status, platform_me) =
        call(app.clone(), Method::GET, "/api/v1/admin/me", "owner", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(platform_me["status"], "active");
    let (status, created) = call(
        app.clone(),
        Method::POST,
        &base,
        "owner",
        Some(json!({"name":"Dra. Ana Álvarez"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let professional_id = Uuid::parse_str(created["professional_id"].as_str().unwrap()).unwrap();
    assert_eq!(created["clinic_id"], clinic.to_string());
    assert_eq!(created["active"], true);
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2",
    )
    .bind(clinic)
    .bind(professional_id)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 1);

    let detail_path = format!("{base}/{professional_id}");
    assert_eq!(
        call(app.clone(), Method::GET, &detail_path, "owner", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(app.clone(), Method::GET, &base, "secretary", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(app.clone(), Method::GET, &detail_path, "professional", None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            app.clone(),
            Method::PATCH,
            &detail_path,
            "secretary",
            Some(json!({"name":"Denied"}))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            app.clone(),
            Method::PATCH,
            &detail_path,
            "professional",
            Some(json!({"name":"Denied"}))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(app.clone(), Method::GET, &detail_path, "outsider", None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            app.clone(),
            Method::GET,
            &detail_path,
            "global-outsider",
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            app.clone(),
            Method::GET,
            &format!("{base}/{other_professional}"),
            "owner",
            None,
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(app.clone(), Method::GET, &detail_path, "inactive", None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let (status, normalized) = call(
        app.clone(),
        Method::PATCH,
        &detail_path,
        "owner",
        Some(json!({"name":"  Dra. Ana Álvarez  "})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(normalized["name"], "Dra. Ana Álvarez");
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2 AND operation='professional_rename'").bind(clinic).bind(professional_id).fetch_one(&db.pool).await.unwrap(), 0);
    let (status, renamed) = call(
        app.clone(),
        Method::PATCH,
        &detail_path,
        "owner",
        Some(json!({"name":"Updated name"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["name"], "Updated name");
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT display_name FROM professionals WHERE id=$1")
            .bind(professional_id)
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        "Updated name"
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2 AND operation='professional_rename'").bind(clinic).bind(professional_id).fetch_one(&db.pool).await.unwrap(), 1);

    let deactivate = format!("{detail_path}/deactivate");
    let reactivate = format!("{detail_path}/reactivate");
    let (status, deactivated) = call(app.clone(), Method::POST, &deactivate, "owner", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deactivated["active"], false);
    let (_, inactive_page) = call(app.clone(), Method::GET, &base, "owner", None).await;
    assert!(
        inactive_page["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| {
                item["professional_id"] == professional_id.to_string() && item["active"] == false
            })
    );
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &deactivate,
            "owner",
            Some(json!({}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2 AND operation='professional_deactivate'").bind(clinic).bind(professional_id).fetch_one(&db.pool).await.unwrap(), 1);
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &reactivate,
            "owner",
            Some(json!({"unexpected":true}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (status, reactivated) = call(
        app.clone(),
        Method::POST,
        &reactivate,
        "owner",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reactivated["active"], true);
    assert_eq!(
        call(app.clone(), Method::POST, &reactivate, "owner", None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2 AND operation='professional_reactivate'").bind(clinic).bind(professional_id).fetch_one(&db.pool).await.unwrap(), 1);

    let mut duplicate_ids = Vec::new();
    for name in ["Same", "Same", "Third"] {
        let (status, response) = call(
            app.clone(),
            Method::POST,
            &base,
            "owner",
            Some(json!({"name":name})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        duplicate_ids.push(Uuid::parse_str(response["professional_id"].as_str().unwrap()).unwrap());
    }
    let mut cursor = None;
    let mut seen_ids = Vec::new();
    loop {
        let uri = cursor
            .as_deref()
            .map(|value| format!("{base}?limit=1&cursor={value}"))
            .unwrap_or_else(|| format!("{base}?limit=1"));
        let (status, page) = call(app.clone(), Method::GET, &uri, "owner", None).await;
        assert_eq!(status, StatusCode::OK);
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        seen_ids.push(Uuid::parse_str(items[0]["professional_id"].as_str().unwrap()).unwrap());
        cursor = page["next_cursor"].as_str().map(ToOwned::to_owned);
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(
        seen_ids
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        seen_ids.len()
    );
    for id in duplicate_ids {
        assert!(seen_ids.contains(&id));
    }
    assert_eq!(
        call(
            app.clone(),
            Method::GET,
            &format!("{base}?limit=0"),
            "owner",
            None
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            app.clone(),
            Method::GET,
            &format!("{base}?limit=101"),
            "owner",
            None
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            app.clone(),
            Method::GET,
            &format!("{base}?cursor=bad"),
            "owner",
            None
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &base,
            "owner",
            Some(json!({"name":"Valid","professional_id":Uuid::new_v4()}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &base,
            "owner",
            Some(json!({"name":"   "}))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            app.clone(),
            Method::GET,
            &format!(
                "/api/v1/management/clinics/{other_clinic}/professionals/{other_professional}"
            ),
            "owner",
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            app.clone(),
            Method::GET,
            "/api/v1/management/clinics/not-a-uuid/professionals",
            "owner",
            None
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    let before_rejected: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE professionals SET display_name='  corrupt  ' WHERE id=$1")
        .bind(professional_id)
        .execute(&db.pool)
        .await
        .unwrap();
    let (status, corrupt_error) = call(app, Method::GET, &detail_path, "owner", None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(corrupt_error["error"]["code"], "internal_error");
    let error_text = corrupt_error.to_string().to_lowercase();
    assert!(!error_text.contains("corrupt"));
    assert!(!error_text.contains("sql"));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        before_rejected
    );
    cleanup(db).await;
}
