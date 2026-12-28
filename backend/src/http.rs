use std::sync::Arc;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{
        Extension, Path, Query, State,
        rejection::{JsonRejection, PathRejection, StringRejection},
    },
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, NaiveTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    account_provisioning::{AccountProvisioningService, CreateAccountInput, ProvisioningError},
    application::{AppointmentRepository, book},
    auth::AuthenticatedIdentity,
    clinic::{
        ClinicId, ClinicMembership, ClinicPublicationStatus, ClinicRole, MembershipStatus,
        Professional, ProfessionalId, ProfessionalName, Service, ServiceId, ServiceName,
    },
    clinic_application::{ClinicApplicationError, ClinicApplicationService},
    domain::{Availability, BookingRequest},
    error::{ApiError, ClinicApiError},
    geographic::{DirectoryProfileFields, LocalityId, ProtectedDirectoryProfile, ProvinceId},
    identity::{IdentityError, IdentityRepository, UserId},
    platform_administration::{
        ClinicOwnerView, PlatformAdministrationError, PlatformAdministrationService,
    },
    professional_account_persistence::{
        GuardedProfessionalAccountService, ProfessionalAccountError,
    },
    professional_persistence::{GuardedProfessionalService, ProfessionalCursor},
    professional_service_persistence::{
        AssociationCursor, GuardedProfessionalServiceAssociationService,
    },
    profile::{PatientProfile, PatientProfileInput},
    public_directory::{
        PublicClinicDetail, PublicClinicPage, PublicDirectoryCursor, PublicDirectoryQuery,
    },
    schedule::{DayOfWeek, ProfessionalWeeklySchedule, WeeklyScheduleInterval},
    schedule_persistence::GuardedScheduleService,
    service_persistence::{GuardedServiceService, ServiceCursor},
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
    base_router(repository)
        .layer(axum::Extension(auth))
        .layer(axum::Extension(identity_repository))
}

fn base_router(repository: Repository) -> Router {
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
        .route(
            "/api/v1/management/clinics/{clinic_id}/directory-profile",
            get(get_management_directory_profile).put(put_management_directory_profile),
        )
        .route("/api/v1/clinics/{slug}/availability", get(get_availability))
        .with_state(repository)
}

pub fn router_with_clinics(
    repository: Repository,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
    clinic_service: Arc<ClinicApplicationService>,
) -> Router {
    base_router(repository)
        .route("/api/v1/me/memberships", get(list_my_memberships))
        .route(
            "/api/v1/management/clinics/{clinic_id}",
            get(get_management_clinic),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/memberships",
            get(list_management_memberships),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/memberships/{user_id}",
            axum::routing::put(put_management_membership),
        )
        .layer(axum::Extension(auth))
        .layer(axum::Extension(identity_repository))
        .layer(axum::Extension(clinic_service))
}

#[derive(Debug)]
enum RequiredNullable<T> {
    Missing,
    Null,
    Value(T),
}

impl<T> Default for RequiredNullable<T> {
    fn default() -> Self {
        Self::Missing
    }
}

impl<'de, T> Deserialize<'de> for RequiredNullable<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match Option::<T>::deserialize(deserializer)? {
            Some(value) => Self::Value(value),
            None => Self::Null,
        })
    }
}

#[allow(dead_code)]
#[derive(Debug)]
struct DirectoryProfileReplaceRequest {
    locality_id: RequiredNullable<String>,
    address_line: RequiredNullable<String>,
    postal_code: RequiredNullable<String>,
    public_phone: RequiredNullable<String>,
    public_email: RequiredNullable<String>,
    website_url: RequiredNullable<String>,
    short_description: RequiredNullable<String>,
}

impl<'de> Deserialize<'de> for DirectoryProfileReplaceRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct Visitor;

        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = DirectoryProfileReplaceRequest;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter
                    .write_str("an object containing each directory profile field exactly once")
            }

            fn visit_map<M>(self, mut map: M) -> Result<Self::Value, M::Error>
            where
                M: serde::de::MapAccess<'de>,
            {
                let mut locality_id = None;
                let mut address_line = None;
                let mut postal_code = None;
                let mut public_phone = None;
                let mut public_email = None;
                let mut website_url = None;
                let mut short_description = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "locality_id" => set_field(&mut locality_id, &mut map, &key)?,
                        "address_line" => set_field(&mut address_line, &mut map, &key)?,
                        "postal_code" => set_field(&mut postal_code, &mut map, &key)?,
                        "public_phone" => set_field(&mut public_phone, &mut map, &key)?,
                        "public_email" => set_field(&mut public_email, &mut map, &key)?,
                        "website_url" => set_field(&mut website_url, &mut map, &key)?,
                        "short_description" => set_field(&mut short_description, &mut map, &key)?,
                        _ => return Err(serde::de::Error::unknown_field(&key, FIELDS)),
                    }
                }
                Ok(DirectoryProfileReplaceRequest {
                    locality_id: locality_id.unwrap_or_default(),
                    address_line: address_line.unwrap_or_default(),
                    postal_code: postal_code.unwrap_or_default(),
                    public_phone: public_phone.unwrap_or_default(),
                    public_email: public_email.unwrap_or_default(),
                    website_url: website_url.unwrap_or_default(),
                    short_description: short_description.unwrap_or_default(),
                })
            }
        }

        const FIELDS: &[&str] = &[
            "locality_id",
            "address_line",
            "postal_code",
            "public_phone",
            "public_email",
            "website_url",
            "short_description",
        ];

        fn set_field<'de, M>(
            slot: &mut Option<RequiredNullable<String>>,
            map: &mut M,
            key: &str,
        ) -> Result<(), M::Error>
        where
            M: serde::de::MapAccess<'de>,
        {
            if slot.is_some() {
                return Err(serde::de::Error::custom(format!("duplicate field: {key}")));
            }
            *slot = Some(map.next_value()?);
            Ok(())
        }

        deserializer.deserialize_map(Visitor)
    }
}

#[allow(dead_code)]
impl DirectoryProfileReplaceRequest {
    fn into_parts(self) -> Result<(Option<String>, DirectoryProfileFields), ()> {
        let Self {
            locality_id,
            address_line,
            postal_code,
            public_phone,
            public_email,
            website_url,
            short_description,
        } = self;
        let locality_id = Some(required_nullable(locality_id)?.ok_or(())?);
        let address_line = required_nullable(address_line)?;
        let postal_code = required_nullable(postal_code)?;
        let public_phone = required_nullable(public_phone)?;
        let public_email = required_nullable(public_email)?;
        let website_url = required_nullable(website_url)?;
        let short_description = required_nullable(short_description)?;
        Ok((
            locality_id,
            DirectoryProfileFields {
                address_line,
                postal_code,
                public_phone,
                public_email,
                website_url,
                short_description,
            },
        ))
    }
}

#[allow(dead_code)]
fn required_nullable<T>(value: RequiredNullable<T>) -> Result<Option<T>, ()> {
    match value {
        RequiredNullable::Missing => Err(()),
        RequiredNullable::Null => Ok(None),
        RequiredNullable::Value(value) => Ok(Some(value)),
    }
}

pub fn router_with_platform(
    repository: Repository,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
    clinic_service: Arc<ClinicApplicationService>,
    platform_service: Arc<PlatformAdministrationService>,
) -> Router {
    let platform_identity = identity_repository.clone();
    let platform_auth = auth.clone();
    router_with_clinics(repository, identity_repository, auth, clinic_service)
        .route("/api/v1/admin/me", get(platform_me))
        .route("/api/v1/admin/clinics", get(platform_clinics))
        .route(
            "/api/v1/admin/clinics/{clinic_id}",
            get(platform_clinic_detail),
        )
        .route(
            "/api/v1/admin/clinics",
            axum::routing::post(platform_create_clinic),
        )
        .route(
            "/api/v1/admin/clinics/{clinic_id}/publish",
            axum::routing::post(platform_publish_clinic),
        )
        .route(
            "/api/v1/admin/clinics/{clinic_id}/unpublish",
            axum::routing::post(platform_unpublish_clinic),
        )
        .route(
            "/api/v1/admin/clinics/{clinic_id}/owners",
            get(platform_owners),
        )
        .route(
            "/api/v1/admin/clinics/{clinic_id}/owners/{user_id}",
            axum::routing::put(platform_assign_owner),
        )
        .route(
            "/api/v1/admin/clinics/{clinic_id}/owners/{user_id}",
            axum::routing::delete(platform_revoke_owner),
        )
        .route(
            "/api/v1/admin/users/eligible-owners",
            get(platform_eligible_owners),
        )
        .layer(axum::Extension(platform_service))
        .layer(axum::Extension(platform_identity))
        .layer(axum::Extension(platform_auth))
}

pub fn router_with_professionals(
    repository: Repository,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
    clinic_service: Arc<ClinicApplicationService>,
    professional_service: Arc<GuardedProfessionalService>,
) -> Router {
    let professional_auth = auth.clone();
    let professional_identity = identity_repository.clone();
    let professional_routes = professional_routes()
        .layer(axum::Extension(professional_auth))
        .layer(axum::Extension(professional_identity))
        .layer(axum::Extension(professional_service));
    router_with_clinics(repository, identity_repository, auth, clinic_service)
        .merge(professional_routes)
}

pub fn router_with_platform_and_professionals(
    repository: Repository,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
    clinic_service: Arc<ClinicApplicationService>,
    platform_service: Arc<PlatformAdministrationService>,
    professional_service: Arc<GuardedProfessionalService>,
) -> Router {
    let professional_auth = auth.clone();
    let professional_identity = identity_repository.clone();
    let professional_routes = professional_routes()
        .layer(axum::Extension(professional_auth))
        .layer(axum::Extension(professional_identity))
        .layer(axum::Extension(professional_service));
    router_with_platform(
        repository,
        identity_repository,
        auth,
        clinic_service,
        platform_service,
    )
    .merge(professional_routes)
}

pub fn router_with_platform_and_professionals_and_services(
    repository: Repository,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
    clinic_service: Arc<ClinicApplicationService>,
    platform_service: Arc<PlatformAdministrationService>,
    professional_service: Arc<GuardedProfessionalService>,
    service_service: Arc<GuardedServiceService>,
) -> Router {
    let professional_auth = auth.clone();
    let professional_identity = identity_repository.clone();
    let professional_routes = professional_routes()
        .layer(axum::Extension(professional_auth))
        .layer(axum::Extension(professional_identity))
        .layer(axum::Extension(professional_service));
    let service_auth = auth.clone();
    let service_identity = identity_repository.clone();
    let service_routes = service_routes()
        .layer(axum::Extension(service_auth))
        .layer(axum::Extension(service_identity))
        .layer(axum::Extension(service_service));
    router_with_platform(
        repository,
        identity_repository,
        auth,
        clinic_service,
        platform_service,
    )
    .merge(professional_routes)
    .merge(service_routes)
}

#[allow(clippy::too_many_arguments)]
pub fn router_with_platform_and_professionals_and_services_and_associations(
    repository: Repository,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
    clinic_service: Arc<ClinicApplicationService>,
    platform_service: Arc<PlatformAdministrationService>,
    professional_service: Arc<GuardedProfessionalService>,
    service_service: Arc<GuardedServiceService>,
    association_service: Arc<GuardedProfessionalServiceAssociationService>,
) -> Router {
    router_with_platform_and_professionals_and_services(
        repository,
        identity_repository.clone(),
        auth.clone(),
        clinic_service,
        platform_service,
        professional_service,
        service_service,
    )
    .merge(
        association_routes()
            .layer(axum::Extension(auth))
            .layer(axum::Extension(identity_repository))
            .layer(axum::Extension(association_service)),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn router_with_platform_and_professionals_and_services_and_associations_and_schedule(
    repository: Repository,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
    clinic_service: Arc<ClinicApplicationService>,
    platform_service: Arc<PlatformAdministrationService>,
    professional_service: Arc<GuardedProfessionalService>,
    service_service: Arc<GuardedServiceService>,
    association_service: Arc<GuardedProfessionalServiceAssociationService>,
    schedule_service: Arc<GuardedScheduleService>,
    account_service: Arc<GuardedProfessionalAccountService>,
) -> Router {
    router_with_platform_and_professionals_and_services_and_associations(
        repository,
        identity_repository.clone(),
        auth.clone(),
        clinic_service,
        platform_service,
        professional_service,
        service_service,
        association_service,
    )
    .merge(
        schedule_routes()
            .layer(axum::Extension(auth.clone()))
            .layer(axum::Extension(identity_repository.clone()))
            .layer(axum::Extension(schedule_service)),
    )
    .merge(
        professional_account_routes()
            .layer(axum::Extension(auth.clone()))
            .layer(axum::Extension(identity_repository.clone()))
            .layer(axum::Extension(account_service)),
    )
}

pub fn router_with_account_provisioning(
    router: Router,
    service: Arc<AccountProvisioningService>,
    identity_repository: Arc<dyn IdentityRepository>,
    auth: crate::auth::AuthConfig,
) -> Router {
    router
        .route(
            "/api/v1/management/accounts",
            axum::routing::post(create_account),
        )
        .layer(axum::Extension(service))
        .layer(axum::Extension(identity_repository))
        .layer(axum::Extension(auth))
}

async fn create_account(
    Extension(service): Extension<Arc<AccountProvisioningService>>,
    identity: AuthenticatedIdentity,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Json(input): Json<CreateAccountInput>,
) -> Result<
    (
        StatusCode,
        Json<crate::account_provisioning::CreatedAccount>,
    ),
    ApiError,
> {
    let actor = resolve_user_id(identity_repository.as_ref(), &identity)
        .await
        .map_err(|_| ApiError(crate::domain::DomainError::Forbidden))?;
    let actor_id = UserId::new(actor);
    service
        .create(actor_id, input)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_provisioning_error)
}

fn map_provisioning_error(error: ProvisioningError) -> ApiError {
    ApiError(match error {
        ProvisioningError::Invalid => crate::domain::DomainError::InvalidRequest,
        ProvisioningError::Forbidden => crate::domain::DomainError::Forbidden,
        ProvisioningError::Duplicate => crate::domain::DomainError::DuplicateAccount,
        _ => crate::domain::DomainError::Internal,
    })
}

#[cfg(test)]
mod account_provisioning_http_tests {
    use super::*;
    #[test]
    fn maps_invalid_to_bad_request_domain_error() {
        assert!(matches!(
            map_provisioning_error(ProvisioningError::Invalid).0,
            crate::domain::DomainError::InvalidRequest
        ));
    }
    #[test]
    fn maps_forbidden_to_forbidden_domain_error() {
        assert!(matches!(
            map_provisioning_error(ProvisioningError::Forbidden).0,
            crate::domain::DomainError::Forbidden
        ));
    }
    #[test]
    fn maps_duplicate_to_conflict_domain_error() {
        assert!(matches!(
            map_provisioning_error(ProvisioningError::Duplicate).0,
            crate::domain::DomainError::DuplicateAccount
        ));
    }
}

fn professional_account_routes() -> Router {
    Router::new().route(
        "/api/v1/management/clinics/{clinic_id}/professionals/{professional_id}/account",
        get(get_professional_account)
            .put(put_professional_account)
            .delete(delete_professional_account),
    )
}

fn professional_routes() -> Router {
    Router::new()
        .route(
            "/api/v1/management/clinics/{clinic_id}/professionals",
            get(list_professionals).post(create_professional),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/professionals/{professional_id}",
            get(get_professional).patch(rename_professional),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/professionals/{professional_id}/deactivate",
            axum::routing::post(deactivate_professional),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/professionals/{professional_id}/reactivate",
            axum::routing::post(reactivate_professional),
        )
}

fn service_routes() -> Router {
    Router::new()
        .route(
            "/api/v1/me/memberships/{clinic_id}/professional/services",
            get(list_my_professional_services),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/services",
            get(list_services).post(create_service),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/services/{service_id}",
            get(get_service).patch(update_service),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/services/{service_id}/deactivate",
            axum::routing::post(deactivate_service),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/services/{service_id}/reactivate",
            axum::routing::post(reactivate_service),
        )
}

fn association_routes() -> Router {
    Router::new()
        .route(
            "/api/v1/management/clinics/{clinic_id}/professionals/{professional_id}/services",
            get(list_associated_services),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/services/{service_id}/professionals",
            get(list_associated_professionals),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/professionals/{professional_id}/services/{service_id}",
            axum::routing::put(assign_association)
                .delete(remove_association),
        )
}

fn schedule_routes() -> Router {
    Router::new()
        .route(
            "/api/v1/me/memberships/{clinic_id}/professional",
            get(get_my_professional),
        )
        .route(
            "/api/v1/management/clinics/{clinic_id}/professionals/{professional_id}/schedule",
            get(get_management_schedule).put(put_management_schedule),
        )
}

#[derive(Serialize)]
struct PlatformMeResponse {
    user_id: Uuid,
    status: &'static str,
}

#[derive(Serialize)]
struct PlatformClinicResponse {
    clinic_id: Uuid,
    name: String,
    slug: String,
    timezone: String,
    publication_status: &'static str,
    created_at: DateTime<Utc>,
}

#[derive(Serialize)]
struct PlatformClinicPageResponse {
    items: Vec<PlatformClinicResponse>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
struct PlatformClinicQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

#[derive(Deserialize)]
struct EligibleOwnerQuery {
    limit: Option<i64>,
    cursor: Option<String>,
    user_id_prefix: Option<String>,
}

#[derive(Serialize)]
struct EligibleOwnerResponse {
    user_id: Uuid,
}

#[derive(Serialize)]
struct EligibleOwnerPageResponse {
    items: Vec<EligibleOwnerResponse>,
    next_cursor: Option<String>,
}

struct PlatformHttpError(PlatformAdministrationError);

impl axum::response::IntoResponse for PlatformHttpError {
    fn into_response(self) -> axum::response::Response {
        let (status, code, message) = match self.0 {
            PlatformAdministrationError::Forbidden => (
                StatusCode::FORBIDDEN,
                "forbidden",
                "You are not authorized to perform this operation.",
            ),
            PlatformAdministrationError::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "The requested resource was not found.",
            ),
            PlatformAdministrationError::Validation(_) => (
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "The request is invalid.",
            ),
            PlatformAdministrationError::BusinessConflict(_) => (
                StatusCode::CONFLICT,
                "state_conflict",
                "The requested state change conflicts with current state.",
            ),
            PlatformAdministrationError::Concurrency => (
                StatusCode::CONFLICT,
                "state_conflict",
                "The requested state change conflicts with current state.",
            ),
            PlatformAdministrationError::AuthorityPersistence(_)
            | PlatformAdministrationError::Persistence(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "An internal error occurred.",
            ),
        };
        (
            status,
            Json(serde_json::json!({"error":{"code":code,"message":message}})),
        )
            .into_response()
    }
}

async fn platform_authorized_actor(
    identity_repository: &dyn IdentityRepository,
    service: &PlatformAdministrationService,
    identity: &AuthenticatedIdentity,
) -> Result<UserId, PlatformHttpError> {
    let actor = identity_repository
        .find_user_id(&identity.external)
        .await
        .map_err(|_| {
            PlatformHttpError(PlatformAdministrationError::Persistence(
                crate::platform_administration::PlatformPersistenceError::Integrity(
                    "identity persistence failure".into(),
                ),
            ))
        })?
        .ok_or(PlatformHttpError(PlatformAdministrationError::Forbidden))?;
    let authority = service
        .current_authority(actor)
        .await
        .map_err(PlatformHttpError)?;
    if authority.is_none_or(|value| !value.is_active()) {
        return Err(PlatformHttpError(PlatformAdministrationError::Forbidden));
    }
    Ok(actor)
}

async fn platform_me(
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<PlatformMeResponse>, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    let authority = service
        .current_authority(actor)
        .await
        .map_err(PlatformHttpError)?
        .ok_or(PlatformHttpError(PlatformAdministrationError::Forbidden))?;
    if !authority.is_active() {
        return Err(PlatformHttpError(PlatformAdministrationError::Forbidden));
    }
    Ok(Json(PlatformMeResponse {
        user_id: actor.as_uuid(),
        status: "active",
    }))
}

async fn platform_eligible_owners(
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
    query: Result<Query<EligibleOwnerQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<EligibleOwnerPageResponse>, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    let Query(query) = query.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid query".into(),
        ))
    })?;
    let page = service
        .list_eligible_owners_page(
            actor,
            query.limit.unwrap_or(50),
            query.cursor.as_deref(),
            query.user_id_prefix.as_deref(),
        )
        .await
        .map_err(PlatformHttpError)?;
    Ok(Json(EligibleOwnerPageResponse {
        items: page
            .items
            .into_iter()
            .map(|user_id| EligibleOwnerResponse {
                user_id: user_id.as_uuid(),
            })
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

async fn platform_clinics(
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
    query: Result<Query<PlatformClinicQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<PlatformClinicPageResponse>, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    let authority = service
        .current_authority(actor)
        .await
        .map_err(PlatformHttpError)?
        .ok_or(PlatformHttpError(PlatformAdministrationError::Forbidden))?;
    if !authority.is_active() {
        return Err(PlatformHttpError(PlatformAdministrationError::Forbidden));
    }
    let Query(query) = query.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid query".into(),
        ))
    })?;
    let page = service
        .list_clinics_page(actor, query.limit.unwrap_or(50), query.cursor.as_deref())
        .await
        .map_err(PlatformHttpError)?;
    Ok(Json(PlatformClinicPageResponse {
        items: page
            .items
            .into_iter()
            .map(|clinic| PlatformClinicResponse {
                clinic_id: clinic.id().as_uuid(),
                name: clinic.name().as_str().to_owned(),
                slug: clinic.slug().as_str().to_owned(),
                timezone: clinic.timezone().as_str().to_owned(),
                publication_status: if clinic.publication_status()
                    == crate::clinic::ClinicPublicationStatus::Published
                {
                    "published"
                } else {
                    "draft"
                },
                created_at: clinic.created_at().unwrap(),
            })
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreatePlatformClinicRequest {
    name: String,
    slug: String,
    timezone: String,
    province_id: String,
    locality_id: String,
}

fn platform_clinic_response(clinic: crate::clinic::Clinic) -> PlatformClinicResponse {
    PlatformClinicResponse {
        clinic_id: clinic.id().as_uuid(),
        name: clinic.name().as_str().to_owned(),
        slug: clinic.slug().as_str().to_owned(),
        timezone: clinic.timezone().as_str().to_owned(),
        publication_status: if clinic.publication_status()
            == crate::clinic::ClinicPublicationStatus::Published
        {
            "published"
        } else {
            "draft"
        },
        created_at: clinic.created_at().unwrap(),
    }
}

async fn platform_clinic_detail(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<PlatformClinicResponse>, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    let Path(id) = path.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid path".into(),
        ))
    })?;
    service
        .read_clinic(actor, ClinicId::new(id))
        .await
        .map(platform_clinic_response)
        .map(Json)
        .map_err(PlatformHttpError)
}

async fn platform_create_clinic(
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<(StatusCode, Json<PlatformClinicResponse>), PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    let body = body.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid request".into(),
        ))
    })?;
    let request: CreatePlatformClinicRequest = serde_json::from_str(&body).map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid request".into(),
        ))
    })?;
    service
        .create_clinic(
            actor,
            &request.name,
            &request.slug,
            &request.timezone,
            &request.province_id,
            &request.locality_id,
        )
        .await
        .map(platform_clinic_response)
        .map(|value| (StatusCode::CREATED, Json(value)))
        .map_err(PlatformHttpError)
}

async fn parse_empty_mutation(
    body: Result<String, StringRejection>,
) -> Result<(), PlatformHttpError> {
    let body = body.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid request".into(),
        ))
    })?;
    if body.trim().is_empty() {
        return Ok(());
    }
    let value: serde_json::Value = serde_json::from_str(&body).map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid request".into(),
        ))
    })?;
    if value.as_object().is_some_and(|object| object.is_empty()) {
        Ok(())
    } else {
        Err(PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid request".into(),
        )))
    }
}

async fn platform_publish_clinic(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<Json<PlatformClinicResponse>, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    parse_empty_mutation(body).await?;
    let Path(id) = path.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid path".into(),
        ))
    })?;
    service
        .publish_clinic_state(actor, ClinicId::new(id))
        .await
        .map(platform_clinic_response)
        .map(Json)
        .map_err(PlatformHttpError)
}

async fn platform_unpublish_clinic(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<Json<PlatformClinicResponse>, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    parse_empty_mutation(body).await?;
    let Path(id) = path.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid path".into(),
        ))
    })?;
    service
        .unpublish_clinic_state(actor, ClinicId::new(id))
        .await
        .map(platform_clinic_response)
        .map(Json)
        .map_err(PlatformHttpError)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyOwnerMutation {}

fn owner_view_response(view: ClinicOwnerView, clinic_id: ClinicId) -> MembershipResponse {
    MembershipResponse {
        clinic_id: clinic_id.as_uuid(),
        user_id: view.user_id.as_uuid(),
        status: match view.status {
            MembershipStatus::Active => "active",
            MembershipStatus::Inactive => "inactive",
        },
        roles: view
            .roles
            .iter()
            .map(|role| match role {
                ClinicRole::Owner => "owner",
                ClinicRole::Secretary => "secretary",
                ClinicRole::Professional => "professional",
            })
            .collect(),
    }
}

#[derive(Serialize)]
struct OwnerPageResponse {
    items: Vec<MembershipResponse>,
    next_cursor: Option<String>,
}

async fn platform_owners(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
    query: Result<Query<PlatformClinicQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<OwnerPageResponse>, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    let Path(clinic_id) = path.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid path".into(),
        ))
    })?;
    let Query(query) = query.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid query".into(),
        ))
    })?;
    let limit = query.limit.unwrap_or(50);
    if !(1..=100).contains(&limit) {
        return Err(PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid limit".into(),
        )));
    }
    let page = service
        .list_owners_page(
            actor,
            ClinicId::new(clinic_id),
            limit,
            query.cursor.as_deref(),
        )
        .await
        .map_err(PlatformHttpError)?;
    let items = page
        .items
        .into_iter()
        .map(|owner| owner_view_response(owner, ClinicId::new(clinic_id)))
        .collect();
    let next_cursor = page.next_cursor;
    Ok(Json(OwnerPageResponse { items, next_cursor }))
}

async fn platform_assign_owner(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<Json<MembershipResponse>, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    parse_empty_mutation(body).await?;
    let Path((clinic_id, user_id)) = path.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid path".into(),
        ))
    })?;
    let clinic_id = ClinicId::new(clinic_id);
    let target = UserId::new(user_id);
    let view = service
        .assign_owner_state(actor, clinic_id, target)
        .await
        .map_err(PlatformHttpError)?;
    Ok(Json(owner_view_response(view, clinic_id)))
}

async fn platform_revoke_owner(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<PlatformAdministrationService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<StatusCode, PlatformHttpError> {
    let actor =
        platform_authorized_actor(identity_repository.as_ref(), service.as_ref(), &identity)
            .await?;
    parse_empty_mutation(body).await?;
    let Path((clinic_id, user_id)) = path.map_err(|_| {
        PlatformHttpError(PlatformAdministrationError::Validation(
            "invalid path".into(),
        ))
    })?;
    service
        .revoke_owner(actor, ClinicId::new(clinic_id), UserId::new(user_id))
        .await
        .map_err(PlatformHttpError)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct MembershipResponse {
    clinic_id: Uuid,
    user_id: Uuid,
    status: &'static str,
    roles: Vec<&'static str>,
}

fn membership_response(membership: ClinicMembership) -> MembershipResponse {
    MembershipResponse {
        clinic_id: membership.clinic_id().as_uuid(),
        user_id: membership.user_id().as_uuid(),
        status: match membership.status() {
            MembershipStatus::Active => "active",
            MembershipStatus::Inactive => "inactive",
        },
        roles: membership
            .roles()
            .iter()
            .map(|role| match role {
                ClinicRole::Owner => "owner",
                ClinicRole::Secretary => "secretary",
                ClinicRole::Professional => "professional",
            })
            .collect(),
    }
}

#[derive(Serialize)]
struct ManagementClinicResponse {
    id: Uuid,
    name: String,
    slug: String,
    timezone: String,
    publication_status: &'static str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MembershipMutationRequest {
    status: String,
    roles: Vec<String>,
}

fn parse_membership_request(
    clinic_id: ClinicId,
    user_id: UserId,
    request: MembershipMutationRequest,
) -> Result<ClinicMembership, ClinicApplicationError> {
    let status = match request.status.as_str() {
        "active" => MembershipStatus::Active,
        "inactive" => MembershipStatus::Inactive,
        _ => return Err(ClinicApplicationError::Validation("invalid status".into())),
    };
    let roles = request
        .roles
        .into_iter()
        .map(|role| match role.as_str() {
            "owner" => Ok(ClinicRole::Owner),
            "secretary" => Ok(ClinicRole::Secretary),
            "professional" => Ok(ClinicRole::Professional),
            _ => Err(ClinicApplicationError::Validation("invalid role".into())),
        })
        .collect::<Result<Vec<_>, _>>()?;
    ClinicMembership::new(clinic_id, user_id, roles, status)
        .map_err(|_| ClinicApplicationError::Validation("invalid membership".into()))
}

async fn list_my_memberships(
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<ClinicApplicationService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<Vec<MembershipResponse>>, crate::error::ClinicApiError> {
    let user_id = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let memberships = service
        .list_my_memberships(UserId::new(user_id))
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(
        memberships.into_iter().map(membership_response).collect(),
    ))
}

async fn get_management_clinic(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<ClinicApplicationService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<ManagementClinicResponse>, crate::error::ClinicApiError> {
    let user_id = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let clinic = service
        .read_authorized_clinic(UserId::new(user_id), ClinicId::new(clinic_id))
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(ManagementClinicResponse {
        id: clinic.id().as_uuid(),
        name: clinic.name().as_str().into(),
        slug: clinic.slug().as_str().into(),
        timezone: clinic.timezone().as_str().into(),
        publication_status: match clinic.publication_status() {
            ClinicPublicationStatus::Draft => "draft",
            ClinicPublicationStatus::Published => "published",
        },
    }))
}

async fn get_management_directory_profile(
    path: Result<Path<Uuid>, PathRejection>,
    State(repository): State<Repository>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<ClinicApplicationService>>,
    platform: Option<Extension<Arc<PlatformAdministrationService>>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<Option<ProtectedDirectoryProfile>>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let clinic = ClinicId::new(clinic_id);
    let locally_authorized = match service
        .list_authorized_clinic_memberships(UserId::new(actor), clinic)
        .await
    {
        Ok(_) => true,
        Err(ClinicApplicationError::NotFound | ClinicApplicationError::Forbidden) => false,
        Err(error) => return Err(ClinicApiError::Application(error)),
    };
    let globally_authorized = if locally_authorized {
        false
    } else if let Some(Extension(platform)) = platform {
        platform
            .current_authority(UserId::new(actor))
            .await
            .map_err(|_| ClinicApiError::Internal)?
            .is_some_and(|authority| authority.is_active())
    } else {
        false
    };
    if !locally_authorized && !globally_authorized {
        return Err(ClinicApiError::Application(
            ClinicApplicationError::NotFound,
        ));
    }
    if !service
        .clinic_exists(clinic)
        .await
        .map_err(ClinicApiError::Application)?
    {
        return Err(ClinicApiError::Application(
            ClinicApplicationError::NotFound,
        ));
    }
    repository
        .get_directory_profile(clinic_id)
        .await
        .map(Json)
        .map_err(|_| ClinicApiError::Internal)
}

async fn put_management_directory_profile(
    path: Result<Path<Uuid>, PathRejection>,
    State(repository): State<Repository>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<Json<Option<ProtectedDirectoryProfile>>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let body = body.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    let request: DirectoryProfileReplaceRequest = serde_json::from_str(&body).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    let (locality_id, fields) = request.into_parts().map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    repository
        .replace_directory_profile(clinic_id, actor, locality_id, fields)
        .await
        .map(Json)
        .map_err(|error| match error {
            crate::domain::DomainError::NotFound => {
                ClinicApiError::Application(ClinicApplicationError::NotFound)
            }
            crate::domain::DomainError::Forbidden => {
                ClinicApiError::Application(ClinicApplicationError::Forbidden)
            }
            crate::domain::DomainError::InvalidRequest => ClinicApiError::Application(
                ClinicApplicationError::Validation("invalid request".into()),
            ),
            _ => ClinicApiError::Internal,
        })
}

async fn list_management_memberships(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<ClinicApplicationService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<Vec<MembershipResponse>>, crate::error::ClinicApiError> {
    let user_id = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let memberships = service
        .list_authorized_clinic_memberships(UserId::new(user_id), ClinicId::new(clinic_id))
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(
        memberships.into_iter().map(membership_response).collect(),
    ))
}

async fn put_management_membership(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<ClinicApplicationService>>,
    identity: AuthenticatedIdentity,
    payload: Result<Json<MembershipMutationRequest>, JsonRejection>,
) -> Result<Json<MembershipResponse>, crate::error::ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, user_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Json(payload) = payload.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    let proposed =
        parse_membership_request(ClinicId::new(clinic_id), UserId::new(user_id), payload)
            .map_err(ClinicApiError::Application)?;
    let result = service
        .change_membership(UserId::new(actor), proposed)
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(membership_response(result)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScheduleIntervalRequest {
    day_of_week: i16,
    start_time: String,
    end_time: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScheduleReplacementRequest {
    intervals: Vec<ScheduleIntervalRequest>,
}

#[derive(Serialize)]
struct ScheduleIntervalResponse {
    day_of_week: u8,
    start_time: String,
    end_time: String,
}

#[derive(Serialize)]
struct ScheduleResponse {
    clinic_id: Uuid,
    professional_id: Uuid,
    intervals: Vec<ScheduleIntervalResponse>,
}

fn schedule_response(schedule: ProfessionalWeeklySchedule) -> ScheduleResponse {
    ScheduleResponse {
        clinic_id: schedule.clinic_id().as_uuid(),
        professional_id: schedule.professional_id().as_uuid(),
        intervals: schedule
            .intervals()
            .iter()
            .map(|interval| ScheduleIntervalResponse {
                day_of_week: u8::from(interval.day()),
                start_time: interval.start().format("%H:%M:%S%.6f").to_string(),
                end_time: interval.end().format("%H:%M:%S%.6f").to_string(),
            })
            .collect(),
    }
}

fn parse_schedule_time(value: &str) -> Result<NaiveTime, ClinicApplicationError> {
    let time = NaiveTime::parse_from_str(value, "%H:%M:%S%.f")
        .map_err(|_| ClinicApplicationError::Validation("invalid schedule time".to_owned()))?;
    if time.nanosecond() >= 1_000_000_000 || time.nanosecond() % 1_000 != 0 {
        return Err(ClinicApplicationError::Validation(
            "invalid schedule time".to_owned(),
        ));
    }
    Ok(time)
}

fn parse_schedule_request(
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    request: ScheduleReplacementRequest,
) -> Result<Vec<WeeklyScheduleInterval>, ClinicApplicationError> {
    request
        .intervals
        .into_iter()
        .map(|interval| {
            let day = DayOfWeek::try_from(interval.day_of_week).map_err(|_| {
                ClinicApplicationError::Validation("invalid day of week".to_owned())
            })?;
            let start = parse_schedule_time(&interval.start_time)?;
            let end = parse_schedule_time(&interval.end_time)?;
            WeeklyScheduleInterval::new(day, start, end)
                .map_err(|_| ClinicApplicationError::Validation("invalid schedule".to_owned()))
        })
        .collect::<Result<Vec<_>, _>>()
        .and_then(|intervals| {
            ProfessionalWeeklySchedule::new(clinic_id, professional_id, intervals.clone())
                .map(|_| intervals)
                .map_err(|_| ClinicApplicationError::Validation("invalid schedule".to_owned()))
        })
}

async fn get_management_schedule(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedScheduleService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<ScheduleResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .read(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
        )
        .await
        .map(schedule_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

#[derive(Serialize)]
struct OwnProfessionalResponse {
    clinic_id: Uuid,
    professional_id: Option<Uuid>,
    professional_name: Option<String>,
}

async fn get_my_professional(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedScheduleService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<OwnProfessionalResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let clinic_id = ClinicId::new(clinic_id);
    let professional = service
        .resolve_own_professional_details(UserId::new(actor), clinic_id)
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(OwnProfessionalResponse {
        clinic_id: clinic_id.as_uuid(),
        professional_id: professional.as_ref().map(|(id, _)| id.as_uuid()),
        professional_name: professional.map(|(_, name)| name),
    }))
}

async fn put_management_schedule(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedScheduleService>>,
    identity: AuthenticatedIdentity,
    payload: Result<Json<ScheduleReplacementRequest>, JsonRejection>,
) -> Result<Json<ScheduleResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Json(payload) = payload.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    let clinic_id = ClinicId::new(clinic_id);
    let professional_id = ProfessionalId::new(professional_id);
    let intervals = parse_schedule_request(clinic_id, professional_id, payload)
        .map_err(ClinicApiError::Application)?;
    service
        .replace(UserId::new(actor), clinic_id, professional_id, intervals)
        .await
        .map(schedule_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

#[derive(Serialize)]
struct ProfessionalAccountResponse {
    clinic_id: Uuid,
    professional_id: Uuid,
    user_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfessionalAccountRequest {
    user_id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyProfessionalAccountDeleteRequest {}

fn professional_account_response(
    linkage: crate::professional_account::ProfessionalAccountLinkage,
) -> ProfessionalAccountResponse {
    ProfessionalAccountResponse {
        clinic_id: linkage.clinic_id().as_uuid(),
        professional_id: linkage.professional_id().as_uuid(),
        user_id: linkage.linked_user_id().map(|value| value.as_uuid()),
    }
}

fn professional_account_api_error(error: ProfessionalAccountError) -> ClinicApiError {
    let application = match error {
        ProfessionalAccountError::NotFound => ClinicApplicationError::NotFound,
        ProfessionalAccountError::Forbidden => ClinicApplicationError::Forbidden,
        ProfessionalAccountError::Validation(error) => {
            ClinicApplicationError::Validation(error.to_string())
        }
        ProfessionalAccountError::Conflict => ClinicApplicationError::BusinessConflict,
        ProfessionalAccountError::Integrity(message) => ClinicApplicationError::Persistence(
            crate::clinic_persistence::ClinicPersistenceError::Integrity(message),
        ),
        ProfessionalAccountError::Persistence(error) => ClinicApplicationError::from(error),
    };
    ClinicApiError::Application(application)
}

async fn get_professional_account(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalAccountService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<ProfessionalAccountResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .read(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
        )
        .await
        .map(professional_account_response)
        .map(Json)
        .map_err(professional_account_api_error)
}

async fn put_professional_account(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalAccountService>>,
    identity: AuthenticatedIdentity,
    payload: Result<Json<ProfessionalAccountRequest>, JsonRejection>,
) -> Result<Json<ProfessionalAccountResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Json(payload) = payload.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    service
        .link(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
            UserId::new(payload.user_id),
        )
        .await
        .map(professional_account_response)
        .map(Json)
        .map_err(professional_account_api_error)
}

async fn delete_professional_account(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalAccountService>>,
    identity: AuthenticatedIdentity,
    body: Bytes,
) -> Result<StatusCode, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    if !body.is_empty() {
        serde_json::from_slice::<EmptyProfessionalAccountDeleteRequest>(&body).map_err(|_| {
            ClinicApiError::Application(ClinicApplicationError::Validation(
                "invalid request".into(),
            ))
        })?;
    }
    service
        .unlink(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
        )
        .await
        .map_err(professional_account_api_error)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfessionalNameRequest {
    name: String,
}

#[derive(Deserialize)]
struct ProfessionalQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

#[derive(Serialize)]
struct ProfessionalResponse {
    professional_id: Uuid,
    clinic_id: Uuid,
    name: String,
    active: bool,
}

#[derive(Serialize)]
struct ProfessionalPageResponse {
    items: Vec<ProfessionalResponse>,
    next_cursor: Option<String>,
}

fn professional_response(professional: Professional) -> ProfessionalResponse {
    ProfessionalResponse {
        professional_id: professional.id().as_uuid(),
        clinic_id: professional.clinic_id().as_uuid(),
        name: professional.name().as_str().to_owned(),
        active: professional.is_active(),
    }
}

fn professional_cursor(value: &str) -> Result<ProfessionalCursor, ClinicApplicationError> {
    let (name, id) = value
        .rsplit_once('|')
        .ok_or_else(|| ClinicApplicationError::Validation("invalid cursor".into()))?;
    let name = ProfessionalName::from_persisted(name)
        .map_err(|_| ClinicApplicationError::Validation("invalid cursor".into()))?;
    let id = Uuid::parse_str(id)
        .map_err(|_| ClinicApplicationError::Validation("invalid cursor".into()))?;
    if id.is_nil() {
        return Err(ClinicApplicationError::Validation("invalid cursor".into()));
    }
    Ok(ProfessionalCursor {
        name: name.as_str().to_owned(),
        id: ProfessionalId::new(id),
    })
}

fn professional_next_cursor(cursor: Option<ProfessionalCursor>) -> Option<String> {
    cursor.map(|value| format!("{}|{}", value.name, value.id.as_uuid()))
}

async fn list_professionals(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalService>>,
    identity: AuthenticatedIdentity,
    query: Result<Query<ProfessionalQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<ProfessionalPageResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Query(query) = query.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid query".into()))
    })?;
    let limit = query.limit.unwrap_or(50);
    let limit = u32::try_from(limit).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid limit".into()))
    })?;
    let cursor = query
        .cursor
        .as_deref()
        .map(professional_cursor)
        .transpose()
        .map_err(ClinicApiError::Application)?;
    let page = service
        .list(UserId::new(actor), ClinicId::new(clinic_id), limit, cursor)
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(ProfessionalPageResponse {
        items: page.items.into_iter().map(professional_response).collect(),
        next_cursor: professional_next_cursor(page.next_cursor),
    }))
}

async fn get_professional(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<ProfessionalResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .read(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
        )
        .await
        .map(professional_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

async fn create_professional(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalService>>,
    identity: AuthenticatedIdentity,
    payload: Result<Json<ProfessionalNameRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<ProfessionalResponse>), ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Json(payload) = payload.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    let name = ProfessionalName::try_from(payload.name.as_str()).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid name".into()))
    })?;
    let professional = service
        .create(UserId::new(actor), ClinicId::new(clinic_id), name)
        .await
        .map_err(ClinicApiError::Application)?;
    Ok((
        StatusCode::CREATED,
        Json(professional_response(professional)),
    ))
}

async fn rename_professional(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalService>>,
    identity: AuthenticatedIdentity,
    payload: Result<Json<ProfessionalNameRequest>, JsonRejection>,
) -> Result<Json<ProfessionalResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Json(payload) = payload.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    let name = ProfessionalName::try_from(payload.name.as_str()).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid name".into()))
    })?;
    service
        .rename(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
            name,
        )
        .await
        .map(professional_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

async fn parse_professional_empty_mutation(
    body: Result<String, StringRejection>,
) -> Result<(), ClinicApiError> {
    let body = body.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    if body.trim().is_empty() {
        return Ok(());
    }
    let value: serde_json::Value = serde_json::from_str(&body).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    if value.as_object().is_some_and(|object| object.is_empty()) {
        Ok(())
    } else {
        Err(ClinicApiError::Application(
            ClinicApplicationError::Validation("invalid request".into()),
        ))
    }
}

async fn deactivate_professional(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<Json<ProfessionalResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    parse_professional_empty_mutation(body).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .deactivate(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
        )
        .await
        .map(professional_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

async fn reactivate_professional(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<Json<ProfessionalResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    parse_professional_empty_mutation(body).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .reactivate(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
        )
        .await
        .map(professional_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceDetailsRequest {
    name: String,
    duration_minutes: i32,
    price_cents: i32,
}

#[derive(Serialize)]
struct ServiceResponse {
    service_id: Uuid,
    clinic_id: Uuid,
    name: String,
    duration_minutes: i32,
    price_cents: i32,
    active: bool,
}

#[derive(Serialize)]
struct ServicePageResponse {
    items: Vec<ServiceResponse>,
    next_cursor: Option<String>,
}

fn service_response(service: Service) -> ServiceResponse {
    ServiceResponse {
        service_id: service.id().as_uuid(),
        clinic_id: service.clinic_id().as_uuid(),
        name: service.name().as_str().to_owned(),
        duration_minutes: service.duration_minutes(),
        price_cents: service.price_cents(),
        active: service.is_active(),
    }
}

fn service_cursor(value: &str) -> Result<ServiceCursor, ClinicApplicationError> {
    let (name, id) = value
        .rsplit_once('|')
        .ok_or_else(|| ClinicApplicationError::Validation("invalid cursor".into()))?;
    let name = ServiceName::from_persisted(name)
        .map_err(|_| ClinicApplicationError::Validation("invalid cursor".into()))?;
    let id = Uuid::parse_str(id)
        .map_err(|_| ClinicApplicationError::Validation("invalid cursor".into()))?;
    if id.is_nil() {
        return Err(ClinicApplicationError::Validation("invalid cursor".into()));
    }
    Ok(ServiceCursor {
        name: name.as_str().to_owned(),
        id: ServiceId::new(id),
    })
}

fn service_next_cursor(cursor: Option<ServiceCursor>) -> Option<String> {
    cursor.map(|value| format!("{}|{}", value.name, value.id.as_uuid()))
}

async fn list_services(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedServiceService>>,
    identity: AuthenticatedIdentity,
    query: Result<Query<ProfessionalQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<ServicePageResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Query(query) = query.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid query".into()))
    })?;
    let limit = u32::try_from(query.limit.unwrap_or(50)).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid limit".into()))
    })?;
    let cursor = query
        .cursor
        .as_deref()
        .map(service_cursor)
        .transpose()
        .map_err(ClinicApiError::Application)?;
    let page = service
        .list(UserId::new(actor), ClinicId::new(clinic_id), limit, cursor)
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(ServicePageResponse {
        items: page.items.into_iter().map(service_response).collect(),
        next_cursor: service_next_cursor(page.next_cursor),
    }))
}

async fn list_my_professional_services(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedServiceService>>,
    identity: AuthenticatedIdentity,
    query: Result<Query<ProfessionalQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<ServicePageResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Query(query) = query.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid query".into()))
    })?;
    let limit = u32::try_from(query.limit.unwrap_or(50)).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid limit".into()))
    })?;
    let cursor = query
        .cursor
        .as_deref()
        .map(service_cursor)
        .transpose()
        .map_err(ClinicApiError::Application)?;
    let page = service
        .list_own(UserId::new(actor), ClinicId::new(clinic_id), limit, cursor)
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(ServicePageResponse {
        items: page.items.into_iter().map(service_response).collect(),
        next_cursor: service_next_cursor(page.next_cursor),
    }))
}

async fn get_service(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedServiceService>>,
    identity: AuthenticatedIdentity,
) -> Result<Json<ServiceResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, service_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .read(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ServiceId::new(service_id),
        )
        .await
        .map(service_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

async fn create_service(
    path: Result<Path<Uuid>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedServiceService>>,
    identity: AuthenticatedIdentity,
    payload: Result<Json<ServiceDetailsRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<ServiceResponse>), ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path(clinic_id) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Json(payload) = payload.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    let name = ServiceName::try_from(payload.name.as_str()).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid name".into()))
    })?;
    let result = service
        .create(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            name,
            payload.duration_minutes,
            payload.price_cents,
        )
        .await
        .map_err(ClinicApiError::Application)?;
    Ok((StatusCode::CREATED, Json(service_response(result))))
}

async fn update_service(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedServiceService>>,
    identity: AuthenticatedIdentity,
    payload: Result<Json<ServiceDetailsRequest>, JsonRejection>,
) -> Result<Json<ServiceResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, service_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let Json(payload) = payload.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid request".into()))
    })?;
    let name = ServiceName::try_from(payload.name.as_str()).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid name".into()))
    })?;
    service
        .update(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ServiceId::new(service_id),
            name,
            payload.duration_minutes,
            payload.price_cents,
        )
        .await
        .map(service_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

async fn deactivate_service(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedServiceService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<Json<ServiceResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    parse_professional_empty_mutation(body).await?;
    let Path((clinic_id, service_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .deactivate(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ServiceId::new(service_id),
        )
        .await
        .map(service_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

async fn reactivate_service(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedServiceService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<Json<ServiceResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    parse_professional_empty_mutation(body).await?;
    let Path((clinic_id, service_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .reactivate(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ServiceId::new(service_id),
        )
        .await
        .map(service_response)
        .map(Json)
        .map_err(ClinicApiError::Application)
}

#[derive(Deserialize)]
struct AssociationQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

#[derive(Serialize)]
struct AssociationPageResponse {
    items: Vec<Uuid>,
    next_cursor: Option<String>,
}

fn association_cursor(value: &str) -> Result<AssociationCursor, ClinicApplicationError> {
    let id = Uuid::parse_str(value)
        .map_err(|_| ClinicApplicationError::Validation("invalid cursor".into()))?;
    if id.is_nil() {
        return Err(ClinicApplicationError::Validation("invalid cursor".into()));
    }
    Ok(AssociationCursor { id })
}

fn association_next_cursor(cursor: Option<AssociationCursor>) -> Option<String> {
    cursor.map(|value| value.id.to_string())
}

fn association_query(
    query: Result<Query<AssociationQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<(u32, Option<AssociationCursor>), ClinicApiError> {
    let Query(query) = query.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid query".into()))
    })?;
    let limit = u32::try_from(query.limit.unwrap_or(50)).map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid limit".into()))
    })?;
    let cursor = query
        .cursor
        .as_deref()
        .map(association_cursor)
        .transpose()
        .map_err(ClinicApiError::Application)?;
    Ok((limit, cursor))
}

async fn list_associated_services(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalServiceAssociationService>>,
    identity: AuthenticatedIdentity,
    query: Result<Query<AssociationQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<AssociationPageResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, professional_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let (limit, cursor) = association_query(query)?;
    let page = service
        .list_services(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
            limit,
            cursor,
        )
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(AssociationPageResponse {
        items: page.items,
        next_cursor: association_next_cursor(page.next_cursor),
    }))
}

async fn list_associated_professionals(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalServiceAssociationService>>,
    identity: AuthenticatedIdentity,
    query: Result<Query<AssociationQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<AssociationPageResponse>, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    let Path((clinic_id, service_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    let (limit, cursor) = association_query(query)?;
    let page = service
        .list_professionals(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ServiceId::new(service_id),
            limit,
            cursor,
        )
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(Json(AssociationPageResponse {
        items: page.items,
        next_cursor: association_next_cursor(page.next_cursor),
    }))
}

async fn assign_association(
    path: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalServiceAssociationService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<StatusCode, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    parse_professional_empty_mutation(body).await?;
    let Path((clinic_id, professional_id, service_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .assign(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
            ServiceId::new(service_id),
        )
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_association(
    path: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
    Extension(identity_repository): Extension<Arc<dyn IdentityRepository>>,
    Extension(service): Extension<Arc<GuardedProfessionalServiceAssociationService>>,
    identity: AuthenticatedIdentity,
    body: Result<String, StringRejection>,
) -> Result<StatusCode, ClinicApiError> {
    let actor = resolve_clinic_user_id(identity_repository.as_ref(), &identity).await?;
    parse_professional_empty_mutation(body).await?;
    let Path((clinic_id, professional_id, service_id)) = path.map_err(|_| {
        ClinicApiError::Application(ClinicApplicationError::Validation("invalid path".into()))
    })?;
    service
        .remove(
            UserId::new(actor),
            ClinicId::new(clinic_id),
            ProfessionalId::new(professional_id),
            ServiceId::new(service_id),
        )
        .await
        .map_err(ClinicApiError::Application)?;
    Ok(StatusCode::NO_CONTENT)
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublicDirectoryQueryParams {
    name: Option<String>,
    province: Option<String>,
    locality: Option<String>,
    limit: Option<u16>,
    cursor: Option<String>,
}

async fn list_clinics(
    State(repository): State<Repository>,
    query: Result<Query<PublicDirectoryQueryParams>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<PublicClinicPage>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError(crate::domain::DomainError::InvalidRequest))?;
    let province = query
        .province
        .map(ProvinceId::try_new)
        .transpose()
        .map_err(|_| ApiError(crate::domain::DomainError::InvalidRequest))?;
    let locality = query
        .locality
        .map(LocalityId::try_new)
        .transpose()
        .map_err(|_| ApiError(crate::domain::DomainError::InvalidRequest))?;
    let cursor = query
        .cursor
        .map(|value| PublicDirectoryCursor::try_from(value.as_str()))
        .transpose()
        .map_err(|_| ApiError(crate::domain::DomainError::InvalidRequest))?;
    let directory_query = PublicDirectoryQuery::new(
        query.name.as_deref(),
        province,
        locality,
        query.limit,
        cursor,
    )
    .map_err(|_| ApiError(crate::domain::DomainError::InvalidRequest))?;
    repository
        .list_public_directory(directory_query)
        .await
        .map(Json)
        .map_err(ApiError)
}

async fn get_clinic(
    Path(slug): Path<String>,
    State(repository): State<Repository>,
) -> Result<Json<PublicClinicDetail>, ApiError> {
    repository
        .public_directory_detail(&slug)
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

async fn resolve_clinic_user_id(
    repository: &dyn IdentityRepository,
    identity: &AuthenticatedIdentity,
) -> Result<Uuid, ClinicApiError> {
    resolve_user_id(repository, identity)
        .await
        .map_err(|error| match error.0 {
            crate::domain::DomainError::Forbidden => {
                ClinicApiError::Application(ClinicApplicationError::Forbidden)
            }
            _ => ClinicApiError::Internal,
        })
}

#[cfg(test)]
mod directory_profile_contract_tests {
    use super::DirectoryProfileReplaceRequest;

    const ALL_FIELDS: &str = r#"{
        "locality_id":"06441030",
        "address_line":"Address",
        "postal_code":"1900",
        "public_phone":"+54 221 555-0100",
        "public_email":"clinic@example.test",
        "website_url":"https://clinic.example.test",
        "short_description":"Description"
    }"#;

    #[test]
    fn accepts_all_seven_fields_and_rejects_null_locality() {
        let request: DirectoryProfileReplaceRequest = serde_json::from_str(ALL_FIELDS).unwrap();
        assert!(request.into_parts().is_ok());
        let nulls = r#"{"locality_id":null,"address_line":null,"postal_code":null,"public_phone":null,"public_email":null,"website_url":null,"short_description":null}"#;
        let request: DirectoryProfileReplaceRequest = serde_json::from_str(nulls).unwrap();
        assert!(request.into_parts().is_err());
    }

    #[test]
    fn rejects_each_omitted_field() {
        for field in [
            "locality_id",
            "address_line",
            "postal_code",
            "public_phone",
            "public_email",
            "website_url",
            "short_description",
        ] {
            let mut value: serde_json::Value = serde_json::from_str(ALL_FIELDS).unwrap();
            value.as_object_mut().unwrap().remove(field);
            let request: DirectoryProfileReplaceRequest = serde_json::from_value(value).unwrap();
            assert!(
                request.into_parts().is_err(),
                "field {field} was accepted as omitted"
            );
        }
    }

    #[test]
    fn rejects_duplicates_unknown_forbidden_and_incorrect_types() {
        assert!(serde_json::from_str::<DirectoryProfileReplaceRequest>(
            r#"{"locality_id":"1","locality_id":"2","address_line":null,"postal_code":null,"public_phone":null,"public_email":null,"website_url":null,"short_description":null}"#
        )
        .is_err());
        for (index, body) in [
            format!(r#"{{"province_id":"06",{}}}"#, &ALL_FIELDS[1..]),
            format!(r#"{{"clinic_id":"{}",{}}}"#, uuid::Uuid::nil(), &ALL_FIELDS[1..]),
            format!(r#"{{"unknown":"value",{}}}"#, &ALL_FIELDS[1..]),
            r#"{"locality_id":1,"address_line":null,"postal_code":null,"public_phone":null,"public_email":null,"website_url":null,"short_description":null}"#.into(),
            "null".into(),
            "[]".into(),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                serde_json::from_str::<DirectoryProfileReplaceRequest>(&body).is_err(),
                "invalid body case {index} was accepted: {body}"
            );
        }
    }
}

#[cfg(test)]
mod platform_clinic_geography_contract_tests {
    use super::CreatePlatformClinicRequest;

    #[test]
    fn creation_requires_non_null_geography_fields() {
        let valid = r#"{"name":"Clinic","slug":"clinic","timezone":"UTC","province_id":"06","locality_id":"06049050"}"#;
        assert!(serde_json::from_str::<CreatePlatformClinicRequest>(valid).is_ok());
        for body in [
            r#"{"name":"Clinic","slug":"clinic","timezone":"UTC"}"#,
            r#"{"name":"Clinic","slug":"clinic","timezone":"UTC","province_id":null,"locality_id":"06049050"}"#,
            r#"{"name":"Clinic","slug":"clinic","timezone":"UTC","province_id":"06","locality_id":null}"#,
        ] {
            assert!(serde_json::from_str::<CreatePlatformClinicRequest>(body).is_err());
        }
    }
}
