use std::{future::Future, pin::Pin};

use crate::domain::{
    Appointment, Availability, BookingRequest, ClinicDetail, ClinicSummary, DomainError,
    booking_end, ensure_future,
};
use crate::profile::PatientProfile;

pub trait PatientProfileRepository: Send + Sync {
    fn get_profile<'a>(
        &'a self,
        user_id: uuid::Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Option<PatientProfile>, DomainError>> + Send + 'a>>;
    fn save_profile<'a>(
        &'a self,
        profile: PatientProfile,
    ) -> Pin<Box<dyn Future<Output = Result<bool, DomainError>> + Send + 'a>>;
}

pub trait AppointmentRepository: Send + Sync {
    fn get_profile<'a>(
        &'a self,
        _user_id: uuid::Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Option<PatientProfile>, DomainError>> + Send + 'a>>
    {
        Box::pin(async { Err(DomainError::Internal) })
    }
    fn save_profile<'a>(
        &'a self,
        _profile: PatientProfile,
    ) -> Pin<Box<dyn Future<Output = Result<bool, DomainError>> + Send + 'a>> {
        Box::pin(async { Err(DomainError::Internal) })
    }
    fn list_appointments_for_user<'a>(
        &'a self,
        patient_id: uuid::Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Appointment>, DomainError>> + Send + 'a>>;
    fn list_clinics<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ClinicSummary>, DomainError>> + Send + 'a>>;
    fn clinic_detail<'a>(
        &'a self,
        slug: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<ClinicDetail, DomainError>> + Send + 'a>>;
    fn availability<'a>(
        &'a self,
        slug: &'a str,
        professional_id: uuid::Uuid,
        service_id: uuid::Uuid,
        date: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Availability, DomainError>> + Send + 'a>>;
    fn service_duration_and_offering<'a>(
        &'a self,
        request: &'a BookingRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Option<i32>, DomainError>> + Send + 'a>>;
    fn create<'a>(
        &'a self,
        request: BookingRequest,
        ends_at: chrono::DateTime<chrono::Utc>,
    ) -> Pin<Box<dyn Future<Output = Result<Appointment, DomainError>> + Send + 'a>>;
}

pub async fn list_availability(
    repository: &dyn AppointmentRepository,
    slug: &str,
    professional_id: uuid::Uuid,
    service_id: uuid::Uuid,
    date: &str,
) -> Result<Availability, DomainError> {
    repository
        .availability(slug, professional_id, service_id, date)
        .await
}

pub async fn book(
    repository: &dyn AppointmentRepository,
    request: BookingRequest,
) -> Result<Appointment, DomainError> {
    book_at(repository, request, chrono::Utc::now()).await
}

pub async fn book_at(
    repository: &dyn AppointmentRepository,
    request: BookingRequest,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Appointment, DomainError> {
    ensure_future(request.starts_at, now)?;
    let duration = repository
        .service_duration_and_offering(&request)
        .await?
        .ok_or(DomainError::InvalidProfessionalService)?;
    let ends_at = booking_end(request.starts_at, duration)?;
    repository.create(request, ends_at).await
}
