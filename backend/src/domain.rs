use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppointmentStatus {
    Confirmed,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct Appointment {
    pub id: Uuid,
    pub clinic_id: Uuid,
    pub patient_id: Uuid,
    pub professional_id: Uuid,
    pub service_id: Uuid,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub status: AppointmentStatus,
}

#[derive(Debug, Clone)]
pub struct BookingRequest {
    pub clinic_id: Uuid,
    pub patient_id: Uuid,
    pub professional_id: Uuid,
    pub service_id: Uuid,
    pub starts_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClinicSummary {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub timezone: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct ClinicDetail {
    pub summary: ClinicSummary,
    pub professionals: Vec<ProfessionalSummary>,
    pub services: Vec<ServiceSummary>,
}
#[derive(Debug, Clone, Serialize)]
pub struct ProfessionalSummary {
    pub id: Uuid,
    pub display_name: String,
    pub service_ids: Vec<Uuid>,
}
#[derive(Debug, Clone, Serialize)]
pub struct ServiceSummary {
    pub id: Uuid,
    pub name: String,
    pub duration_minutes: i32,
    pub price_cents: i32,
}
#[derive(Debug, Clone, Serialize)]
pub struct Availability {
    pub clinic_id: Uuid,
    pub timezone: String,
    pub professional_id: Uuid,
    pub service_id: Uuid,
    pub date: String,
    pub duration_minutes: i32,
    pub slots: Vec<Slot>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Slot {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

pub fn booking_end(
    starts_at: DateTime<Utc>,
    duration_minutes: i32,
) -> Result<DateTime<Utc>, DomainError> {
    if duration_minutes <= 0 {
        return Err(DomainError::InvalidServiceDuration);
    }
    Ok(starts_at + Duration::minutes(i64::from(duration_minutes)))
}

#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("The requested resource was not found")]
    NotFound,
    #[error("The request is invalid")]
    InvalidRequest,
    #[error("Service duration must be positive")]
    InvalidServiceDuration,
    #[error("The professional does not offer the requested service for this clinic")]
    InvalidProfessionalService,
    #[error("The selected professional is unavailable for this interval")]
    AppointmentConflict,
    #[error("An internal error occurred")]
    Internal,
    #[error("The operation is forbidden")]
    Forbidden,
    #[error("The requested time is outside the professional schedule")]
    OutsideSchedule,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_end_from_service_duration() {
        let start = "2026-12-03T14:00:00Z".parse().unwrap();
        assert_eq!(
            booking_end(start, 30).unwrap(),
            "2026-12-03T14:30:00Z".parse::<DateTime<Utc>>().unwrap()
        );
    }

    #[test]
    fn rejects_non_positive_duration() {
        let start = "2026-12-03T14:00:00Z".parse().unwrap();
        assert!(booking_end(start, 0).is_err());
    }
}
