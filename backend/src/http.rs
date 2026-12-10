use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Extension, Path, Query, State, rejection::JsonRejection},
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    application::{AppointmentRepository, book},
    auth::AuthenticatedIdentity,
    domain::{Availability, BookingRequest, ClinicDetail, ClinicSummary},
    error::ApiError,
    identity::{IdentityError, IdentityRepository, UserId},
    profile::{PatientProfile, PatientProfileInput},
};

type Repository = Arc<dyn AppointmentRepository>;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateAppointmentRequest {
    clinic_id: Uuid,
    professional_id: Uuid,
    service_id: Uuid,
    starts_at: DateTime<Utc>,
}
#[derive(Serialize)]
struct Health {
    status: &'static str,
}

pub fn router(
    repository: Repository,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/me", get(me))
        .route("/api/v1/me/profile", get(get_profile).put(put_profile))
        .route("/api/v1/me/provision", axum::routing::post(provision_me))
        .route(
            "/api/v1/appointments",
            get(list_appointments).post(create_appointment),
        )
        .route("/api/v1/clinics", get(list_clinics))
        .route("/api/v1/clinics/{slug}", get(get_clinic))
        .route("/api/v1/clinics/{slug}/availability", get(get_availability))
        .layer(axum::Extension(auth))
        .layer(axum::Extension(identity_repository))
        .with_state(repository)
}

async fn get_profile(
    State(repository): State<Repository>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<PatientProfile>, ApiError> {
    let user_id = resolve_user_id(identity_repository.as_ref(), &identity).await?;
    repository
        .get_profile(user_id)
        .await
        .map_err(ApiError)?
        .map(Json)
        .ok_or(ApiError(crate::domain::DomainError::NotFound))
}

async fn put_profile(
    State(repository): State<Repository>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    identity: AuthenticatedIdentity,
    payload: Result<Json<PatientProfileInput>, JsonRejection>,
) -> Result<(StatusCode, Json<PatientProfile>), ApiError> {
    let user_id = resolve_user_id(identity_repository.as_ref(), &identity).await?;
    let Json(input) = payload.map_err(|_| ApiError(crate::domain::DomainError::InvalidRequest))?;
    let profile = PatientProfile::create(UserId::new(user_id), input).map_err(ApiError)?;
    let created = repository
        .save_profile(profile.clone())
        .await
        .map_err(ApiError)?;
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(profile),
    ))
}

#[derive(Serialize)]
struct MeResponse {
    user_id: Uuid,
}

async fn me(
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<MeResponse>, ApiError> {
    let user_id = resolve_user_id(identity_repository.as_ref(), &identity).await?;
    Ok(Json(MeResponse { user_id }))
}

async fn provision_me(
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    identity: AuthenticatedIdentity,
) -> Result<(StatusCode, Json<MeResponse>), ApiError> {
    let provisioned = identity_repository
        .provision_identity(&identity.external)
        .await
        .map_err(|error| match error {
            IdentityError::Persistence | IdentityError::IncompatibleBackfill { .. } => {
                ApiError(crate::domain::DomainError::Internal)
            }
        })?;
    let status = if provisioned.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(MeResponse {
            user_id: provisioned.user_id.as_uuid(),
        }),
    ))
}

#[derive(Deserialize)]
struct AvailabilityQuery {
    professional_id: Uuid,
    service_id: Uuid,
    date: String,
}

async fn list_clinics(
    State(repository): State<Repository>,
) -> Result<Json<Vec<ClinicSummary>>, ApiError> {
    repository.list_clinics().await.map(Json).map_err(ApiError)
}

async fn get_clinic(
    Path(slug): Path<String>,
    State(repository): State<Repository>,
) -> Result<Json<ClinicDetail>, ApiError> {
    repository
        .clinic_detail(&slug)
        .await
        .map(Json)
        .map_err(ApiError)
}

async fn get_availability(
    Path(slug): Path<String>,
    Query(query): Query<AvailabilityQuery>,
    State(repository): State<Repository>,
) -> Result<Json<Availability>, ApiError> {
    repository
        .availability(&slug, query.professional_id, query.service_id, &query.date)
        .await
        .map(Json)
        .map_err(ApiError)
}

async fn health() -> Json<Health> {
    Json(Health { status: "ok" })
}

async fn create_appointment(
    State(repository): State<Repository>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    patient: AuthenticatedIdentity,
    payload: Result<Json<CreateAppointmentRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<crate::domain::Appointment>), ApiError> {
    let Json(payload) =
        payload.map_err(|_| ApiError(crate::domain::DomainError::InvalidRequest))?;
    let patient_id = resolve_user_id(identity_repository.as_ref(), &patient).await?;
    let booking = BookingRequest {
        clinic_id: payload.clinic_id,
        patient_id,
        professional_id: payload.professional_id,
        service_id: payload.service_id,
        starts_at: payload.starts_at,
    };
    let appointment = book(repository.as_ref(), booking).await.map_err(ApiError)?;
    Ok((StatusCode::CREATED, Json(appointment)))
}

async fn list_appointments(
    State(repository): State<Repository>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    patient: AuthenticatedIdentity,
) -> Result<Json<Vec<crate::domain::Appointment>>, ApiError> {
    let patient_id = resolve_user_id(identity_repository.as_ref(), &patient).await?;
    repository
        .list_appointments_for_user(patient_id)
        .await
        .map(Json)
        .map_err(ApiError)
}

async fn resolve_user_id(
    repository: &dyn IdentityRepository,
    identity: &AuthenticatedIdentity,
) -> Result<uuid::Uuid, ApiError> {
    repository
        .find_user_id(&identity.external)
        .await
        .map_err(|error| match error {
            IdentityError::Persistence | IdentityError::IncompatibleBackfill { .. } => {
                ApiError(crate::domain::DomainError::Internal)
            }
        })?
        .map(|user_id| user_id.as_uuid())
        .ok_or(ApiError(crate::domain::DomainError::Forbidden))
}
