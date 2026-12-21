use std::time::{Duration, Instant};

use bookflow_backend::{
    clinic::{ClinicId, ClinicMembership, MembershipStatus, ProfessionalId},
    clinic_application::GuardedMembershipMutationPort,
    clinic_persistence::PostgresGuardedMembershipMutationAdapter,
    identity::UserId,
    professional_account_persistence::{
        GuardedProfessionalAccountService, ProfessionalAccountError,
    },
    schedule_persistence::GuardedScheduleService,
};
use sqlx::{PgPool, Postgres, Row, Transaction, migrate::Migrator, postgres::PgPoolOptions};
use tokio::{
    task::JoinHandle,
    time::{sleep, timeout},
};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
    clinic: Uuid,
    owner: UserId,
    target: UserId,
    first: ProfessionalId,
    second: ProfessionalId,
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_account_concurrency_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(4)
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
    let clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let target = Uuid::new_v4();
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,'concurrency-owner'),($2,'concurrency-target')").bind(owner).bind(target).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Concurrency Clinic','UTC','draft')").bind(clinic).bind(format!("concurrency-{}", clinic.simple())).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active'),($1,$3,'active')").bind(clinic).bind(owner).bind(target).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner'),($1,$3,'professional')").bind(clinic).bind(owner).bind(target).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$3,'First',true),($2,$3,'Second',true)").bind(first).bind(second).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'09:00','10:00')").bind(Uuid::new_v4()).bind(first).execute(&pool).await.unwrap();
    Db {
        pool,
        admin,
        name,
        clinic,
        owner: UserId::new(owner),
        target: UserId::new(target),
        first: ProfessionalId::new(first),
        second: ProfessionalId::new(second),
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

async fn app_pool(db: &Db, name: &str) -> PgPool {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.database(&db.name).application_name(name))
        .await
        .unwrap()
}

async fn control(db: &Db) -> (Transaction<'_, Postgres>, i32) {
    let mut tx = db.pool.begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
        .bind(db.clinic)
        .execute(&mut *tx)
        .await
        .unwrap();
    (tx, pid)
}

async fn wait_for_waiter(db: &Db, pid: i32, app: &str) -> i32 {
    let result = timeout(Duration::from_secs(5), async {
        loop {
            let found: Option<i32> = sqlx::query_scalar("WITH RECURSIVE wait_chain(waiter, blocker) AS (SELECT a.pid, unnest(pg_blocking_pids(a.pid)) FROM pg_stat_activity a WHERE a.datname=$1 AND a.application_name=$2 UNION ALL SELECT w.waiter, unnest(pg_blocking_pids(w.blocker)) FROM wait_chain w) SELECT waiter FROM wait_chain WHERE blocker=$3 LIMIT 1")
                .bind(&db.name).bind(app).bind(pid).fetch_optional(&db.admin).await.unwrap();
            if let Some(found) = found { return found; }
            sleep(Duration::from_millis(10)).await;
        }
    }).await;
    if let Ok(pid) = result {
        return pid;
    }
    let sessions = sqlx::query_as::<_, (i32, String, String, Option<String>, Option<String>, Vec<i32>)>(
        "SELECT pid, application_name, state, wait_event_type, wait_event, pg_blocking_pids(pid) FROM pg_stat_activity WHERE datname=$1",
    ).bind(&db.name).fetch_all(&db.admin).await.unwrap();
    panic!("operation {app} did not become a waiter; sessions={sessions:?}");
}

async fn wait_two(db: &Db, pid: i32, first_app: &str, second_app: &str) -> (i32, i32) {
    let first = wait_for_waiter(db, pid, first_app).await;
    let second = wait_for_waiter(db, pid, second_app).await;
    assert_ne!(first, second);
    (first, second)
}

async fn failure_diagnostics(db: &Db, label: &str, started: Instant) {
    eprintln!(
        "T009.8 diagnostics: label={label:?} elapsed_ms={}",
        started.elapsed().as_millis()
    );
    let sessions = sqlx::query(
        "SELECT pid, application_name, state, wait_event_type, wait_event, pg_blocking_pids(pid) AS blocking_pids
         FROM pg_stat_activity WHERE datname=$1 ORDER BY pid",
    )
    .bind(&db.name)
    .fetch_all(&db.admin)
    .await;
    match sessions {
        Ok(rows) => {
            eprintln!("T009.8 diagnostics: backend_sessions=");
            for row in rows {
                let pid: i32 = row.get("pid");
                let application_name: String = row.get("application_name");
                let state: Option<String> = row.get("state");
                let wait_event_type: Option<String> = row.get("wait_event_type");
                let wait_event: Option<String> = row.get("wait_event");
                let blocking_pids: Vec<i32> = row.get("blocking_pids");
                eprintln!(
                    "  pid={pid} application={application_name:?} state={state:?} wait_event_type={wait_event_type:?} wait_event={wait_event:?} blocking_pids={blocking_pids:?}"
                );
            }
        }
        Err(error) => eprintln!("T009.8 diagnostics: backend_sessions_error={error:?}"),
    }
    let memberships = sqlx::query(
        "SELECT clinic_id, user_id, status::text AS status
         FROM clinic_memberships WHERE clinic_id=$1 ORDER BY user_id",
    )
    .bind(db.clinic)
    .fetch_all(&db.pool)
    .await;
    match memberships {
        Ok(rows) => eprintln!(
            "T009.8 diagnostics: memberships={:?}",
            rows.iter()
                .map(|row| {
                    (
                        row.get::<Uuid, _>("clinic_id"),
                        row.get::<Uuid, _>("user_id"),
                        row.get::<String, _>("status"),
                    )
                })
                .collect::<Vec<_>>()
        ),
        Err(error) => eprintln!("T009.8 diagnostics: memberships_error={error:?}"),
    }
    let links = sqlx::query(
        "SELECT clinic_id, professional_id, user_id
         FROM professional_account_links WHERE clinic_id=$1 ORDER BY professional_id",
    )
    .bind(db.clinic)
    .fetch_all(&db.pool)
    .await;
    match links {
        Ok(rows) => eprintln!(
            "T009.8 diagnostics: professional_account_links={:?}",
            rows.iter()
                .map(|row| {
                    (
                        row.get::<Uuid, _>("clinic_id"),
                        row.get::<Uuid, _>("professional_id"),
                        row.get::<Uuid, _>("user_id"),
                    )
                })
                .collect::<Vec<_>>()
        ),
        Err(error) => eprintln!("T009.8 diagnostics: professional_account_links_error={error:?}"),
    }
}

async fn bounded_join<T>(db: &Db, mut task: JoinHandle<T>, label: &str, started: Instant) -> T {
    match timeout(Duration::from_secs(5), &mut task).await {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            failure_diagnostics(db, label, started).await;
            panic!("{label} task failed: {error}");
        }
        Err(_) => {
            failure_diagnostics(db, label, started).await;
            task.abort();
            let _ = task.await;
            panic!("{label} task did not complete within the bounded cleanup timeout");
        }
    }
}

fn revoked_membership(db: &Db) -> ClinicMembership {
    ClinicMembership::new(
        ClinicId::new(db.clinic),
        db.target,
        vec![],
        MembershipStatus::Inactive,
    )
    .unwrap()
}

async fn run_iteration_a(db: &Db) {
    let started = Instant::now();
    let (control_tx, control_pid) = control(db).await;
    let membership_pool = app_pool(db, "m65d-membership-a").await;
    let linkage_pool = app_pool(db, "m65d-link-a").await;
    let owner = db.owner;
    let revoked = revoked_membership(db);
    let membership = tokio::spawn(async move {
        PostgresGuardedMembershipMutationAdapter::new(membership_pool)
            .change(owner, &revoked)
            .await
    });
    let _membership_pid = wait_for_waiter(db, control_pid, "m65d-membership-a").await;
    let clinic = ClinicId::new(db.clinic);
    let target = db.target;
    let second = db.second;
    let linkage = tokio::spawn(async move {
        GuardedProfessionalAccountService::new(linkage_pool)
            .link(owner, clinic, second, target)
            .await
    });
    let (_first_pid, _second_pid) =
        wait_two(db, control_pid, "m65d-membership-a", "m65d-link-a").await;
    control_tx.commit().await.unwrap();
    let membership_result = bounded_join(db, membership, "membership revocation", started).await;
    let linkage_result = bounded_join(db, linkage, "waiting linkage", started).await;
    assert!(membership_result.is_ok());
    assert!(matches!(
        linkage_result,
        Err(ProfessionalAccountError::Validation(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM professional_account_links")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_account_membership_unlink'").fetch_one(&db.pool).await.unwrap(), 0);
}

async fn run_iteration_b(db: &Db) {
    let started = Instant::now();
    let (control_tx, control_pid) = control(db).await;
    let linkage_pool = app_pool(db, "m65d-link-b").await;
    let membership_pool = app_pool(db, "m65d-membership-b").await;
    let clinic = ClinicId::new(db.clinic);
    let owner = db.owner;
    let target = db.target;
    let second = db.second;
    let linkage = tokio::spawn(async move {
        GuardedProfessionalAccountService::new(linkage_pool)
            .link(owner, clinic, second, target)
            .await
    });
    let _linkage_pid = wait_for_waiter(db, control_pid, "m65d-link-b").await;
    let revoked = revoked_membership(db);
    let membership = tokio::spawn(async move {
        PostgresGuardedMembershipMutationAdapter::new(membership_pool)
            .change(owner, &revoked)
            .await
    });
    let (_first_pid, _second_pid) =
        wait_two(db, control_pid, "m65d-link-b", "m65d-membership-b").await;
    control_tx.commit().await.unwrap();
    let linkage_result = bounded_join(db, linkage, "linkage", started).await;
    let membership_result = bounded_join(db, membership, "membership revocation", started).await;
    assert!(linkage_result.is_ok());
    assert!(membership_result.is_ok());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM professional_account_links")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_account_link'").fetch_one(&db.pool).await.unwrap(), 1);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_account_membership_unlink'").fetch_one(&db.pool).await.unwrap(), 1);
}

async fn run_iteration_schedule(db: &Db, read_first: bool) {
    let started = Instant::now();
    let account = GuardedProfessionalAccountService::new(db.pool.clone());
    account
        .link(db.owner, ClinicId::new(db.clinic), db.first, db.target)
        .await
        .unwrap();
    let (control_tx, control_pid) = control(db).await;
    let revoke_pool = app_pool(
        db,
        if read_first {
            "m65d-schedule-revoke-b"
        } else {
            "m65d-schedule-revoke-a"
        },
    )
    .await;
    let read_pool = app_pool(
        db,
        if read_first {
            "m65d-schedule-read-b"
        } else {
            "m65d-schedule-read-a"
        },
    )
    .await;
    let revoke_app = if read_first {
        "m65d-schedule-revoke-b"
    } else {
        "m65d-schedule-revoke-a"
    };
    let read_app = if read_first {
        "m65d-schedule-read-b"
    } else {
        "m65d-schedule-read-a"
    };
    let owner = db.owner;
    let target = db.target;
    let clinic = ClinicId::new(db.clinic);
    let first = db.first;
    let revoked = revoked_membership(db);
    let revoke = || {
        let pool = revoke_pool.clone();
        let revoked = revoked.clone();
        async move {
            PostgresGuardedMembershipMutationAdapter::new(pool)
                .change(owner, &revoked)
                .await
        }
    };
    let read = || {
        let pool = read_pool.clone();
        async move {
            GuardedScheduleService::new(pool)
                .read(target, clinic, first)
                .await
        }
    };
    let (read_task, revoke_task): (JoinHandle<_>, JoinHandle<_>) = if read_first {
        let read_task = tokio::spawn(read());
        let _ = wait_for_waiter(db, control_pid, read_app).await;
        let revoke_task = tokio::spawn(revoke());
        let _ = wait_two(db, control_pid, read_app, revoke_app).await;
        (read_task, revoke_task)
    } else {
        let revoke_task = tokio::spawn(revoke());
        let _ = wait_for_waiter(db, control_pid, revoke_app).await;
        let read_task = tokio::spawn(read());
        let _ = wait_two(db, control_pid, revoke_app, read_app).await;
        (read_task, revoke_task)
    };
    control_tx.commit().await.unwrap();
    let read_result = bounded_join(db, read_task, "own-schedule read", started).await;
    let revoke_result = bounded_join(db, revoke_task, "membership revocation", started).await;
    assert!(revoke_result.is_ok());
    if read_first {
        if read_result.is_err() {
            eprintln!("T009.8 diagnostics: actual_read_result={read_result:?}");
            failure_diagnostics(db, "authorized own-schedule read assertion", started).await;
        }
        assert!(read_result.is_ok());
    } else {
        if read_result.is_ok() {
            eprintln!("T009.8 diagnostics: actual_read_result={read_result:?}");
            failure_diagnostics(db, "revoked own-schedule read assertion", started).await;
        }
        assert!(read_result.is_err());
    }
    assert!(
        GuardedScheduleService::new(db.pool.clone())
            .read(db.target, ClinicId::new(db.clinic), db.first)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn membership_revocation_precedes_waiting_linkage() {
    for _ in 0..5 {
        let db = db().await;
        run_iteration_a(&db).await;
        cleanup(db).await;
    }
}

#[tokio::test]
async fn linkage_precedes_membership_revocation_and_is_removed() {
    for _ in 0..5 {
        let db = db().await;
        run_iteration_b(&db).await;
        cleanup(db).await;
    }
}

#[tokio::test]
async fn revocation_commits_first_and_waiting_own_schedule_read_is_denied() {
    for _ in 0..5 {
        let db = db().await;
        run_iteration_schedule(&db, false).await;
        cleanup(db).await;
    }
}

#[tokio::test]
async fn authorized_own_schedule_read_completes_before_revocation() {
    for _ in 0..5 {
        let db = db().await;
        run_iteration_schedule(&db, true).await;
        cleanup(db).await;
    }
}
