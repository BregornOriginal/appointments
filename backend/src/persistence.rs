use std::{future::Future, pin::Pin};

use chrono::{Datelike, NaiveDate, NaiveTime, Timelike};
use sqlx::{PgPool, Row, postgres::PgDatabaseError};
use uuid::Uuid;

use crate::{
    application::AppointmentRepository,
    domain::{
        Appointment, AppointmentStatus, Availability, BookingRequest, ClinicDetail, ClinicSummary,
        Clock, DomainError, ProfessionalSummary, ServiceSummary, Slot, SystemClock, booking_end,
    },
    profile::PatientProfile,
    temporal,
};

pub struct PostgresAppointmentRepository {
    pool: PgPool,
    clock: std::sync::Arc<dyn Clock>,
}
impl PostgresAppointmentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_clock(pool, std::sync::Arc::new(SystemClock))
    }

    pub fn with_clock(pool: PgPool, clock: std::sync::Arc<dyn Clock>) -> Self {
        Self { pool, clock }
    }
}

impl AppointmentRepository for PostgresAppointmentRepository {
    fn get_profile<'a>(
        &'a self,
        user_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Option<PatientProfile>, DomainError>> + Send + 'a>>
    {
        <Self as crate::application::PatientProfileRepository>::get_profile(self, user_id)
    }

    fn save_profile<'a>(
        &'a self,
        profile: PatientProfile,
    ) -> Pin<Box<dyn Future<Output = Result<bool, DomainError>> + Send + 'a>> {
        <Self as crate::application::PatientProfileRepository>::save_profile(self, profile)
    }

    fn list_appointments_for_user<'a>(
        &'a self,
        patient_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Appointment>, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let rows = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid, Uuid, chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>, String)>("SELECT id, clinic_id, patient_id, professional_id, service_id, starts_at, ends_at, status::text FROM appointments WHERE patient_id = $1 ORDER BY starts_at ASC")
                .bind(patient_id).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?;
            rows.into_iter()
                .map(
                    |(
                        id,
                        clinic_id,
                        patient_id,
                        professional_id,
                        service_id,
                        starts_at,
                        ends_at,
                        status,
                    )| {
                        let status = match status.as_str() {
                            "confirmed" => AppointmentStatus::Confirmed,
                            "completed" => AppointmentStatus::Completed,
                            "cancelled" => AppointmentStatus::Cancelled,
                            _ => return Err(DomainError::Internal),
                        };
                        Ok(Appointment {
                            id,
                            clinic_id,
                            patient_id,
                            professional_id,
                            service_id,
                            starts_at,
                            ends_at,
                            status,
                        })
                    },
                )
                .collect()
        })
    }
    fn list_clinics<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ClinicSummary>, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            sqlx::query_as::<_, (Uuid, String, String, String)>("SELECT id, slug, name, timezone FROM clinics WHERE publication_status = 'published' ORDER BY name").fetch_all(&self.pool).await.map(|rows| rows.into_iter().map(|(id,slug,name,timezone)| ClinicSummary{id,slug,name,timezone}).collect()).map_err(|_| DomainError::Internal)
        })
    }

    fn clinic_detail<'a>(
        &'a self,
        slug: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<ClinicDetail, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let summary = sqlx::query_as::<_, (Uuid, String, String, String)>("SELECT id, slug, name, timezone FROM clinics WHERE slug = $1 AND publication_status = 'published'").bind(slug).fetch_optional(&self.pool).await.map_err(|_| DomainError::Internal)?.map(|(id,slug,name,timezone)| ClinicSummary{id,slug,name,timezone}).ok_or(DomainError::NotFound)?;
            let professionals = sqlx::query_as::<_, (Uuid, String)> ("SELECT id, display_name FROM professionals WHERE clinic_id = $1 AND active ORDER BY display_name").bind(summary.id).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?;
            let mut ps = Vec::new();
            for (id, display_name) in professionals {
                let service_ids = sqlx::query_scalar("SELECT service_id FROM professional_services WHERE professional_id = $1 ORDER BY service_id").bind(id).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?;
                ps.push(ProfessionalSummary {
                    id,
                    display_name,
                    service_ids,
                });
            }
            let services = sqlx::query_as::<_, (Uuid, String, i32, i32)>("SELECT id, name, duration_minutes, price_cents FROM services WHERE clinic_id = $1 AND active ORDER BY name").bind(summary.id).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?.into_iter().map(|(id,name,duration_minutes,price_cents)| ServiceSummary{id,name,duration_minutes,price_cents}).collect();
            Ok(ClinicDetail {
                summary,
                professionals: ps,
                services,
            })
        })
    }

    fn availability<'a>(
        &'a self,
        slug: &'a str,
        professional_id: Uuid,
        service_id: Uuid,
        date: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Availability, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let date_value = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .map_err(|_| DomainError::InvalidRequest)?;
            let (clinic_id, timezone) = sqlx::query_as::<_, (Uuid, String)>(
                "SELECT id, timezone FROM clinics WHERE slug = $1 AND publication_status = 'published'",
            )
            .bind(slug)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?
            .ok_or(DomainError::NotFound)?;
            let dow = date_value.weekday().num_days_from_sunday() as i16;
            temporal::validate_timezone(&timezone).map_err(|_| DomainError::Internal)?;
            let service = sqlx::query_as::<_, (String,i32,i32)>("SELECT name, duration_minutes, price_cents FROM services WHERE id=$1 AND clinic_id=$2 AND active").bind(service_id).bind(clinic_id).fetch_optional(&self.pool).await.map_err(|_| DomainError::Internal)?.ok_or(DomainError::NotFound)?;
            let professional_exists = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM professionals WHERE id=$1 AND clinic_id=$2 AND active)").bind(professional_id).bind(clinic_id).fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !professional_exists {
                return Err(DomainError::NotFound);
            }
            let offered = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM professional_services WHERE professional_id=$1 AND service_id=$2 AND clinic_id=$3)").bind(professional_id).bind(service_id).bind(clinic_id).fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !offered {
                return Err(DomainError::InvalidProfessionalService);
            }
            let schedule_rows = sqlx::query_as::<_, (String, String)>(
                "SELECT start_time::text, end_time::text FROM professional_schedules WHERE professional_id=$1 AND day_of_week=$2 ORDER BY start_time, end_time",
            )
            .bind(professional_id)
            .bind(dow)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?;
            let windows = eligible_schedule_occurrences(date_value, &timezone, schedule_rows)?;
            let occupied = sqlx::query_as::<_, (chrono::DateTime<chrono::Utc>,chrono::DateTime<chrono::Utc>)>("SELECT starts_at, ends_at FROM appointments WHERE professional_id=$1 AND status IN ('confirmed','completed')")
                .bind(professional_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|_| DomainError::Internal)?;
            let duration = chrono::Duration::minutes(i64::from(service.1));
            let mut slots = Vec::new();
            let now = self.clock.now();
            for (start, end) in windows {
                let mut cursor = start;
                while cursor + duration <= end {
                    let slot_end = cursor + duration;
                    if cursor > now && !occupied.iter().any(|(a, b)| cursor < *b && slot_end > *a) {
                        slots.push(Slot {
                            starts_at: cursor,
                            ends_at: slot_end,
                        });
                    }
                    cursor = slot_end;
                }
            }
            Ok(Availability {
                clinic_id,
                timezone,
                professional_id,
                service_id,
                date: date.to_owned(),
                duration_minutes: service.1,
                slots,
            })
        })
    }
    fn service_duration_and_offering<'a>(
        &'a self,
        request: &'a BookingRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Option<i32>, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let published = sqlx::query_scalar::<_, bool>(
                "SELECT publication_status = 'published' FROM clinics WHERE id = $1",
            )
            .bind(request.clinic_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?
            .ok_or(DomainError::NotFound)?;
            if !published {
                return Err(DomainError::NotFound);
            }
            let professional =
                sqlx::query("SELECT clinic_id, active FROM professionals WHERE id = $1")
                    .bind(request.professional_id)
                    .fetch_optional(&self.pool)
                    .await
                    .map_err(|_| DomainError::Internal)?
                    .ok_or(DomainError::NotFound)?;
            if !professional.get::<bool, _>("active") {
                return Err(DomainError::NotFound);
            }
            let service = sqlx::query(
                "SELECT clinic_id, duration_minutes, active FROM services WHERE id = $1",
            )
            .bind(request.service_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?
            .ok_or(DomainError::NotFound)?;
            if !service.get::<bool, _>("active") {
                return Err(DomainError::NotFound);
            }
            let professional_clinic: Uuid = professional.get("clinic_id");
            let service_clinic: Uuid = service.get("clinic_id");
            if professional_clinic != request.clinic_id || service_clinic != request.clinic_id {
                return Ok(None);
            }
            let offering = sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM professional_services WHERE professional_id = $1 AND service_id = $2 AND clinic_id = $3)")
                .bind(request.professional_id).bind(request.service_id).bind(request.clinic_id)
                .fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !offering {
                return Ok(None);
            }
            let duration: i32 = service.get("duration_minutes");
            Ok(Some(duration))
        })
    }
    fn create<'a>(
        &'a self,
        request: BookingRequest,
        ends_at: chrono::DateTime<chrono::Utc>,
    ) -> Pin<Box<dyn Future<Output = Result<Appointment, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let appointment = Appointment {
                id: Uuid::new_v4(),
                clinic_id: request.clinic_id,
                patient_id: request.patient_id,
                professional_id: request.professional_id,
                service_id: request.service_id,
                starts_at: request.starts_at,
                ends_at,
                status: AppointmentStatus::Confirmed,
            };
            for attempt in 1..=MAX_INSERT_ATTEMPTS {
                let mut tx = self.pool.begin().await.map_err(|_| DomainError::Internal)?;
                sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
                    .execute(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?;
                let (published, timezone): (bool, String) = sqlx::query_as(
                    "SELECT publication_status = 'published', timezone FROM clinics WHERE id=$1 FOR UPDATE",
                )
                .bind(appointment.clinic_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?
                .ok_or(DomainError::NotFound)?;
                if !published {
                    return Err(DomainError::NotFound);
                }
                let professional_active: Option<bool> = sqlx::query_scalar(
                    "SELECT active FROM professionals WHERE id=$1 AND clinic_id=$2",
                )
                .bind(appointment.professional_id)
                .bind(appointment.clinic_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?;
                if professional_active != Some(true) {
                    return Err(DomainError::NotFound);
                }
                let service = sqlx::query("SELECT clinic_id, duration_minutes, active FROM services WHERE id=$1 AND clinic_id=$2")
                    .bind(appointment.service_id)
                    .bind(appointment.clinic_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?
                    .ok_or(DomainError::NotFound)?;
                if !service.get::<bool, _>("active") {
                    return Err(DomainError::NotFound);
                }
                let offered = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM professional_services WHERE professional_id=$1 AND service_id=$2 AND clinic_id=$3)")
                    .bind(appointment.professional_id)
                    .bind(appointment.service_id)
                    .bind(appointment.clinic_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?;
                if !offered {
                    return Err(DomainError::InvalidProfessionalService);
                }
                let current_duration: i32 = service.get("duration_minutes");
                let current_end = booking_end(appointment.starts_at, current_duration)?;
                if current_end != appointment.ends_at {
                    return Err(DomainError::InvalidProfessionalService);
                }
                let local_date = temporal::local_date_for_instant(appointment.starts_at, &timezone)
                    .map_err(|_| DomainError::Internal)?;
                let dow = local_date.weekday().num_days_from_sunday() as i16;
                let schedule_rows = sqlx::query_as::<_, (String, String)>(
                    "SELECT start_time::text, end_time::text FROM professional_schedules WHERE professional_id=$1 AND day_of_week=$2 ORDER BY start_time, end_time",
                )
                .bind(appointment.professional_id)
                .bind(dow)
                .fetch_all(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?;
                let covered = eligible_schedule_occurrences(local_date, &timezone, schedule_rows)?
                    .into_iter()
                    .any(|(start, end)| {
                        start <= appointment.starts_at && end >= appointment.ends_at
                    });
                if !covered {
                    return Err(DomainError::OutsideSchedule);
                }
                let result = sqlx::query(
                    "INSERT INTO appointments \
                     (id, clinic_id, patient_id, professional_id, \
                      service_id, starts_at, ends_at, status) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7,'confirmed')",
                )
                .bind(appointment.id)
                .bind(appointment.clinic_id)
                .bind(appointment.patient_id)
                .bind(appointment.professional_id)
                .bind(appointment.service_id)
                .bind(appointment.starts_at)
                .bind(appointment.ends_at)
                .execute(&mut *tx)
                .await;
                match result {
                    Ok(_) => {
                        tx.commit().await.map_err(|_| DomainError::Internal)?;
                        if attempt > 1 {
                            tracing::info!(attempts = attempt, "appointment_insert_recovered");
                        }
                        return Ok(appointment);
                    }
                    Err(error) => match classify_insert_error(&error) {
                        InsertFailure::Conflict => return Err(DomainError::AppointmentConflict),
                        InsertFailure::Deadlock if attempt < MAX_INSERT_ATTEMPTS => {
                            tx.rollback().await.map_err(|_| DomainError::Internal)?;
                            tokio::time::sleep(INSERT_RETRY_DELAY).await;
                        }
                        InsertFailure::Deadlock | InsertFailure::Other => {
                            return Err(DomainError::Internal);
                        }
                    },
                }
            }
            Err(DomainError::Internal)
        })
    }
}

impl crate::application::PatientProfileRepository for PostgresAppointmentRepository {
    fn get_profile<'a>(
        &'a self,
        user_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Option<PatientProfile>, DomainError>> + Send + 'a>>
    {
        Box::pin(async move {
            sqlx::query_as::<_, (Uuid,String,String,Option<String>,Option<String>,Option<chrono::NaiveDate>,Option<String>,Option<String>,Option<String>,Option<String>)>("SELECT user_id, first_name, last_name, document_type, document_number, birth_date, contact_email, phone, province, city FROM patient_profiles WHERE user_id=$1")
                .bind(user_id).fetch_optional(&self.pool).await.map_err(|_| DomainError::Internal).map(|row| row.map(|(user_id,first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city)| PatientProfile { user_id: crate::identity::UserId::new(user_id), first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city }))
        })
    }
    fn save_profile<'a>(
        &'a self,
        profile: PatientProfile,
    ) -> Pin<Box<dyn Future<Output = Result<bool, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let exists = sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM patient_profiles WHERE user_id=$1)",
            )
            .bind(profile.user_id.as_uuid())
            .fetch_one(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?;
            sqlx::query("INSERT INTO patient_profiles (user_id,first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT (user_id) DO UPDATE SET first_name=EXCLUDED.first_name,last_name=EXCLUDED.last_name,document_type=EXCLUDED.document_type,document_number=EXCLUDED.document_number,birth_date=EXCLUDED.birth_date,contact_email=EXCLUDED.contact_email,phone=EXCLUDED.phone,province=EXCLUDED.province,city=EXCLUDED.city,updated_at=now()")
                .bind(profile.user_id.as_uuid()).bind(profile.first_name).bind(profile.last_name).bind(profile.document_type).bind(profile.document_number).bind(profile.birth_date).bind(profile.contact_email).bind(profile.phone).bind(profile.province).bind(profile.city).execute(&self.pool).await.map_err(|_| DomainError::Internal)?;
            Ok(!exists)
        })
    }
}

const MAX_INSERT_ATTEMPTS: usize = 3;
const INSERT_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(50);
type UtcInterval = (chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>);

#[derive(Debug, Clone, Copy)]
enum InsertFailure {
    Conflict,
    Deadlock,
    Other,
}

fn classify_insert_error(error: &sqlx::Error) -> InsertFailure {
    match error
        .as_database_error()
        .and_then(|error| error.try_downcast_ref::<PgDatabaseError>())
    {
        Some(error) if error.code() == "23P01" => InsertFailure::Conflict,
        Some(error) if error.code() == "40P01" => InsertFailure::Deadlock,
        _ => InsertFailure::Other,
    }
}

fn eligible_schedule_occurrences(
    date: NaiveDate,
    timezone: &str,
    rows: Vec<(String, String)>,
) -> Result<Vec<UtcInterval>, DomainError> {
    let mut occurrences = Vec::with_capacity(rows.len());
    for (start_text, end_text) in rows {
        let start = parse_schedule_time(&start_text)?;
        let end = parse_schedule_time(&end_text)?;
        match temporal::resolve_schedule_occurrence(date, start, end, timezone) {
            Ok(Some(occurrence)) => occurrences.push((occurrence.starts_at, occurrence.ends_at)),
            Ok(None) | Err(temporal::TemporalEligibilityError::InvalidLocalValue) => {}
            Err(_) => return Err(DomainError::Internal),
        }
    }
    Ok(occurrences)
}

fn parse_schedule_time(value: &str) -> Result<NaiveTime, DomainError> {
    if value.starts_with("24:") {
        return Err(DomainError::Internal);
    }
    let parsed =
        NaiveTime::parse_from_str(value, "%H:%M:%S%.f").map_err(|_| DomainError::Internal)?;
    if parsed.nanosecond() % 1_000 != 0 {
        return Err(DomainError::Internal);
    }
    Ok(parsed)
}

#[allow(dead_code)]
async fn insert_with_retry<F, Fut>(
    appointment: Appointment,
    mut insert: F,
) -> Result<Appointment, DomainError>
where
    F: FnMut(Appointment) -> Fut,
    Fut: Future<Output = Result<(), InsertFailure>>,
{
    for attempt in 1..=MAX_INSERT_ATTEMPTS {
        match insert(appointment.clone()).await {
            Ok(()) => {
                if attempt > 1 {
                    tracing::info!(attempts = attempt, "appointment_insert_recovered");
                }
                return Ok(appointment);
            }

            Err(InsertFailure::Conflict) => {
                return Err(DomainError::AppointmentConflict);
            }

            Err(InsertFailure::Deadlock) if attempt < MAX_INSERT_ATTEMPTS => {
                tracing::warn!(
                    sqlstate = "40P01",
                    attempt,
                    max_attempts = MAX_INSERT_ATTEMPTS,
                    "appointment_insert_retry"
                );

                tokio::time::sleep(INSERT_RETRY_DELAY).await;
            }

            Err(InsertFailure::Deadlock) => {
                tracing::error!(
                    sqlstate = "40P01",
                    attempts = attempt,
                    "appointment_insert_retries_exhausted"
                );

                return Err(DomainError::Internal);
            }

            Err(InsertFailure::Other) => {
                return Err(DomainError::Internal);
            }
        }
    }

    Err(DomainError::Internal)
}

#[cfg(test)]
mod retry_tests {
    use super::*;
    use std::{collections::VecDeque, future::ready};

    fn appointment() -> Appointment {
        Appointment {
            id: Uuid::new_v4(),
            clinic_id: Uuid::new_v4(),
            patient_id: Uuid::new_v4(),
            professional_id: Uuid::new_v4(),
            service_id: Uuid::new_v4(),
            starts_at: "2026-12-03T14:00:00Z".parse().unwrap(),
            ends_at: "2026-12-03T14:30:00Z".parse().unwrap(),
            status: AppointmentStatus::Confirmed,
        }
    }

    async fn run_sequence(
        sequence: Vec<Result<(), InsertFailure>>,
    ) -> (Result<Appointment, DomainError>, usize) {
        let mut outcomes = VecDeque::from(sequence);
        let mut attempts = 0;

        let result = insert_with_retry(appointment(), |_| {
            attempts += 1;
            ready(outcomes.pop_front().expect("Unexpected attempt"))
        })
        .await;

        (result, attempts)
    }

    #[tokio::test]
    async fn tu01_success_without_retry() {
        let (result, attempts) = run_sequence(vec![Ok(())]).await;
        assert!(result.is_ok());
        assert_eq!(attempts, 1);
    }

    #[tokio::test]
    async fn tu02_conflict_without_retry() {
        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Conflict)]).await;

        assert!(matches!(result, Err(DomainError::AppointmentConflict)));
        assert_eq!(attempts, 1);
    }

    #[tokio::test]
    async fn tu03_deadlock_then_success() {
        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Deadlock), Ok(())]).await;

        assert!(result.is_ok());
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn tu04_deadlock_then_conflict() {
        let (result, attempts) = run_sequence(vec![
            Err(InsertFailure::Deadlock),
            Err(InsertFailure::Conflict),
        ])
        .await;

        assert!(matches!(result, Err(DomainError::AppointmentConflict)));
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn tu05_two_deadlocks_then_success() {
        let (result, attempts) = run_sequence(vec![
            Err(InsertFailure::Deadlock),
            Err(InsertFailure::Deadlock),
            Ok(()),
        ])
        .await;

        assert!(result.is_ok());
        assert_eq!(attempts, 3);
    }

    #[tokio::test]
    async fn tu06_retry_budget_exhausted() {
        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Deadlock); 3]).await;

        assert!(matches!(result, Err(DomainError::Internal)));
        assert_eq!(attempts, 3);
    }

    #[tokio::test]
    async fn tu07_other_error_without_retry() {
        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Other)]).await;

        assert!(matches!(result, Err(DomainError::Internal)));
        assert_eq!(attempts, 1);
    }

    #[tokio::test]
    async fn tu08_deadlock_then_other_error() {
        let (result, attempts) = run_sequence(vec![
            Err(InsertFailure::Deadlock),
            Err(InsertFailure::Other),
        ])
        .await;

        assert!(matches!(result, Err(DomainError::Internal)));
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn tu09_preserves_uuid_and_parameters() {
        let original = appointment();
        let expected = serde_json::to_value(&original).unwrap();
        let mut attempts = 0;

        let result = insert_with_retry(original, |candidate| {
            assert_eq!(serde_json::to_value(&candidate).unwrap(), expected);

            attempts += 1;

            ready(if attempts == 1 {
                Err(InsertFailure::Deadlock)
            } else {
                Ok(())
            })
        })
        .await;

        assert_eq!(attempts, 2);
        assert_eq!(serde_json::to_value(result.unwrap()).unwrap(), expected);
    }

    #[tokio::test]
    async fn tv01_postgres_sqlstate_classification() {
        let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");

        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .expect("PostgreSQL connection failed");

        for (state, expected) in [
            ("40P01", "deadlock"),
            ("23P01", "conflict"),
            ("40001", "other"),
            ("23505", "other"),
        ] {
            let statement = format!(
                "DO $$ BEGIN RAISE EXCEPTION \
                 'Verification error' USING ERRCODE = '{state}'; END $$;"
            );

            let error = sqlx::query(&statement)
                .execute(&pool)
                .await
                .expect_err("Expected PostgreSQL error");

            let database_error = error.as_database_error().expect("Expected database error");

            assert_eq!(database_error.code().as_deref(), Some(state));

            let actual = match classify_insert_error(&error) {
                InsertFailure::Deadlock => "deadlock",
                InsertFailure::Conflict => "conflict",
                InsertFailure::Other => "other",
            };

            assert_eq!(actual, expected, "SQLSTATE {state}");
        }

        assert!(matches!(
            classify_insert_error(&sqlx::Error::PoolClosed),
            InsertFailure::Other
        ));
    }

    #[tokio::test]
    async fn tv02a_retry_waits_are_respected() {
        let mut timestamps = Vec::new();

        let result = insert_with_retry(appointment(), |_| {
            timestamps.push(std::time::Instant::now());

            ready(if timestamps.len() < 3 {
                Err(InsertFailure::Deadlock)
            } else {
                Ok(())
            })
        })
        .await;

        assert!(result.is_ok());
        assert_eq!(timestamps.len(), 3);

        for pair in timestamps.windows(2) {
            let elapsed = pair[1].duration_since(pair[0]);

            assert!(
                elapsed >= std::time::Duration::from_millis(50),
                "Retry occurred too early: {elapsed:?}"
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tv02b_retry_logging_events() {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct LogBuffer(Arc<Mutex<Vec<u8>>>, std::thread::ThreadId);

        impl Write for LogBuffer {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if std::thread::current().id() == self.1 {
                    self.0.lock().unwrap().extend_from_slice(bytes);
                }
                Ok(bytes.len())
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let buffer = Arc::new(Mutex::new(Vec::new()));
        let writer = LogBuffer(buffer.clone(), std::thread::current().id());

        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_ansi(false)
            .without_time()
            .with_writer(move || writer.clone())
            .finish();

        tracing::subscriber::set_global_default(subscriber)
            .expect("Unable to install test subscriber");

        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Deadlock), Ok(())]).await;

        assert!(result.is_ok());
        assert_eq!(attempts, 2);

        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Deadlock); 3]).await;

        assert!(matches!(result, Err(DomainError::Internal)));
        assert_eq!(attempts, 3);

        let logs = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();

        assert_eq!(logs.matches("appointment_insert_retry").count(), 3);

        assert_eq!(logs.matches("appointment_insert_recovered").count(), 1);

        assert_eq!(
            logs.matches("appointment_insert_retries_exhausted").count(),
            1
        );

        assert!(logs.lines().any(|line| {
            line.contains("WARN")
                && line.contains("appointment_insert_retry")
                && line.contains("40P01")
                && line.contains("max_attempts=3")
        }));

        assert!(logs.lines().any(|line| {
            line.contains("INFO")
                && line.contains("appointment_insert_recovered")
                && line.contains("attempts=2")
        }));

        assert!(logs.lines().any(|line| {
            line.contains("ERROR")
                && line.contains("appointment_insert_retries_exhausted")
                && line.contains("attempts=3")
                && line.contains("40P01")
        }));
    }
}
