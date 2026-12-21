use std::{future::Future, pin::Pin};

use crate::domain::{
    Appointment, Availability, BookingRequest, ClinicDetail, ClinicSummary, DomainError,
    booking_end, ensure_future,
};
use crate::geographic::{DirectoryProfileFields, ProtectedDirectoryProfile};
use crate::profile::PatientProfile;
use crate::public_directory::{
    PublicClinicDetail, PublicClinicPage, PublicClinicProfile, PublicClinicSummary,
    PublicDirectoryQuery,
};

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
    fn replace_directory_profile<'a>(
        &'a self,
        _clinic_id: uuid::Uuid,
        _actor_user_id: uuid::Uuid,
        _locality_id: Option<String>,
        _fields: DirectoryProfileFields,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Option<ProtectedDirectoryProfile>, DomainError>> + Send + 'a,
        >,
    > {
        Box::pin(async { Err(DomainError::Internal) })
    }
    fn get_directory_profile<'a>(
        &'a self,
        _clinic_id: uuid::Uuid,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Option<ProtectedDirectoryProfile>, DomainError>> + Send + 'a,
        >,
    > {
        Box::pin(async { Err(DomainError::Internal) })
    }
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
    fn list_public_directory<'a>(
        &'a self,
        query: PublicDirectoryQuery,
    ) -> Pin<Box<dyn Future<Output = Result<PublicClinicPage, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            if query.name().is_some()
                || query.province().is_some()
                || query.locality().is_some()
                || query.cursor().is_some()
            {
                return Err(DomainError::InvalidRequest);
            }
            let items = self
                .list_clinics()
                .await?
                .into_iter()
                .take(usize::from(query.limit()))
                .map(|clinic| PublicClinicSummary {
                    id: clinic.id,
                    slug: clinic.slug,
                    name: clinic.name,
                    timezone: clinic.timezone,
                    province: None,
                    locality: None,
                    short_description: None,
                })
                .collect();
            Ok(PublicClinicPage {
                items,
                next_cursor: None,
            })
        })
    }
    fn public_directory_detail<'a>(
        &'a self,
        slug: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<PublicClinicDetail, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let detail = self.clinic_detail(slug).await?;
            Ok(PublicClinicDetail {
                summary: PublicClinicSummary {
                    id: detail.summary.id,
                    slug: detail.summary.slug,
                    name: detail.summary.name,
                    timezone: detail.summary.timezone,
                    province: None,
                    locality: None,
                    short_description: None,
                },
                profile: None::<PublicClinicProfile>,
                professionals: detail.professionals,
                services: detail.services,
            })
        })
    }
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
