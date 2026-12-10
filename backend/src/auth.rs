use std::sync::Arc;

use axum::{
    Json,
    extract::FromRequestParts,
    http::{StatusCode, header::AUTHORIZATION, request::Parts},
    response::{IntoResponse, Response},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::{Deserialize, Serialize};

use crate::identity::{ExternalIdentity, IdentityIssuer, IdentitySubject};

#[derive(Clone)]
pub struct AuthConfig {
    pub secret: Arc<[u8]>,
    pub issuer: String,
    pub audience: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub iss: String,
    pub aud: String,
    pub exp: usize,
}

#[derive(Clone)]
pub struct AuthenticatedIdentity {
    pub external: ExternalIdentity,
}

pub struct AuthRejection {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
}

impl AuthRejection {
    fn unauthorized(code: &'static str, message: &'static str) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code,
            message,
        }
    }
}

impl IntoResponse for AuthRejection {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({
                "error": { "code": self.code, "message": self.message }
            })),
        )
            .into_response()
    }
}

impl<S> FromRequestParts<S> for AuthenticatedIdentity
where
    S: Send + Sync,
{
    type Rejection = AuthRejection;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let config = parts
            .extensions
            .get::<AuthConfig>()
            .cloned()
            .ok_or_else(|| {
                AuthRejection::unauthorized(
                    "authentication_unavailable",
                    "Authentication is unavailable",
                )
            })?;
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                AuthRejection::unauthorized("authentication_required", "Authentication is required")
            })?;
        let token = header
            .strip_prefix("Bearer ")
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
            })?;
        if token.len() > 8192 {
            return Err(AuthRejection::unauthorized(
                "invalid_credentials",
                "Credentials are invalid",
            ));
        }
        let mut validation = Validation::new(Algorithm::HS256);
        validation.iss = Some(std::collections::HashSet::from([config.issuer.clone()]));
        validation.aud = Some(std::collections::HashSet::from([config.audience.clone()]));
        let token = decode::<Claims>(
            token,
            &DecodingKey::from_secret(&config.secret),
            &validation,
        )
        .map_err(|_| {
            AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
        })?;
        let issuer = IdentityIssuer::try_from(token.claims.iss.as_str()).map_err(|_| {
            AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
        })?;
        let subject = IdentitySubject::try_from(token.claims.sub.as_str()).map_err(|_| {
            AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
        })?;
        Ok(Self {
            external: ExternalIdentity::new(issuer, subject),
        })
    }
}
