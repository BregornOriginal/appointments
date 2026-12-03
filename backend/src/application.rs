use std::{future::Future, pin::Pin};

use crate::domain::{
    Appointment, Availability, BookingRequest, ClinicDetail, ClinicSummary, DomainError,
    booking_end,
};

pub trait AppointmentRepository: Send + Sync {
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
    fn find_user_id_by_external_subject<'a>(
        &'a self,
        external_subject: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<uuid::Uuid>, DomainError>> + Send + 'a>>;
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
    let duration = repository
        .service_duration_and_offering(&request)
        .await?
        .ok_or(DomainError::InvalidProfessionalService)?;
    let ends_at = booking_end(request.starts_at, duration)?;
    repository.create(request, ends_at).await
}
