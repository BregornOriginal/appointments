use bookflow_backend::{
    global_authority::{GlobalAdministrator, GlobalAdministratorStatus},
    global_authority_persistence::{GlobalAuthorityRepository, PostgresGlobalAuthorityRepository},
    identity::UserId,
};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::sync::oneshot;
use uuid::Uuid;

struct Database {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn database() -> Database {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let (prefix, _) = url
        .rsplit_once('/')
        .expect("database URL must contain a database");
    let name = format!("bookflow_authority_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&format!("{prefix}/postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&format!("{prefix}/{name}"))
        .await
        .unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();
    Database { pool, admin, name }
}

async fn cleanup(db: Database) {
    db.pool.close().await;
    sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", db.name))
        .execute(&db.admin)
        .await
        .unwrap();
    db.admin.close().await;
}

fn user(value: u128) -> UserId {
    UserId::new(Uuid::from_u128(value))
}
fn time(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .unwrap()
        .with_timezone(&Utc)
}

#[tokio::test]
async fn migration_creates_empty_authority_and_singleton() {
    let db = database().await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM platform_authority_coordination")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    let authorities: i64 = sqlx::query_scalar("SELECT count(*) FROM global_administrators")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(authorities, 0);
    cleanup(db).await;
}

#[tokio::test]
async fn authority_round_trip_and_user_isolation() {
    let db = database().await;
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(user(1).as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    let authority = GlobalAdministrator::active(user(1), time("2026-01-01T00:00:00Z"));
    let mut tx = db.pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO global_administrators(user_id,status,created_at) VALUES ($1,'active',$2)",
    )
    .bind(authority.user_id().as_uuid())
    .bind(authority.created_at())
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let repo = PostgresGlobalAuthorityRepository::new(db.pool.clone());
    assert_eq!(repo.get(user(1)).await.unwrap().unwrap(), authority);
    assert!(repo.get(user(2)).await.unwrap().is_none());
    cleanup(db).await;
}

#[tokio::test]
async fn singleton_lock_exists_without_authorities_and_missing_row_fails_closed() {
    let db = database().await;
    let mut tx = db.pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .fetch_one(&mut *tx).await.unwrap();
    tx.rollback().await.unwrap();
    sqlx::query("DELETE FROM platform_authority_coordination")
        .execute(&db.pool)
        .await
        .unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    assert!(sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .fetch_optional(&mut *tx).await.unwrap().is_none());
    tx.rollback().await.unwrap();
    cleanup(db).await;
}

#[tokio::test]
async fn second_transaction_waits_for_coordination_lock_and_reads_fresh_state() {
    let db = database().await;
    let waiting_pool = db.pool.clone();
    let mut first = db.pool.begin().await.unwrap();
    let first_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *first)
        .await
        .unwrap();
    sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .fetch_one(&mut *first).await.unwrap();
    let (pid_sender, pid_receiver) = oneshot::channel();
    let handle = tokio::spawn(async move {
        let mut second = waiting_pool.begin().await.unwrap();
        let second_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *second)
            .await
            .unwrap();
        pid_sender.send(second_pid).unwrap();
        sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
            .fetch_one(&mut *second).await.unwrap();
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM global_administrators WHERE status='active'")
                .fetch_one(&mut *second)
                .await
                .unwrap();
        second.rollback().await.unwrap();
        count
    });
    let second_pid = tokio::time::timeout(std::time::Duration::from_secs(2), pid_receiver)
        .await
        .unwrap()
        .unwrap();
    let blocked = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let row: Option<(String, Vec<i32>)> = sqlx::query_as(
                "SELECT wait_event_type::text, pg_blocking_pids($1)
                 FROM pg_stat_activity WHERE pid=$1 AND wait_event_type IS NOT NULL",
            )
            .bind(second_pid)
            .fetch_optional(&db.pool)
            .await
            .unwrap();
            if row
                .as_ref()
                .is_some_and(|(_, blockers)| blockers.contains(&first_pid))
            {
                break true;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(blocked);
    first.commit().await.unwrap();
    assert_eq!(
        tokio::time::timeout(std::time::Duration::from_secs(2), handle)
            .await
            .unwrap()
            .unwrap(),
        0
    );
    cleanup(db).await;
}

#[tokio::test]
async fn inactive_authority_round_trip_preserves_creation_timestamp() {
    let db = database().await;
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(user(3).as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    let authority = GlobalAdministrator::rehydrate(
        user(3),
        GlobalAdministratorStatus::Inactive,
        time("2026-01-01T00:00:00Z"),
        Some(time("2026-01-02T00:00:00Z")),
    )
    .unwrap();
    let mut tx = db.pool.begin().await.unwrap();
    sqlx::query("INSERT INTO global_administrators(user_id,status,created_at,revoked_at) VALUES ($1,'inactive',$2,$3)")
        .bind(authority.user_id().as_uuid()).bind(authority.created_at()).bind(authority.revoked_at()).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    let loaded = PostgresGlobalAuthorityRepository::new(db.pool.clone())
        .get(user(3))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.created_at(), time("2026-01-01T00:00:00Z"));
    assert!(!loaded.is_active());
    cleanup(db).await;
}

#[tokio::test]
async fn creation_uses_database_generated_timestamp() {
    let db = database().await;
    let id = user(9).as_uuid();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    let before: DateTime<Utc> = sqlx::query_scalar("SELECT now()")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO global_administrators (user_id,status) VALUES ($1,'active')")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    let created: DateTime<Utc> =
        sqlx::query_scalar("SELECT created_at FROM global_administrators WHERE user_id=$1")
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let after: DateTime<Utc> = sqlx::query_scalar("SELECT now()")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(created >= before && created <= after);
    cleanup(db).await;
}

#[tokio::test]
async fn database_constraints_reject_invalid_authority_states_and_user_deletion() {
    let db = database().await;
    let id = user(8).as_uuid();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(sqlx::query("INSERT INTO global_administrators (user_id,status,revoked_at) VALUES ($1,'active',now())")
        .bind(id).execute(&db.pool).await.is_err());
    assert!(sqlx::query("INSERT INTO global_administrators (user_id,status,revoked_at) VALUES ($1,'inactive','2020-01-01')")
        .bind(id).execute(&db.pool).await.is_err());
    sqlx::query("INSERT INTO global_administrators (user_id,status) VALUES ($1,'active')")
        .bind(id)
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(
        sqlx::query("INSERT INTO global_administrators (user_id,status) VALUES ($1,'active')")
            .bind(id)
            .execute(&db.pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM users WHERE id=$1")
            .bind(id)
            .execute(&db.pool)
            .await
            .is_err()
    );
    cleanup(db).await;
}
