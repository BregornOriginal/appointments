use bookflow_backend::{
    global_authority_application::{
        GlobalAuthorityApplicationError, GlobalAuthorityApplicationService,
    },
    identity::UserId,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let name = format!("bookflow_lifecycle_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .connect(&format!("{prefix}/postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&format!("{prefix}/{name}"))
        .await
        .unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();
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

async fn user(pool: &PgPool, id: u128, linked: bool) -> UserId {
    let id = Uuid::from_u128(id);
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,$2)")
        .bind(id)
        .bind(linked.then_some(format!("legacy-{id}")))
        .execute(pool)
        .await
        .unwrap();
    if linked {
        sqlx::query(
            "INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ('issuer.test',$1,$2)",
        )
        .bind(format!("subject-{id}"))
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    }
    UserId::new(id)
}

async fn audit_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM global_authority_audit")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn wait_for_lifecycle_waiters(pool: &PgPool, expected: i64, control_pid: i32) {
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE '%platform_authority_coordination%' AND $1 = ANY(pg_blocking_pids(pid))")
                .bind(control_pid).fetch_one(pool).await.unwrap();
            if count >= expected { return; }
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
}

async fn hold_coordination(pool: &PgPool) -> (sqlx::Transaction<'_, sqlx::Postgres>, i32) {
    let mut tx = pool.begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .fetch_one(&mut *tx).await.unwrap();
    (tx, pid)
}

#[tokio::test]
async fn grant_reactivate_revoke_and_noops_are_atomic_and_audited() {
    let db = db().await;
    let first = user(&db.pool, 1, true).await;
    let second = user(&db.pool, 2, true).await;
    let service = GlobalAuthorityApplicationService::new(db.pool.clone());
    assert!(service.grant(first, "operator-a").await.unwrap().is_some());
    assert_eq!(audit_count(&db.pool).await, 1);
    assert!(service.grant(first, "operator-a").await.unwrap().is_none());
    assert_eq!(audit_count(&db.pool).await, 1);
    assert!(matches!(
        service.revoke(first, "operator-a").await,
        Err(GlobalAuthorityApplicationError::LastAdministrator)
    ));
    assert_eq!(audit_count(&db.pool).await, 1);
    assert!(service.grant(second, "operator-a").await.unwrap().is_some());
    assert!(service.revoke(first, "operator-a").await.unwrap().is_some());
    assert_eq!(audit_count(&db.pool).await, 3);
    assert!(service.revoke(first, "operator-a").await.unwrap().is_none());
    assert_eq!(audit_count(&db.pool).await, 3);
    assert!(service.grant(first, "operator-a").await.unwrap().is_some());
    assert_eq!(audit_count(&db.pool).await, 4);
    cleanup(db).await;
}

#[tokio::test]
async fn grant_requires_existing_linked_user_and_revoke_missing_is_noop() {
    let db = db().await;
    let unlinked = user(&db.pool, 3, false).await;
    let service = GlobalAuthorityApplicationService::new(db.pool.clone());
    assert!(matches!(
        service.grant(unlinked, "operator-a").await,
        Err(GlobalAuthorityApplicationError::UserNotLinked)
    ));
    assert_eq!(audit_count(&db.pool).await, 0);
    assert!(
        service
            .revoke(UserId::new(Uuid::from_u128(99)), "operator-a")
            .await
            .unwrap()
            .is_none()
    );
    cleanup(db).await;
}

#[tokio::test]
async fn authoritative_identity_eligibility_distinguishes_all_fixture_states() {
    let db = db().await;
    let mapped = user(&db.pool, 10, true).await;
    sqlx::query("UPDATE users SET external_subject=NULL WHERE id=$1")
        .bind(mapped.as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    let legacy = user(&db.pool, 11, false).await;
    sqlx::query("UPDATE users SET external_subject='legacy-only' WHERE id=$1")
        .bind(legacy.as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    let unlinked = user(&db.pool, 12, false).await;
    let missing = UserId::new(Uuid::from_u128(13));
    let multiple = user(&db.pool, 14, true).await;
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ('issuer.two','subject-two',$1)").bind(multiple.as_uuid()).execute(&db.pool).await.unwrap();
    let service = GlobalAuthorityApplicationService::new(db.pool.clone());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM user_auth_identities WHERE user_id=$1")
            .bind(mapped.as_uuid())
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        1
    );
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT external_subject IS NULL FROM users WHERE id=$1")
            .bind(mapped.as_uuid())
            .fetch_one(&db.pool)
            .await
            .unwrap()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM user_auth_identities WHERE user_id=$1")
            .bind(multiple.as_uuid())
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        2
    );
    assert!(service.grant(mapped, "operator").await.unwrap().is_some());
    assert!(matches!(
        service.grant(legacy, "operator").await,
        Err(GlobalAuthorityApplicationError::UserNotLinked)
    ));
    assert!(matches!(
        service.grant(unlinked, "operator").await,
        Err(GlobalAuthorityApplicationError::UserNotLinked)
    ));
    assert!(matches!(
        service.grant(missing, "operator").await,
        Err(GlobalAuthorityApplicationError::UserNotFound)
    ));
    assert!(service.grant(multiple, "operator").await.unwrap().is_some());
    assert_eq!(audit_count(&db.pool).await, 2);
    cleanup(db).await;
}

#[tokio::test]
async fn existing_administrator_can_be_revoked_after_mapping_removal() {
    let db = db().await;
    let removed_mapping = user(&db.pool, 15, true).await;
    let remaining = user(&db.pool, 16, true).await;
    let service = GlobalAuthorityApplicationService::new(db.pool.clone());
    service.grant(removed_mapping, "operator").await.unwrap();
    service.grant(remaining, "operator").await.unwrap();
    sqlx::query("DELETE FROM user_auth_identities WHERE user_id=$1")
        .bind(removed_mapping.as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(
        service
            .revoke(removed_mapping, "operator")
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(audit_count(&db.pool).await, 3);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_administrators WHERE user_id=$1 AND status='inactive'"
        )
        .bind(removed_mapping.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_administrators WHERE user_id=$1 AND status='active'"
        )
        .bind(remaining.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        1
    );
    cleanup(db).await;
}

#[tokio::test]
async fn concurrent_grants_same_user_create_one_authority_and_one_audit() {
    let db = db().await;
    let target = user(&db.pool, 20, true).await;
    let service = GlobalAuthorityApplicationService::new(db.pool.clone());
    let (control, control_pid) = hold_coordination(&db.pool).await;
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.grant(target, "operator-a").await }
    });
    let second = tokio::spawn({
        let service = service.clone();
        async move { service.grant(target, "operator-b").await }
    });
    wait_for_lifecycle_waiters(&db.pool, 1, control_pid).await;
    drop(control);
    let (a, b) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(first, second)
    })
    .await
    .unwrap();
    let results = [a.unwrap(), b.unwrap()];
    assert_eq!(
        results.iter().filter(|r| matches!(r, Ok(Some(_)))).count(),
        1
    );
    assert_eq!(results.iter().filter(|r| matches!(r, Ok(None))).count(), 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_administrators WHERE user_id=$1 AND status='active'"
        )
        .bind(target.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(audit_count(&db.pool).await, 1);
    cleanup(db).await;
}

#[tokio::test]
async fn concurrent_grants_distinct_users_create_two_authorities_and_two_audits() {
    let db = db().await;
    let first_user = user(&db.pool, 21, true).await;
    let second_user = user(&db.pool, 22, true).await;
    let service = GlobalAuthorityApplicationService::new(db.pool.clone());
    let (control, control_pid) = hold_coordination(&db.pool).await;
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.grant(first_user, "operator-a").await }
    });
    let second = tokio::spawn({
        let service = service.clone();
        async move { service.grant(second_user, "operator-b").await }
    });
    wait_for_lifecycle_waiters(&db.pool, 1, control_pid).await;
    drop(control);
    let (first, second) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(first, second)
    })
    .await
    .unwrap();
    assert!(first.unwrap().unwrap().is_some());
    assert!(second.unwrap().unwrap().is_some());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_administrators WHERE status='active'"
        )
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        2
    );
    assert_eq!(audit_count(&db.pool).await, 2);
    cleanup(db).await;
}

#[tokio::test]
async fn concurrent_revocations_preserve_last_active_administrator() {
    let db = db().await;
    let first_user = user(&db.pool, 23, true).await;
    let second_user = user(&db.pool, 24, true).await;
    let service = GlobalAuthorityApplicationService::new(db.pool.clone());
    service.grant(first_user, "operator").await.unwrap();
    service.grant(second_user, "operator").await.unwrap();
    let before = audit_count(&db.pool).await;
    let (control, control_pid) = hold_coordination(&db.pool).await;
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.revoke(first_user, "operator").await }
    });
    let second = tokio::spawn({
        let service = service.clone();
        async move { service.revoke(second_user, "operator").await }
    });
    wait_for_lifecycle_waiters(&db.pool, 1, control_pid).await;
    drop(control);
    let (a, b) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(first, second)
    })
    .await
    .unwrap();
    let results = [a.unwrap(), b.unwrap()];
    assert_eq!(
        results.iter().filter(|r| matches!(r, Ok(Some(_)))).count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(GlobalAuthorityApplicationError::LastAdministrator)))
            .count(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_administrators WHERE status='active'"
        )
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(audit_count(&db.pool).await, before + 1);
    cleanup(db).await;
}

#[tokio::test]
async fn audit_failure_rolls_back_authority_change() {
    let db = db().await;
    let target = user(&db.pool, 4, true).await;
    sqlx::query("CREATE FUNCTION fail_authority_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION USING ERRCODE='23514', CONSTRAINT='audit_failure_constraint', MESSAGE='audit failure'; END; $$;").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_audit BEFORE INSERT ON global_authority_audit FOR EACH ROW EXECUTE FUNCTION fail_authority_audit();").execute(&db.pool).await.unwrap();
    let service = GlobalAuthorityApplicationService::new(db.pool.clone());
    assert!(matches!(
        service.grant(target, "operator-a").await,
        Err(GlobalAuthorityApplicationError::Persistence(bookflow_backend::global_authority_persistence::GlobalAuthorityPersistenceError::Constraint(error))) if error.as_database_error().and_then(|e| e.code()).as_deref() == Some("23514") && error.as_database_error().and_then(|e| e.constraint()) == Some("audit_failure_constraint")
    ));
    let authorities: i64 = sqlx::query_scalar("SELECT count(*) FROM global_administrators")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(authorities, 0);
    sqlx::query("DROP TRIGGER fail_audit ON global_authority_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_authority_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(service.grant(target, "operator-a").await.unwrap().is_some());
    cleanup(db).await;
}
