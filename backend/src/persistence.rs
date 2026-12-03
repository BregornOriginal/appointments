use std::{future::Future, pin::Pin};

use sqlx::{PgPool, Row, postgres::PgDatabaseError};
use uuid::Uuid;

use crate::{
    application::AppointmentRepository,
    domain::{
        Appointment, AppointmentStatus, Availability, BookingRequest, ClinicDetail, ClinicSummary,
        DomainError, ProfessionalSummary, ServiceSummary, Slot,
    },
};

pub struct PostgresAppointmentRepository {
    pool: PgPool,
}
impl PostgresAppointmentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl AppointmentRepository for PostgresAppointmentRepository {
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
            let clinic = sqlx::query_as::<_, (Uuid,String,i32,String)>("SELECT id, timezone, EXTRACT(DOW FROM $2::date)::int, timezone FROM clinics WHERE slug = $1 AND publication_status = 'published'").bind(slug).bind(date).fetch_optional(&self.pool).await.map_err(|_| DomainError::Internal)?.ok_or(DomainError::NotFound)?;
            let (clinic_id, timezone, dow, _) = clinic;
            let service = sqlx::query_as::<_, (String,i32,i32)>("SELECT name, duration_minutes, price_cents FROM services WHERE id=$1 AND clinic_id=$2 AND active").bind(service_id).bind(clinic_id).fetch_optional(&self.pool).await.map_err(|_| DomainError::Internal)?.ok_or(DomainError::NotFound)?;
            let professional_exists = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM professionals WHERE id=$1 AND clinic_id=$2 AND active)").bind(professional_id).bind(clinic_id).fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !professional_exists {
                return Err(DomainError::NotFound);
            }
            let offered = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM professional_services WHERE professional_id=$1 AND service_id=$2 AND clinic_id=$3)").bind(professional_id).bind(service_id).bind(clinic_id).fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !offered {
                return Err(DomainError::InvalidProfessionalService);
            }
            let windows = sqlx::query_as::<_, (chrono::DateTime<chrono::Utc>,chrono::DateTime<chrono::Utc>)>("SELECT (($2::date + start_time) AT TIME ZONE $3), (($2::date + end_time) AT TIME ZONE $3) FROM professional_schedules WHERE professional_id=$1 AND day_of_week=$4 ORDER BY start_time").bind(professional_id).bind(date).bind(&timezone).bind(dow).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?;
            let occupied = sqlx::query_as::<_, (chrono::DateTime<chrono::Utc>,chrono::DateTime<chrono::Utc>)>("SELECT starts_at, ends_at FROM appointments WHERE professional_id=$1 AND status IN ('confirmed','completed') AND starts_at < (($2::date + interval '1 day') AT TIME ZONE $3) AND ends_at > (($2::date) AT TIME ZONE $3)").bind(professional_id).bind(date).bind(&timezone).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?;
            let mut merged: Vec<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)> =
                Vec::new();
            for (start, end) in windows {
                if let Some(last) = merged.last_mut() {
                    if start <= last.1 {
                        if end > last.1 {
                            last.1 = end;
                        }
                        continue;
                    }
                }
                merged.push((start, end));
            }
            let duration = chrono::Duration::minutes(i64::from(service.1));
            let mut slots = Vec::new();
            for (start, end) in merged {
                let mut cursor = start;
                while cursor + duration <= end {
                    let slot_end = cursor + duration;
                    if !occupied.iter().any(|(a, b)| cursor < *b && slot_end > *a) {
                        slots.push(Slot {
                            starts_at: cursor,
                            ends_at: slot_end,
                        });
                    }
                    cursor = slot_end;
                }
            }
            let _ = date_value;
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
    fn find_user_id_by_external_subject<'a>(
        &'a self,
        external_subject: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<Uuid>, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            sqlx::query_scalar("SELECT id FROM users WHERE external_subject = $1")
                .bind(external_subject)
                .fetch_optional(&self.pool)
                .await
                .map_err(|_| DomainError::Internal)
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
            let in_schedule = sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM professional_schedules ps JOIN clinics c ON c.id = $1 WHERE ps.professional_id = $2 AND (($3 AT TIME ZONE c.timezone)::date = (($3 + ($4 || ' minutes')::interval) AT TIME ZONE c.timezone)::date) AND ps.day_of_week = EXTRACT(DOW FROM ($3 AT TIME ZONE c.timezone))::int AND ps.start_time <= ($3 AT TIME ZONE c.timezone)::time AND ps.end_time >= (($3 + ($4 || ' minutes')::interval) AT TIME ZONE c.timezone)::time)")
                .bind(request.clinic_id).bind(request.professional_id).bind(request.starts_at).bind(duration).fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !in_schedule {
                return Err(DomainError::OutsideSchedule);
            }
            Ok(Some(duration))
        })
    }
    fn create<'a>(
        &'a self,
        request: BookingRequest,
        ends_at: chrono::DateTime<chrono::Utc>,
    ) -> Pin<Box<dyn Future<Output = Result<Appointment, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let id = Uuid::new_v4();
            let result = sqlx::query("INSERT INTO appointments (id, clinic_id, patient_id, professional_id, service_id, starts_at, ends_at, status) VALUES ($1,$2,$3,$4,$5,$6,$7,'confirmed')")
                .bind(id).bind(request.clinic_id).bind(request.patient_id).bind(request.professional_id).bind(request.service_id).bind(request.starts_at).bind(ends_at).execute(&self.pool).await;
            match result {
                Ok(_) => Ok(Appointment {
                    id,
                    clinic_id: request.clinic_id,
                    patient_id: request.patient_id,
                    professional_id: request.professional_id,
                    service_id: request.service_id,
                    starts_at: request.starts_at,
                    ends_at,
                    status: AppointmentStatus::Confirmed,
                }),
                Err(error) if is_exclusion_conflict(&error) => {
                    Err(DomainError::AppointmentConflict)
                }
                Err(_) => Err(DomainError::Internal),
            }
        })
    }
}

fn is_exclusion_conflict(error: &sqlx::Error) -> bool {
    matches!(error.as_database_error().and_then(|error| error.try_downcast_ref::<PgDatabaseError>()), Some(error) if error.code() == "23P01")
}
