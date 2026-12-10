use std::time::Duration;

use axum::{body::Body, http::Request};
use bookflow_backend::identity::{
    BackfillPolicy, ExternalIdentity, IdentityError, IdentityIssuer, IdentityRepository,
    IdentitySubject, PostgresIdentityRepository, UserId, persistence::backfill_existing_users,
};
use bookflow_backend::{
    auth::AuthConfig, http::router, persistence::PostgresAppointmentRepository,
};
use jsonwebtoken::{EncodingKey, Header, encode};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use tower::ServiceExt;
use uuid::Uuid;

struct TestDatabase {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn database(migrate: bool) -> TestDatabase {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_identity_{}", Uuid::new_v4().simple());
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
        .max_connections(4)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    if migrate {
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    }
    TestDatabase { pool, admin, name }
}

impl TestDatabase {
    async fn cleanup(self) {
        self.pool.close().await;
        sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", self.name))
            .execute(&self.admin)
            .await
            .unwrap();
        self.admin.close().await;
    }
}

fn identity(issuer: &str, subject: &str) -> ExternalIdentity {
    ExternalIdentity::new(
        IdentityIssuer::try_from(issuer).unwrap(),
        IdentitySubject::try_from(subject).unwrap(),
    )
}

#[tokio::test]
async fn resolves_by_both_values_and_has_no_subject_fallback() {
    let db = database(true).await;
    let user = Uuid::new_v4();
    let subject = format!("shared-subject-{user}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2)")
        .bind(user)
        .bind(&subject)
        .execute(&db.pool)
        .await
        .unwrap();
    let first = identity("issuer-a", &subject);
    let second = identity("issuer-b", &subject);
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ($1, $2, $3)")
        .bind(first.issuer().as_str())
        .bind(first.subject().as_str())
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ($1, $2, $3)")
        .bind(second.issuer().as_str())
        .bind(second.subject().as_str())
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    assert_eq!(
        repository.find_user_id(&first).await.unwrap(),
        Some(UserId::new(user))
    );
    assert_eq!(
        repository.find_user_id(&second).await.unwrap(),
        Some(UserId::new(user))
    );
    assert_eq!(
        repository
            .find_user_id(&identity("issuer-c", &subject))
            .await
            .unwrap(),
        None
    );
    db.cleanup().await;
}

#[tokio::test]
async fn same_subject_with_different_issuers_can_belong_to_different_users() {
    let db = database(true).await;
    let first_user = Uuid::new_v4();
    let second_user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2), ($3, $4)")
        .bind(first_user)
        .bind(format!("legacy-{first_user}"))
        .bind(second_user)
        .bind(format!("legacy-{second_user}"))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ($1, 'same-subject', $2), ($3, 'same-subject', $4)")
        .bind("issuer-a").bind(first_user).bind("issuer-b").bind(second_user)
        .execute(&db.pool).await.unwrap();
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    assert_eq!(
        repository
            .find_user_id(&identity("issuer-a", "same-subject"))
            .await
            .unwrap(),
        Some(UserId::new(first_user))
    );
    assert_eq!(
        repository
            .find_user_id(&identity("issuer-b", "same-subject"))
            .await
            .unwrap(),
        Some(UserId::new(second_user))
    );
    db.cleanup().await;
}

#[tokio::test]
async fn distinguishes_missing_identity_from_persistence_failure() {
    let db = database(true).await;
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    assert_eq!(
        repository
            .find_user_id(&identity("missing", "subject"))
            .await
            .unwrap(),
        None
    );
    db.pool.close().await;
    assert!(matches!(
        repository
            .find_user_id(&identity("issuer", "subject"))
            .await,
        Err(IdentityError::Persistence)
    ));
    db.cleanup().await;
}

#[tokio::test]
async fn provisioning_is_idempotent_and_does_not_use_legacy_subject_column() {
    let db = database(true).await;
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    let external = identity("issuer-provision", "subject-provision");

    let first = repository.provision_identity(&external).await.unwrap();
    let second = repository.provision_identity(&external).await.unwrap();

    assert!(first.created);
    assert!(!second.created);
    assert_eq!(first.user_id, second.user_id);
    let (users, links): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM users WHERE id = $1),
                (SELECT count(*) FROM user_auth_identities WHERE issuer = $2 AND subject = $3)",
    )
    .bind(first.user_id.as_uuid())
    .bind(external.issuer().as_str())
    .bind(external.subject().as_str())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!((users, links), (1, 1));
    let legacy_subject: Option<String> =
        sqlx::query_scalar("SELECT external_subject FROM users WHERE id = $1")
            .bind(first.user_id.as_uuid())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(legacy_subject, None);
    db.cleanup().await;
}

#[tokio::test]
async fn provisioning_same_subject_with_different_issuers_creates_distinct_users() {
    let db = database(true).await;
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    let first = repository
        .provision_identity(&identity("issuer-a", "shared-subject"))
        .await
        .unwrap();
    let second = repository
        .provision_identity(&identity("issuer-b", "shared-subject"))
        .await
        .unwrap();
    assert!(first.created);
    assert!(second.created);
    assert_ne!(first.user_id, second.user_id);
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_auth_identities WHERE subject = 'shared-subject'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(count, 2);
    db.cleanup().await;
}

#[tokio::test]
async fn concurrent_provisioning_creates_one_user_and_one_link() {
    let db = database(true).await;
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    let external = identity("issuer-concurrent", "subject-concurrent");
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let repository = repository.clone();
        let external = external.clone();
        tasks.push(tokio::spawn(async move {
            repository.provision_identity(&external).await.unwrap()
        }));
    }
    let mut ids = Vec::new();
    let mut created = 0;
    let mut existing = 0;
    for task in tasks {
        let result = task.await.unwrap();
        ids.push(result.user_id);
        if result.created {
            created += 1;
        } else {
            existing += 1;
        }
    }
    assert!(ids.windows(2).all(|pair| pair[0] == pair[1]));
    assert_eq!(created, 1);
    assert_eq!(existing, 7);
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let links: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_auth_identities WHERE issuer = $1 AND subject = $2",
    )
    .bind(external.issuer().as_str())
    .bind(external.subject().as_str())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(users, 1);
    assert_eq!(links, 1);
    db.cleanup().await;
}

#[tokio::test]
async fn legacy_reconciliation_requires_same_user_and_allows_authorized_other_subjects() {
    let db = database(true).await;
    let legacy = Uuid::new_v4();
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, 'legacy-subject'), ($2, 'other-subject')")
        .bind(legacy).bind(other).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('issuer', 'legacy-subject', $1)")
        .bind(other).execute(&db.pool).await.unwrap();
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    assert!(matches!(
        repository
            .provision_identity(&identity("new", "subject"))
            .await,
        Err(IdentityError::IncompatibleBackfill { .. })
    ));
    sqlx::query(
        "DELETE FROM user_auth_identities WHERE issuer = 'issuer' AND subject = 'legacy-subject'",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('issuer', 'other-subject', $1)")
        .bind(other).execute(&db.pool).await.unwrap();
    assert!(matches!(
        repository
            .provision_identity(&identity("new", "subject"))
            .await,
        Err(IdentityError::IncompatibleBackfill { .. })
    ));
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('issuer', 'authorized-subject', $1)")
        .bind(legacy).execute(&db.pool).await.unwrap();
    let provisioned = repository
        .provision_identity(&identity("new", "subject"))
        .await
        .unwrap();
    assert!(provisioned.created);
    db.cleanup().await;
}

#[tokio::test]
async fn provisioning_rolls_back_user_when_link_insert_fails() {
    let db = database(true).await;
    sqlx::query("CREATE FUNCTION fail_identity_insert() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'controlled test failure'; END; $$")
        .execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_identity_insert BEFORE INSERT ON user_auth_identities FOR EACH ROW EXECUTE FUNCTION fail_identity_insert()")
        .execute(&db.pool).await.unwrap();
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    assert!(matches!(
        repository
            .provision_identity(&identity("issuer", "subject"))
            .await,
        Err(IdentityError::Persistence)
    ));
    sqlx::query("DROP TRIGGER fail_identity_insert ON user_auth_identities")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_identity_insert()")
        .execute(&db.pool)
        .await
        .unwrap();
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let links: i64 = sqlx::query_scalar("SELECT count(*) FROM user_auth_identities")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!((users, links), (0, 0));
    db.cleanup().await;
}

#[tokio::test]
async fn real_router_provisions_only_from_validated_jwt_identity() {
    let db = database(true).await;
    let app = router(
        std::sync::Arc::new(PostgresAppointmentRepository::new(db.pool.clone())),
        std::sync::Arc::new(PostgresIdentityRepository::new(db.pool.clone())),
        AuthConfig {
            keys: std::sync::Arc::new(std::collections::HashMap::from([(
                "bookflow-static".into(),
                jsonwebtoken::DecodingKey::from_rsa_pem(include_bytes!(
                    "fixtures/rs256-test-public.pem"
                ))
                .unwrap(),
            )])),
            issuer: "bookflow-tests".into(),
            audience: "bookflow-api".into(),
            discovery_url: "http://127.0.0.1:1".into(),
            provider: None,
            auth_allow_http: false,
            auth_allowed_jwks_origin: None,
        },
    );
    let token = |subject: &str| {
        let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
        header.kid = Some("bookflow-static".into());
        encode(
            &header,
            &serde_json::json!({"sub": subject, "iss": "bookflow-tests", "aud": "bookflow-api", "exp": 4102444800usize, "typ": "Bearer"}),
            &EncodingKey::from_rsa_pem(include_bytes!("fixtures/rs256-test-private.pem")).unwrap(),
        ).unwrap()
    };
    let call = |app: axum::Router, method: &str, uri: &str, auth: Option<String>, body: &str| {
        let method = method.to_owned();
        let uri = uri.to_owned();
        let body = body.to_owned();
        async move {
            let mut request = Request::builder().method(method.as_str()).uri(uri);
            if method == "POST" {
                request = request.header("content-type", "application/json");
            }
            if let Some(auth) = auth {
                request = request.header("authorization", format!("Bearer {auth}"));
            }
            app.oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap()
        }
    };
    assert_eq!(
        call(
            app.clone(),
            "GET",
            "/api/v1/me",
            Some(token("unlinked")),
            ""
        )
        .await
        .status(),
        axum::http::StatusCode::FORBIDDEN
    );
    let first = call(
        app.clone(),
        "POST",
        "/api/v1/me/provision",
        Some(token("patient-1")),
        r#"{"user_id":"spoofed"}"#,
    )
    .await;
    assert_eq!(first.status(), axum::http::StatusCode::CREATED);
    let first_body: serde_json::Value =
        serde_json::from_slice(&axum::body::to_bytes(first.into_body(), 4096).await.unwrap())
            .unwrap();
    let first_id = first_body["user_id"].clone();
    let second = call(
        app.clone(),
        "POST",
        "/api/v1/me/provision",
        Some(token("patient-1")),
        "",
    )
    .await;
    assert_eq!(second.status(), axum::http::StatusCode::OK);
    let second_body: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(second.into_body(), 4096)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(second_body["user_id"], first_id);
    let me = call(
        app.clone(),
        "GET",
        "/api/v1/me",
        Some(token("patient-1")),
        "",
    )
    .await;
    assert_eq!(me.status(), axum::http::StatusCode::OK);
    let me_body: serde_json::Value =
        serde_json::from_slice(&axum::body::to_bytes(me.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(me_body["user_id"], first_id);
    let persisted: Uuid = sqlx::query_scalar(
        "SELECT user_id FROM user_auth_identities WHERE issuer = 'bookflow-tests' AND subject = 'patient-1'",
    ).fetch_one(&db.pool).await.unwrap();
    assert_eq!(persisted.to_string(), first_id.as_str().unwrap());
    let users_before_invalid: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let links_before_invalid: i64 = sqlx::query_scalar("SELECT count(*) FROM user_auth_identities")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let invalid = call(
        app.clone(),
        "POST",
        "/api/v1/me/provision",
        Some("invalid".into()),
        "",
    )
    .await;
    assert_eq!(invalid.status(), axum::http::StatusCode::UNAUTHORIZED);
    let users_after_invalid: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let links_after_invalid: i64 = sqlx::query_scalar("SELECT count(*) FROM user_auth_identities")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        (users_before_invalid, links_before_invalid),
        (users_after_invalid, links_after_invalid)
    );
    let booking = call(app, "POST", "/api/v1/appointments", Some(token("unlinked-booking")), r#"{"clinic_id":"00000000-0000-0000-0000-000000000001","professional_id":"00000000-0000-0000-0000-000000000002","service_id":"00000000-0000-0000-0000-000000000003","starts_at":"2026-12-03T14:00:00Z"}"#).await;
    assert_eq!(booking.status(), axum::http::StatusCode::FORBIDDEN);
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(users_after_invalid, after);
    db.cleanup().await;
}

#[tokio::test]
async fn backfill_is_explicit_and_exactly_idempotent() {
    let db = database(true).await;
    let user = Uuid::new_v4();
    let subject = format!("backfill-{user}");
    let issuer = format!("verified-{user}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2)")
        .bind(user)
        .bind(&subject)
        .execute(&db.pool)
        .await
        .unwrap();
    let policy =
        BackfillPolicy::operator_confirmed(IdentityIssuer::try_from(issuer.as_str()).unwrap());
    assert_eq!(backfill_existing_users(&db.pool, &policy).await.unwrap(), 1);
    let first: (Uuid, String, chrono::DateTime<chrono::Utc>) = sqlx::query_as("SELECT user_id, subject, created_at FROM user_auth_identities WHERE issuer = $1 AND subject = $2")
        .bind(&issuer).bind(&subject).fetch_one(&db.pool).await.unwrap();
    assert_eq!(backfill_existing_users(&db.pool, &policy).await.unwrap(), 0);
    let second: (Uuid, String, chrono::DateTime<chrono::Utc>) = sqlx::query_as("SELECT user_id, subject, created_at FROM user_auth_identities WHERE issuer = $1 AND subject = $2")
        .bind(&issuer).bind(&subject).fetch_one(&db.pool).await.unwrap();
    assert_eq!(first, second);
    db.cleanup().await;
}

#[tokio::test]
async fn concurrent_incompatible_identity_is_not_ignored() {
    let db = database(true).await;
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let subject = format!("concurrent-{first}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2), ($3, $4)")
        .bind(first)
        .bind(&subject)
        .bind(second)
        .bind(format!("other-{second}"))
        .execute(&db.pool)
        .await
        .unwrap();
    let mut competing = db.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE user_auth_identities IN ROW EXCLUSIVE MODE")
        .execute(&mut *competing)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('concurrent-issuer', $1, $2)")
        .bind(&subject).bind(second).execute(&mut *competing).await.unwrap();
    let policy =
        BackfillPolicy::operator_confirmed(IdentityIssuer::try_from("concurrent-issuer").unwrap());
    let backfill_pool = db.pool.clone();
    let backfill = backfill_existing_users(&backfill_pool, &policy);
    tokio::pin!(backfill);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut backfill)
            .await
            .is_err()
    );
    competing.commit().await.unwrap();
    assert!(matches!(
        backfill.await,
        Err(IdentityError::IncompatibleBackfill { .. })
    ));
    let existing: (Uuid, String) = sqlx::query_as(
        "SELECT user_id, subject FROM user_auth_identities WHERE issuer = 'concurrent-issuer'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(existing, (second, subject));
    let associations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_auth_identities WHERE issuer = 'concurrent-issuer'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(associations, 1);
    db.cleanup().await;
}

#[tokio::test]
async fn constraints_return_expected_sqlstate_codes() {
    let db = database(true).await;
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2)")
        .bind(user)
        .bind(format!("constraints-{user}"))
        .execute(&db.pool)
        .await
        .unwrap();
    for (issuer, subject) in [("", "subject"), ("issuer", "   ")] {
        let error = sqlx::query(
            "INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ($1, $2, $3)",
        )
        .bind(issuer)
        .bind(subject)
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().as_deref(),
            Some("23514")
        );
    }
    let error = sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('issuer', 'subject', $1)")
        .bind(Uuid::new_v4()).execute(&db.pool).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23503")
    );
    sqlx::query(
        "INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('duplicate', 'subject', $1)",
    )
    .bind(user)
    .execute(&db.pool)
    .await
    .unwrap();
    let error = sqlx::query(
        "INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('duplicate', 'subject', $1)",
    )
    .bind(user)
    .execute(&db.pool)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23505")
    );
    db.cleanup().await;
}

#[tokio::test]
async fn migration_from_0002_preserves_users_and_appointments_without_backfill() {
    let db = database(false).await;
    sqlx::raw_sql(include_str!("../migrations/0001_initial.sql"))
        .execute(&db.pool)
        .await
        .unwrap();
    let user = Uuid::new_v4();
    let clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let appointment = Uuid::new_v4();
    sqlx::raw_sql(include_str!("../migrations/0002_catalog_availability.sql"))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, 'legacy-subject')")
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1, 'legacy', 'Legacy', 'UTC', 'published')").bind(clinic).execute(&db.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professionals (id, clinic_id, display_name) VALUES ($1, $2, 'Professional')",
    )
    .bind(professional)
    .bind(clinic)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents) VALUES ($1, $2, 'Service', 30, 100)").bind(service).bind(clinic).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO appointments (id, clinic_id, patient_id, professional_id, service_id, starts_at, ends_at) VALUES ($1, $2, $3, $4, $5, '2026-12-03T14:00:00Z', '2026-12-03T14:30:00Z')")
        .bind(appointment).bind(clinic).bind(user).bind(professional).bind(service).execute(&db.pool).await.unwrap();
    sqlx::raw_sql(include_str!("../migrations/0003_identity_foundation.sql"))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../migrations/0004_identity_provisioning.sql"))
        .execute(&db.pool)
        .await
        .unwrap();
    let preserved: Uuid = sqlx::query_scalar("SELECT patient_id FROM appointments WHERE id = $1")
        .bind(appointment)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(preserved, user);
    let identity_count: i64 = sqlx::query_scalar("SELECT count(*) FROM user_auth_identities")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(identity_count, 0);
    let null_user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(null_user)
        .execute(&db.pool)
        .await
        .unwrap();
    let backfilled = backfill_existing_users(
        &db.pool,
        &BackfillPolicy::operator_confirmed(IdentityIssuer::try_from("issuer").unwrap()),
    )
    .await
    .unwrap();
    assert_eq!(backfilled, 1);
    let null_legacy_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_auth_identities i JOIN users u ON u.id = i.user_id WHERE u.external_subject IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(null_legacy_count, 0);
    db.cleanup().await;
}
