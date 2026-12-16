use bookflow_backend::{
    application::book,
    clinic::{ClinicId, ServiceName},
    domain::{BookingRequest, DomainError},
    identity::UserId,
    persistence::PostgresAppointmentRepository,
    service_persistence::GuardedServiceService,
};
use chrono::{Datelike, TimeZone, Utc};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::sync::OnceLock;
use std::time::Duration;
use uuid::Uuid;

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}
static TEST_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
async fn serial() -> tokio::sync::MutexGuard<'static, ()> {
    TEST_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}
async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_service_concurrency_{}", Uuid::new_v4().simple());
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
async fn user(pool: &PgPool) -> UserId {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    UserId::new(id)
}
async fn owner(pool: &PgPool, clinic: Uuid, user: UserId) {
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic)
        .bind(user.as_uuid())
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(user.as_uuid())
    .execute(pool)
    .await
    .unwrap();
}
async fn fixture(pool: &PgPool) -> (Uuid, UserId, Uuid, Uuid, Uuid) {
    let clinic = Uuid::new_v4();
    let first = user(pool).await;
    let second = user(pool).await;
    let patient = user(pool).await;
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Service Concurrency Clinic','UTC','published')").bind(clinic).bind(format!("service-concurrency-{}",clinic.simple())).execute(pool).await.unwrap();
    owner(pool, clinic, first).await;
    owner(pool, clinic, second).await;
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Concurrency Professional',true)").bind(professional).bind(clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Concurrency Service',30,100,true)").bind(service).bind(clinic).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,4,'13:00','17:00')").bind(Uuid::new_v4()).bind(professional).execute(pool).await.unwrap();
    (clinic, first, patient.as_uuid(), professional, service)
}
async fn hold(pool: &PgPool, clinic: Uuid) -> (sqlx::Transaction<'_, sqlx::Postgres>, i32) {
    let mut tx = pool.begin().await.unwrap();
    let pid = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
        .bind(clinic)
        .execute(&mut *tx)
        .await
        .unwrap();
    (tx, pid)
}
async fn waiters(pool: &PgPool, control: i32, expected: usize) -> Vec<i32> {
    tokio::time::timeout(Duration::from_secs(5),async{loop{let pids:Vec<i32>=sqlx::query_scalar("WITH RECURSIVE blocked(pid) AS (SELECT $1::int UNION SELECT a.pid FROM pg_stat_activity a JOIN blocked b ON b.pid=ANY(pg_blocking_pids(a.pid)) WHERE a.datname=current_database()) SELECT pid FROM blocked WHERE pid<>$1 AND pid IN (SELECT pid FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock') ORDER BY pid").bind(control).fetch_all(pool).await.unwrap();if pids.len()>=expected{return pids;}tokio::task::yield_now().await}}).await.unwrap_or_else(|_|{panic!("service clinic lock waiters not observed: control_pid={control}")})
}

async fn waiter_matching(pool: &PgPool, control: i32, pattern: &str) -> i32 {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let found: Option<i32> = sqlx::query_scalar("WITH RECURSIVE blocked(pid) AS (SELECT $1::int UNION SELECT a.pid FROM pg_stat_activity a JOIN blocked b ON b.pid=ANY(pg_blocking_pids(a.pid)) WHERE a.datname=current_database()) SELECT a.pid FROM pg_stat_activity a JOIN blocked b ON b.pid=a.pid WHERE a.pid<>$1 AND a.wait_event_type='Lock' AND a.query LIKE $2 LIMIT 1")
                .bind(control).bind(pattern).fetch_optional(pool).await.unwrap();
            if let Some(pid) = found { return pid; }
            tokio::task::yield_now().await;
        }
    }).await.expect("matching clinic-lock waiter was not observed")
}
async fn relations(pool: &PgPool, pids: &[i32]) -> Vec<(i32, Vec<i32>)> {
    let mut out = Vec::new();
    for pid in pids {
        out.push((
            *pid,
            sqlx::query_scalar("SELECT pg_blocking_pids($1)")
                .bind(pid)
                .fetch_one(pool)
                .await
                .unwrap(),
        ));
    }
    out
}
fn future_thursday(hour: u32) -> chrono::DateTime<Utc> {
    let today = Utc::now().date_naive();
    let days = (4 + 7 - today.weekday().num_days_from_sunday()) % 7 + 7;
    Utc.from_utc_datetime(
        &(today + chrono::Duration::days(i64::from(days)))
            .and_hms_opt(hour, 0, 0)
            .unwrap(),
    )
}
async fn join_with_cleanup<T>(mut handle: tokio::task::JoinHandle<T>, label: &str) -> T {
    match tokio::time::timeout(Duration::from_secs(5), &mut handle).await {
        Ok(result) => result.unwrap_or_else(|_| panic!("{label} task panicked")),
        Err(_) => {
            handle.abort();
            let _ = handle.await;
            panic!("{label} task did not complete within the bounded timeout");
        }
    }
}
fn request(
    clinic: Uuid,
    patient: Uuid,
    professional: Uuid,
    service: Uuid,
    hour: u32,
) -> BookingRequest {
    BookingRequest {
        clinic_id: clinic,
        patient_id: patient,
        professional_id: professional,
        service_id: service,
        starts_at: future_thursday(hour),
    }
}
async fn audit(
    pool: &PgPool,
    clinic: Uuid,
    service: Uuid,
    operation: &str,
) -> (i64, serde_json::Value, serde_json::Value) {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2 AND operation=$3::clinic_operational_audit_operation").bind(clinic).bind(service).bind(operation).fetch_one(pool).await.unwrap();
    let (previous, resulting): (Option<serde_json::Value>, serde_json::Value) = sqlx::query_as("SELECT previous_state,resulting_state FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2 AND operation=$3::clinic_operational_audit_operation ORDER BY occurred_at DESC,id DESC LIMIT 1").bind(clinic).bind(service).bind(operation).fetch_one(pool).await.unwrap();
    (
        count,
        previous.unwrap_or(serde_json::Value::Null),
        resulting,
    )
}

#[tokio::test]
async fn service_deactivation_precedes_waiting_booking() {
    let _serial = serial().await;
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, patient, professional, service) = fixture(&db.pool).await;
        let req = request(clinic, patient, professional, service, 14);
        let (control, control_pid) = hold(&db.pool, clinic).await;
        let mutation = GuardedServiceService::new(db.pool.clone());
        let mutation_task = tokio::spawn(async move {
            mutation
                .deactivate(
                    owner,
                    ClinicId::new(clinic),
                    bookflow_backend::clinic::ServiceId::new(service),
                )
                .await
        });
        let _first = waiters(&db.pool, control_pid, 1).await;
        let booking_pool = db.pool.clone();
        let booking_task = tokio::spawn(async move {
            book(&PostgresAppointmentRepository::new(booking_pool), req).await
        });
        let second = waiters(&db.pool, control_pid, 2).await;
        let rel = relations(&db.pool, &second).await;
        drop(control);
        let deactivated = join_with_cleanup(mutation_task, "service deactivation")
            .await
            .unwrap();
        let booking = join_with_cleanup(booking_task, "booking").await;
        assert!(!deactivated.is_active());
        assert!(matches!(booking, Err(DomainError::NotFound)));
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appointments WHERE clinic_id=$1")
                .bind(clinic)
                .fetch_one(&db.pool)
                .await
                .unwrap(),
            0
        );
        let state: (bool, Uuid) =
            sqlx::query_as("SELECT active,clinic_id FROM services WHERE id=$1")
                .bind(service)
                .fetch_one(&db.pool)
                .await
                .unwrap();
        assert!(!state.0 && state.1 == clinic);
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM professional_services WHERE professional_id=$1 AND service_id=$2 AND clinic_id=$3").bind(professional).bind(service).bind(clinic).fetch_one(&db.pool).await.unwrap(),1);
        let (a, p, r) = audit(&db.pool, clinic, service, "service_deactivate").await;
        assert_eq!(a, 1);
        assert_eq!(p["active"], true);
        assert_eq!(r["active"], false);
        eprintln!(
            "service_deactivation_precedes_waiting_booking iteration={iteration} control_pid={control_pid} waiters={second:?} blocking={rel:?} outcome=service_inactive_booking_not_found audit={a}"
        );
    }
    cleanup(db).await;
}

#[tokio::test]
async fn booking_precedes_service_deactivation_and_is_preserved() {
    let _serial = serial().await;
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, patient, professional, service) = fixture(&db.pool).await;
        let req = request(clinic, patient, professional, service, 14);
        let (control, control_pid) = hold(&db.pool, clinic).await;
        let booking_pool = db.pool.clone();
        let booking_task = tokio::spawn(async move {
            book(&PostgresAppointmentRepository::new(booking_pool), req).await
        });
        let first_pid =
            waiter_matching(&db.pool, control_pid, "%publication_status = 'published'%").await;
        let mutation = GuardedServiceService::new(db.pool.clone());
        let mutation_task = tokio::spawn(async move {
            mutation
                .deactivate(
                    owner,
                    ClinicId::new(clinic),
                    bookflow_backend::clinic::ServiceId::new(service),
                )
                .await
        });
        let second = waiters(&db.pool, control_pid, 2).await;
        assert!(second.contains(&first_pid));
        let rel = relations(&db.pool, &second).await;
        drop(control);
        let appointment = join_with_cleanup(booking_task, "booking")
            .await
            .unwrap_or_else(|error| {
                panic!("booking failed before service deactivation: {error:?}; waiters={second:?}")
            });
        let deactivated = join_with_cleanup(mutation_task, "service deactivation")
            .await
            .unwrap();
        let persisted:(Uuid,Uuid,Uuid,Uuid,Uuid,chrono::DateTime<Utc>,chrono::DateTime<Utc>,String)=sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1").bind(appointment.id).fetch_one(&db.pool).await.unwrap();
        assert_eq!(
            persisted,
            (
                appointment.id,
                clinic,
                patient,
                professional,
                service,
                appointment.starts_at,
                appointment.ends_at,
                "confirmed".into()
            )
        );
        assert!(!deactivated.is_active());
        assert!(matches!(
            book(
                &PostgresAppointmentRepository::new(db.pool.clone()),
                request(clinic, patient, professional, service, 16)
            )
            .await,
            Err(DomainError::NotFound)
        ));
        let (a, p, r) = audit(&db.pool, clinic, service, "service_deactivate").await;
        assert_eq!(a, 1);
        assert_eq!(p["active"], true);
        assert_eq!(r["active"], false);
        let reactivated = GuardedServiceService::new(db.pool.clone())
            .reactivate(
                owner,
                ClinicId::new(clinic),
                bookflow_backend::clinic::ServiceId::new(service),
            )
            .await
            .unwrap();
        assert!(reactivated.is_active());
        let later = book(
            &PostgresAppointmentRepository::new(db.pool.clone()),
            request(clinic, patient, professional, service, 16),
        )
        .await
        .unwrap();
        assert_eq!(
            (later.starts_at, later.ends_at),
            (
                future_thursday(16),
                future_thursday(16) + chrono::Duration::minutes(30)
            )
        );
        eprintln!(
            "booking_precedes_service_deactivation_and_is_preserved iteration={iteration} control_pid={control_pid} waiters={second:?} blocking={rel:?} outcome=appointment_preserved_service_reactivated audit={a}"
        );
    }
    cleanup(db).await;
}

#[tokio::test]
async fn service_duration_update_rejects_stale_waiting_booking() {
    let _serial = serial().await;
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, patient, professional, service) = fixture(&db.pool).await;
        let req = request(clinic, patient, professional, service, 14);
        let (control, control_pid) = hold(&db.pool, clinic).await;
        let mutation = GuardedServiceService::new(db.pool.clone());
        let mutation_task = tokio::spawn(async move {
            mutation
                .update(
                    owner,
                    ClinicId::new(clinic),
                    bookflow_backend::clinic::ServiceId::new(service),
                    ServiceName::try_from("Concurrency Service").unwrap(),
                    45,
                    100,
                )
                .await
        });
        let _first = waiters(&db.pool, control_pid, 1).await;
        let booking_pool = db.pool.clone();
        let booking_task = tokio::spawn(async move {
            book(&PostgresAppointmentRepository::new(booking_pool), req).await
        });
        let second = waiters(&db.pool, control_pid, 2).await;
        let rel = relations(&db.pool, &second).await;
        drop(control);
        let updated = join_with_cleanup(mutation_task, "service update")
            .await
            .unwrap();
        assert_eq!(updated.duration_minutes(), 45);
        assert!(matches!(
            join_with_cleanup(booking_task, "booking").await,
            Err(DomainError::InvalidProfessionalService)
        ));
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appointments WHERE clinic_id=$1")
                .bind(clinic)
                .fetch_one(&db.pool)
                .await
                .unwrap(),
            0
        );
        let (a, p, r) = audit(&db.pool, clinic, service, "service_update").await;
        assert_eq!(a, 1);
        assert_eq!(p["duration_minutes"], 30);
        assert_eq!(r["duration_minutes"], 45);
        let fresh = book(
            &PostgresAppointmentRepository::new(db.pool.clone()),
            request(clinic, patient, professional, service, 14),
        )
        .await
        .unwrap();
        assert_eq!(
            (fresh.starts_at, fresh.ends_at),
            (
                future_thursday(14),
                future_thursday(14) + chrono::Duration::minutes(45)
            )
        );
        eprintln!(
            "service_duration_update_rejects_stale_waiting_booking iteration={iteration} control_pid={control_pid} waiters={second:?} blocking={rel:?} outcome=stale_booking_rejected fresh_duration=45 audit={a}"
        );
    }
    cleanup(db).await;
}

#[tokio::test]
async fn booking_precedes_duration_update_and_is_preserved() {
    let _serial = serial().await;
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, patient, professional, service) = fixture(&db.pool).await;
        let req = request(clinic, patient, professional, service, 14);
        let (control, control_pid) = hold(&db.pool, clinic).await;
        let booking_pool = db.pool.clone();
        let booking_task = tokio::spawn(async move {
            book(&PostgresAppointmentRepository::new(booking_pool), req).await
        });
        let _first = waiters(&db.pool, control_pid, 1).await;
        let mutation = GuardedServiceService::new(db.pool.clone());
        let mutation_task = tokio::spawn(async move {
            mutation
                .update(
                    owner,
                    ClinicId::new(clinic),
                    bookflow_backend::clinic::ServiceId::new(service),
                    ServiceName::try_from("Concurrency Service").unwrap(),
                    45,
                    100,
                )
                .await
        });
        let second = waiters(&db.pool, control_pid, 2).await;
        let rel = relations(&db.pool, &second).await;
        drop(control);
        let appointment = join_with_cleanup(booking_task, "booking").await.unwrap();
        let updated = join_with_cleanup(mutation_task, "service update")
            .await
            .unwrap();
        assert_eq!(updated.duration_minutes(), 45);
        let persisted: (chrono::DateTime<Utc>, chrono::DateTime<Utc>, String) =
            sqlx::query_as("SELECT starts_at,ends_at,status::text FROM appointments WHERE id=$1")
                .bind(appointment.id)
                .fetch_one(&db.pool)
                .await
                .unwrap();
        assert_eq!(
            persisted,
            (
                appointment.starts_at,
                appointment.ends_at,
                "confirmed".into()
            )
        );
        let later = book(
            &PostgresAppointmentRepository::new(db.pool.clone()),
            request(clinic, patient, professional, service, 16),
        )
        .await
        .unwrap();
        assert_eq!(
            later.ends_at - later.starts_at,
            chrono::Duration::minutes(45)
        );
        let (a, p, r) = audit(&db.pool, clinic, service, "service_update").await;
        assert_eq!(a, 1);
        assert_eq!(p["duration_minutes"], 30);
        assert_eq!(r["duration_minutes"], 45);
        eprintln!(
            "booking_precedes_duration_update_and_is_preserved iteration={iteration} control_pid={control_pid} waiters={second:?} blocking={rel:?} outcome=original_preserved_followup_duration=45 audit={a}"
        );
    }
    cleanup(db).await;
}
