use std::collections::HashMap;
use std::sync::Arc;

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
    http::router_with_clinics,
    identity::PostgresIdentityRepository,
    persistence::PostgresAppointmentRepository,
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
struct Fixture {
    db: Db,
    clinic: Uuid,
    other_clinic: Uuid,
    owner: Uuid,
    secretary: Uuid,
    professional: Uuid,
    outsider: Uuid,
    other_actor: Uuid,
    second_owner: Uuid,
    no_membership: Uuid,
}

async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_http_{}", Uuid::new_v4().simple());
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
        .max_connections(8)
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
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,$2)")
        .bind(id)
        .bind(subject)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer,subject,user_id) VALUES ($1,$2,$3)")
        .bind(ISSUER)
        .bind(subject)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}
async fn membership(pool: &PgPool, clinic: Uuid, user: Uuid, status: &str, roles: &[&str]) {
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,status) VALUES ($1,$2,$3::clinic_membership_status)").bind(clinic).bind(user).bind(status).execute(pool).await.unwrap();
    for role in roles {
        sqlx::query("INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,$3::clinic_membership_role)").bind(clinic).bind(user).bind(role).execute(pool).await.unwrap();
    }
}
async fn fixture() -> Fixture {
    let db = db().await;
    let ids = [
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    ];
    for (i, id) in ids[2..].iter().enumerate() {
        user(&db.pool, *id, &format!("subject-{i}-{id}")).await;
    }
    sqlx::query("INSERT INTO clinics (id,slug,name,timezone) VALUES ($1,$2,'Primary','UTC'),($3,$4,'Other','UTC')").bind(ids[0]).bind(format!("primary-{}",ids[0])).bind(ids[1]).bind(format!("other-{}",ids[1])).execute(&db.pool).await.unwrap();
    membership(&db.pool, ids[0], ids[2], "active", &["owner"]).await;
    membership(&db.pool, ids[0], ids[3], "active", &["secretary"]).await;
    membership(&db.pool, ids[0], ids[4], "active", &["professional"]).await;
    membership(&db.pool, ids[1], ids[3], "active", &["professional"]).await;
    membership(&db.pool, ids[1], ids[6], "active", &["secretary"]).await;
    membership(&db.pool, ids[0], ids[7], "active", &["owner"]).await;
    Fixture {
        db,
        clinic: ids[0],
        other_clinic: ids[1],
        owner: ids[2],
        secretary: ids[3],
        professional: ids[4],
        outsider: ids[5],
        other_actor: ids[6],
        second_owner: ids[7],
        no_membership: ids[8],
    }
}
fn app(pool: &PgPool) -> axum::Router {
    let clinic = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    let auth = AuthConfig {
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
    };
    router_with_clinics(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth,
        clinic,
    )
}
fn token(subject: &str) -> String {
    let mut h = Header::new(jsonwebtoken::Algorithm::RS256);
    h.kid = Some("bookflow-static".into());
    encode(
        &h,
        &json!({"sub":subject,"iss":ISSUER,"aud":AUDIENCE,"exp":4_000_000_000u64,"typ":"Bearer"}),
        &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap(),
    )
    .unwrap()
}
async fn get(app: axum::Router, path: &str, subject: Option<&str>) -> (StatusCode, Value) {
    let mut r = Request::builder().method("GET").uri(path);
    if let Some(subject) = subject {
        r = r.header("authorization", format!("Bearer {}", token(subject)));
    }
    let response = app.oneshot(r.body(Body::empty()).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn put(app: axum::Router, path: &str, subject: &str, payload: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("PUT")
        .uri(path)
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {}", token(subject)))
        .body(Body::from(payload.to_string()))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn mutation_path(clinic: Uuid, user: Uuid) -> String {
    format!("/api/v1/management/clinics/{clinic}/memberships/{user}")
}

fn active_membership(clinic: Uuid, user: Uuid, roles: &[&str]) -> Value {
    json!({"clinic_id":clinic,"user_id":user,"status":"active","roles":roles})
}

fn inactive_membership(clinic: Uuid, user: Uuid) -> Value {
    json!({"clinic_id":clinic,"user_id":user,"status":"inactive","roles":[]})
}

fn forbidden() -> Value {
    json!({"error":{"code":"forbidden","message":"The operation is forbidden."}})
}

fn not_found() -> Value {
    json!({"error":{"code":"not_found","message":"The requested resource was not found."}})
}

fn internal_error() -> Value {
    json!({"error":{"code":"internal_error","message":"An internal error occurred."}})
}

async fn install_role_failure_trigger(pool: &PgPool) {
    sqlx::query("CREATE FUNCTION test_http_role_insert_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF (SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=NEW.clinic_id AND user_id=NEW.user_id) >= 1 THEN RAISE EXCEPTION 'http guarded test role insertion failure' USING ERRCODE='23514', CONSTRAINT='test_http_role_insert_failure'; END IF; RETURN NEW; END $$")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("CREATE TRIGGER test_http_role_insert_failure BEFORE INSERT ON clinic_membership_roles FOR EACH ROW EXECUTE FUNCTION test_http_role_insert_failure()")
        .execute(pool)
        .await
        .unwrap();
}

async fn remove_role_failure_trigger(pool: &PgPool) {
    sqlx::query("DROP TRIGGER test_http_role_insert_failure ON clinic_membership_roles")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION test_http_role_insert_failure()")
        .execute(pool)
        .await
        .unwrap();
}

async fn persisted_membership(pool: &PgPool, clinic: Uuid, user: Uuid) -> Value {
    let row: Option<(String, Vec<String>)> = sqlx::query_as(
        "SELECT m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text) FILTER (WHERE r.role IS NOT NULL), ARRAY[]::text[]) FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2 GROUP BY m.status",
    )
    .bind(clinic)
    .bind(user)
    .fetch_optional(pool)
    .await
    .unwrap();
    match row {
        Some((status, roles)) => {
            json!({"clinic_id":clinic,"user_id":user,"status":status,"roles":roles})
        }
        None => Value::Null,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StateSnapshot {
    memberships: Vec<(Uuid, Uuid, String, Vec<String>)>,
    active_owners: Vec<(Uuid, i64)>,
}

async fn state_snapshot(pool: &PgPool) -> StateSnapshot {
    let memberships = sqlx::query_as::<_, (Uuid, Uuid, String, Vec<String>)>(
        "SELECT m.clinic_id, m.user_id, m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text) FILTER (WHERE r.role IS NOT NULL), ARRAY[]::text[]) FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING (clinic_id,user_id) GROUP BY m.clinic_id,m.user_id,m.status ORDER BY m.clinic_id,m.user_id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let active_owners = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT m.clinic_id, count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.status='active' AND r.role='owner' GROUP BY m.clinic_id ORDER BY m.clinic_id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    StateSnapshot {
        memberships,
        active_owners,
    }
}

#[tokio::test]
async fn personal_membership_listing_returns_only_linked_user_records() {
    let f = fixture().await;
    assert_ne!(f.clinic, f.other_clinic);
    let subject = format!("subject-1-{}", f.secretary);
    let (status, body) = get(app(&f.db.pool), "/api/v1/me/memberships", Some(&subject)).await;
    assert_eq!(status, StatusCode::OK);
    let mut records = body.as_array().unwrap().clone();
    records.sort_by_key(|record| record["clinic_id"].as_str().unwrap().to_owned());
    let mut expected = vec![
        json!({"clinic_id":f.clinic,"user_id":f.secretary,"status":"active","roles":["secretary"]}),
        json!({"clinic_id":f.other_clinic,"user_id":f.secretary,"status":"active","roles":["professional"]}),
    ];
    expected.sort_by_key(|record| record["clinic_id"].as_str().unwrap().to_owned());
    assert_eq!(records, expected);
    cleanup(f.db).await;
}

#[tokio::test]
async fn linked_user_without_memberships_returns_empty_array() {
    let f = fixture().await;
    let subject = format!("subject-3-{}", f.outsider);
    let (status, body) = get(app(&f.db.pool), "/api/v1/me/memberships", Some(&subject)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));
    cleanup(f.db).await;
}

#[tokio::test]
async fn personal_listing_includes_inactive_and_unlinked_is_forbidden() {
    let f = fixture().await;
    membership(&f.db.pool, f.clinic, f.outsider, "inactive", &[]).await;
    let subject = format!("subject-3-{}", f.outsider);
    let (status, body) = get(app(&f.db.pool), "/api/v1/me/memberships", Some(&subject)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 1);
    assert_eq!(
        body[0],
        json!({"clinic_id":f.clinic,"user_id":f.outsider,"status":"inactive","roles":[]})
    );
    let users_before: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    let identities_before: i64 = sqlx::query_scalar("SELECT count(*) FROM user_auth_identities")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    let (status, body) = get(
        app(&f.db.pool),
        "/api/v1/me/memberships",
        Some("not-linked"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        body,
        json!({"error":{"code":"forbidden","message":"The operation is forbidden."}})
    );
    let users_after: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    let identities_after: i64 = sqlx::query_scalar("SELECT count(*) FROM user_auth_identities")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    assert_eq!(users_after, users_before);
    assert_eq!(identities_after, identities_before);
    let mapped: Option<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM user_auth_identities WHERE issuer = $1 AND subject = $2",
    )
    .bind(ISSUER)
    .bind("not-linked")
    .fetch_optional(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(mapped, None);
    cleanup(f.db).await;
}

#[tokio::test]
async fn protected_clinic_read_covers_owner_secretary_professional_and_invisible_cases() {
    let f = fixture().await;
    membership(&f.db.pool, f.clinic, f.outsider, "inactive", &[]).await;
    for user in [f.owner, f.secretary, f.professional] {
        let subject = format!(
            "subject-{}-{}",
            if user == f.owner {
                0
            } else if user == f.secretary {
                1
            } else {
                2
            },
            user
        );
        let (status, body) = get(
            app(&f.db.pool),
            &format!("/api/v1/management/clinics/{}", f.clinic),
            Some(&subject),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["id"], f.clinic.to_string());
        assert_eq!(body["name"], "Primary");
        assert_eq!(body["slug"], format!("primary-{}", f.clinic));
        assert_eq!(body["timezone"], "UTC");
    }
    let outsider_subject = format!("subject-3-{}", f.outsider);
    let other_subject = format!("subject-4-{}", f.other_actor);
    let missing_id = Uuid::new_v4();
    user(&f.db.pool, missing_id, "missing-clinic-member").await;
    let missing_subject = "missing-clinic-member";
    let cases = [
        get(
            app(&f.db.pool),
            &format!("/api/v1/management/clinics/{}", f.clinic),
            Some(&outsider_subject),
        )
        .await,
        get(
            app(&f.db.pool),
            &format!("/api/v1/management/clinics/{}", f.clinic),
            Some(&other_subject),
        )
        .await,
        get(
            app(&f.db.pool),
            &format!("/api/v1/management/clinics/{}", f.clinic),
            Some(missing_subject),
        )
        .await,
        get(
            app(&f.db.pool),
            &format!("/api/v1/management/clinics/{}", Uuid::new_v4()),
            Some(&outsider_subject),
        )
        .await,
    ];
    for (status, body) in &cases {
        assert_eq!(*status, StatusCode::NOT_FOUND);
        assert_eq!(body, &cases[0].1);
    }
    cleanup(f.db).await;
}

#[tokio::test]
async fn protected_membership_listing_enforces_contextual_roles() {
    let f = fixture().await;
    sqlx::query("INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,'professional')")
        .bind(f.clinic).bind(f.secretary).execute(&f.db.pool).await.unwrap();
    membership(&f.db.pool, f.clinic, f.outsider, "inactive", &[]).await;
    for (user, index, expected) in [
        (f.owner, 0, StatusCode::OK),
        (f.secretary, 1, StatusCode::OK),
        (f.professional, 2, StatusCode::FORBIDDEN),
    ] {
        let subject = format!("subject-{index}-{user}");
        let (status, body) = get(
            app(&f.db.pool),
            &format!("/api/v1/management/clinics/{}/memberships", f.clinic),
            Some(&subject),
        )
        .await;
        assert_eq!(status, expected);
        if expected == StatusCode::OK {
            let mut rows = body.as_array().unwrap().clone();
            rows.sort_by_key(|m| m["user_id"].as_str().unwrap().to_owned());
            let mut expected_rows = vec![
                json!({"clinic_id":f.clinic,"user_id":f.owner,"status":"active","roles":["owner"]}),
                json!({"clinic_id":f.clinic,"user_id":f.second_owner,"status":"active","roles":["owner"]}),
                json!({"clinic_id":f.clinic,"user_id":f.secretary,"status":"active","roles":["secretary","professional"]}),
                json!({"clinic_id":f.clinic,"user_id":f.professional,"status":"active","roles":["professional"]}),
                json!({"clinic_id":f.clinic,"user_id":f.outsider,"status":"inactive","roles":[]}),
            ];
            expected_rows.sort_by_key(|m| m["user_id"].as_str().unwrap().to_owned());
            assert_eq!(rows, expected_rows);
            assert!(rows.iter().all(|m| m.as_object().unwrap().len() == 4));
        } else {
            assert_eq!(
                body,
                json!({"error":{"code":"forbidden","message":"The operation is forbidden."}})
            );
        }
    }
    let missing_id = Uuid::new_v4();
    user(&f.db.pool, missing_id, "missing-membership-listing").await;
    let cases = [
        format!("subject-3-{}", f.outsider),
        format!("subject-4-{}", f.other_actor),
        "missing-membership-listing".to_owned(),
    ];
    for subject in cases {
        let (status, body) = get(
            app(&f.db.pool),
            &format!("/api/v1/management/clinics/{}/memberships", f.clinic),
            Some(&subject),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            body,
            json!({"error":{"code":"not_found","message":"The requested resource was not found."}})
        );
    }
    cleanup(f.db).await;
}

#[tokio::test]
async fn protected_membership_mutations_cover_hm01_through_hm17() {
    let f = fixture().await;
    let owner_subject = format!("subject-0-{}", f.owner);
    let secretary_subject = format!("subject-1-{}", f.secretary);
    let professional_subject = format!("subject-2-{}", f.professional);
    let other_actor_subject = format!("subject-4-{}", f.other_actor);
    let no_membership_subject = format!("subject-6-{}", f.no_membership);
    let path = |user| mutation_path(f.clinic, user);

    // HM-01: owner creates an existing registered user's membership.
    let (status, body) = put(
        app(&f.db.pool),
        &path(f.outsider),
        &owner_subject,
        json!({"status":"active","roles":["secretary"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        active_membership(f.clinic, f.outsider, &["secretary"])
    );
    assert_eq!(
        persisted_membership(&f.db.pool, f.clinic, f.outsider).await,
        active_membership(f.clinic, f.outsider, &["secretary"])
    );

    // HM-02: owner replaces the non-owner role set; removed roles are absent.
    let (status, body) = put(
        app(&f.db.pool),
        &path(f.outsider),
        &owner_subject,
        json!({"status":"active","roles":["professional"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        active_membership(f.clinic, f.outsider, &["professional"])
    );
    assert_eq!(
        persisted_membership(&f.db.pool, f.clinic, f.outsider).await,
        active_membership(f.clinic, f.outsider, &["professional"])
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2 AND role='secretary'")
            .bind(f.clinic).bind(f.outsider).fetch_one(&f.db.pool).await.unwrap(),
        0
    );

    // HM-03/HM-04: active -> inactive -> active lifecycle.
    let (status, body) = put(
        app(&f.db.pool),
        &path(f.outsider),
        &owner_subject,
        json!({"status":"inactive","roles":[]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, inactive_membership(f.clinic, f.outsider));
    assert_eq!(
        persisted_membership(&f.db.pool, f.clinic, f.outsider).await,
        inactive_membership(f.clinic, f.outsider)
    );
    let (status, body) = put(
        app(&f.db.pool),
        &path(f.outsider),
        &owner_subject,
        json!({"status":"active","roles":["secretary","professional"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        active_membership(f.clinic, f.outsider, &["secretary", "professional"])
    );
    assert_eq!(
        persisted_membership(&f.db.pool, f.clinic, f.outsider).await,
        active_membership(f.clinic, f.outsider, &["professional", "secretary"])
    );

    // HM-05: identical authorized PUT is idempotent at the row level.
    let before_rows = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(f.clinic)
    .bind(f.outsider)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let before_roles = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(f.clinic)
    .bind(f.outsider)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let (status, body) = put(
        app(&f.db.pool),
        &path(f.outsider),
        &owner_subject,
        json!({"status":"active","roles":["secretary","professional"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        active_membership(f.clinic, f.outsider, &["secretary", "professional"])
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2"
        )
        .bind(f.clinic)
        .bind(f.outsider)
        .fetch_one(&f.db.pool)
        .await
        .unwrap(),
        before_rows
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2"
        )
        .bind(f.clinic)
        .bind(f.outsider)
        .fetch_one(&f.db.pool)
        .await
        .unwrap(),
        before_roles
    );

    let (status, body) = put(
        app(&f.db.pool),
        &path(f.outsider),
        &owner_subject,
        json!({"status":"inactive","roles":[]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, inactive_membership(f.clinic, f.outsider));

    // HM-06..HM-10: role, visibility and target protections.
    for (subject, target, expected) in [
        (&secretary_subject, f.outsider, forbidden()),
        (&professional_subject, f.outsider, forbidden()),
        (&no_membership_subject, f.professional, not_found()),
        (&other_actor_subject, f.outsider, not_found()),
    ] {
        let before = persisted_membership(&f.db.pool, f.clinic, target).await;
        let (status, body) = put(
            app(&f.db.pool),
            &path(target),
            subject,
            json!({"status":"active","roles":["professional"]}),
        )
        .await;
        assert_eq!(
            status,
            if expected == forbidden() {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::NOT_FOUND
            }
        );
        assert_eq!(body, expected);
        assert_eq!(
            persisted_membership(&f.db.pool, f.clinic, target).await,
            before
        );
    }
    let (status, body) = put(
        app(&f.db.pool),
        &mutation_path(Uuid::new_v4(), f.outsider),
        &owner_subject,
        json!({"status":"active","roles":["professional"]}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, not_found());

    // HM-11..HM-13: owner and target protections.
    for (target, payload) in [
        (f.owner, json!({"status":"active","roles":["owner"]})),
        (f.outsider, json!({"status":"active","roles":["owner"]})),
        (f.second_owner, json!({"status":"inactive","roles":[]})),
    ] {
        let before = sqlx::query_as::<_, (String, Vec<String>)>("SELECT m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text) FILTER (WHERE r.role IS NOT NULL), ARRAY[]::text[]) FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2 GROUP BY m.status")
            .bind(f.clinic).bind(target).fetch_one(&f.db.pool).await.unwrap();
        let (status, body) = put(app(&f.db.pool), &path(target), &owner_subject, payload).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body, forbidden());
        let after = sqlx::query_as::<_, (String, Vec<String>)>("SELECT m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text) FILTER (WHERE r.role IS NOT NULL), ARRAY[]::text[]) FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2 GROUP BY m.status").bind(f.clinic).bind(target).fetch_one(&f.db.pool).await.unwrap();
        assert_eq!(after, before);
    }
    let second_owner_before = persisted_membership(&f.db.pool, f.clinic, f.second_owner).await;
    let (status, body) = put(
        app(&f.db.pool),
        &path(f.second_owner),
        &owner_subject,
        json!({"status":"active","roles":["professional"]}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, forbidden());
    assert_eq!(
        persisted_membership(&f.db.pool, f.clinic, f.second_owner).await,
        second_owner_before
    );

    // HM-14/HM-15: secretary cannot mutate, including unchanged proposals.
    for target in [f.professional, f.outsider] {
        let (status, body) = put(
            app(&f.db.pool),
            &path(target),
            &secretary_subject,
            json!({"status":"active","roles":["professional"]}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body, forbidden());
    }

    // HM-16: secretary receives the same anti-enumeration response for every target.
    let anti_enum_before = state_snapshot(&f.db.pool).await;
    for target in [f.owner, f.professional, f.no_membership, Uuid::new_v4()] {
        if target == f.no_membership {
            assert!(
                persisted_membership(&f.db.pool, f.clinic, target)
                    .await
                    .is_null()
            );
        }
        let (status, body) = put(
            app(&f.db.pool),
            &path(target),
            &secretary_subject,
            json!({"status":"active","roles":["professional"]}),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body, forbidden());
    }
    assert_eq!(state_snapshot(&f.db.pool).await, anti_enum_before);

    // HM-17: SQLSTATE 23514 is sanitized and the transaction rolls back fully.
    let before = state_snapshot(&f.db.pool).await;
    install_role_failure_trigger(&f.db.pool).await;
    let (status, body) = put(
        app(&f.db.pool),
        &path(f.outsider),
        &owner_subject,
        json!({"status":"active","roles":["secretary","professional"]}),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, internal_error());
    assert_eq!(state_snapshot(&f.db.pool).await, before);
    remove_role_failure_trigger(&f.db.pool).await;
    let (status, body) = put(
        app(&f.db.pool),
        &path(f.outsider),
        &owner_subject,
        json!({"status":"active","roles":["secretary","professional"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        active_membership(f.clinic, f.outsider, &["secretary", "professional"])
    );
    assert_eq!(
        persisted_membership(&f.db.pool, f.clinic, f.outsider).await,
        active_membership(f.clinic, f.outsider, &["professional", "secretary"])
    );
    cleanup(f.db).await;
}
