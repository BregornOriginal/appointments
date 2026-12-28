use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use bookflow_backend::{
    auth::AuthConfig,
    clinic::ClinicId,
    clinic_application::ClinicApplicationService,
    clinic_persistence::{
        PostgresClinicMembershipRepository, PostgresClinicRepository,
        PostgresGuardedMembershipMutationAdapter,
    },
    global_authority_application::GlobalAuthorityApplicationService,
    http::{router_with_clinics, router_with_platform},
    identity::PostgresIdentityRepository,
    identity::UserId,
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
};
use chrono::{DateTime, Utc};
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

fn app_with_platform(pool: &PgPool) -> axum::Router {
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
    router_with_platform(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth,
        clinic,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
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

async fn hold_global_coordination(pool: &PgPool) -> (sqlx::Transaction<'_, sqlx::Postgres>, i32) {
    let mut tx = pool.begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    (tx, pid)
}

async fn wait_for_global_waiters(pool: &PgPool, expected: i64, blocker: i32) {
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let count: i64 = sqlx::query_scalar(
                "WITH RECURSIVE wait_chain(waiter, blocker) AS (SELECT a.pid, unnest(pg_blocking_pids(a.pid)) FROM pg_stat_activity a WHERE a.datname=current_database() UNION ALL SELECT w.waiter, unnest(pg_blocking_pids(w.blocker)) FROM wait_chain w) SELECT count(DISTINCT waiter) FROM wait_chain WHERE blocker=$1",
            )
            .bind(blocker)
            .fetch_one(pool)
            .await
            .unwrap();
            if count >= expected {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await;
    if result.is_err() {
        let rows: Vec<(i32, String, Option<String>, Vec<i32>)> = sqlx::query_as(
            "SELECT pid, state, wait_event_type, pg_blocking_pids(pid) FROM pg_stat_activity WHERE datname=current_database() AND pid <> pg_backend_pid()",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        eprintln!("global contention diagnostic blocker={blocker}: {rows:?}");
    }
    result.expect("bounded wait for global coordination contention");
}

async fn wait_for_clinic_waiters(pool: &PgPool, expected: i64, blocker: i32) {
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let count: i64 = sqlx::query_scalar(
                "WITH RECURSIVE wait_chain(waiter, blocker) AS (SELECT a.pid, unnest(pg_blocking_pids(a.pid)) FROM pg_stat_activity a WHERE a.datname=current_database() UNION ALL SELECT w.waiter, unnest(pg_blocking_pids(w.blocker)) FROM wait_chain w) SELECT count(DISTINCT waiter) FROM wait_chain WHERE blocker=$1",
            )
            .bind(blocker)
            .fetch_one(pool)
            .await
            .unwrap();
            if count >= expected {
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await;
    if result.is_err() {
        let rows: Vec<(i32, String, Option<String>, Vec<i32>)> = sqlx::query_as(
            "SELECT pid, state, wait_event_type, pg_blocking_pids(pid) FROM pg_stat_activity WHERE datname=current_database() AND pid <> pg_backend_pid()",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        eprintln!("clinic contention diagnostic blocker={blocker}: {rows:?}");
    }
    result.expect("bounded wait for clinic-row contention");
}

async fn seed_directory_profile(pool: &PgPool, clinic: Uuid, snapshot: &str, locality: &str) {
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ($1,1,1,$2,$3)")
        .bind(snapshot)
        .bind("a".repeat(64))
        .bind("b".repeat(64))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES ('07','Córdoba',$1,$1)")
        .bind(snapshot)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES ($1,'07','Córdoba','Localidad simple',$2,$2)")
        .bind(locality)
        .bind(snapshot)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_directory_profiles(clinic_id,locality_id,address_line,postal_code,public_phone,public_email,website_url,short_description) VALUES ($1,$2,'Initial','5000','+54 351 555-0100','initial@example.test','https://initial.example.test','Initial profile')")
        .bind(clinic)
        .bind(locality)
        .execute(pool)
        .await
        .unwrap();
}

async fn profile_audit_rows(pool: &PgPool, clinic: Uuid) -> Value {
    sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(a) ORDER BY a.id), '[]'::jsonb) FROM clinic_operational_audit a WHERE a.clinic_id=$1 AND a.operation='clinic_directory_profile_replace'",
    )
    .bind(clinic)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn audit_non_contact(state: &Value) -> Value {
    let mut state = state.clone();
    if let Some(object) = state.as_object_mut() {
        object.remove("contact_changes");
    }
    state
}

fn profile_audit_projection(profile: &Value) -> Value {
    json!({
        "locality_id": profile["locality_id"],
        "province_id": profile["province_id"],
        "address_line": profile["address_line"],
        "postal_code": profile["postal_code"],
        "website_url": profile["website_url"],
        "short_description": profile["short_description"],
    })
}

fn reconstruct_audit_chain(
    initial_profile: &Value,
    final_profile: &Value,
    records: &[(Uuid, Option<Value>, Value)],
) -> Option<(usize, usize)> {
    if records.len() != 2 {
        return None;
    }
    let initial = profile_audit_projection(initial_profile);
    let final_state = profile_audit_projection(final_profile);
    let matches = [(0, 1), (1, 0)]
        .into_iter()
        .filter(|(first, second)| {
            records[*first]
                .1
                .as_ref()
                .is_some_and(|state| audit_non_contact(state) == initial)
                && audit_non_contact(&records[*first].2)
                    == records[*second]
                        .1
                        .as_ref()
                        .map(audit_non_contact)
                        .unwrap_or(Value::Null)
                && audit_non_contact(&records[*second].2) == final_state
        })
        .collect::<Vec<_>>();
    if matches.len() == 1 {
        Some(matches[0])
    } else {
        None
    }
}

#[test]
fn reconstruct_audit_chain_accepts_both_serialization_orders_and_reversed_rows() {
    let initial = json!({"locality_id":"07001001","province_id":"07","address_line":"Initial","postal_code":"5000","website_url":"https://initial.example.test","short_description":"Initial profile"});
    let owner = json!({"locality_id":"07001001","province_id":"07","address_line":"Owner committed","postal_code":"5000","website_url":null,"short_description":"Owner committed","contact_changes":["public_email","public_phone"]});
    let admin = json!({"locality_id":"07001001","province_id":"07","address_line":"Admin committed","postal_code":"5000","website_url":null,"short_description":"Admin committed","contact_changes":["public_email","public_phone"]});
    let owner_first_direct = vec![
        (Uuid::new_v4(), Some(initial.clone()), owner.clone()),
        (Uuid::new_v4(), Some(owner.clone()), admin.clone()),
    ];
    let owner_first_reversed = vec![
        (Uuid::new_v4(), Some(owner.clone()), admin.clone()),
        (Uuid::new_v4(), Some(initial.clone()), owner.clone()),
    ];
    let admin_first_direct = vec![
        (Uuid::new_v4(), Some(initial.clone()), admin.clone()),
        (Uuid::new_v4(), Some(admin.clone()), owner.clone()),
    ];
    let admin_first_reversed = vec![
        (Uuid::new_v4(), Some(admin.clone()), owner.clone()),
        (Uuid::new_v4(), Some(initial.clone()), admin.clone()),
    ];
    let admin_final = json!({"locality_id":"07001001","province_id":"07","address_line":"Admin committed","postal_code":"5000","website_url":null,"short_description":"Admin committed"});
    let owner_final = json!({"locality_id":"07001001","province_id":"07","address_line":"Owner committed","postal_code":"5000","website_url":null,"short_description":"Owner committed"});
    assert_eq!(
        reconstruct_audit_chain(&initial, &admin_final, &owner_first_direct),
        Some((0, 1))
    );
    assert_eq!(
        reconstruct_audit_chain(&initial, &admin_final, &owner_first_reversed),
        Some((1, 0))
    );
    assert_eq!(
        reconstruct_audit_chain(&initial, &owner_final, &admin_first_direct),
        Some((0, 1))
    );
    assert_eq!(
        reconstruct_audit_chain(&initial, &owner_final, &admin_first_reversed),
        Some((1, 0))
    );
}

#[test]
fn reconstruct_audit_chain_rejects_each_invalid_boundary_independently() {
    let initial = json!({"locality_id":"07001001","province_id":"07","address_line":"Initial","postal_code":"5000","website_url":"https://initial.example.test","short_description":"Initial profile"});
    let owner = json!({"locality_id":"07001001","province_id":"07","address_line":"Owner committed","postal_code":"5000","website_url":null,"short_description":"Owner committed","contact_changes":["public_email","public_phone"]});
    let admin = json!({"locality_id":"07001001","province_id":"07","address_line":"Admin committed","postal_code":"5000","website_url":null,"short_description":"Admin committed","contact_changes":["public_email","public_phone"]});
    let final_admin = json!({"locality_id":"07001001","province_id":"07","address_line":"Admin committed","postal_code":"5000","website_url":null,"short_description":"Admin committed"});
    let final_owner = json!({"locality_id":"07001001","province_id":"07","address_line":"Owner committed","postal_code":"5000","website_url":null,"short_description":"Owner committed"});
    let wrong_initial = json!({"locality_id":"07001001","province_id":"07","address_line":"Wrong","postal_code":"5000","website_url":null,"short_description":"Wrong"});
    let disconnected = vec![
        (Uuid::new_v4(), Some(initial.clone()), owner.clone()),
        (Uuid::new_v4(), Some(admin.clone()), final_admin.clone()),
    ];
    let duplicate = vec![
        (Uuid::new_v4(), Some(initial.clone()), owner.clone()),
        (Uuid::new_v4(), Some(initial.clone()), owner.clone()),
    ];
    let incorrect_initial = vec![
        (Uuid::new_v4(), Some(wrong_initial), owner.clone()),
        (Uuid::new_v4(), Some(owner.clone()), admin.clone()),
    ];
    let valid_chain = vec![
        (Uuid::new_v4(), Some(initial.clone()), owner.clone()),
        (Uuid::new_v4(), Some(owner.clone()), admin.clone()),
    ];
    let missing_previous = vec![
        (Uuid::new_v4(), None, owner),
        (Uuid::new_v4(), Some(initial.clone()), admin),
    ];
    let ambiguous_state = initial.clone();
    let ambiguous = vec![
        (
            Uuid::new_v4(),
            Some(ambiguous_state.clone()),
            ambiguous_state.clone(),
        ),
        (
            Uuid::new_v4(),
            Some(ambiguous_state.clone()),
            ambiguous_state,
        ),
    ];
    assert!(reconstruct_audit_chain(&initial, &final_admin, &valid_chain[..1]).is_none());
    assert!(reconstruct_audit_chain(&initial, &final_admin, &disconnected).is_none());
    assert!(reconstruct_audit_chain(&initial, &final_owner, &duplicate).is_none());
    assert!(reconstruct_audit_chain(&initial, &final_admin, &incorrect_initial).is_none());
    assert!(reconstruct_audit_chain(&initial, &final_owner, &valid_chain).is_none());
    assert!(reconstruct_audit_chain(&initial, &final_admin, &missing_previous).is_none());
    assert!(reconstruct_audit_chain(&initial, &initial, &ambiguous).is_none());
}

#[test]
fn reconstruct_audit_chain_rejects_incorrect_record_cardinality() {
    let state = json!({"locality_id":"07001001","province_id":"07","address_line":"Initial","postal_code":"5000","website_url":null,"short_description":"Initial profile"});
    let record = (Uuid::new_v4(), Some(state.clone()), state.clone());
    assert!(reconstruct_audit_chain(&state, &state, &[]).is_none());
    assert!(
        reconstruct_audit_chain(&state, &state, &[record.clone(), record.clone(), record])
            .is_none()
    );
}

fn assert_profile_audit_keys(state: &Value) {
    let mut keys: Vec<&str> = state
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "address_line",
            "contact_changes",
            "locality_id",
            "postal_code",
            "province_id",
            "short_description",
            "website_url",
        ]
    );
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
async fn directory_profile_get_is_protected_read_only_and_global_admin_aware() {
    let f = fixture().await;
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ('t003',1,1,$1,$2)")
        .bind("1".repeat(64))
        .bind("2".repeat(64))
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES ('06','Buenos Aires','t003','t003')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES ('06441030','06','La Plata','Localidad simple','t003','t003')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_directory_profiles(clinic_id,locality_id,address_line,postal_code,public_phone,public_email,website_url,short_description) VALUES ($1,'06441030','Public address','1900','+54 221 555-0100','clinic@example.test','https://clinic.example.test','Description')")
        .bind(f.clinic)
        .execute(&f.db.pool)
        .await
        .unwrap();
    let before_profile: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_directory_profiles")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    let before_audit: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    let before_profile_state: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE p.clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let persisted_updated_at: DateTime<Utc> =
        sqlx::query_scalar("SELECT updated_at FROM clinic_directory_profiles WHERE clinic_id=$1")
            .bind(f.clinic)
            .fetch_one(&f.db.pool)
            .await
            .unwrap();
    let before_audit_state: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(a) ORDER BY a.id), '[]'::jsonb) FROM clinic_operational_audit a",
    )
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    for subject in [
        format!("subject-0-{}", f.owner),
        format!("subject-1-{}", f.secretary),
    ] {
        let (status, body) = get(app(&f.db.pool), &path, Some(&subject)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({
                "locality_id":"06441030",
                "province_id":"06",
                "province":"Buenos Aires",
                "locality":"La Plata",
                "address_line":"Public address",
                "postal_code":"1900",
                "public_phone":"+54 221 555-0100",
                "public_email":"clinic@example.test",
                "website_url":"https://clinic.example.test",
                "short_description":"Description",
                "updated_at":body["updated_at"]
            })
        );
        let response_updated_at: DateTime<Utc> =
            serde_json::from_value(body["updated_at"].clone()).unwrap();
        assert_eq!(response_updated_at, persisted_updated_at);
    }
    let (status, body) = get(
        app(&f.db.pool),
        &format!(
            "/api/v1/management/clinics/{}/directory-profile",
            f.other_clinic
        ),
        Some(&format!("subject-4-{}", f.other_actor)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, Value::Null);
    for subject in [
        Some(format!("subject-2-{}", f.professional)),
        Some(format!("subject-3-{}", f.outsider)),
        Some(format!("subject-6-{}", f.no_membership)),
        None,
    ] {
        let (status, _) = get(app(&f.db.pool), &path, subject.as_deref()).await;
        assert_eq!(
            status,
            if subject.is_none() {
                StatusCode::UNAUTHORIZED
            } else {
                StatusCode::NOT_FOUND
            }
        );
    }
    sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
        .bind(f.no_membership)
        .execute(&f.db.pool)
        .await
        .unwrap();
    let global_subject = format!("subject-6-{}", f.no_membership);
    let (status, _) = get(app_with_platform(&f.db.pool), &path, Some(&global_subject)).await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query(
        "UPDATE global_administrators SET status='inactive', revoked_at=now() WHERE user_id=$1",
    )
    .bind(f.no_membership)
    .execute(&f.db.pool)
    .await
    .unwrap();
    let (status, _) = get(app_with_platform(&f.db.pool), &path, Some(&global_subject)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_directory_profiles")
            .fetch_one(&f.db.pool)
            .await
            .unwrap(),
        before_profile
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit")
            .fetch_one(&f.db.pool)
            .await
            .unwrap(),
        before_audit
    );
    let after_profile_state: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE p.clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let after_audit_state: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(a) ORDER BY a.id), '[]'::jsonb) FROM clinic_operational_audit a",
    )
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(after_profile_state, before_profile_state);
    assert_eq!(after_audit_state, before_audit_state);
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_get_global_admin_missing_clinic_is_not_found() {
    let f = fixture().await;
    sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
        .bind(f.no_membership)
        .execute(&f.db.pool)
        .await
        .unwrap();
    let (status, body) = get(
        app_with_platform(&f.db.pool),
        &format!(
            "/api/v1/management/clinics/{}/directory-profile",
            Uuid::new_v4()
        ),
        Some(&format!("subject-6-{}", f.no_membership)),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, not_found());
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_get_local_authorization_failure_is_internal() {
    let f = fixture().await;
    sqlx::query("DROP TABLE clinic_memberships CASCADE")
        .execute(&f.db.pool)
        .await
        .unwrap();
    let (status, body) = get(
        app(&f.db.pool),
        &format!("/api/v1/management/clinics/{}/directory-profile", f.clinic),
        Some(&format!("subject-0-{}", f.owner)),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, internal_error());
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_get_global_authority_failure_is_internal() {
    let f = fixture().await;
    sqlx::query("DROP TABLE platform_authority_coordination CASCADE")
        .execute(&f.db.pool)
        .await
        .unwrap();
    let (status, body) = get(
        app_with_platform(&f.db.pool),
        &format!("/api/v1/management/clinics/{}/directory-profile", f.clinic),
        Some(&format!("subject-6-{}", f.no_membership)),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, internal_error());
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_owner_creates_profile() {
    let f = fixture().await;
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ('t004',1,1,$1,$2)")
        .bind("3".repeat(64))
        .bind("4".repeat(64))
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES ('06','Buenos Aires','t004','t004')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES ('06441030','06','La Plata','Localidad simple','t004','t004')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    let payload = json!({
        "locality_id":"06441030",
        "address_line":"T004 address",
        "postal_code":"1900",
        "public_phone":"+54 221 555-0100",
        "public_email":"owner@example.test",
        "website_url":"https://owner.example.test",
        "short_description":"T004 description"
    });
    let (status, body) = put(
        app(&f.db.pool),
        &format!("/api/v1/management/clinics/{}/directory-profile", f.clinic),
        &format!("subject-0-{}", f.owner),
        payload,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["locality_id"], "06441030");
    assert_eq!(body["address_line"], "T004 address");
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_owner_replaces_rejects_clear_and_preserves_noop_state() {
    let f = fixture().await;
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ('t004-life',1,1,$1,$2)")
        .bind("5".repeat(64))
        .bind("6".repeat(64))
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES ('06','Buenos Aires','t004-life','t004-life')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES ('06441030','06','La Plata','Localidad simple','t004-life','t004-life')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    let create = json!({
        "locality_id":"06441030", "address_line":"A", "postal_code":"1900",
        "public_phone":"111", "public_email":"a@example.test",
        "website_url":"https://a.example.test", "short_description":"A"
    });
    assert_eq!(
        put(
            app(&f.db.pool),
            &path,
            &format!("subject-0-{}", f.owner),
            create
        )
        .await
        .0,
        StatusCode::OK
    );
    let first_audit: (Option<Value>, Value) = sqlx::query_as(
        "SELECT previous_state, resulting_state FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace' ORDER BY occurred_at, id LIMIT 1",
    )
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(first_audit.0, None);
    assert_eq!(
        first_audit.1["contact_changes"],
        json!(["public_email", "public_phone"])
    );
    assert!(first_audit.1.get("public_phone").is_none());

    let replace = json!({
        "locality_id":"06441030", "address_line":"B", "postal_code":"1900",
        "public_phone":"222", "public_email":"b@example.test",
        "website_url":"https://b.example.test", "short_description":"B"
    });
    assert_eq!(
        put(
            app(&f.db.pool),
            &path,
            &format!("subject-0-{}", f.owner),
            replace.clone()
        )
        .await
        .0,
        StatusCode::OK
    );
    let second_audit: (Value, Value) = sqlx::query_as(
        "SELECT previous_state, resulting_state FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace' ORDER BY occurred_at, id OFFSET 1 LIMIT 1",
    )
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(
        second_audit.0["contact_changes"],
        json!(["public_email", "public_phone"])
    );
    assert_eq!(
        second_audit.1["contact_changes"],
        json!(["public_email", "public_phone"])
    );
    assert!(second_audit.0.get("public_email").is_none());
    let before_noop: (Value, i64) = sqlx::query_as(
        "SELECT to_jsonb(p), (SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace') FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(
        put(
            app(&f.db.pool),
            &path,
            &format!("subject-0-{}", f.owner),
            replace
        )
        .await
        .0,
        StatusCode::OK
    );
    let after_noop: (Value, i64) = sqlx::query_as(
        "SELECT to_jsonb(p), (SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace') FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(after_noop, before_noop);

    let clear = json!({
        "locality_id":null, "address_line":null, "postal_code":null,
        "public_phone":null, "public_email":null, "website_url":null,
        "short_description":null
    });
    let (status, body) = put(
        app(&f.db.pool),
        &path,
        &format!("subject-0-{}", f.owner),
        clear.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_request");
    assert_eq!(
        put(
            app(&f.db.pool),
            &path,
            &format!("subject-0-{}", f.owner),
            clear
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace'",
    )
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 2);
    let after_rejection: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(after_rejection, before_noop.0);
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_authorization_and_validation_are_scoped() {
    let f = fixture().await;
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    let empty = json!({
        "locality_id":"unknown-locality", "address_line":null, "postal_code":null,
        "public_phone":null, "public_email":null, "website_url":null,
        "short_description":null
    });
    for subject in [
        format!("subject-1-{}", f.secretary),
        format!("subject-2-{}", f.professional),
    ] {
        assert_eq!(
            put(app(&f.db.pool), &path, &subject, empty.clone()).await.0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        put(
            app(&f.db.pool),
            &path,
            &format!("subject-3-{}", f.outsider),
            empty.clone()
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (status, body) = put(
        app(&f.db.pool),
        &path,
        &format!("subject-0-{}", f.owner),
        json!({
            "locality_id":"retired-or-unknown", "address_line":null, "postal_code":null,
            "public_phone":null, "public_email":null, "website_url":null,
            "short_description":null
        }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body,
        json!({"error":{"code":"invalid_request","message":"The request is invalid."}})
    );
    let profile_count: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_directory_profiles")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    let audit_count: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace'")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    assert_eq!(profile_count, 0);
    assert_eq!(audit_count, 0);
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ('t005-retired',1,1,$1,$2)")
        .bind("b".repeat(64))
        .bind("c".repeat(64))
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES ('09','Tucumán','t005-retired','t005-retired')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES ('09001001','09','Retired locality','Localidad simple','t005-retired','t005-retired')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ('t005-retired-close',1,2,$1,$2)")
        .bind("d".repeat(64))
        .bind("e".repeat(64))
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE geographic_localities SET retired_in_snapshot_id='t005-retired-close', available=FALSE WHERE id='09001001'")
        .execute(&f.db.pool)
        .await
        .unwrap();
    let (status, body) = put(
        app(&f.db.pool),
        &path,
        &format!("subject-0-{}", f.owner),
        json!({
            "locality_id":"09001001", "address_line":null, "postal_code":null,
            "public_phone":null, "public_email":null, "website_url":null,
            "short_description":null
        }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body,
        json!({"error":{"code":"invalid_request","message":"The request is invalid."}})
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_directory_profiles")
            .fetch_one(&f.db.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace'").fetch_one(&f.db.pool).await.unwrap(), 0);
    sqlx::query(
        "UPDATE clinic_memberships SET status='inactive' WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(f.clinic)
    .bind(f.owner)
    .execute(&f.db.pool)
    .await
    .unwrap();
    let (status, body) = put(
        app(&f.db.pool),
        &path,
        &format!("subject-0-{}", f.owner),
        empty,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, not_found());
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_retains_retired_locality_but_rejects_new_retired_assignment() {
    let f = fixture().await;
    seed_directory_profile(&f.db.pool, f.clinic, "retained-retired", "07001001").await;
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES('07001002','07','Other','Localidad simple','retained-retired','retained-retired')").execute(&f.db.pool).await.unwrap();
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES('retirement-next',1,2,repeat('c',64),repeat('d',64))").execute(&f.db.pool).await.unwrap();
    sqlx::query("UPDATE geographic_localities SET available=FALSE,retired_in_snapshot_id='retirement-next' WHERE id IN ('07001001','07001002')").execute(&f.db.pool).await.unwrap();
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    let subject = format!("subject-0-{}", f.owner);
    let retained = json!({"locality_id":"07001001","address_line":"Changed","postal_code":"5000","public_phone":"+54 351 555-0100","public_email":"initial@example.test","website_url":"https://initial.example.test","short_description":"Initial profile"});
    let (status, body) = put(app(&f.db.pool), &path, &subject, retained.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["address_line"], "Changed");
    let rejected = json!({"locality_id":"07001002","address_line":"Rejected","postal_code":"5000","public_phone":"+54 351 555-0100","public_email":"initial@example.test","website_url":"https://initial.example.test","short_description":"Initial profile"});
    let (status, body) = put(app(&f.db.pool), &path, &subject, rejected).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_request");
    let current: (String, String) = sqlx::query_as(
        "SELECT locality_id,address_line FROM clinic_directory_profiles WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(current, ("07001001".into(), "Changed".into()));
    sqlx::query("UPDATE clinics SET publication_status='published' WHERE id=$1")
        .bind(f.clinic)
        .execute(&f.db.pool)
        .await
        .unwrap();
    let mut cleared = retained;
    cleared["locality_id"] = Value::Null;
    let (status, body) = put(app(&f.db.pool), &path, &subject, cleared).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_request");
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_global_admin_cross_clinic_and_revocation() {
    let f = fixture().await;
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ('t004-global',1,1,$1,$2)")
        .bind("7".repeat(64))
        .bind("8".repeat(64))
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES ('07','Córdoba','t004-global','t004-global')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES ('07001001','07','Córdoba','Localidad simple','t004-global','t004-global')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
        .bind(f.no_membership)
        .execute(&f.db.pool)
        .await
        .unwrap();
    let path = format!(
        "/api/v1/management/clinics/{}/directory-profile",
        f.other_clinic
    );
    let payload = json!({
        "locality_id":"07001001", "address_line":"Global address", "postal_code":"5000",
        "public_phone":null, "public_email":null, "website_url":null,
        "short_description":"Global description"
    });
    let (status, body) = put(
        app_with_platform(&f.db.pool),
        &path,
        &format!("subject-6-{}", f.no_membership),
        payload,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["locality_id"], "07001001");
    membership(&f.db.pool, f.other_clinic, f.owner, "active", &["owner"]).await;
    let owner_update = json!({
        "locality_id":"07001001", "address_line":"Owner concurrent", "postal_code":"5000",
        "public_phone":null, "public_email":null, "website_url":null,
        "short_description":"Owner concurrent"
    });
    let admin_update = json!({
        "locality_id":"07001001", "address_line":"Admin concurrent", "postal_code":"5000",
        "public_phone":null, "public_email":null, "website_url":null,
        "short_description":"Admin concurrent"
    });
    let owner_subject = format!("subject-0-{}", f.owner);
    let admin_subject = format!("subject-6-{}", f.no_membership);
    let (owner_result, admin_result) = tokio::join!(
        put(app(&f.db.pool), &path, &owner_subject, owner_update),
        put(
            app_with_platform(&f.db.pool),
            &path,
            &admin_subject,
            admin_update
        )
    );
    assert_eq!(owner_result.0, StatusCode::OK);
    assert_eq!(admin_result.0, StatusCode::OK);
    let global_subject = format!("subject-6-{}", f.no_membership);
    let (get_status, current) =
        get(app_with_platform(&f.db.pool), &path, Some(&global_subject)).await;
    assert_eq!(get_status, StatusCode::OK);
    let same_payload = json!({
        "locality_id": current["locality_id"],
        "address_line": current["address_line"],
        "postal_code": current["postal_code"],
        "public_phone": current["public_phone"],
        "public_email": current["public_email"],
        "website_url": current["website_url"],
        "short_description": current["short_description"]
    });
    let before_noop_audits: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace'")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    assert_eq!(
        put(
            app_with_platform(&f.db.pool),
            &path,
            &global_subject,
            same_payload
        )
        .await
        .0,
        StatusCode::OK
    );
    let after_noop_audits: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace'")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    assert_eq!(after_noop_audits, before_noop_audits);
    let clear_payload = json!({
        "locality_id":null, "address_line":null, "postal_code":null,
        "public_phone":null, "public_email":null, "website_url":null,
        "short_description":null
    });
    let (clear_status, clear_body) = put(
        app_with_platform(&f.db.pool),
        &path,
        &global_subject,
        clear_payload.clone(),
    )
    .await;
    assert_eq!(clear_status, StatusCode::BAD_REQUEST);
    assert_eq!(clear_body["error"]["code"], "invalid_request");
    let (repeat_status, repeat_body) = put(
        app_with_platform(&f.db.pool),
        &path,
        &global_subject,
        clear_payload,
    )
    .await;
    assert_eq!(repeat_status, StatusCode::BAD_REQUEST);
    assert_eq!(repeat_body["error"]["code"], "invalid_request");
    sqlx::query(
        "UPDATE global_administrators SET status='inactive', revoked_at=now() WHERE user_id=$1",
    )
    .bind(f.no_membership)
    .execute(&f.db.pool)
    .await
    .unwrap();
    let (status, body) = put(
        app_with_platform(&f.db.pool),
        &path,
        &format!("subject-6-{}", f.no_membership),
        json!({
            "locality_id":"07001001", "address_line":null, "postal_code":null,
            "public_phone":null, "public_email":null, "website_url":null,
            "short_description":null
        }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, not_found());
    cleanup(f.db).await;
}

#[tokio::test]
async fn t005_fix_revocation_first_blocks_put_and_preserves_profile_state() {
    let f = fixture().await;
    seed_directory_profile(&f.db.pool, f.clinic, "t005-fix-a", "07001001").await;
    sqlx::query(
        "INSERT INTO global_administrators(user_id,status) VALUES ($1,'active'),($2,'active')",
    )
    .bind(f.no_membership)
    .bind(f.other_actor)
    .execute(&f.db.pool)
    .await
    .unwrap();
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    let before_profile: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let before_audits = profile_audit_rows(&f.db.pool, f.clinic).await;
    let (gate, blocker) = hold_global_coordination(&f.db.pool).await;
    let revoke_pool = f.db.pool.clone();
    let revoke = tokio::spawn(async move {
        GlobalAuthorityApplicationService::new(revoke_pool)
            .revoke(UserId::new(f.no_membership), "t005-fix-a")
            .await
    });
    wait_for_global_waiters(&f.db.pool, 1, blocker).await;
    let put_path = path.clone();
    let put_pool = f.db.pool.clone();
    let put_task = tokio::spawn(async move {
        put(
            app_with_platform(&put_pool),
            &put_path,
            &format!("subject-6-{}", f.no_membership),
            json!({
                "locality_id":"07001001", "address_line":"Rejected", "postal_code":"5000",
                "public_phone":null, "public_email":null, "website_url":null,
                "short_description":"Rejected"
            }),
        )
        .await
    });
    wait_for_global_waiters(&f.db.pool, 2, blocker).await;
    gate.commit().await.unwrap();
    assert!(revoke.await.unwrap().unwrap().is_some());
    let (status, body) = put_task.await.unwrap();
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, not_found());
    let after_profile: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let after_audits = profile_audit_rows(&f.db.pool, f.clinic).await;
    assert_eq!(after_profile, before_profile);
    assert_eq!(after_audits, before_audits);
    cleanup(f.db).await;
}

#[tokio::test]
async fn t005_fix_put_first_serializes_before_revocation_and_later_put_is_denied() {
    let f = fixture().await;
    seed_directory_profile(&f.db.pool, f.clinic, "t005-fix-b", "07001001").await;
    sqlx::query(
        "INSERT INTO global_administrators(user_id,status) VALUES ($1,'active'),($2,'active')",
    )
    .bind(f.no_membership)
    .bind(f.other_actor)
    .execute(&f.db.pool)
    .await
    .unwrap();
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    let before_audits = profile_audit_rows(&f.db.pool, f.clinic).await;
    let (gate, blocker) = hold_global_coordination(&f.db.pool).await;
    let put_pool = f.db.pool.clone();
    let put_path = path.clone();
    let put_task = tokio::spawn(async move {
        put(
            app_with_platform(&put_pool),
            &put_path,
            &format!("subject-6-{}", f.no_membership),
            json!({
                "locality_id":"07001001", "address_line":"Committed first", "postal_code":"5000",
                "public_phone":"111", "public_email":"first@example.test", "website_url":null,
                "short_description":"Committed first"
            }),
        )
        .await
    });
    wait_for_global_waiters(&f.db.pool, 1, blocker).await;
    let revoke_pool = f.db.pool.clone();
    let revoke = tokio::spawn(async move {
        GlobalAuthorityApplicationService::new(revoke_pool)
            .revoke(UserId::new(f.no_membership), "t005-fix-b")
            .await
    });
    wait_for_global_waiters(&f.db.pool, 2, blocker).await;
    gate.commit().await.unwrap();
    let (put_status, put_body) = put_task.await.unwrap();
    assert_eq!(put_status, StatusCode::OK);
    assert_eq!(put_body["short_description"], "Committed first");
    assert!(revoke.await.unwrap().unwrap().is_some());
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace'",
    )
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(audits, before_audits.as_array().unwrap().len() as i64 + 1);
    let (denied_status, denied_body) = put(
        app_with_platform(&f.db.pool),
        &path,
        &format!("subject-6-{}", f.no_membership),
        json!({
            "locality_id":"07001001", "address_line":"Denied", "postal_code":"5000",
            "public_phone":null, "public_email":null, "website_url":null,
            "short_description":"Denied"
        }),
    )
    .await;
    assert_eq!(denied_status, StatusCode::NOT_FOUND);
    assert_eq!(denied_body, not_found());
    cleanup(f.db).await;
}

#[tokio::test]
async fn t005_fix_owner_revocation_first_blocks_put_and_preserves_state() {
    let f = fixture().await;
    seed_directory_profile(&f.db.pool, f.clinic, "t005-fix-c", "07001001").await;
    sqlx::query(
        "INSERT INTO global_administrators(user_id,status) VALUES ($1,'active'),($2,'active')",
    )
    .bind(f.no_membership)
    .bind(f.other_actor)
    .execute(&f.db.pool)
    .await
    .unwrap();
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    let before_profile: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let before_audits = profile_audit_rows(&f.db.pool, f.clinic).await;
    let mut gate = f.db.pool.begin().await.unwrap();
    let blocker: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *gate)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
        .bind(f.clinic)
        .fetch_one(&mut *gate)
        .await
        .unwrap();
    let membership_task = tokio::spawn({
        let pool = f.db.pool.clone();
        async move {
            PlatformAdministrationService::new(pool)
                .revoke_owner(
                    UserId::new(f.no_membership),
                    ClinicId::new(f.clinic),
                    UserId::new(f.owner),
                )
                .await
        }
    });
    wait_for_clinic_waiters(&f.db.pool, 1, blocker).await;
    let profile_task = tokio::spawn({
        let pool = f.db.pool.clone();
        let subject = format!("subject-0-{}", f.owner);
        let path = path.clone();
        async move {
            put(
                app(&pool),
                &path,
                &subject,
                json!({
                    "locality_id":"07001001", "address_line":"Rejected owner", "postal_code":"5000",
                    "public_phone":null, "public_email":null, "website_url":null,
                    "short_description":"Rejected owner"
                }),
            )
            .await
        }
    });
    wait_for_clinic_waiters(&f.db.pool, 2, blocker).await;
    gate.commit().await.unwrap();
    assert!(membership_task.await.unwrap().unwrap().is_some());
    let (profile_status, profile_body) = profile_task.await.unwrap();
    assert_eq!(profile_status, StatusCode::NOT_FOUND);
    assert_eq!(profile_body, not_found());
    let after_profile: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let after_audits = profile_audit_rows(&f.db.pool, f.clinic).await;
    assert_eq!(after_profile, before_profile);
    assert_eq!(after_audits, before_audits);
    cleanup(f.db).await;
}

#[tokio::test]
async fn t005_fix_competing_replacements_are_serialized_and_audited() {
    let f = fixture().await;
    seed_directory_profile(&f.db.pool, f.clinic, "t005-fix-d", "07001001").await;
    sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
        .bind(f.no_membership)
        .execute(&f.db.pool)
        .await
        .unwrap();
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    let (historical_status, _) = put(
        app(&f.db.pool),
        &path,
        &format!("subject-0-{}", f.owner),
        json!({
            "locality_id":"07001001", "address_line":"Historical profile", "postal_code":"5000",
            "public_phone":"111", "public_email":"historical@example.test", "website_url":"https://historical.example.test",
            "short_description":"Historical profile"
        }),
    )
    .await;
    assert_eq!(historical_status, StatusCode::OK);
    let initial_profile: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) || jsonb_build_object('province_id', l.province_id) FROM clinic_directory_profiles p JOIN geographic_localities l ON l.id=p.locality_id WHERE p.clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let before_audits = profile_audit_rows(&f.db.pool, f.clinic).await;
    assert!(!before_audits.as_array().unwrap().is_empty());
    let before_audit_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM clinic_operational_audit WHERE clinic_id=$1 AND operation='clinic_directory_profile_replace'",
    )
    .bind(f.clinic)
    .fetch_all(&f.db.pool)
    .await
    .unwrap();
    let (gate, blocker) = hold_global_coordination(&f.db.pool).await;
    let owner_pool = f.db.pool.clone();
    let owner_path = path.clone();
    let owner_task = tokio::spawn(async move {
        put(
            app(&owner_pool),
            &owner_path,
            &format!("subject-0-{}", f.owner),
            json!({
                "locality_id":"07001001", "address_line":"Owner committed", "postal_code":"5000",
                "public_phone":"222", "public_email":"owner2@example.test", "website_url":null,
                "short_description":"Owner committed"
            }),
        )
        .await
    });
    wait_for_global_waiters(&f.db.pool, 1, blocker).await;
    let admin_pool = f.db.pool.clone();
    let admin_path = path.clone();
    let admin_task = tokio::spawn(async move {
        put(
            app_with_platform(&admin_pool),
            &admin_path,
            &format!("subject-6-{}", f.no_membership),
            json!({
                "locality_id":"07001001", "address_line":"Admin committed", "postal_code":"5000",
                "public_phone":"333", "public_email":"admin2@example.test", "website_url":null,
                "short_description":"Admin committed"
            }),
        )
        .await
    });
    wait_for_global_waiters(&f.db.pool, 2, blocker).await;
    gate.commit().await.unwrap();
    assert_eq!(owner_task.await.unwrap().0, StatusCode::OK);
    assert_eq!(admin_task.await.unwrap().0, StatusCode::OK);
    let audits: Vec<(Uuid, Option<Value>, Value)> = sqlx::query_as(
        "SELECT id, previous_state, resulting_state FROM clinic_operational_audit WHERE clinic_id=$1 AND operation='clinic_directory_profile_replace'",
    )
    .bind(f.clinic)
    .fetch_all(&f.db.pool)
    .await
    .unwrap();
    let new_audits: Vec<_> = audits
        .iter()
        .filter(|audit| !before_audit_ids.contains(&audit.0))
        .cloned()
        .collect();
    assert_eq!(audits.len(), before_audits.as_array().unwrap().len() + 2);
    assert_eq!(new_audits.len(), 2);
    let historical_after: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(a) ORDER BY a.id), '[]'::jsonb) FROM clinic_operational_audit a WHERE a.id = ANY($1)",
    )
    .bind(&before_audit_ids)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(historical_after, before_audits);
    let final_profile: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) || jsonb_build_object('province_id', l.province_id) FROM clinic_directory_profiles p JOIN geographic_localities l ON l.id=p.locality_id WHERE p.clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let (first_index, second_index) =
        reconstruct_audit_chain(&initial_profile, &final_profile, &new_audits)
            .expect("audit transitions must form exactly one chain");
    let first = &new_audits[first_index];
    let second = &new_audits[second_index];
    assert_profile_audit_keys(first.1.as_ref().unwrap());
    assert_profile_audit_keys(&first.2);
    assert_profile_audit_keys(second.1.as_ref().unwrap());
    assert_profile_audit_keys(&second.2);
    assert_eq!(
        audit_non_contact(&first.2),
        audit_non_contact(second.1.as_ref().unwrap())
    );
    for state in [&first.2, second.1.as_ref().unwrap(), &second.2] {
        assert_eq!(
            state["contact_changes"],
            json!(["public_email", "public_phone"])
        );
    }
    let resulting_states = [&first.2, &second.2];
    assert_eq!(
        resulting_states
            .iter()
            .filter(|state| state["short_description"] == "Owner committed")
            .count(),
        1
    );
    assert_eq!(
        resulting_states
            .iter()
            .filter(|state| state["short_description"] == "Admin committed")
            .count(),
        1
    );
    assert!(first.2.get("public_phone").is_none());
    assert!(second.1.as_ref().unwrap().get("public_email").is_none());
    assert!(second.2.get("public_phone").is_none());
    let audit_payloads: Vec<Value> = new_audits
        .iter()
        .map(|(_, previous, resulting)| json!({"previous_state": previous, "resulting_state": resulting}))
        .collect();
    let audit_text = serde_json::to_string(&audit_payloads).unwrap();
    for raw_contact in ["222", "333", "owner2@example.test", "admin2@example.test"] {
        assert!(!audit_text.contains(raw_contact));
    }
    assert!(
        final_profile["short_description"] == "Owner committed"
            || final_profile["short_description"] == "Admin committed"
    );
    for key in [
        "locality_id",
        "address_line",
        "postal_code",
        "website_url",
        "short_description",
    ] {
        assert_eq!(final_profile[key], second.2[key]);
    }
    let expected_phone = if final_profile["short_description"] == "Owner committed" {
        "222"
    } else {
        "333"
    };
    assert_eq!(final_profile["public_phone"], expected_phone);
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_rolls_back_profile_when_audit_fails() {
    let f = fixture().await;
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES ('t004-rollback',1,1,$1,$2)")
        .bind("9".repeat(64))
        .bind("a".repeat(64))
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES ('08','Mendoza','t004-rollback','t004-rollback')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES ('08001001','08','Mendoza','Localidad simple','t004-rollback','t004-rollback')")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("CREATE FUNCTION test_directory_audit_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'directory audit failure' USING ERRCODE='23514', CONSTRAINT='test_directory_audit_failure'; END $$")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("CREATE TRIGGER test_directory_audit_failure AFTER INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION test_directory_audit_failure()")
        .execute(&f.db.pool)
        .await
        .unwrap();
    let (status, body) = put(
        app(&f.db.pool),
        &format!("/api/v1/management/clinics/{}/directory-profile", f.clinic),
        &format!("subject-0-{}", f.owner),
        json!({
            "locality_id":"08001001", "address_line":"Rollback", "postal_code":null,
            "public_phone":null, "public_email":null, "website_url":null,
            "short_description":null
        }),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, internal_error());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_directory_profiles")
            .fetch_one(&f.db.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace'").fetch_one(&f.db.pool).await.unwrap(), 0);
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_rejects_strict_dto_shapes_at_route_boundary() {
    let f = fixture().await;
    let path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    for payload in [
        json!({}),
        json!({"locality_id":null,"address_line":null,"postal_code":null,"public_phone":null,"public_email":null,"website_url":null,"short_description":null,"province_id":"06"}),
        json!([]),
    ] {
        let (status, body) = put(
            app(&f.db.pool),
            &path,
            &format!("subject-0-{}", f.owner),
            payload,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            body,
            json!({"error":{"code":"invalid_request","message":"The request is invalid."}})
        );
    }
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_existing_profile_write_failure_preserves_state() {
    let f = fixture().await;
    seed_directory_profile(&f.db.pool, f.clinic, "profile-write-failure", "07001001").await;
    let before_profile: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let before_audits: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(a) ORDER BY a.id), '[]'::jsonb) FROM clinic_operational_audit a",
    )
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    sqlx::query("CREATE FUNCTION test_directory_profile_write_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'directory profile write failure' USING ERRCODE='23514', CONSTRAINT='test_directory_profile_write_failure'; END $$")
        .execute(&f.db.pool)
        .await
        .unwrap();
    sqlx::query("CREATE TRIGGER test_directory_profile_write_failure BEFORE UPDATE ON clinic_directory_profiles FOR EACH ROW EXECUTE FUNCTION test_directory_profile_write_failure()")
        .execute(&f.db.pool)
        .await
        .unwrap();
    let (status, body) = put(
        app(&f.db.pool),
        &format!("/api/v1/management/clinics/{}/directory-profile", f.clinic),
        &format!("subject-0-{}", f.owner),
        json!({
            "locality_id":"07001001", "address_line":"After", "postal_code":null,
            "public_phone":null, "public_email":"after@example.test",
            "website_url":null, "short_description":null
        }),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, internal_error());
    let after_profile: Value = sqlx::query_scalar(
        "SELECT to_jsonb(p) FROM clinic_directory_profiles p WHERE clinic_id=$1",
    )
    .bind(f.clinic)
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    let after_audits: Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(a) ORDER BY a.id), '[]'::jsonb) FROM clinic_operational_audit a",
    )
    .fetch_one(&f.db.pool)
    .await
    .unwrap();
    assert_eq!(after_profile, before_profile);
    assert_eq!(after_audits, before_audits);
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_profile_persistence_failure_is_internal() {
    let f = fixture().await;
    seed_directory_profile(&f.db.pool, f.clinic, "profile-table-failure", "07001001").await;
    sqlx::query("DROP TABLE clinic_directory_profiles CASCADE")
        .execute(&f.db.pool)
        .await
        .unwrap();
    let (status, body) = put(
        app(&f.db.pool),
        &format!("/api/v1/management/clinics/{}/directory-profile", f.clinic),
        &format!("subject-0-{}", f.owner),
        json!({
            "locality_id":"07001001", "address_line":null, "postal_code":null,
            "public_phone":null, "public_email":null, "website_url":null,
            "short_description":null
        }),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, internal_error());
    cleanup(f.db).await;
}

#[tokio::test]
async fn directory_profile_put_invisible_and_missing_clinics_share_safe_not_found() {
    let f = fixture().await;
    membership(&f.db.pool, f.clinic, f.outsider, "inactive", &[]).await;
    let existing_path = format!("/api/v1/management/clinics/{}/directory-profile", f.clinic);
    let missing_path = format!(
        "/api/v1/management/clinics/{}/directory-profile",
        Uuid::new_v4()
    );
    let payload = json!({
        "locality_id":"unknown-locality", "address_line":null, "postal_code":null,
        "public_phone":null, "public_email":null, "website_url":null,
        "short_description":null
    });
    let subject = format!("subject-3-{}", f.outsider);
    let existing = put(app(&f.db.pool), &existing_path, &subject, payload.clone()).await;
    let missing = put(app(&f.db.pool), &missing_path, &subject, payload).await;
    assert_eq!(existing.0, StatusCode::NOT_FOUND);
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    assert_eq!(existing.1, not_found());
    assert_eq!(missing.1, not_found());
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
