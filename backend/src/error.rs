use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

use crate::clinic_application::ClinicApplicationError;
use crate::domain::DomainError;

#[derive(Serialize)]
struct ErrorBody {
    error: ErrorDetails,
}
#[derive(Serialize)]
struct ErrorDetails {
    code: &'static str,
    message: String,
}

pub struct ApiError(pub DomainError);

pub enum ClinicApiError {
    Application(ClinicApplicationError),
    Internal,
}

impl IntoResponse for ClinicApiError {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            ClinicApiError::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
            ClinicApiError::Application(error) => match error {
                ClinicApplicationError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
                ClinicApplicationError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
                ClinicApplicationError::Validation(_) => {
                    (StatusCode::BAD_REQUEST, "invalid_request")
                }
                ClinicApplicationError::BusinessConflict => {
                    (StatusCode::CONFLICT, "business_conflict")
                }
                ClinicApplicationError::Concurrency(_) => {
                    (StatusCode::CONFLICT, "concurrency_conflict")
                }
                ClinicApplicationError::Persistence(_) => {
                    (StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
                }
            },
        };
        (
            status,
            Json(ErrorBody {
                error: ErrorDetails {
                    code,
                    message: match code {
                        "not_found" => "The requested resource was not found.".to_owned(),
                        "forbidden" => "The operation is forbidden.".to_owned(),
                        "invalid_request" => "The request is invalid.".to_owned(),
                        "business_conflict" | "concurrency_conflict" => {
                            "The requested operation could not be completed.".to_owned()
                        }
                        _ => "An internal error occurred.".to_owned(),
                    },
                },
            }),
        )
            .into_response()
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match self.0 {
            DomainError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            DomainError::InvalidRequest => (StatusCode::BAD_REQUEST, "invalid_request"),
            DomainError::DuplicateAccount => (StatusCode::CONFLICT, "duplicate_account"),
            DomainError::AppointmentConflict => (StatusCode::CONFLICT, "appointment_conflict"),
            DomainError::InvalidProfessionalService | DomainError::InvalidServiceDuration => {
                (StatusCode::BAD_REQUEST, "invalid_request")
            }
            DomainError::OutsideSchedule => (StatusCode::BAD_REQUEST, "outside_schedule"),
            DomainError::AppointmentInPast => (StatusCode::BAD_REQUEST, "appointment_in_past"),
            DomainError::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
            DomainError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
        };
        (
            status,
            Json(ErrorBody {
                error: ErrorDetails {
                    code,
                    message: match code {
                        "appointment_conflict" => {
                            "The selected professional is unavailable for this interval.".to_owned()
                        }
                        "not_found" => "The requested resource was not found.".to_owned(),
                        "forbidden" => "The operation is forbidden.".to_owned(),
                        "invalid_request" => "The request is invalid.".to_owned(),
                        "duplicate_account" => "An account already exists.".to_owned(),
                        "outside_schedule" => {
                            "The requested time is outside the professional schedule.".to_owned()
                        }
                        "appointment_in_past" => {
                            "The appointment must start in the future.".to_owned()
                        }
                        _ => "An internal error occurred.".to_owned(),
                    },
                },
            }),
        )
            .into_response()
    }
}
