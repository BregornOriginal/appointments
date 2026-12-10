use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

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

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match self.0 {
            DomainError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            DomainError::InvalidRequest => (StatusCode::BAD_REQUEST, "invalid_request"),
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
