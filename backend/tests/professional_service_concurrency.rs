use std::time::Duration;

use bookflow_backend::{
    application::book,
    clinic::{ClinicId, ProfessionalId, ServiceId},
    domain::{BookingRequest, DomainError},
    identity::UserId,
    persistence::PostgresAppointmentRepository,
    professional_service_persistence::GuardedProfessionalServiceAssociationService,
};
use chrono::{Datelike, Duration as ChronoDuration, TimeZone, Utc};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_assoc_concurrency_{}", Uuid::new_v4().simple());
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

async fn fixture(pool: &PgPool) -> (Uuid, UserId, Uuid, Uuid, Uuid, chrono::DateTime<Utc>) {
    let clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2),($3,$4)")
        .bind(owner)
        .bind(format!("owner-{owner}"))
        .bind(patient)
        .bind(format!("patient-{patient}"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Association Concurrency Clinic','UTC','published')")
        .bind(clinic).bind(format!("assoc-concurrency-{}", clinic.simple())).execute(pool).await.unwrap();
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
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Association Professional',true)").bind(professional).bind(clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Association Service',30,100,true)").bind(service).bind(clinic).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(pool)
    .await
    .unwrap();
    let today = Utc::now().date_naive();
    let days = (4 + 7 - today.weekday().num_days_from_sunday()) % 7 + 7;
    let starts = Utc.from_utc_datetime(
        &(today + ChronoDuration::days(i64::from(days)))
            .and_hms_opt(14, 0, 0)
            .unwrap(),
    );
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,4,'13:00','18:00')").bind(Uuid::new_v4()).bind(professional).execute(pool).await.unwrap();
    (
        clinic,
        UserId::new(owner),
        patient,
        professional,
        service,
        starts,
    )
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
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let pids: Vec<i32> = sqlx::query_scalar("WITH RECURSIVE blocked(pid) AS (SELECT $1::int UNION SELECT a.pid FROM pg_stat_activity a JOIN blocked b ON b.pid=ANY(pg_blocking_pids(a.pid)) WHERE a.datname=current_database()) SELECT pid FROM blocked WHERE pid<>$1 AND pid IN (SELECT pid FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock') ORDER BY pid")
                .bind(control).fetch_all(pool).await.unwrap();
            if pids.len() >= expected { return pids; }
            tokio::task::yield_now().await;
        }
    }).await.unwrap_or_else(|_| panic!("association clinic-lock waiters not observed: control_pid={control}"))
}

async fn booking_waiter(pool: &PgPool, control: i32) -> i32 {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let pid: Option<i32> = sqlx::query_scalar("WITH RECURSIVE blocked(pid) AS (SELECT $1::int UNION SELECT a.pid FROM pg_stat_activity a JOIN blocked b ON b.pid=ANY(pg_blocking_pids(a.pid)) WHERE a.datname=current_database()) SELECT a.pid FROM pg_stat_activity a JOIN blocked b ON b.pid=a.pid WHERE a.pid<>$1 AND a.wait_event_type='Lock' AND a.query LIKE '%publication_status%' LIMIT 1")
                .bind(control).fetch_optional(pool).await.unwrap();
            if let Some(pid) = pid { return pid; }
            tokio::task::yield_now().await;
        }
    }).await.expect("booking clinic-lock waiter not observed")
}

async fn relations(pool: &PgPool, pids: &[i32]) -> Vec<(i32, Vec<i32>)> {
    let mut result = Vec::new();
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

fn request(
    clinic: Uuid,
    patient: Uuid,
    professional: Uuid,
    service: Uuid,
    starts_at: chrono::DateTime<Utc>,
) -> BookingRequest {
    BookingRequest {
        clinic_id: clinic,
        patient_id: patient,
        professional_id: professional,
        service_id: service,
        starts_at,
    }
}

async fn audit(
    pool: &PgPool,
    clinic: Uuid,
    professional: Uuid,
    service: Uuid,
) -> (
    Uuid,
    Uuid,
    Uuid,
    String,
    Option<serde_json::Value>,
    serde_json::Value,
) {
    sqlx::query_as("SELECT actor_user_id,clinic_id,association_professional_id,operation::text,previous_state,resulting_state FROM clinic_operational_audit WHERE clinic_id=$1 AND target_type::text='professional_service' AND association_professional_id=$2 AND association_service_id=$3 ORDER BY occurred_at DESC,id DESC LIMIT 1")
        .bind(clinic).bind(professional).bind(service).fetch_one(pool).await.unwrap()
}
async fn audit_count(pool: &PgPool, clinic: Uuid, professional: Uuid, service: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND target_type::text='professional_service' AND association_professional_id=$2 AND association_service_id=$3")
        .bind(clinic)
        .bind(professional)
        .bind(service)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn association_removal_precedes_waiting_booking() {
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, patient, professional, service, starts) = fixture(&db.pool).await;
        let (control, control_pid) = hold(&db.pool, clinic).await;
        let association = GuardedProfessionalServiceAssociationService::new(db.pool.clone());
        let remove_task = tokio::spawn(async move {
            association
                .remove(
                    owner,
                    ClinicId::new(clinic),
                    ProfessionalId::new(professional),
                    ServiceId::new(service),
                )
                .await
        });
        let first = waiters(&db.pool, control_pid, 1).await;
        let booking_pool = db.pool.clone();
        let booking_task = tokio::spawn(async move {
            book(
                &PostgresAppointmentRepository::new(booking_pool),
                request(clinic, patient, professional, service, starts),
            )
            .await
        });
        let second = waiters(&db.pool, control_pid, 2).await;
        assert_eq!(second.len(), 2);
        assert!(second.iter().any(|pid| !first.contains(pid)));
        let blocking = relations(&db.pool, &second).await;
        drop(control);
        join_with_cleanup(remove_task, "association removal")
            .await
            .unwrap();
        assert!(matches!(
            join_with_cleanup(booking_task, "booking").await,
            Err(DomainError::InvalidProfessionalService)
        ));
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM professional_services WHERE professional_id=$1 AND service_id=$2 AND clinic_id=$3").bind(professional).bind(service).bind(clinic).fetch_one(&db.pool).await.unwrap(),0);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appointments WHERE clinic_id=$1")
                .bind(clinic)
                .fetch_one(&db.pool)
                .await
                .unwrap(),
            0
        );
        let state:(bool,bool)=sqlx::query_as("SELECT p.active,s.active FROM professionals p JOIN services s ON s.clinic_id=p.clinic_id WHERE p.id=$1 AND s.id=$2").bind(professional).bind(service).fetch_one(&db.pool).await.unwrap();
        assert_eq!(state, (true, true));
        let (actor, audit_clinic, audit_professional, operation, previous, resulting) =
            audit(&db.pool, clinic, professional, service).await;
        assert_eq!(
            audit_count(&db.pool, clinic, professional, service).await,
            1
        );
        assert_eq!(
            (actor, audit_clinic, audit_professional, operation),
            (
                owner.as_uuid(),
                clinic,
                professional,
                "professional_service_remove".into()
            )
        );
        assert_eq!(previous.unwrap()["associated"], true);
        assert_eq!(resulting["associated"], false);
        eprintln!(
            "association_removal_precedes_waiting_booking iteration={iteration} control_pid={control_pid} waiters={second:?} blocking={blocking:?} outcome=removed_then_booking_invalid_professional_service audit=1"
        );
    }
    cleanup(db).await;
}

#[tokio::test]
async fn booking_precedes_association_removal_and_is_preserved() {
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, patient, professional, service, starts) = fixture(&db.pool).await;
        let (control, control_pid) = hold(&db.pool, clinic).await;
        let booking_pool = db.pool.clone();
        let booking_task = tokio::spawn(async move {
            book(
                &PostgresAppointmentRepository::new(booking_pool),
                request(clinic, patient, professional, service, starts),
            )
            .await
        });
        let first_booking_pid = booking_waiter(&db.pool, control_pid).await;
        let association = GuardedProfessionalServiceAssociationService::new(db.pool.clone());
        let remove_task = tokio::spawn(async move {
            association
                .remove(
                    owner,
                    ClinicId::new(clinic),
                    ProfessionalId::new(professional),
                    ServiceId::new(service),
                )
                .await
        });
        let second = waiters(&db.pool, control_pid, 2).await;
        assert!(second.contains(&first_booking_pid));
        let blocking = relations(&db.pool, &second).await;
        drop(control);
        let appointment = join_with_cleanup(booking_task, "booking").await.unwrap();
        join_with_cleanup(remove_task, "association removal")
            .await
            .unwrap();
        let saved:(Uuid,Uuid,Uuid,Uuid,Uuid,chrono::DateTime<Utc>,chrono::DateTime<Utc>,String)=sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1").bind(appointment.id).fetch_one(&db.pool).await.unwrap();
        assert_eq!(
            saved,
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
        assert!(matches!(
            book(
                &PostgresAppointmentRepository::new(db.pool.clone()),
                request(
                    clinic,
                    patient,
                    professional,
                    service,
                    starts + ChronoDuration::hours(2)
                )
            )
            .await,
            Err(DomainError::InvalidProfessionalService)
        ));
        let association = GuardedProfessionalServiceAssociationService::new(db.pool.clone());
        association
            .assign(
                owner,
                ClinicId::new(clinic),
                ProfessionalId::new(professional),
                ServiceId::new(service),
            )
            .await
            .unwrap();
        assert_eq!(
            audit_count(&db.pool, clinic, professional, service).await,
            2
        );
        let later = book(
            &PostgresAppointmentRepository::new(db.pool.clone()),
            request(
                clinic,
                patient,
                professional,
                service,
                starts + ChronoDuration::hours(2),
            ),
        )
        .await
        .unwrap();
        assert_eq!(later.service_id, service);
        let (audit_actor, audit_clinic, audit_professional, operation, previous, resulting) =
            audit(&db.pool, clinic, professional, service).await;
        assert_eq!(
            (audit_actor, audit_clinic, audit_professional, operation),
            (
                owner.as_uuid(),
                clinic,
                professional,
                "professional_service_assign".into()
            )
        );
        assert_eq!(previous, None);
        assert_eq!(resulting["associated"], true);
        eprintln!(
            "booking_precedes_association_removal_and_is_preserved iteration={iteration} control_pid={control_pid} waiters={second:?} blocking={blocking:?} outcome=appointment_preserved_removed_reassigned audit=2"
        );
    }
    cleanup(db).await;
}
