use std::sync::Arc;

use bookflow_backend::{
    clinic::{ClinicId, ClinicMembership, ClinicRole, MembershipStatus},
    clinic_application::{ClinicApplicationError, ClinicApplicationService},
    clinic_authorization::{Permission, authorize_permission},
    clinic_persistence::{
        ClinicMembershipRepository, PostgresClinicMembershipRepository, PostgresClinicRepository,
        PostgresGuardedMembershipMutationAdapter,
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

struct Fixture {
    db: TestDatabase,
    clinic: Uuid,
    other_clinic: Uuid,
    owner: Uuid,
    secretary: Uuid,
    professional: Uuid,
    target: Uuid,
    other_target: Uuid,
}

async fn database() -> TestDatabase {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_guarded_{}", Uuid::new_v4().simple());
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
        .max_connections(6)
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

async fn insert_membership(pool: &PgPool, clinic: Uuid, user: Uuid, status: &str, roles: &[&str]) {
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,status) VALUES ($1,$2,$3::clinic_membership_status)")
        .bind(clinic).bind(user).bind(status).execute(pool).await.unwrap();
    for role in roles {
        sqlx::query("INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,$3::clinic_membership_role)")
            .bind(clinic).bind(user).bind(role).execute(pool).await.unwrap();
    }
}

async fn fixture() -> Fixture {
    let db = database().await;
    let ids = [
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    ];
    for id in ids {
        sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
            .bind(id)
            .execute(&db.pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO clinics (id,slug,name,timezone) VALUES ($1,$2,$3,'UTC'),($4,$5,$6,'UTC')",
    )
    .bind(ids[0])
    .bind(format!("guarded-{}", ids[0]))
    .bind("Guarded Clinic")
    .bind(ids[1])
    .bind(format!("other-{}", ids[1]))
    .bind("Other Clinic")
    .execute(&db.pool)
    .await
    .unwrap();
    insert_membership(&db.pool, ids[0], ids[2], "active", &["owner"]).await;
    insert_membership(&db.pool, ids[0], ids[3], "active", &["secretary"]).await;
    insert_membership(&db.pool, ids[0], ids[4], "active", &["professional"]).await;
    Fixture {
        db,
        clinic: ids[0],
        other_clinic: ids[1],
        owner: ids[2],
        secretary: ids[3],
        professional: ids[4],
        target: ids[5],
        other_target: ids[6],
    }
}

fn service(db: &TestDatabase) -> ClinicApplicationService {
    let clinics = Arc::new(PostgresClinicRepository::new(db.pool.clone()));
    let memberships = Arc::new(PostgresClinicMembershipRepository::new(db.pool.clone()));
    let guarded = Arc::new(PostgresGuardedMembershipMutationAdapter::new(
        db.pool.clone(),
    ));
    ClinicApplicationService::new(clinics, memberships, guarded)
}

fn membership(
    clinic: Uuid,
    user: Uuid,
    status: MembershipStatus,
    roles: Vec<ClinicRole>,
) -> ClinicMembership {
    ClinicMembership::new(ClinicId::new(clinic), UserId::new(user), roles, status).unwrap()
}

async fn persisted(db: &TestDatabase, clinic: Uuid, user: Uuid) -> Option<ClinicMembership> {
    PostgresClinicMembershipRepository::new(db.pool.clone())
        .get(ClinicId::new(clinic), UserId::new(user))
        .await
        .unwrap()
}

async fn assert_state(db: &TestDatabase, expected: &ClinicMembership) {
    assert_eq!(
        persisted(
            db,
            expected.clinic_id().as_uuid(),
            expected.user_id().as_uuid()
        )
        .await
        .as_ref(),
        Some(expected)
    );
}

async fn membership_rows(db: &TestDatabase, clinic: Uuid) -> Vec<(Uuid, String, Vec<String>)> {
    sqlx::query_as("SELECT m.user_id, m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text) FILTER (WHERE r.role IS NOT NULL), ARRAY[]::text[]) FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 GROUP BY m.user_id,m.status ORDER BY m.user_id")
        .bind(clinic).fetch_all(&db.pool).await.unwrap()
}

async fn provenance_rows(
    db: &TestDatabase,
    clinic: Uuid,
    user: Uuid,
) -> Vec<(Uuid, Uuid, String, String, chrono::DateTime<chrono::Utc>)> {
    sqlx::query_as("SELECT clinic_id, user_id, legacy_role, source_migration, migrated_at FROM clinic_membership_legacy_roles WHERE clinic_id=$1 AND user_id=$2 ORDER BY legacy_role")
        .bind(clinic).bind(user).fetch_all(&db.pool).await.unwrap()
}

async fn install_role_failure_trigger(db: &TestDatabase) {
    sqlx::query("CREATE FUNCTION test_guarded_role_insert_failure() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF (SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=NEW.clinic_id AND user_id=NEW.user_id) >= 1 THEN RAISE EXCEPTION 'guarded test role insertion failure' USING ERRCODE='23514', CONSTRAINT='test_guarded_role_insert_failure'; END IF; RETURN NEW; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER test_guarded_role_insert_failure BEFORE INSERT ON clinic_membership_roles FOR EACH ROW EXECUTE FUNCTION test_guarded_role_insert_failure()").execute(&db.pool).await.unwrap();
}

async fn remove_role_failure_trigger(db: &TestDatabase) {
    sqlx::query("DROP TRIGGER test_guarded_role_insert_failure ON clinic_membership_roles")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION test_guarded_role_insert_failure()")
        .execute(&db.pool)
        .await
        .unwrap();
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

async fn wait_for_guarded_lock_wait(db: &TestDatabase, control_pid: i32) {
    timeout(Duration::from_secs(5), async {
        loop {
            let blocked: i64 = sqlx::query_scalar("WITH RECURSIVE wait_chain AS (SELECT a.pid AS waiter, unnest(pg_blocking_pids(a.pid)) AS blocker FROM pg_stat_activity a WHERE a.datname=$1 AND a.state='active' AND a.query LIKE '%FROM clinics WHERE id%' AND a.query LIKE '%FOR UPDATE%' UNION SELECT w.waiter, unnest(pg_blocking_pids(w.blocker)) FROM wait_chain w) SELECT count(*) FROM wait_chain WHERE blocker=$2")
                .bind(&db.name)
                .bind(control_pid)
                .fetch_one(&db.admin)
                .await
                .unwrap();
            if blocked >= 1 {
                return;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("guarded mutation did not wait for clinic lock");
}

async fn run_guarded(
    pool: PgPool,
    actor: Uuid,
    proposal: ClinicMembership,
) -> Result<ClinicMembership, ClinicApplicationError> {
    service_for_pool(pool)
        .change_membership(UserId::new(actor), proposal)
        .await
}

fn service_for_pool(pool: PgPool) -> ClinicApplicationService {
    let clinics = Arc::new(PostgresClinicRepository::new(pool.clone()));
    let memberships = Arc::new(PostgresClinicMembershipRepository::new(pool.clone()));
    let guarded = Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool));
    ClinicApplicationService::new(clinics, memberships, guarded)
}

#[tokio::test]
async fn owner_can_create_non_owner_membership() {
    let f = fixture().await;
    let target = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    let result = service(&f.db)
        .change_membership(UserId::new(f.owner), target.clone())
        .await
        .unwrap();
    assert_eq!(result, target);
    assert_state(&f.db, &target).await;
    assert!(persisted(&f.db, f.clinic, f.other_target).await.is_none());
    cleanup(f.db).await;
}

#[tokio::test]
async fn owner_can_replace_non_owner_roles() {
    let f = fixture().await;
    insert_membership(
        &f.db.pool,
        f.clinic,
        f.target,
        "active",
        &["secretary", "professional"],
    )
    .await;
    let target = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    let result = service(&f.db)
        .change_membership(UserId::new(f.owner), target.clone())
        .await
        .unwrap();
    assert_eq!(result, target);
    assert_state(&f.db, &target).await;
    cleanup(f.db).await;
}

#[tokio::test]
async fn owner_can_deactivate_non_owner_membership() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.clinic, f.target, "active", &["secretary"]).await;
    let target = membership(f.clinic, f.target, MembershipStatus::Inactive, vec![]);
    service(&f.db)
        .change_membership(UserId::new(f.owner), target.clone())
        .await
        .unwrap();
    assert_state(&f.db, &target).await;
    cleanup(f.db).await;
}

#[tokio::test]
async fn owner_can_explicitly_reactivate_non_owner_membership() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.clinic, f.target, "active", &["secretary"]).await;
    let inactive = membership(f.clinic, f.target, MembershipStatus::Inactive, vec![]);
    service(&f.db)
        .change_membership(UserId::new(f.owner), inactive.clone())
        .await
        .unwrap();
    assert_state(&f.db, &inactive).await;
    let active = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    let result = service(&f.db)
        .change_membership(UserId::new(f.owner), active.clone())
        .await
        .unwrap();
    assert_eq!(result, active);
    assert_state(&f.db, &active).await;
    cleanup(f.db).await;
}

async fn rejected(
    f: &Fixture,
    actor: Uuid,
    proposal: ClinicMembership,
    expected: ClinicApplicationError,
) {
    let before = persisted(
        &f.db,
        proposal.clinic_id().as_uuid(),
        proposal.user_id().as_uuid(),
    )
    .await;
    let result = service(&f.db)
        .change_membership(UserId::new(actor), proposal.clone())
        .await;
    let actual = result.unwrap_err();
    match expected {
        ClinicApplicationError::NotFound => {
            assert!(matches!(actual, ClinicApplicationError::NotFound))
        }
        ClinicApplicationError::Forbidden => {
            assert!(matches!(actual, ClinicApplicationError::Forbidden))
        }
        other => panic!("unexpected test expectation: {other:?}"),
    }
    assert_eq!(
        persisted(
            &f.db,
            proposal.clinic_id().as_uuid(),
            proposal.user_id().as_uuid()
        )
        .await,
        before
    );
}

#[tokio::test]
async fn secretary_cannot_change_membership() {
    let f = fixture().await;
    let p = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    rejected(&f, f.secretary, p, ClinicApplicationError::Forbidden).await;
    cleanup(f.db).await;
}
#[tokio::test]
async fn professional_cannot_change_membership() {
    let f = fixture().await;
    let p = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    rejected(&f, f.professional, p, ClinicApplicationError::Forbidden).await;
    cleanup(f.db).await;
}
#[tokio::test]
async fn missing_actor_membership_returns_not_found() {
    let f = fixture().await;
    let p = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    rejected(&f, Uuid::new_v4(), p, ClinicApplicationError::NotFound).await;
    cleanup(f.db).await;
}
#[tokio::test]
async fn inactive_actor_membership_returns_not_found() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.clinic, f.target, "inactive", &[]).await;
    let p = membership(
        f.clinic,
        f.other_target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    rejected(&f, f.target, p, ClinicApplicationError::NotFound).await;
    cleanup(f.db).await;
}
#[tokio::test]
async fn cross_clinic_actor_returns_not_found() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.other_clinic, f.target, "active", &["owner"]).await;
    let p = membership(
        f.clinic,
        f.other_target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    rejected(&f, f.target, p, ClinicApplicationError::NotFound).await;
    cleanup(f.db).await;
}
#[tokio::test]
async fn missing_clinic_returns_not_found() {
    let f = fixture().await;
    let missing = Uuid::new_v4();
    let p = membership(
        missing,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    rejected(&f, f.owner, p, ClinicApplicationError::NotFound).await;
    cleanup(f.db).await;
}
#[tokio::test]
async fn owner_cannot_modify_own_membership() {
    let f = fixture().await;
    let p = membership(
        f.clinic,
        f.owner,
        MembershipStatus::Active,
        vec![ClinicRole::Owner],
    );
    rejected(&f, f.owner, p, ClinicApplicationError::Forbidden).await;
    cleanup(f.db).await;
}
#[tokio::test]
async fn owner_cannot_assign_owner_role() {
    let f = fixture().await;
    let p = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Owner],
    );
    rejected(&f, f.owner, p, ClinicApplicationError::Forbidden).await;
    cleanup(f.db).await;
}
#[tokio::test]
async fn owner_cannot_modify_another_owner() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.clinic, f.target, "active", &["owner"]).await;
    let p = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    rejected(&f, f.owner, p, ClinicApplicationError::Forbidden).await;
    cleanup(f.db).await;
}

#[tokio::test]
async fn historical_provenance_without_membership_grants_no_authority() {
    let f = fixture().await;
    sqlx::query("INSERT INTO clinic_membership_legacy_roles (clinic_id,user_id,legacy_role,source_migration) VALUES ($1,$2,'admin','0001_initial')").bind(f.clinic).bind(f.target).execute(&f.db.pool).await.unwrap();
    let p = membership(
        f.clinic,
        f.other_target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    rejected(&f, f.target, p, ClinicApplicationError::NotFound).await;
    assert!(persisted(&f.db, f.clinic, f.target).await.is_none());
    cleanup(f.db).await;
}

#[tokio::test]
async fn secretary_cannot_authorize_unchanged_membership() {
    let f = fixture().await;
    let current = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    insert_membership(&f.db.pool, f.clinic, f.target, "active", &["secretary"]).await;
    rejected(&f, f.secretary, current, ClinicApplicationError::Forbidden).await;
    cleanup(f.db).await;
}

#[tokio::test]
async fn secretary_cannot_distinguish_owner_and_non_owner_targets() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.clinic, f.target, "active", &["owner"]).await;
    insert_membership(
        &f.db.pool,
        f.clinic,
        f.other_target,
        "active",
        &["professional"],
    )
    .await;
    let before = membership_rows(&f.db, f.clinic).await;
    let missing_membership = Uuid::new_v4();
    let nonexistent_user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,external_subject) VALUES ($1,NULL)")
        .bind(missing_membership)
        .execute(&f.db.pool)
        .await
        .unwrap();
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM users WHERE id=$1)")
            .bind(missing_membership)
            .fetch_one(&f.db.pool)
            .await
            .unwrap()
    );
    assert!(
        !sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM users WHERE id=$1)")
            .bind(nonexistent_user)
            .fetch_one(&f.db.pool)
            .await
            .unwrap()
    );
    for user in [
        f.target,
        f.other_target,
        missing_membership,
        nonexistent_user,
    ] {
        let proposal = membership(
            f.clinic,
            user,
            MembershipStatus::Active,
            vec![ClinicRole::Secretary],
        );
        let error = service(&f.db)
            .change_membership(UserId::new(f.secretary), proposal)
            .await
            .unwrap_err();
        assert!(matches!(error, ClinicApplicationError::Forbidden));
        assert_eq!(error.to_string(), "operation forbidden");
    }
    assert_eq!(membership_rows(&f.db, f.clinic).await, before);
    cleanup(f.db).await;
}

#[tokio::test]
async fn concurrent_actor_revocation_prevents_guarded_mutation() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.clinic, f.other_target, "active", &["owner"]).await;
    insert_membership(&f.db.pool, f.clinic, f.target, "active", &["secretary"]).await;
    let actor = UserId::new(f.owner);
    let target_before = persisted(&f.db, f.clinic, f.target).await.unwrap();
    let unrelated_before = membership_rows(&f.db, f.clinic).await;
    let authorized = authorize_permission(
        actor,
        ClinicId::new(f.clinic),
        persisted(&f.db, f.clinic, f.owner).await.as_ref(),
        Permission::ManageMemberships,
    );
    assert!(authorized.is_ok());
    let proposal = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    let (mut control, control_pid) = control_transaction(&f.db, f.clinic).await;
    let task = tokio::spawn(run_guarded(f.db.pool.clone(), f.owner, proposal));
    wait_for_guarded_lock_wait(&f.db, control_pid).await;
    sqlx::query("DELETE FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2")
        .bind(f.clinic)
        .bind(f.owner)
        .execute(&mut *control)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,'secretary'::clinic_membership_role)")
        .bind(f.clinic).bind(f.owner).execute(&mut *control).await.unwrap();
    control.commit().await.unwrap();
    let result = timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap();
    let error = result.unwrap_err();
    assert!(matches!(error, ClinicApplicationError::Forbidden));
    assert_eq!(error.to_string(), "operation forbidden");
    assert_eq!(
        persisted(&f.db, f.clinic, f.target).await.unwrap(),
        target_before
    );
    assert_eq!(
        persisted(&f.db, f.clinic, f.owner).await.unwrap().roles(),
        &[ClinicRole::Secretary]
    );
    let owners: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.status='active' AND r.role='owner'")
        .bind(f.clinic).fetch_one(&f.db.pool).await.unwrap();
    assert_eq!(owners, 1);
    let after = membership_rows(&f.db, f.clinic).await;
    assert_eq!(
        after
            .iter()
            .filter(|row| row.0 != f.owner)
            .cloned()
            .collect::<Vec<_>>(),
        unrelated_before
            .iter()
            .filter(|row| row.0 != f.owner)
            .cloned()
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        after.iter().find(|row| row.0 == f.owner).unwrap().2,
        vec!["secretary"]
    );
    cleanup(f.db).await;
}

#[tokio::test]
async fn concurrent_target_promotion_prevents_guarded_mutation() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.clinic, f.target, "active", &["secretary"]).await;
    let target_before = persisted(&f.db, f.clinic, f.target).await.unwrap();
    let unrelated_before = membership_rows(&f.db, f.clinic).await;
    let proposal = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Professional],
    );
    let (mut control, control_pid) = control_transaction(&f.db, f.clinic).await;
    let task = tokio::spawn(run_guarded(f.db.pool.clone(), f.owner, proposal));
    wait_for_guarded_lock_wait(&f.db, control_pid).await;
    sqlx::query("DELETE FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2")
        .bind(f.clinic)
        .bind(f.target)
        .execute(&mut *control)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,'owner'::clinic_membership_role)")
        .bind(f.clinic).bind(f.target).execute(&mut *control).await.unwrap();
    control.commit().await.unwrap();
    let result = timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap();
    let error = result.unwrap_err();
    assert!(matches!(error, ClinicApplicationError::Forbidden));
    assert_eq!(error.to_string(), "operation forbidden");
    let promoted = persisted(&f.db, f.clinic, f.target).await.unwrap();
    assert_eq!(promoted.roles(), &[ClinicRole::Owner]);
    assert_eq!(
        persisted(&f.db, f.clinic, f.owner).await.unwrap().roles(),
        &[ClinicRole::Owner]
    );
    let owners: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.status='active' AND r.role='owner'")
        .bind(f.clinic).fetch_one(&f.db.pool).await.unwrap();
    assert_eq!(owners, 2);
    assert_eq!(target_before.status(), MembershipStatus::Active);
    assert_eq!(
        membership_rows(&f.db, f.clinic)
            .await
            .iter()
            .filter(|row| row.0 != f.target && row.0 != f.owner)
            .cloned()
            .collect::<Vec<_>>(),
        unrelated_before
            .iter()
            .filter(|row| row.0 != f.target && row.0 != f.owner)
            .cloned()
            .collect::<Vec<_>>()
    );
    cleanup(f.db).await;
}

#[tokio::test]
async fn unauthorized_actor_cannot_distinguish_absent_and_existing_clinics() {
    let f = fixture().await;
    let before = membership_rows(&f.db, f.clinic).await;
    let existing = membership(
        f.clinic,
        f.other_target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    let absent = membership(
        Uuid::new_v4(),
        f.other_target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    let first = service(&f.db)
        .change_membership(UserId::new(f.target), existing)
        .await
        .unwrap_err();
    let second = service(&f.db)
        .change_membership(UserId::new(f.target), absent)
        .await
        .unwrap_err();
    assert!(matches!(first, ClinicApplicationError::NotFound));
    assert!(matches!(second, ClinicApplicationError::NotFound));
    assert_eq!(first.to_string(), second.to_string());
    assert_eq!(membership_rows(&f.db, f.clinic).await, before);
    cleanup(f.db).await;
}

#[tokio::test]
async fn unauthorized_actor_does_not_read_corrupt_target_membership() {
    let f = fixture().await;
    sqlx::query(
        "INSERT INTO clinic_memberships (clinic_id,user_id,status) VALUES ($1,$2,'active')",
    )
    .bind(f.clinic)
    .bind(f.target)
    .execute(&f.db.pool)
    .await
    .unwrap();
    let hydration = PostgresClinicMembershipRepository::new(f.db.pool.clone())
        .get(ClinicId::new(f.clinic), UserId::new(f.target))
        .await;
    assert!(matches!(
        hydration,
        Err(bookflow_backend::clinic_persistence::ClinicPersistenceError::Integrity(_))
    ));
    let before = membership_rows(&f.db, f.clinic).await;
    let proposal = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary],
    );
    let error = service(&f.db)
        .change_membership(UserId::new(f.secretary), proposal)
        .await
        .unwrap_err();
    assert!(matches!(error, ClinicApplicationError::Forbidden));
    assert_eq!(membership_rows(&f.db, f.clinic).await, before);
    cleanup(f.db).await;
}

#[tokio::test]
async fn guarded_mutation_rolls_back_on_role_insert_failure() {
    let f = fixture().await;
    insert_membership(&f.db.pool, f.clinic, f.target, "active", &["secretary"]).await;
    insert_membership(
        &f.db.pool,
        f.clinic,
        f.other_target,
        "active",
        &["professional"],
    )
    .await;
    sqlx::query("INSERT INTO clinic_membership_legacy_roles (clinic_id,user_id,legacy_role,source_migration) VALUES ($1,$2,'admin','0001_initial')").bind(f.clinic).bind(f.target).execute(&f.db.pool).await.unwrap();
    let before_memberships = membership_rows(&f.db, f.clinic).await;
    let before_provenance = provenance_rows(&f.db, f.clinic, f.target).await;
    let proposal = membership(
        f.clinic,
        f.target,
        MembershipStatus::Active,
        vec![ClinicRole::Secretary, ClinicRole::Professional],
    );
    install_role_failure_trigger(&f.db).await;
    let error = service(&f.db)
        .change_membership(UserId::new(f.owner), proposal.clone())
        .await
        .unwrap_err();
    let persistence = match error {
        ClinicApplicationError::Persistence(error) => error,
        other => panic!("unexpected application error: {other:?}"),
    };
    match &persistence {
        bookflow_backend::clinic_persistence::ClinicPersistenceError::ConstraintViolation {
            source,
            constraint,
        } => {
            assert_eq!(
                constraint.as_deref(),
                Some("test_guarded_role_insert_failure")
            );
            assert_eq!(
                source.as_database_error().and_then(|e| e.code()).as_deref(),
                Some("23514")
            );
        }
        other => panic!("unexpected persistence error: {other:?}"),
    }
    let public = ClinicApplicationError::Persistence(persistence);
    assert_eq!(public.to_string(), "persistence failure");
    assert!(!public.to_string().contains("23514"));
    assert_eq!(membership_rows(&f.db, f.clinic).await, before_memberships);
    assert_eq!(
        provenance_rows(&f.db, f.clinic, f.target).await,
        before_provenance
    );
    remove_role_failure_trigger(&f.db).await;
    let result = service(&f.db)
        .change_membership(UserId::new(f.owner), proposal.clone())
        .await
        .unwrap();
    assert_eq!(result, proposal);
    assert_state(&f.db, &proposal).await;
    cleanup(f.db).await;
}
