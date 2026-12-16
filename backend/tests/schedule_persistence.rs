use std::sync::Arc;

use bookflow_backend::{
    application::{book_at, list_availability},
    clinic::{ClinicId, ProfessionalId},
    clinic_application::ClinicApplicationError,
    identity::UserId,
    persistence::PostgresAppointmentRepository,
    schedule::{DayOfWeek, WeeklyScheduleInterval},
    schedule_persistence::{GuardedScheduleService, PostgresScheduleRepository},
};
use chrono::{Datelike, NaiveDate, NaiveTime, TimeZone, Utc};
use serde_json::Value;
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_schedule_{}", Uuid::new_v4().simple());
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

fn time(value: &str) -> NaiveTime {
    NaiveTime::parse_from_str(value, "%H:%M:%S%.f").unwrap()
}

fn interval(day: DayOfWeek, start: &str, end: &str) -> WeeklyScheduleInterval {
    WeeklyScheduleInterval::new(day, time(start), time(end)).unwrap()
}

fn future_thursday() -> NaiveDate {
    let today = Utc::now().date_naive();
    let days = (4 + 7 - today.weekday().num_days_from_sunday()) % 7 + 7;
    today + chrono::Duration::days(i64::from(days))
}

async fn user(pool: &PgPool, id: Uuid, subject: &str) {
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2)")
        .bind(id)
        .bind(subject)
        .execute(pool)
        .await
        .unwrap();
}

async fn membership(pool: &PgPool, clinic: Uuid, user: Uuid, status: &str, role: Option<&str>) {
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,$3::clinic_membership_status)").bind(clinic).bind(user).bind(status).execute(pool).await.unwrap();
    if let Some(role) = role {
        sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,$3::clinic_membership_role)").bind(clinic).bind(user).bind(role).execute(pool).await.unwrap();
    }
}

async fn fixture(pool: &PgPool) -> (Uuid, UserId, UserId, UserId, Uuid, Uuid) {
    let clinic = Uuid::new_v4();
    let other_clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let secretary = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let other_professional = Uuid::new_v4();
    for (id, name) in [
        (owner, "schedule-owner"),
        (secretary, "schedule-secretary"),
        (patient, "schedule-patient"),
    ] {
        user(pool, id, name).await;
    }
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Schedule Clinic','UTC','draft'),($3,$4,'Other Clinic','UTC','draft')")
        .bind(clinic).bind(format!("schedule-{}", clinic.simple())).bind(other_clinic).bind(format!("other-schedule-{}", other_clinic.simple())).execute(pool).await.unwrap();
    membership(pool, clinic, owner, "active", Some("owner")).await;
    membership(pool, clinic, secretary, "active", Some("secretary")).await;
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$3,'Schedule Professional',true),($2,$4,'Other Professional',true)")
        .bind(professional).bind(other_professional).bind(clinic).bind(other_clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO patient_profiles(user_id,first_name,last_name) VALUES($1,'Patient','No Membership')").bind(patient).execute(pool).await.unwrap();
    (
        clinic,
        UserId::new(owner),
        UserId::new(secretary),
        UserId::new(patient),
        professional,
        other_professional,
    )
}

fn svc(pool: &PgPool) -> GuardedScheduleService {
    GuardedScheduleService::new(pool.clone())
}

#[tokio::test]
async fn guarded_schedule_replacement_preserves_identity_audit_and_authorization() {
    let db = db().await;
    let (clinic, owner, secretary, patient, professional, other_professional) =
        fixture(&db.pool).await;
    let clinic_id = ClinicId::new(clinic);
    let professional_id = ProfessionalId::new(professional);
    let schedule = svc(&db.pool);
    assert!(
        schedule
            .read(owner, clinic_id, professional_id)
            .await
            .unwrap()
            .intervals()
            .is_empty()
    );

    let first = vec![
        interval(DayOfWeek::Monday, "09:00:00.123456", "10:00:00.123456"),
        interval(DayOfWeek::Monday, "10:00:00.123456", "11:00:00.123456"),
        interval(DayOfWeek::Thursday, "13:00:00", "14:00:00"),
    ];
    let created = schedule
        .replace(owner, clinic_id, professional_id, first.clone())
        .await
        .unwrap();
    assert_eq!(created.intervals(), first.as_slice());
    let before_ids = sqlx::query_as::<_, (Uuid, i16, String, String)>("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules WHERE professional_id=$1 ORDER BY day_of_week,start_time,id")
        .bind(professional).fetch_all(&db.pool).await.unwrap();
    let audit_before_noop: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace'").fetch_one(&db.pool).await.unwrap();
    assert_eq!(audit_before_noop, 1);

    let reordered = vec![first[2], first[0], first[1]];
    let no_op = schedule
        .replace(owner, clinic_id, professional_id, reordered)
        .await
        .unwrap();
    assert_eq!(no_op, created);
    assert_eq!(sqlx::query_as::<_, (Uuid, i16, String, String)>("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules WHERE professional_id=$1 ORDER BY day_of_week,start_time,id").bind(professional).fetch_all(&db.pool).await.unwrap(), before_ids);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace'").fetch_one(&db.pool).await.unwrap(), audit_before_noop);

    let effective = schedule
        .replace(
            owner,
            clinic_id,
            professional_id,
            vec![
                first[0],
                interval(DayOfWeek::Friday, "08:00:00", "09:00:00"),
            ],
        )
        .await
        .unwrap();
    assert_eq!(effective.intervals().len(), 2);
    let after_ids = sqlx::query_as::<_, (Uuid, i16, String, String)>("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules WHERE professional_id=$1 ORDER BY day_of_week,start_time,id").bind(professional).fetch_all(&db.pool).await.unwrap();
    assert_eq!(after_ids[0].0, before_ids[0].0);
    assert!(
        !after_ids
            .iter()
            .any(|row| row.0 == before_ids[1].0 || row.0 == before_ids[2].0)
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace'").fetch_one(&db.pool).await.unwrap(), 2);
    let audit: (Uuid, Uuid, Uuid, String, Value, Value) = sqlx::query_as("SELECT actor_user_id,clinic_id,schedule_professional_id,operation::text,previous_state,resulting_state FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace' ORDER BY occurred_at DESC,id DESC LIMIT 1").fetch_one(&db.pool).await.unwrap();
    assert_eq!(audit.0, owner.as_uuid());
    assert_eq!(audit.1, clinic);
    assert_eq!(audit.2, professional);
    assert_eq!(audit.3, "professional_schedule_replace");
    assert_eq!(audit.4.as_array().unwrap().len(), 3);
    assert_eq!(audit.5.as_array().unwrap().len(), 2);

    assert!(matches!(
        schedule
            .replace(
                owner,
                clinic_id,
                professional_id,
                vec![
                    interval(DayOfWeek::Monday, "09:00:00", "11:00:00"),
                    interval(DayOfWeek::Monday, "10:00:00", "12:00:00")
                ]
            )
            .await,
        Err(ClinicApplicationError::Validation(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM professional_schedules WHERE professional_id=$1"
        )
        .bind(professional)
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        2
    );
    assert_eq!(
        schedule
            .read(secretary, clinic_id, professional_id)
            .await
            .unwrap(),
        effective
    );
    assert!(matches!(
        schedule
            .replace(secretary, clinic_id, professional_id, vec![])
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert!(matches!(
        schedule.read(patient, clinic_id, professional_id).await,
        Err(ClinicApplicationError::NotFound)
    ));
    assert!(matches!(
        schedule
            .read(owner, clinic_id, ProfessionalId::new(other_professional))
            .await,
        Err(ClinicApplicationError::NotFound)
    ));
    assert!(matches!(
        schedule
            .read(owner, ClinicId::new(Uuid::new_v4()), professional_id)
            .await,
        Err(ClinicApplicationError::NotFound)
    ));
    assert!(matches!(
        schedule
            .replace(owner, clinic_id, professional_id, vec![])
            .await
            .unwrap()
            .intervals(),
        []
    ));
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace'").fetch_one(&db.pool).await.unwrap(), 3);
    assert!(
        schedule
            .replace(owner, clinic_id, professional_id, vec![])
            .await
            .unwrap()
            .intervals()
            .is_empty()
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace'").fetch_one(&db.pool).await.unwrap(), 3);
    cleanup(db).await;
}

#[tokio::test]
async fn schedule_audit_failure_rolls_back_creation_replacement_and_empty_replacement() {
    let db = db().await;
    let (clinic, owner, _, _, professional, _) = fixture(&db.pool).await;
    let service = svc(&db.pool);
    let cid = ClinicId::new(clinic);
    let pid = ProfessionalId::new(professional);
    sqlx::query("CREATE FUNCTION fail_schedule_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test schedule audit failure'; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_schedule_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_schedule_audit()").execute(&db.pool).await.unwrap();
    let initial = vec![interval(DayOfWeek::Monday, "09:00:00", "10:00:00")];
    let replacement = vec![interval(DayOfWeek::Tuesday, "11:00:00", "12:00:00")];
    let snapshot = || async {
        (
            sqlx::query_as::<_, (Uuid, i16, String, String)>("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules WHERE professional_id=$1 ORDER BY id").bind(professional).fetch_all(&db.pool).await.unwrap(),
            sqlx::query_as::<_, (Uuid, Value, Value)>("SELECT id,previous_state,resulting_state FROM clinic_operational_audit WHERE operation::text='professional_schedule_replace' ORDER BY id").fetch_all(&db.pool).await.unwrap(),
        )
    };
    let before_create = snapshot().await;
    assert!(
        service
            .replace(owner, cid, pid, initial.clone())
            .await
            .is_err()
    );
    assert_eq!(snapshot().await, before_create);
    sqlx::query("DROP TRIGGER fail_schedule_audit_trigger ON clinic_operational_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_schedule_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    service.replace(owner, cid, pid, initial).await.unwrap();

    sqlx::query("CREATE FUNCTION fail_schedule_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test schedule audit failure'; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_schedule_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_schedule_audit()").execute(&db.pool).await.unwrap();
    let before_replace = snapshot().await;
    assert!(service.replace(owner, cid, pid, replacement).await.is_err());
    assert_eq!(snapshot().await, before_replace);
    sqlx::query("DROP TRIGGER fail_schedule_audit_trigger ON clinic_operational_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_schedule_audit()")
        .execute(&db.pool)
        .await
        .unwrap();

    sqlx::query("CREATE FUNCTION fail_schedule_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test schedule audit failure'; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_schedule_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_schedule_audit()").execute(&db.pool).await.unwrap();
    let before_empty = snapshot().await;
    assert!(service.replace(owner, cid, pid, Vec::new()).await.is_err());
    assert_eq!(snapshot().await, before_empty);
    sqlx::query("DROP TRIGGER fail_schedule_audit_trigger ON clinic_operational_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_schedule_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    cleanup(db).await;
}

#[tokio::test]
async fn schedule_repository_rejects_corrupt_time_without_silent_midnight_hydration() {
    let db = db().await;
    let (clinic, owner, _, _, professional, _) = fixture(&db.pool).await;
    sqlx::query("ALTER TABLE professional_schedules DROP CONSTRAINT professional_schedules_no_24_hour_values, DROP CONSTRAINT professional_schedules_start_before_end, DROP CONSTRAINT professional_schedules_check").execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'24:00','24:00')").bind(Uuid::new_v4()).bind(professional).execute(&db.pool).await.unwrap();
    let result = PostgresScheduleRepository::new(db.pool.clone())
        .get(ClinicId::new(clinic), ProfessionalId::new(professional))
        .await;
    assert!(matches!(
        result,
        Err(bookflow_backend::schedule_persistence::SchedulePersistenceError::Integrity(_))
    ));
    let service_result = svc(&db.pool)
        .read(
            owner,
            ClinicId::new(clinic),
            ProfessionalId::new(professional),
        )
        .await;
    assert!(matches!(
        service_result,
        Err(ClinicApplicationError::Persistence(_))
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn schedule_replacement_revalidates_booking_without_rewriting_existing_appointments() {
    let db = db().await;
    let (clinic, owner, _secretary, patient, professional, _other_professional) =
        fixture(&db.pool).await;
    let service = Uuid::new_v4();
    sqlx::query("UPDATE clinics SET publication_status='published' WHERE id=$1")
        .bind(clinic)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Schedule Service',30,0,true)")
        .bind(service)
        .bind(clinic)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(&db.pool)
    .await
    .unwrap();

    let schedules = svc(&db.pool);
    schedules
        .replace(
            owner,
            ClinicId::new(clinic),
            ProfessionalId::new(professional),
            vec![interval(DayOfWeek::Thursday, "13:00:00", "15:00:00")],
        )
        .await
        .unwrap();
    let thursday = future_thursday();
    let friday_date = thursday + chrono::Duration::days(1);
    let starts_at = Utc.from_utc_datetime(&thursday.and_hms_opt(14, 0, 0).unwrap());
    let repository = PostgresAppointmentRepository::with_clock(
        db.pool.clone(),
        Arc::new(bookflow_backend::domain::SystemClock),
    );
    let request = bookflow_backend::domain::BookingRequest {
        clinic_id: clinic,
        patient_id: patient.as_uuid(),
        professional_id: professional,
        service_id: service,
        starts_at,
    };
    let appointment = book_at(
        &repository,
        request.clone(),
        starts_at - chrono::Duration::days(1),
    )
    .await
    .unwrap();

    schedules
        .replace(
            owner,
            ClinicId::new(clinic),
            ProfessionalId::new(professional),
            vec![interval(DayOfWeek::Friday, "09:00:00", "10:00:00")],
        )
        .await
        .unwrap();
    let persisted: (Uuid, Uuid, Uuid, Uuid, Uuid, chrono::DateTime<Utc>, chrono::DateTime<Utc>, String) =
        sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1")
            .bind(appointment.id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(persisted.0, appointment.id);
    assert_eq!(persisted.1, clinic);
    assert_eq!(persisted.2, patient.as_uuid());
    assert_eq!(persisted.3, professional);
    assert_eq!(persisted.4, service);
    assert_eq!(persisted.5, appointment.starts_at);
    assert_eq!(persisted.6, appointment.ends_at);
    assert_eq!(persisted.7, "confirmed");

    let stale = book_at(
        &repository,
        bookflow_backend::domain::BookingRequest {
            starts_at: starts_at + chrono::Duration::hours(1),
            ..request
        },
        starts_at - chrono::Duration::days(1),
    )
    .await;
    assert!(matches!(
        stale,
        Err(bookflow_backend::domain::DomainError::OutsideSchedule)
    ));

    let friday = book_at(
        &repository,
        bookflow_backend::domain::BookingRequest {
            starts_at: Utc.from_utc_datetime(&friday_date.and_hms_opt(9, 0, 0).unwrap()),
            ..bookflow_backend::domain::BookingRequest {
                clinic_id: clinic,
                patient_id: patient.as_uuid(),
                professional_id: professional,
                service_id: service,
                starts_at: Utc.from_utc_datetime(&friday_date.and_hms_opt(9, 0, 0).unwrap()),
            }
        },
        starts_at - chrono::Duration::days(1),
    )
    .await
    .unwrap();
    assert_ne!(friday.id, appointment.id);

    let thursday = list_availability(
        &repository,
        &format!("schedule-{}", clinic.simple()),
        professional,
        service,
        &thursday.to_string(),
    )
    .await
    .unwrap();
    let friday_availability = list_availability(
        &repository,
        &format!("schedule-{}", clinic.simple()),
        professional,
        service,
        &friday_date.to_string(),
    )
    .await
    .unwrap();
    assert!(thursday.slots.is_empty());
    assert!(!friday_availability.slots.is_empty());

    schedules
        .replace(
            owner,
            ClinicId::new(clinic),
            ProfessionalId::new(professional),
            vec![],
        )
        .await
        .unwrap();
    let empty = list_availability(
        &repository,
        &format!("schedule-{}", clinic.simple()),
        professional,
        service,
        &friday_date.to_string(),
    )
    .await
    .unwrap();
    assert!(empty.slots.is_empty());
    let empty_booking = book_at(
        &repository,
        bookflow_backend::domain::BookingRequest {
            starts_at: Utc.from_utc_datetime(&friday_date.and_hms_opt(9, 0, 0).unwrap()),
            ..request
        },
        starts_at - chrono::Duration::days(1),
    )
    .await;
    assert!(matches!(
        empty_booking,
        Err(bookflow_backend::domain::DomainError::OutsideSchedule)
    ));
    cleanup(db).await;
}
