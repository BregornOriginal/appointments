use std::sync::Arc;

use bookflow_backend::{
    application::{book_at, list_availability},
    domain::{BookingRequest, DomainError},
    persistence::PostgresAppointmentRepository,
};
use chrono::{DateTime, TimeZone, Utc};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct FixedClock(DateTime<Utc>);

impl bookflow_backend::domain::Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_temporal_{}", Uuid::new_v4().simple());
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

#[tokio::test]
async fn production_availability_and_booking_reject_dst_gap_fold_and_transition_occurrences() {
    let db = db().await;
    let clinic = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let slug = format!("temporal-{}", clinic.simple());
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2)")
        .bind(patient)
        .bind(format!("temporal-{patient}"))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Temporal Clinic','America/New_York','published')")
        .bind(clinic)
        .bind(&slug)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Temporal Professional',true)")
        .bind(professional)
        .bind(clinic)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Temporal Service',30,0,true)")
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
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,0,'01:30','03:30'),($3,$2,0,'04:00','05:00'),($4,$2,1,'09:00','10:00')")
        .bind(Uuid::new_v4())
        .bind(professional)
        .bind(Uuid::new_v4())
        .bind(Uuid::new_v4())
        .execute(&db.pool)
        .await
        .unwrap();

    let repository = PostgresAppointmentRepository::with_clock(
        db.pool.clone(),
        Arc::new(FixedClock("2027-01-01T00:00:00Z".parse().unwrap())),
    );
    let spring = list_availability(&repository, &slug, professional, service, "2027-03-14")
        .await
        .unwrap();
    assert!(!spring.slots.is_empty());
    assert!(spring.slots.iter().all(|slot| {
        slot.starts_at >= "2027-03-14T08:00:00Z".parse::<DateTime<Utc>>().unwrap()
    }));
    assert!(
        spring.slots.iter().all(|slot| {
            slot.ends_at <= "2027-03-14T09:00:00Z".parse::<DateTime<Utc>>().unwrap()
        })
    );

    let fold = list_availability(&repository, &slug, professional, service, "2027-11-07")
        .await
        .unwrap();
    assert!(!fold.slots.is_empty());
    assert!(fold.slots.iter().all(|slot| {
        slot.starts_at >= "2027-11-07T09:00:00Z".parse::<DateTime<Utc>>().unwrap()
    }));
    let fold_booking = book_at(
        &repository,
        BookingRequest {
            clinic_id: clinic,
            patient_id: patient,
            professional_id: professional,
            service_id: service,
            starts_at: Utc.with_ymd_and_hms(2027, 11, 7, 6, 30, 0).unwrap(),
        },
        Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
    )
    .await;
    assert!(matches!(fold_booking, Err(DomainError::OutsideSchedule)));
    let normal = list_availability(&repository, &slug, professional, service, "2027-11-08")
        .await
        .unwrap();
    assert!(!normal.slots.is_empty());

    let gap_booking = book_at(
        &repository,
        BookingRequest {
            clinic_id: clinic,
            patient_id: patient,
            professional_id: professional,
            service_id: service,
            starts_at: Utc.with_ymd_and_hms(2027, 3, 14, 7, 30, 0).unwrap(),
        },
        Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
    )
    .await;
    assert!(matches!(gap_booking, Err(DomainError::OutsideSchedule)));
    cleanup(db).await;
}

#[tokio::test]
async fn invalid_persisted_timezone_is_not_hidden_by_empty_schedule() {
    let db = db().await;
    let clinic = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let slug = format!("empty-timezone-{}", clinic.simple());
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2)")
        .bind(patient)
        .bind(format!("empty-timezone-{patient}"))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Empty Schedule Clinic','UTC','published')")
        .bind(clinic)
        .bind(&slug)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Empty Schedule Professional',true)")
        .bind(professional)
        .bind(clinic)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Empty Schedule Service',30,0,true)")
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
    let repository = PostgresAppointmentRepository::with_clock(
        db.pool.clone(),
        Arc::new(FixedClock("2027-01-01T00:00:00Z".parse().unwrap())),
    );
    let valid = list_availability(&repository, &slug, professional, service, "2027-01-07")
        .await
        .unwrap();
    assert!(valid.slots.is_empty());
    sqlx::query("UPDATE clinics SET timezone='Not/A/Timezone' WHERE id=$1")
        .bind(clinic)
        .execute(&db.pool)
        .await
        .unwrap();
    let invalid = list_availability(&repository, &slug, professional, service, "2027-01-07").await;
    assert!(matches!(invalid, Err(DomainError::Internal)));
    let booking = book_at(
        &repository,
        BookingRequest {
            clinic_id: clinic,
            patient_id: patient,
            professional_id: professional,
            service_id: service,
            starts_at: Utc.with_ymd_and_hms(2027, 1, 7, 14, 0, 0).unwrap(),
        },
        Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
    )
    .await;
    assert!(matches!(booking, Err(DomainError::Internal)));
    cleanup(db).await;
}
