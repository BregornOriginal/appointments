use bookflow_backend::{
    clinic::{ClinicId, ClinicMembership, ClinicRole, MembershipStatus},
    clinic_persistence::{
        ClinicMembershipRepository, ClinicPersistenceError, PostgresClinicMembershipRepository,
    },
    identity::UserId,
};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use std::time::Duration;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct TestDatabase {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn database() -> TestDatabase {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_membership_reads_{}", Uuid::new_v4().simple());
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
    MIGRATOR.run(&pool).await.unwrap();
    TestDatabase { pool, admin, name }
}

async fn cleanup(db: TestDatabase) {
    db.pool.close().await;
    sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", db.name))
        .execute(&db.admin)
        .await
        .unwrap();
    db.admin.close().await;
}

async fn seed() -> (TestDatabase, Uuid, Uuid, Uuid) {
    let db = database().await;
    let clinic_a = Uuid::new_v4();
    let clinic_b = Uuid::new_v4();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id,slug,name,timezone) VALUES ($1,'read-a','Read A','UTC'),($2,'read-b','Read B','UTC')").bind(clinic_a).bind(clinic_b).execute(&db.pool).await.unwrap();
    (db, clinic_a, clinic_b, user)
}

async fn insert_membership(pool: &PgPool, clinic: Uuid, user: Uuid, status: &str, roles: &[&str]) {
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,status) VALUES ($1,$2,$3::clinic_membership_status)").bind(clinic).bind(user).bind(status).execute(pool).await.unwrap();
    for role in roles {
        sqlx::query("INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,$3::clinic_membership_role)").bind(clinic).bind(user).bind(role).execute(pool).await.unwrap();
    }
}

fn repo(pool: &PgPool) -> PostgresClinicMembershipRepository {
    PostgresClinicMembershipRepository::new(pool.clone())
}

type ActivitySnapshot = (i32, String, Option<String>, Option<String>, Vec<i32>);

async fn wait_for_blocked_writers(db: &TestDatabase, control_pid: i32, expected: i64) {
    let observed = timeout(Duration::from_secs(5), async {
        loop {
            let blocked: i64 = sqlx::query_scalar(
                "WITH RECURSIVE wait_chain AS (SELECT a.pid AS waiter, unnest(pg_blocking_pids(a.pid)) AS blocker FROM pg_stat_activity a WHERE a.datname=$1 AND a.state='active' AND a.query LIKE '%FROM clinics WHERE id%' AND a.query LIKE '%FOR UPDATE%' UNION SELECT w.waiter, unnest(pg_blocking_pids(w.blocker)) FROM wait_chain w) SELECT count(DISTINCT waiter) FROM wait_chain WHERE blocker=$2",
            )
            .bind(&db.name)
            .bind(control_pid)
            .fetch_one(&db.admin)
            .await
            .unwrap();
            if blocked >= expected {
                return;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    if observed.is_err() {
        let sessions: Vec<ActivitySnapshot> = sqlx::query_as(
            "SELECT pid, state, wait_event_type, wait_event, pg_blocking_pids(pid) FROM pg_stat_activity WHERE datname=$1",
        )
        .bind(&db.name)
        .fetch_all(&db.admin)
        .await
        .unwrap();
        panic!(
            "repository writers did not reach the clinic row lock in time; sessions={sessions:?}"
        );
    }
}

async fn control_transaction(
    db: &TestDatabase,
    clinic: Uuid,
) -> (sqlx::Transaction<'_, sqlx::Postgres>, i32) {
    let mut tx = db.pool.begin().await.unwrap();
    let pid = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
        .bind(clinic)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    (tx, pid)
}

#[tokio::test]
async fn get_returns_active_membership() {
    let (db, clinic, _, user) = seed().await;
    insert_membership(&db.pool, clinic, user, "active", &["owner"]).await;
    let membership = repo(&db.pool)
        .get(ClinicId::new(clinic), UserId::new(user))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.status(), MembershipStatus::Active);
    assert_eq!(membership.roles(), &[ClinicRole::Owner]);
    cleanup(db).await;
}

#[tokio::test]
async fn get_returns_multiple_canonical_roles() {
    let (db, clinic, _, user) = seed().await;
    insert_membership(
        &db.pool,
        clinic,
        user,
        "active",
        &["professional", "owner", "secretary"],
    )
    .await;
    let membership = repo(&db.pool)
        .get(ClinicId::new(clinic), UserId::new(user))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        membership.roles(),
        &[
            ClinicRole::Owner,
            ClinicRole::Secretary,
            ClinicRole::Professional
        ]
    );
    cleanup(db).await;
}

#[tokio::test]
async fn get_returns_inactive_membership_without_roles() {
    let (db, clinic, _, user) = seed().await;
    insert_membership(&db.pool, clinic, user, "inactive", &[]).await;
    let membership = repo(&db.pool)
        .get(ClinicId::new(clinic), UserId::new(user))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(membership.status(), MembershipStatus::Inactive);
    assert!(membership.roles().is_empty());
    cleanup(db).await;
}

#[tokio::test]
async fn get_returns_none_for_missing_membership() {
    let (db, clinic, _, user) = seed().await;
    assert!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .is_none()
    );
    cleanup(db).await;
}

#[tokio::test]
async fn list_for_clinic_isolates_memberships() {
    let (db, clinic_a, clinic_b, user) = seed().await;
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(other)
        .execute(&db.pool)
        .await
        .unwrap();
    insert_membership(&db.pool, clinic_a, user, "active", &["owner"]).await;
    insert_membership(&db.pool, clinic_b, user, "active", &["professional"]).await;
    insert_membership(&db.pool, clinic_a, other, "inactive", &[]).await;
    let memberships = repo(&db.pool)
        .list_for_clinic(ClinicId::new(clinic_a))
        .await
        .unwrap();
    assert_eq!(memberships.len(), 2);
    assert!(
        memberships
            .iter()
            .all(|m| m.clinic_id() == ClinicId::new(clinic_a))
    );
    cleanup(db).await;
}

#[tokio::test]
async fn list_for_user_isolates_memberships() {
    let (db, clinic_a, clinic_b, user) = seed().await;
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(other)
        .execute(&db.pool)
        .await
        .unwrap();
    insert_membership(&db.pool, clinic_a, user, "active", &["owner"]).await;
    insert_membership(&db.pool, clinic_b, user, "active", &["professional"]).await;
    insert_membership(&db.pool, clinic_a, other, "active", &["secretary"]).await;
    let memberships = repo(&db.pool)
        .list_for_user(UserId::new(user))
        .await
        .unwrap();
    assert_eq!(memberships.len(), 2);
    assert!(memberships.iter().all(|m| m.user_id() == UserId::new(user)));
    cleanup(db).await;
}

#[tokio::test]
async fn read_rejects_active_membership_without_roles() {
    let (db, clinic, _, user) = seed().await;
    insert_membership(&db.pool, clinic, user, "active", &[]).await;
    assert!(matches!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await,
        Err(ClinicPersistenceError::Integrity(_))
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn read_rejects_inactive_membership_with_roles() {
    let (db, clinic, _, user) = seed().await;
    insert_membership(&db.pool, clinic, user, "inactive", &["owner"]).await;
    assert!(matches!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await,
        Err(ClinicPersistenceError::Integrity(_))
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn historical_provenance_does_not_create_membership() {
    let (db, clinic, _, user) = seed().await;
    sqlx::query("INSERT INTO clinic_membership_legacy_roles (clinic_id,user_id,legacy_role) VALUES ($1,$2,'admin')").bind(clinic).bind(user).execute(&db.pool).await.unwrap();
    assert!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repo(&db.pool)
            .list_for_clinic(ClinicId::new(clinic))
            .await
            .unwrap()
            .is_empty()
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_membership_with_missing_user_returns_foreign_key_violation() {
    let (db, clinic, _, _) = seed().await;
    let missing_user = Uuid::new_v4();
    let membership = ClinicMembership::new(
        ClinicId::new(clinic),
        UserId::new(missing_user),
        vec![ClinicRole::Secretary],
        MembershipStatus::Active,
    )
    .unwrap();
    let error = repo(&db.pool).save(&membership).await.unwrap_err();
    match error {
        ClinicPersistenceError::ForeignKeyViolation { constraint, .. } => {
            assert_eq!(
                constraint.as_deref(),
                Some("clinic_memberships_user_id_fkey1")
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }
    cleanup(db).await;
}

fn membership(
    clinic: Uuid,
    user: Uuid,
    status: MembershipStatus,
    roles: Vec<ClinicRole>,
) -> ClinicMembership {
    ClinicMembership::new(ClinicId::new(clinic), UserId::new(user), roles, status).unwrap()
}

#[tokio::test]
async fn save_creates_active_membership() {
    let (db, clinic, _, user) = seed().await;
    let value = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    repo(&db.pool).save(&value).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        value
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2 AND status='active'").bind(clinic).bind(user).fetch_one(&db.pool).await.unwrap();
    assert_eq!(count, 1);
    cleanup(db).await;
}

#[tokio::test]
async fn save_persists_multiple_roles() {
    let (db, clinic, _, user) = seed().await;
    let value = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Professional, ClinicRole::Owner],
    );
    repo(&db.pool).save(&value).await.unwrap();
    let roles: Vec<String> = sqlx::query_scalar("SELECT role::text FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2 ORDER BY role").bind(clinic).bind(user).fetch_all(&db.pool).await.unwrap();
    assert_eq!(roles, vec!["owner", "professional"]);
    cleanup(db).await;
}

#[tokio::test]
async fn save_replaces_existing_role_set() {
    let (db, clinic, _, user) = seed().await;
    repo(&db.pool)
        .save(&membership(
            clinic,
            user,
            MembershipStatus::Active,
            vec![ClinicRole::Secretary, ClinicRole::Professional],
        ))
        .await
        .unwrap();
    let replacement = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Owner],
    );
    repo(&db.pool).save(&replacement).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        replacement
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_deactivates_membership_and_removes_roles() {
    let (db, clinic, _, user) = seed().await;
    repo(&db.pool)
        .save(&membership(
            clinic,
            user,
            MembershipStatus::Active,
            vec![ClinicRole::Secretary],
        ))
        .await
        .unwrap();
    let inactive = membership(clinic, user, MembershipStatus::Inactive, vec![]);
    repo(&db.pool).save(&inactive).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        inactive
    );
    let roles: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(roles, 0);
    cleanup(db).await;
}

#[tokio::test]
async fn save_reactivates_membership_with_explicit_roles() {
    let (db, clinic, _, user) = seed().await;
    repo(&db.pool)
        .save(&membership(
            clinic,
            user,
            MembershipStatus::Inactive,
            vec![],
        ))
        .await
        .unwrap();
    let active = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    repo(&db.pool).save(&active).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        active
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_is_idempotent_for_same_membership() {
    let (db, clinic, _, user) = seed().await;
    let value = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary, ClinicRole::Professional],
    );
    repo(&db.pool).save(&value).await.unwrap();
    repo(&db.pool).save(&value).await.unwrap();
    let membership_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let role_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!((membership_count, role_count), (1, 2));
    cleanup(db).await;
}

#[tokio::test]
async fn save_isolates_memberships_across_clinics() {
    let (db, clinic_a, clinic_b, user) = seed().await;
    let first = membership(
        clinic_a,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    let second = membership(
        clinic_b,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    repo(&db.pool).save(&first).await.unwrap();
    repo(&db.pool).save(&second).await.unwrap();
    repo(&db.pool)
        .save(&membership(
            clinic_a,
            user,
            MembershipStatus::Active,
            vec![ClinicRole::Owner],
        ))
        .await
        .unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic_b), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        second
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_preserves_historical_provenance() {
    let (db, clinic, _, user) = seed().await;
    sqlx::query("INSERT INTO clinic_membership_legacy_roles (clinic_id,user_id,legacy_role,source_migration) VALUES ($1,$2,'admin','0001_initial')").bind(clinic).bind(user).execute(&db.pool).await.unwrap();
    let before: (Uuid, Uuid, String, String, chrono::DateTime<chrono::Utc>) = sqlx::query_as("SELECT clinic_id,user_id,legacy_role,source_migration,migrated_at FROM clinic_membership_legacy_roles WHERE clinic_id=$1 AND user_id=$2").bind(clinic).bind(user).fetch_one(&db.pool).await.unwrap();
    repo(&db.pool)
        .save(&membership(
            clinic,
            user,
            MembershipStatus::Active,
            vec![ClinicRole::Secretary],
        ))
        .await
        .unwrap();
    let after: (Uuid, Uuid, String, String, chrono::DateTime<chrono::Utc>) = sqlx::query_as("SELECT clinic_id,user_id,legacy_role,source_migration,migrated_at FROM clinic_membership_legacy_roles WHERE clinic_id=$1 AND user_id=$2").bind(clinic).bind(user).fetch_one(&db.pool).await.unwrap();
    assert_eq!(after, before);
    cleanup(db).await;
}

#[tokio::test]
async fn save_returns_not_found_for_missing_clinic() {
    let (db, _, _, user) = seed().await;
    let missing_clinic = Uuid::new_v4();
    let value = membership(
        missing_clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    assert!(matches!(
        repo(&db.pool).save(&value).await,
        Err(ClinicPersistenceError::NotFound)
    ));
    let membership_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(missing_clinic)
    .bind(user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let role_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(missing_clinic)
    .bind(user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!((membership_count, role_count), (0, 0));
    cleanup(db).await;
}

async fn install_role_failure_trigger(pool: &PgPool) {
    sqlx::query("CREATE FUNCTION test_reject_professional_role() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.role = 'professional' THEN RAISE EXCEPTION 'test role rejection' USING ERRCODE = '23514', CONSTRAINT = 'test_membership_role_insert_constraint'; END IF; RETURN NEW; END; $$")
        .execute(pool).await.unwrap();
    sqlx::query("CREATE TRIGGER test_reject_professional_role BEFORE INSERT ON clinic_membership_roles FOR EACH ROW EXECUTE FUNCTION test_reject_professional_role()")
        .execute(pool).await.unwrap();
}

async fn remove_role_failure_trigger(pool: &PgPool) {
    sqlx::query("DROP TRIGGER test_reject_professional_role ON clinic_membership_roles")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION test_reject_professional_role()")
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn save_rolls_back_existing_membership_on_role_insert_failure() {
    let (db, clinic, _, user) = seed().await;
    let original = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    repo(&db.pool).save(&original).await.unwrap();
    let original_roles: Vec<String> = sqlx::query_scalar("SELECT role::text FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2 ORDER BY role")
        .bind(clinic).bind(user).fetch_all(&db.pool).await.unwrap();
    install_role_failure_trigger(&db.pool).await;
    let replacement = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary, ClinicRole::Professional],
    );
    let error = repo(&db.pool).save(&replacement).await.unwrap_err();
    match error {
        ClinicPersistenceError::ConstraintViolation { constraint, .. } => assert_eq!(
            constraint.as_deref(),
            Some("test_membership_role_insert_constraint")
        ),
        other => panic!("unexpected error: {other:?}"),
    }
    let persisted = repo(&db.pool)
        .get(ClinicId::new(clinic), UserId::new(user))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(persisted, original);
    let roles_after: Vec<String> = sqlx::query_scalar("SELECT role::text FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2 ORDER BY role")
        .bind(clinic).bind(user).fetch_all(&db.pool).await.unwrap();
    assert_eq!(roles_after, original_roles);
    remove_role_failure_trigger(&db.pool).await;
    repo(&db.pool).save(&replacement).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        replacement
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_rolls_back_new_membership_on_role_insert_failure() {
    let (db, clinic, _, user) = seed().await;
    install_role_failure_trigger(&db.pool).await;
    let value = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary, ClinicRole::Professional],
    );
    let error = repo(&db.pool).save(&value).await.unwrap_err();
    match error {
        ClinicPersistenceError::ConstraintViolation { constraint, .. } => assert_eq!(
            constraint.as_deref(),
            Some("test_membership_role_insert_constraint")
        ),
        other => panic!("unexpected error: {other:?}"),
    }
    let membership_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let role_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!((membership_count, role_count), (0, 0));
    remove_role_failure_trigger(&db.pool).await;
    repo(&db.pool).save(&value).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        value
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_allows_first_active_owner() {
    let (db, clinic, _, user) = seed().await;
    let value = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Owner],
    );
    repo(&db.pool).save(&value).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        value
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_allows_non_owner_in_ownerless_clinic() {
    let (db, clinic, _, user) = seed().await;
    let value = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    repo(&db.pool).save(&value).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        value
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_allows_removing_owner_when_another_owner_remains() {
    let (db, clinic, _, user) = seed().await;
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(other)
        .execute(&db.pool)
        .await
        .unwrap();
    insert_membership(&db.pool, clinic, user, "active", &["owner", "secretary"]).await;
    insert_membership(&db.pool, clinic, other, "active", &["owner"]).await;
    let proposed = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    repo(&db.pool).save(&proposed).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        proposed
    );
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(other))
            .await
            .unwrap()
            .unwrap()
            .roles(),
        &[ClinicRole::Owner]
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_allows_deactivating_owner_when_another_owner_remains() {
    let (db, clinic, _, user) = seed().await;
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(other)
        .execute(&db.pool)
        .await
        .unwrap();
    insert_membership(&db.pool, clinic, user, "active", &["owner"]).await;
    insert_membership(&db.pool, clinic, other, "active", &["owner"]).await;
    let proposed = membership(clinic, user, MembershipStatus::Inactive, vec![]);
    repo(&db.pool).save(&proposed).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        proposed
    );
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(other))
            .await
            .unwrap()
            .unwrap()
            .roles(),
        &[ClinicRole::Owner]
    );
    cleanup(db).await;
}

async fn assert_last_owner_rejected(
    db: &TestDatabase,
    clinic: Uuid,
    user: Uuid,
    proposed: ClinicMembership,
    original: ClinicMembership,
) {
    let error = repo(&db.pool).save(&proposed).await.unwrap_err();
    assert!(matches!(error, ClinicPersistenceError::LastActiveOwner));
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        original
    );
    let roles: Vec<String> = sqlx::query_scalar("SELECT role::text FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2 ORDER BY role").bind(clinic).bind(user).fetch_all(&db.pool).await.unwrap();
    assert_eq!(roles, vec!["owner", "secretary"]);
}

#[tokio::test]
async fn save_rejects_removing_last_active_owner_role() {
    let (db, clinic, _, user) = seed().await;
    let original = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Secretary],
    );
    repo(&db.pool).save(&original).await.unwrap();
    assert_last_owner_rejected(
        &db,
        clinic,
        user,
        membership(
            clinic,
            user,
            MembershipStatus::Active,
            vec![ClinicRole::Secretary],
        ),
        original,
    )
    .await;
    cleanup(db).await;
}

#[tokio::test]
async fn save_rejects_deactivating_last_active_owner() {
    let (db, clinic, _, user) = seed().await;
    let original = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Secretary],
    );
    repo(&db.pool).save(&original).await.unwrap();
    assert_last_owner_rejected(
        &db,
        clinic,
        user,
        membership(clinic, user, MembershipStatus::Inactive, vec![]),
        original,
    )
    .await;
    cleanup(db).await;
}

#[tokio::test]
async fn save_allows_changing_other_roles_of_last_owner() {
    let (db, clinic, _, user) = seed().await;
    let original = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Secretary],
    );
    repo(&db.pool).save(&original).await.unwrap();
    let proposed = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Professional],
    );
    repo(&db.pool).save(&proposed).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        proposed
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_does_not_count_inactive_or_cross_clinic_memberships_as_owners() {
    let (db, clinic, other_clinic, user) = seed().await;
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(other)
        .execute(&db.pool)
        .await
        .unwrap();
    insert_membership(&db.pool, clinic, user, "active", &["owner", "secretary"]).await;
    insert_membership(&db.pool, clinic, other, "inactive", &["owner"]).await;
    insert_membership(&db.pool, other_clinic, other, "active", &["owner"]).await;
    let proposed = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    let original = membership(
        clinic,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Secretary],
    );
    let error = repo(&db.pool).save(&proposed).await.unwrap_err();
    assert!(matches!(error, ClinicPersistenceError::LastActiveOwner));
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        original
    );
    let roles: Vec<String> = sqlx::query_scalar("SELECT role::text FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2 ORDER BY role").bind(clinic).bind(user).fetch_all(&db.pool).await.unwrap();
    assert_eq!(roles, vec!["owner", "secretary"]);
    cleanup(db).await;
}

#[tokio::test]
async fn concurrent_owner_role_removals_preserve_one_active_owner() {
    let (db, clinic, _, user_a) = seed().await;
    let user_b = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(user_b)
        .execute(&db.pool)
        .await
        .unwrap();
    let original_a = membership(
        clinic,
        user_a,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Secretary],
    );
    let original_b = membership(
        clinic,
        user_b,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Professional],
    );
    repo(&db.pool).save(&original_a).await.unwrap();
    repo(&db.pool).save(&original_b).await.unwrap();
    let proposed_a = membership(
        clinic,
        user_a,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    let proposed_b = membership(
        clinic,
        user_b,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    let (control, control_pid) = control_transaction(&db, clinic).await;
    let repo_a = repo(&db.pool);
    let repo_b = repo(&db.pool);
    let task_a = tokio::spawn(async move { repo_a.save(&proposed_a).await });
    let task_b = tokio::spawn(async move { repo_b.save(&proposed_b).await });
    wait_for_blocked_writers(&db, control_pid, 2).await;
    control.commit().await.unwrap();
    let (result_a, result_b) = tokio::join!(task_a, task_b);
    let result_a = result_a.unwrap();
    let result_b = result_b.unwrap();
    assert_eq!(result_a.is_ok() as u8 + result_b.is_ok() as u8, 1);
    assert_eq!(
        matches!(result_a, Err(ClinicPersistenceError::LastActiveOwner)) as u8
            + matches!(result_b, Err(ClinicPersistenceError::LastActiveOwner)) as u8,
        1
    );
    let active_owners: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.status='active' AND r.role='owner'")
        .bind(clinic)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(active_owners, 1);
    let persisted_a = repo(&db.pool)
        .get(ClinicId::new(clinic), UserId::new(user_a))
        .await
        .unwrap()
        .unwrap();
    let persisted_b = repo(&db.pool)
        .get(ClinicId::new(clinic), UserId::new(user_b))
        .await
        .unwrap()
        .unwrap();
    if result_a.is_ok() {
        assert_eq!(
            persisted_a,
            membership(
                clinic,
                user_a,
                MembershipStatus::Active,
                vec![ClinicRole::Secretary]
            )
        );
        assert_eq!(persisted_b, original_b);
    } else {
        assert_eq!(persisted_a, original_a);
        assert_eq!(
            persisted_b,
            membership(
                clinic,
                user_b,
                MembershipStatus::Active,
                vec![ClinicRole::Professional]
            )
        );
    }
    cleanup(db).await;
}

#[tokio::test]
async fn concurrent_owner_deactivations_preserve_one_active_owner() {
    let (db, clinic, _, user_a) = seed().await;
    let user_b = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(user_b)
        .execute(&db.pool)
        .await
        .unwrap();
    let original_a = membership(
        clinic,
        user_a,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Secretary],
    );
    let original_b = membership(
        clinic,
        user_b,
        MembershipStatus::Active,
        vec![ClinicRole::Owner, ClinicRole::Professional],
    );
    repo(&db.pool).save(&original_a).await.unwrap();
    repo(&db.pool).save(&original_b).await.unwrap();
    let proposed_a = membership(clinic, user_a, MembershipStatus::Inactive, vec![]);
    let proposed_b = membership(clinic, user_b, MembershipStatus::Inactive, vec![]);
    let (control, control_pid) = control_transaction(&db, clinic).await;
    let repo_a = repo(&db.pool);
    let repo_b = repo(&db.pool);
    let task_a = tokio::spawn(async move { repo_a.save(&proposed_a).await });
    let task_b = tokio::spawn(async move { repo_b.save(&proposed_b).await });
    wait_for_blocked_writers(&db, control_pid, 2).await;
    control.commit().await.unwrap();
    let (result_a, result_b) = tokio::join!(task_a, task_b);
    let result_a = result_a.unwrap();
    let result_b = result_b.unwrap();
    assert_eq!(result_a.is_ok() as u8 + result_b.is_ok() as u8, 1);
    assert_eq!(
        matches!(result_a, Err(ClinicPersistenceError::LastActiveOwner)) as u8
            + matches!(result_b, Err(ClinicPersistenceError::LastActiveOwner)) as u8,
        1
    );
    let active_owners: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.status='active' AND r.role='owner'")
        .bind(clinic)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(active_owners, 1);
    let persisted_a = repo(&db.pool)
        .get(ClinicId::new(clinic), UserId::new(user_a))
        .await
        .unwrap()
        .unwrap();
    let persisted_b = repo(&db.pool)
        .get(ClinicId::new(clinic), UserId::new(user_b))
        .await
        .unwrap()
        .unwrap();
    if result_a.is_ok() {
        assert_eq!(
            persisted_a,
            membership(clinic, user_a, MembershipStatus::Inactive, vec![])
        );
        assert_eq!(persisted_b, original_b);
    } else {
        assert_eq!(persisted_a, original_a);
        assert_eq!(
            persisted_b,
            membership(clinic, user_b, MembershipStatus::Inactive, vec![])
        );
    }
    cleanup(db).await;
}

#[tokio::test]
async fn membership_writes_do_not_block_unrelated_clinics() {
    let (db, clinic_a, clinic_b, user) = seed().await;
    let original_a = membership(
        clinic_a,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    let original_b = membership(
        clinic_b,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    repo(&db.pool).save(&original_a).await.unwrap();
    repo(&db.pool).save(&original_b).await.unwrap();
    let (control, control_pid) = control_transaction(&db, clinic_a).await;
    let proposed_a = membership(
        clinic_a,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    let repo_a = repo(&db.pool);
    let proposed_a_for_task = proposed_a.clone();
    let task_a = tokio::spawn(async move { repo_a.save(&proposed_a_for_task).await });
    wait_for_blocked_writers(&db, control_pid, 1).await;
    let proposed_b = membership(
        clinic_b,
        user,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    timeout(Duration::from_secs(2), repo(&db.pool).save(&proposed_b))
        .await
        .expect("unrelated clinic write was blocked")
        .unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic_b), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        proposed_b
    );
    control.commit().await.unwrap();
    timeout(Duration::from_secs(2), task_a)
        .await
        .expect("clinic A writer did not complete after lock release")
        .unwrap()
        .unwrap();
    assert_eq!(
        repo(&db.pool)
            .get(ClinicId::new(clinic_a), UserId::new(user))
            .await
            .unwrap()
            .unwrap(),
        proposed_a
    );
    assert_ne!(original_a, proposed_a);
    assert_ne!(original_b, proposed_b);
    cleanup(db).await;
}
