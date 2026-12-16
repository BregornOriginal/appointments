use std::sync::Arc;

use bookflow_backend::{
    application::{AppointmentRepository, book},
    domain::{BookingRequest, Clock, DomainError},
    global_authority_application::GlobalAuthorityApplicationService,
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
};
use chrono::{DateTime, Datelike, TimeZone, Utc};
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

async fn hold_clinic(
    pool: &PgPool,
    clinic_id: Uuid,
) -> (sqlx::Transaction<'_, sqlx::Postgres>, i32) {
    let mut tx = pool.begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
        .bind(clinic_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    (tx, pid)
}

async fn wait_for_clinic_waiters(pool: &PgPool, pid: i32) {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE '%FROM clinics WHERE id%' AND $1 = ANY(pg_blocking_pids(pid))")
                .bind(pid).fetch_one(pool).await.unwrap();
            if count >= 1 { return; }
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
}

async fn platform_admin(pool: &PgPool) -> bookflow_backend::identity::UserId {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('issuer',$1,$1)")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    let user = bookflow_backend::identity::UserId::new(id);
    bookflow_backend::global_authority_application::GlobalAuthorityApplicationService::new(
        pool.clone(),
    )
    .grant(user, "publication-concurrency")
    .await
    .unwrap();
    user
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
    let starts_at = {
        let today = Utc::now().date_naive();
        let days = (4 + 7 - today.weekday().num_days_from_sunday()) % 7 + 7;
        Utc.from_utc_datetime(
            &(today + chrono::Duration::days(i64::from(days)))
                .and_hms_opt(14, 0, 0)
                .unwrap(),
        )
    };
    (
        BookingRequest {
            clinic_id,
            patient_id,
            professional_id,
            service_id,
            starts_at,
        },
        clinic_id,
    )
}

#[tokio::test]
async fn concurrent_overlapping_bookings_are_rejected_by_postgres() {
    let pool = test_pool().await;
    let (request, clinic_id) = fixture(&pool).await;
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','17:00')")
        .bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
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
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','17:00')")
        .bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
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
            &request.starts_at.date_naive().to_string(),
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
            &request.starts_at.date_naive().to_string(),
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
        starts_at: Utc.from_utc_datetime(
            &request
                .starts_at
                .date_naive()
                .and_hms_opt(23, 45, 0)
                .unwrap(),
        ),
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
async fn published_booking_succeeds_and_unpublication_preserves_existing_appointment() {
    let pool = test_pool().await;
    let (request, _) = fixture(&pool).await;
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,4,'13:00','16:00')")
        .bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
    let repository = PostgresAppointmentRepository::new(pool.clone());
    let appointment = book(&repository, request.clone()).await.unwrap();
    let administrator = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(administrator)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('issuer',$1,$1)")
        .bind(administrator)
        .execute(&pool)
        .await
        .unwrap();
    let administrator = bookflow_backend::identity::UserId::new(administrator);
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(administrator, "publication-test")
        .await
        .unwrap();
    let platform = PlatformAdministrationService::new(pool.clone());
    platform
        .unpublish_clinic(
            administrator,
            bookflow_backend::clinic::ClinicId::new(request.clinic_id),
        )
        .await
        .unwrap();
    let persisted: (Uuid, chrono::DateTime<Utc>, chrono::DateTime<Utc>, String) =
        sqlx::query_as("SELECT id,starts_at,ends_at,status::text FROM appointments WHERE id=$1")
            .bind(appointment.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        persisted,
        (
            appointment.id,
            appointment.starts_at,
            appointment.ends_at,
            "confirmed".into()
        )
    );
    assert!(matches!(
        book(
            &repository,
            BookingRequest {
                starts_at: request.starts_at + chrono::Duration::hours(1),
                ..request
            }
        )
        .await,
        Err(DomainError::NotFound)
    ));
}

#[tokio::test]
async fn unpublication_commits_before_waiting_booking_is_rejected() {
    let pool = test_pool().await;
    let (request, clinic_id) = fixture(&pool).await;
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,4,'13:00','16:00')").bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
    let admin = platform_admin(&pool).await;
    let platform =
        bookflow_backend::platform_administration::PlatformAdministrationService::new(pool.clone());
    let (control, pid) = hold_clinic(&pool, clinic_id).await;
    let unpublish = tokio::spawn({
        let platform = platform.clone();
        async move {
            platform
                .unpublish_clinic(admin, bookflow_backend::clinic::ClinicId::new(clinic_id))
                .await
        }
    });
    wait_for_clinic_waiters(&pool, pid).await;
    let booking_request = request.clone();
    let booking = tokio::spawn({
        let pool = pool.clone();
        async move { book(&PostgresAppointmentRepository::new(pool), booking_request).await }
    });
    wait_for_clinic_waiters(&pool, pid).await;
    drop(control);
    assert!(unpublish.await.unwrap().unwrap().is_some());
    assert!(matches!(booking.await.unwrap(), Err(DomainError::NotFound)));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appointments WHERE clinic_id=$1")
            .bind(clinic_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit WHERE operation_type='clinic_unpublish' AND target_clinic_id=$1").bind(clinic_id).fetch_one(&pool).await.unwrap(), 1);
}

#[tokio::test]
async fn booking_commits_before_waiting_unpublication_preserves_appointment() {
    let pool = test_pool().await;
    let (request, clinic_id) = fixture(&pool).await;
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,4,'13:00','16:00')").bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
    let admin = platform_admin(&pool).await;
    let platform =
        bookflow_backend::platform_administration::PlatformAdministrationService::new(pool.clone());
    let (control, pid) = hold_clinic(&pool, clinic_id).await;
    let booking_request = request.clone();
    let booking = tokio::spawn({
        let pool = pool.clone();
        async move { book(&PostgresAppointmentRepository::new(pool), booking_request).await }
    });
    wait_for_clinic_waiters(&pool, pid).await;
    let unpublish = tokio::spawn({
        let platform = platform.clone();
        async move {
            platform
                .unpublish_clinic(admin, bookflow_backend::clinic::ClinicId::new(clinic_id))
                .await
        }
    });
    wait_for_clinic_waiters(&pool, pid).await;
    drop(control);
    let appointment = booking.await.unwrap().unwrap();
    assert!(unpublish.await.unwrap().unwrap().is_some());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appointments WHERE id=$1")
            .bind(appointment.id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT publication_status::text FROM clinics WHERE id=$1")
            .bind(clinic_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        "draft"
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit WHERE operation_type='clinic_unpublish' AND target_clinic_id=$1").bind(clinic_id).fetch_one(&pool).await.unwrap(), 1);
    assert!(matches!(
        book(
            &PostgresAppointmentRepository::new(pool.clone()),
            BookingRequest {
                starts_at: appointment.starts_at + chrono::Duration::hours(1),
                ..request_from_appointment(&appointment)
            }
        )
        .await,
        Err(DomainError::NotFound)
    ));
}

fn request_from_appointment(appointment: &bookflow_backend::domain::Appointment) -> BookingRequest {
    BookingRequest {
        clinic_id: appointment.clinic_id,
        patient_id: appointment.patient_id,
        professional_id: appointment.professional_id,
        service_id: appointment.service_id,
        starts_at: appointment.starts_at,
    }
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
    let fixed_now = request.starts_at + chrono::Duration::hours(1);
    let repo = PostgresAppointmentRepository::with_clock(pool, Arc::new(FixedClock(fixed_now)));
    let today = repo
        .availability(
            &format!("test-clinic-{clinic_id}"),
            request.professional_id,
            request.service_id,
            &request.starts_at.date_naive().to_string(),
        )
        .await
        .unwrap();
    assert!(today.slots.iter().all(|slot| slot.starts_at > fixed_now));
    let previous = repo
        .availability(
            &format!("test-clinic-{clinic_id}"),
            request.professional_id,
            request.service_id,
            &(request.starts_at.date_naive() - chrono::Duration::days(1)).to_string(),
        )
        .await
        .unwrap();
    assert!(previous.slots.is_empty());
}

#[tokio::test]
async fn concurrent_bookings_for_different_professionals_succeed() {
    let pool = test_pool().await;
    let (first, clinic_id) = fixture(&pool).await;
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','17:00')")
        .bind(Uuid::new_v4()).bind(first.professional_id).execute(&pool).await.unwrap();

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
    sqlx::query(
        "INSERT INTO professional_schedules \
         (id, professional_id, day_of_week, start_time, end_time) \
         VALUES ($1, $2, 4, '13:00', '17:00')",
    )
    .bind(Uuid::new_v4())
    .bind(second_professional)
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
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','17:00')")
        .bind(Uuid::new_v4()).bind(request.professional_id).execute(&pool).await.unwrap();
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
