use std::sync::Arc;

use bookflow_backend::{
    application::{AppointmentRepository, book},
    domain::{BookingRequest, Clock, DomainError},
    persistence::PostgresAppointmentRepository,
};
use chrono::{DateTime, TimeZone, Utc};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

struct FixedClock(DateTime<Utc>);

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

async fn test_pool() -> PgPool {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .expect("PostgreSQL connection failed");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("PostgreSQL migrations failed");

    pool
}

async fn fixture(pool: &PgPool) -> (BookingRequest, Uuid) {
    let clinic_id = Uuid::new_v4();
    let patient_id = Uuid::new_v4();
    let professional_id = Uuid::new_v4();
    let service_id = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2)")
        .bind(patient_id)
        .bind(format!("test-{patient_id}"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1, $2, 'Test Clinic', 'UTC', 'published')")
        .bind(clinic_id)
        .bind(format!("test-clinic-{clinic_id}"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals (id, clinic_id, display_name) VALUES ($1, $2, 'Test Professional')")
        .bind(professional_id).bind(clinic_id).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents) VALUES ($1, $2, 'Test Service', 30, 100)")
        .bind(service_id).bind(clinic_id).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO professional_services (professional_id, clinic_id, service_id) VALUES ($1, $2, $3)")
        .bind(professional_id).bind(clinic_id).bind(service_id).execute(pool).await.unwrap();
    (
        BookingRequest {
            clinic_id,
            patient_id,
            professional_id,
            service_id,
            starts_at: Utc.with_ymd_and_hms(2027, 1, 7, 14, 0, 0).unwrap(),
        },
        clinic_id,
    )
}

#[tokio::test]
async fn concurrent_overlapping_bookings_are_rejected_by_postgres() {
    let pool = test_pool().await;
    let (request, clinic_id) = fixture(&pool).await;
    let first = Arc::new(PostgresAppointmentRepository::new(pool.clone()));
    let second = Arc::new(PostgresAppointmentRepository::new(pool.clone()));
    let ends_at = request.starts_at + chrono::Duration::minutes(30);

    let (one, two) = tokio::join!(
        first.create(request.clone(), ends_at),
        second.create(request.clone(), ends_at),
    );

    assert!(matches!(
        (&one, &two),
        (Ok(_), Err(DomainError::AppointmentConflict))
            | (Err(DomainError::AppointmentConflict), Ok(_))
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id = $1")
        .bind(clinic_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn adjacent_and_cancelled_intervals_are_available_while_completed_intervals_are_not() {
    let pool = test_pool().await;
    let (request, _) = fixture(&pool).await;
    let repository = PostgresAppointmentRepository::new(pool.clone());
    let end = request.starts_at + chrono::Duration::minutes(30);
    repository.create(request.clone(), end).await.unwrap();

    let adjacent = BookingRequest {
        starts_at: end,
        ..request.clone()
    };
    assert!(
        repository
            .create(adjacent.clone(), end + chrono::Duration::minutes(30))
            .await
            .is_ok()
    );

    sqlx::query("UPDATE appointments SET status = 'cancelled' WHERE professional_id = $1 AND starts_at = $2")
        .bind(request.professional_id).bind(request.starts_at).execute(&pool).await.unwrap();
    assert!(repository.create(request.clone(), end).await.is_ok());

    sqlx::query("UPDATE appointments SET status = 'completed' WHERE professional_id = $1 AND starts_at = $2 AND status = 'confirmed'")
        .bind(request.professional_id).bind(request.starts_at).execute(&pool).await.unwrap();
    assert!(matches!(
        repository.create(request, end).await,
        Err(DomainError::AppointmentConflict)
    ));
}

#[tokio::test]
async fn availability_uses_schedule_duration_and_gist_occupancy() {
    let pool = test_pool().await;
    let (request, clinic_id) = fixture(&pool).await;
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','16:00')")
        .bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
    let repo = PostgresAppointmentRepository::new(pool.clone());
    let availability = repo
        .availability(
            &format!("test-clinic-{clinic_id}"),
            request.professional_id,
            request.service_id,
            "2027-01-07",
        )
        .await
        .unwrap();
    assert_eq!(availability.duration_minutes, 30);
    assert!(!availability.slots.is_empty());
    repo.create(
        request.clone(),
        request.starts_at + chrono::Duration::minutes(30),
    )
    .await
    .unwrap();
    let after = repo
        .availability(
            &format!("test-clinic-{clinic_id}"),
            request.professional_id,
            request.service_id,
            "2027-01-07",
        )
        .await
        .unwrap();
    assert!(
        !after
            .slots
            .iter()
            .any(|slot| slot.starts_at == request.starts_at)
    );
}

#[tokio::test]
async fn booking_rejects_inactive_resources_and_crossing_local_midnight() {
    let pool = test_pool().await;
    let (request, clinic_id) = fixture(&pool).await;
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'23:30','23:59')")
        .bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
    let repo = PostgresAppointmentRepository::new(pool.clone());
    let crossing = BookingRequest {
        starts_at: Utc.with_ymd_and_hms(2027, 1, 7, 23, 45, 0).unwrap(),
        ..request.clone()
    };
    assert!(matches!(
        book(&repo, crossing).await,
        Err(DomainError::OutsideSchedule)
    ));
    sqlx::query("UPDATE professionals SET active = false WHERE id = $1")
        .bind(request.professional_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        book(&repo, request.clone()).await,
        Err(DomainError::NotFound)
    ));
    sqlx::query("UPDATE professionals SET active = true WHERE id = $1")
        .bind(request.professional_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE clinics SET publication_status = 'draft' WHERE id = $1")
        .bind(clinic_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        book(&repo, request).await,
        Err(DomainError::NotFound)
    ));
}

#[tokio::test]
async fn availability_filters_past_slots_using_utc_across_clinic_timezones() {
    let pool = test_pool().await;
    let (request, clinic_id) = fixture(&pool).await;
    sqlx::query("UPDATE clinics SET timezone = 'America/Argentina/Buenos_Aires' WHERE id = $1")
        .bind(clinic_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'09:00','16:00')")
        .bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
    let repo = PostgresAppointmentRepository::with_clock(
        pool,
        Arc::new(FixedClock(
            Utc.with_ymd_and_hms(2027, 1, 7, 15, 0, 0).unwrap(),
        )),
    );
    let today = repo
        .availability(
            &format!("test-clinic-{clinic_id}"),
            request.professional_id,
            request.service_id,
            "2027-01-07",
        )
        .await
        .unwrap();
    assert!(
        today
            .slots
            .iter()
            .all(|slot| { slot.starts_at > Utc.with_ymd_and_hms(2027, 1, 7, 15, 0, 0).unwrap() })
    );
    let previous = repo
        .availability(
            &format!("test-clinic-{clinic_id}"),
            request.professional_id,
            request.service_id,
            "2027-01-06",
        )
        .await
        .unwrap();
    assert!(previous.slots.is_empty());
}

#[tokio::test]
async fn concurrent_bookings_for_different_professionals_succeed() {
    let pool = test_pool().await;
    let (first, clinic_id) = fixture(&pool).await;

    let second_professional = Uuid::new_v4();

    sqlx::query(
        "INSERT INTO professionals \
         (id, clinic_id, display_name) \
         VALUES ($1, $2, 'Second Professional')",
    )
    .bind(second_professional)
    .bind(clinic_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO professional_services \
         (professional_id, clinic_id, service_id) \
         VALUES ($1, $2, $3)",
    )
    .bind(second_professional)
    .bind(clinic_id)
    .bind(first.service_id)
    .execute(&pool)
    .await
    .unwrap();

    let second = BookingRequest {
        professional_id: second_professional,
        ..first.clone()
    };

    let end = first.starts_at + chrono::Duration::minutes(30);
    let repo = PostgresAppointmentRepository::new(pool.clone());

    let (one, two) = tokio::join!(repo.create(first, end), repo.create(second, end),);

    let one = one.unwrap();
    let two = two.unwrap();

    assert_ne!(one.id, two.id);
    assert_ne!(one.professional_id, two.professional_id);

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id = $1")
        .bind(clinic_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(count, 2);
}

#[tokio::test]
async fn existing_confirmed_booking_rejects_overlapping_insert() {
    let pool = test_pool().await;
    let (request, clinic_id) = fixture(&pool).await;
    let repo = PostgresAppointmentRepository::new(pool.clone());

    let end = request.starts_at + chrono::Duration::minutes(30);

    repo.create(request.clone(), end).await.unwrap();

    let overlapping = BookingRequest {
        starts_at: request.starts_at + chrono::Duration::minutes(15),
        ..request
    };

    let overlapping_end = overlapping.starts_at + chrono::Duration::minutes(30);

    assert!(matches!(
        repo.create(overlapping, overlapping_end).await,
        Err(DomainError::AppointmentConflict)
    ));

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id = $1")
        .bind(clinic_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(count, 1);
}
