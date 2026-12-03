use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, State, rejection::JsonRejection},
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
};

type Repository = Arc<dyn AppointmentRepository>;

#[derive(Clone)]
pub struct AuthenticatedPatient(pub Uuid);

#[derive(Deserialize)]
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

pub fn router(repository: Repository, auth: crate::auth::AuthConfig) -> Router {
    Router::new()
        .route("/health", get(health))
        .route(
            "/api/v1/appointments",
            get(list_appointments).post(create_appointment),
        )
        .route("/api/v1/clinics", get(list_clinics))
        .route("/api/v1/clinics/{slug}", get(get_clinic))
        .route("/api/v1/clinics/{slug}/availability", get(get_availability))
        .layer(axum::Extension(auth))
        .with_state(repository)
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
    patient: AuthenticatedIdentity,
    payload: Result<Json<CreateAppointmentRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<crate::domain::Appointment>), ApiError> {
    let Json(payload) =
        payload.map_err(|_| ApiError(crate::domain::DomainError::InvalidRequest))?;
    let patient_id = repository
        .find_user_id_by_external_subject(&patient.external_subject)
        .await
        .map_err(ApiError)?
        .ok_or_else(|| ApiError(crate::domain::DomainError::Forbidden))?;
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
    patient: AuthenticatedIdentity,
) -> Result<Json<Vec<crate::domain::Appointment>>, ApiError> {
    let patient_id = repository
        .find_user_id_by_external_subject(&patient.external_subject)
        .await
        .map_err(ApiError)?
        .ok_or_else(|| ApiError(crate::domain::DomainError::Forbidden))?;
    repository
        .list_appointments_for_user(patient_id)
        .await
        .map(Json)
        .map_err(ApiError)
}
