use std::{sync::Arc, time::Duration};

use bookflow_backend::{
    application::{book_at, list_availability},
    clinic::{ClinicId, ProfessionalId},
    domain::{BookingRequest, Clock, DomainError},
    identity::UserId,
    persistence::PostgresAppointmentRepository,
    schedule::{DayOfWeek, WeeklyScheduleInterval},
    schedule_persistence::GuardedScheduleService,
};
use chrono::{DateTime, Datelike, NaiveTime, TimeZone, Utc};
use serde_json::{Value, json};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

struct FixedClock(DateTime<Utc>);

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_schedule_concurrency_{}", Uuid::new_v4().simple());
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
        .max_connections(16)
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

async fn app_pool(db: &Db, application_name: &str) -> PgPool {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    PgPoolOptions::new()
        .max_connections(4)
        .connect_with(
            options
                .database(&db.name)
                .application_name(application_name),
        )
        .await
        .unwrap()
}

fn time(value: &str) -> NaiveTime {
    NaiveTime::parse_from_str(value, "%H:%M:%S%.f").unwrap()
}

fn interval(day: DayOfWeek, start: &str, end: &str) -> WeeklyScheduleInterval {
    WeeklyScheduleInterval::new(day, time(start), time(end)).unwrap()
}

fn future_thursday(hour: u32) -> DateTime<Utc> {
    let today = Utc::now().date_naive();
    let days = (4 + 7 - today.weekday().num_days_from_sunday()) % 7 + 7;
    Utc.from_utc_datetime(
        &(today + chrono::Duration::days(i64::from(days)))
            .and_hms_opt(hour, 0, 0)
            .unwrap(),
    )
}

fn request(
    clinic: Uuid,
    patient: Uuid,
    professional: Uuid,
    service: Uuid,
    starts_at: DateTime<Utc>,
) -> BookingRequest {
    BookingRequest {
        clinic_id: clinic,
        patient_id: patient,
        professional_id: professional,
        service_id: service,
        starts_at,
    }
}

async fn fixture(pool: &PgPool) -> (Uuid, UserId, Uuid, Uuid, Uuid, DateTime<Utc>) {
    let clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let starts_at = future_thursday(14);
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2),($3,$4)")
        .bind(owner)
        .bind(format!("schedule-owner-{owner}"))
        .bind(patient)
        .bind(format!("schedule-patient-{patient}"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Schedule Concurrency Clinic','UTC','published')")
        .bind(clinic)
        .bind(format!("schedule-concurrency-{}", clinic.simple()))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic)
        .bind(owner)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(owner)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Schedule Concurrency Professional',true)")
        .bind(professional)
        .bind(clinic)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Schedule Concurrency Service',30,0,true)")
        .bind(service)
        .bind(clinic)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,4,'13:00','16:00'),($3,$2,5,'08:00','09:00')")
        .bind(Uuid::new_v4())
        .bind(professional)
        .bind(Uuid::new_v4())
        .execute(pool)
        .await
        .unwrap();
    (
        clinic,
        UserId::new(owner),
        patient,
        professional,
        service,
        starts_at,
    )
}

async fn hold_clinic(pool: &PgPool, clinic: Uuid) -> (sqlx::Transaction<'_, sqlx::Postgres>, i32) {
    let mut tx = pool.begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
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

async fn wait_for_waiters(pool: &PgPool, control_pid: i32, expected: usize) -> Vec<i32> {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let pids: Vec<i32> = sqlx::query_scalar("WITH RECURSIVE blocked(pid) AS (SELECT $1::int UNION SELECT a.pid FROM pg_stat_activity a JOIN blocked b ON b.pid=ANY(pg_blocking_pids(a.pid)) WHERE a.datname=current_database()) SELECT pid FROM blocked WHERE pid<>$1 AND pid IN (SELECT pid FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock') ORDER BY pid")
                .bind(control_pid)
                .fetch_all(pool)
                .await
                .unwrap();
            if pids.len() >= expected {
                return pids;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("schedule clinic waiters not observed: control_pid={control_pid}"))
}

async fn blocking_relationships(pool: &PgPool, pids: &[i32]) -> Vec<(i32, Vec<i32>)> {
    let mut result = Vec::with_capacity(pids.len());
    for pid in pids {
        result.push((
            *pid,
            sqlx::query_scalar("SELECT pg_blocking_pids($1)")
                .bind(pid)
                .fetch_one(pool)
                .await
                .unwrap(),
        ));
    }
    result
}

async fn session_applications(pool: &PgPool, pids: &[i32]) -> Vec<(i32, String)> {
    sqlx::query_as(
        "SELECT pid, application_name FROM pg_stat_activity WHERE pid = ANY($1) ORDER BY pid",
    )
    .bind(pids)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn join_with_cleanup<T>(mut handle: tokio::task::JoinHandle<T>, label: &str) -> T {
    match tokio::time::timeout(Duration::from_secs(5), &mut handle).await {
        Ok(result) => result.unwrap_or_else(|_| panic!("{label} task panicked")),
        Err(_) => {
            handle.abort();
            let _ = handle.await;
            panic!("{label} task did not complete within bounded timeout");
        }
    }
}

async fn schedule_rows(pool: &PgPool, professional: Uuid) -> Vec<(Uuid, i16, String, String)> {
    sqlx::query_as("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules WHERE professional_id=$1 ORDER BY day_of_week,start_time,id")
        .bind(professional)
        .fetch_all(pool)
        .await
        .unwrap()
}

fn audit_state(rows: &[(Uuid, i16, String, String)]) -> Value {
    Value::Array(
        rows.iter()
            .map(|(id, day, start, end)| {
                json!({
                    "id": id,
                    "day_of_week": day,
                    "start_time": format!("{start}.000000").trim_end_matches(".000000").to_owned() + ".000000",
                    "end_time": format!("{end}.000000").trim_end_matches(".000000").to_owned() + ".000000",
                })
            })
            .collect(),
    )
}

async fn latest_audit(
    pool: &PgPool,
    clinic: Uuid,
    professional: Uuid,
) -> (Uuid, Uuid, Uuid, String, Value, Value) {
    sqlx::query_as("SELECT actor_user_id,clinic_id,schedule_professional_id,operation::text,previous_state,resulting_state FROM clinic_operational_audit WHERE clinic_id=$1 AND schedule_professional_id=$2 ORDER BY occurred_at DESC,id DESC LIMIT 1")
        .bind(clinic)
        .bind(professional)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn replacement() -> Vec<WeeklyScheduleInterval> {
    vec![
        interval(DayOfWeek::Friday, "08:00:00", "09:00:00"),
        interval(DayOfWeek::Friday, "09:00:00", "11:00:00"),
    ]
}

#[tokio::test]
async fn schedule_replacement_precedes_waiting_booking() {
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, patient, professional, service, starts_at) = fixture(&db.pool).await;
        let before = schedule_rows(&db.pool, professional).await;
        let audit_before: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND schedule_professional_id=$2 AND operation::text='professional_schedule_replace'")
            .bind(clinic)
            .bind(professional)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        let control_pool = app_pool(&db, "schedule-control").await;
        let replacement_pool = app_pool(&db, "schedule-replacement").await;
        let booking_pool = app_pool(&db, "schedule-booking").await;
        let (control, control_pid) = hold_clinic(&control_pool, clinic).await;
        let replacement_service = GuardedScheduleService::new(replacement_pool.clone());
        let replacement_task = tokio::spawn(async move {
            replacement_service
                .replace(
                    UserId::new(owner.as_uuid()),
                    ClinicId::new(clinic),
                    ProfessionalId::new(professional),
                    replacement(),
                )
                .await
        });
        let first = wait_for_waiters(&db.pool, control_pid, 1).await;
        let booking = tokio::spawn(async move {
            let repository = PostgresAppointmentRepository::with_clock(
                booking_pool,
                Arc::new(FixedClock(starts_at - chrono::Duration::days(1))),
            );
            book_at(
                &repository,
                request(clinic, patient, professional, service, starts_at),
                starts_at - chrono::Duration::days(1),
            )
            .await
        });
        let waiters = wait_for_waiters(&db.pool, control_pid, 2).await;
        let relations = blocking_relationships(&db.pool, &waiters).await;
        assert!(waiters.iter().any(|pid| !first.contains(pid)));
        assert!(relations.iter().all(|(_, blockers)| !blockers.is_empty()));
        drop(control);
        let replaced = join_with_cleanup(replacement_task, "schedule replacement")
            .await
            .unwrap();
        let booking_result = join_with_cleanup(booking, "booking").await;
        assert_eq!(replaced.intervals().len(), 2);
        assert!(matches!(booking_result, Err(DomainError::OutsideSchedule)));
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM appointments WHERE clinic_id=$1 AND starts_at=$2"
            )
            .bind(clinic)
            .bind(starts_at)
            .fetch_one(&db.pool)
            .await
            .unwrap(),
            0
        );
        let after = schedule_rows(&db.pool, professional).await;
        assert_eq!(after.len(), 2);
        assert!(after.iter().any(|row| row.0 == before[1].0));
        let audit = latest_audit(&db.pool, clinic, professional).await;
        assert_eq!(audit.0, owner.as_uuid());
        assert_eq!(audit.1, clinic);
        assert_eq!(audit.2, professional);
        assert_eq!(audit.3, "professional_schedule_replace");
        assert_eq!(audit.4, audit_state(&before));
        assert_eq!(audit.5, audit_state(&after));
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND schedule_professional_id=$2 AND operation::text='professional_schedule_replace'").bind(clinic).bind(professional).fetch_one(&db.pool).await.unwrap(), audit_before + 1);
        replacement_pool.close().await;
        control_pool.close().await;
        println!(
            "schedule_replacement_precedes_waiting_booking iteration={iteration} control_pid={control_pid} waiters={waiters:?} blocking={relations:?} outcome=outside_schedule_after_replacement"
        );
    }
    cleanup(db).await;
}

#[tokio::test]
async fn booking_precedes_schedule_replacement_and_is_preserved() {
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, patient, professional, service, starts_at) = fixture(&db.pool).await;
        let before = schedule_rows(&db.pool, professional).await;
        let control_pool = app_pool(&db, "schedule-control").await;
        let booking_pool = app_pool(&db, "schedule-booking").await;
        let (control, control_pid) = hold_clinic(&control_pool, clinic).await;
        let booking = tokio::spawn(async move {
            let repository = PostgresAppointmentRepository::with_clock(
                booking_pool,
                Arc::new(FixedClock(starts_at - chrono::Duration::days(1))),
            );
            book_at(
                &repository,
                request(clinic, patient, professional, service, starts_at),
                starts_at - chrono::Duration::days(1),
            )
            .await
        });
        let booking_waiters = wait_for_waiters(&db.pool, control_pid, 1).await;
        let replacement_pool = app_pool(&db, "schedule-replacement").await;
        let replacement_service = GuardedScheduleService::new(replacement_pool.clone());
        let replacement_task = tokio::spawn(async move {
            replacement_service
                .replace(
                    UserId::new(owner.as_uuid()),
                    ClinicId::new(clinic),
                    ProfessionalId::new(professional),
                    replacement(),
                )
                .await
        });
        let waiters = wait_for_waiters(&db.pool, control_pid, 2).await;
        let relations = blocking_relationships(&db.pool, &waiters).await;
        let applications = session_applications(&db.pool, &waiters).await;
        assert!(
            applications
                .iter()
                .any(|(_, value)| value == "schedule-booking")
        );
        assert!(
            applications
                .iter()
                .any(|(_, value)| value == "schedule-replacement")
        );
        drop(control);
        let appointment = join_with_cleanup(booking, "booking").await.unwrap();
        let snapshot_before: (Uuid, Uuid, Uuid, Uuid, Uuid, DateTime<Utc>, DateTime<Utc>, String) = sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1").bind(appointment.id).fetch_one(&db.pool).await.unwrap();
        let replaced = join_with_cleanup(replacement_task, "schedule replacement")
            .await
            .unwrap();
        assert_eq!(replaced.intervals().len(), 2);
        let snapshot_after: (Uuid, Uuid, Uuid, Uuid, Uuid, DateTime<Utc>, DateTime<Utc>, String) = sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1").bind(appointment.id).fetch_one(&db.pool).await.unwrap();
        assert_eq!(snapshot_after, snapshot_before);
        let repository = PostgresAppointmentRepository::with_clock(
            db.pool.clone(),
            Arc::new(FixedClock(starts_at - chrono::Duration::days(1))),
        );
        let stale = book_at(
            &repository,
            request(
                clinic,
                patient,
                professional,
                service,
                starts_at + chrono::Duration::hours(1),
            ),
            starts_at - chrono::Duration::days(1),
        )
        .await;
        assert!(matches!(stale, Err(DomainError::OutsideSchedule)));
        let friday = starts_at + chrono::Duration::hours(19);
        let availability = list_availability(
            &repository,
            &format!("schedule-concurrency-{}", clinic.simple()),
            professional,
            service,
            &friday.format("%Y-%m-%d").to_string(),
        )
        .await
        .unwrap();
        assert!(!availability.slots.is_empty());
        let fresh = book_at(
            &repository,
            request(clinic, patient, professional, service, friday),
            starts_at - chrono::Duration::days(1),
        )
        .await
        .unwrap();
        assert_ne!(fresh.id, appointment.id);
        let after = schedule_rows(&db.pool, professional).await;
        let audit = latest_audit(&db.pool, clinic, professional).await;
        assert_eq!(audit.0, owner.as_uuid());
        assert_eq!(audit.1, clinic);
        assert_eq!(audit.2, professional);
        assert_eq!(audit.3, "professional_schedule_replace");
        assert_eq!(audit.4, audit_state(&before));
        assert_eq!(audit.5, audit_state(&after));
        println!(
            "booking_precedes_schedule_replacement_and_is_preserved iteration={iteration} control_pid={control_pid} booking_waiters={booking_waiters:?} waiters={waiters:?} applications={applications:?} blocking={relations:?} outcome=appointment_preserved_then_replacement"
        );
        replacement_pool.close().await;
        control_pool.close().await;
    }
    cleanup(db).await;
}
