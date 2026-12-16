use crate::identity::UserId;
use chrono::{DateTime, Utc};
use jiff::tz::TimeZone;
use std::fmt;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClinicId(Uuid);

impl ClinicId {
    pub const fn new(value: Uuid) -> Self {
        Self(value)
    }
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

#[cfg(test)]
mod professional_tests {
    use super::*;

    fn clinic_id() -> ClinicId {
        ClinicId::new(Uuid::from_u128(10))
    }
    fn professional_id() -> ProfessionalId {
        ProfessionalId::new(Uuid::from_u128(11))
    }

    #[test]
    fn professional_name_validates_and_normalizes_without_restricting_unicode() {
        let name = ProfessionalName::try_from("  Dra.   Álvarez  ").unwrap();
        assert_eq!(name.as_str(), "Dra.   Álvarez");
        assert_eq!(
            ProfessionalName::try_from("   "),
            Err(ProfessionalValueError::EmptyName)
        );
        assert_eq!(
            ProfessionalName::try_from(""),
            Err(ProfessionalValueError::EmptyName)
        );
    }

    #[test]
    fn professional_lifecycle_preserves_identity_and_tenant() {
        let (mut professional, created) = Professional::new(
            professional_id(),
            clinic_id(),
            ProfessionalName::try_from("Dr. Lee").unwrap(),
        );
        assert_eq!(created, ProfessionalTransition::Created);
        assert!(professional.is_active());
        assert_eq!(
            professional.rename(ProfessionalName::try_from(" Dr. Lee ").unwrap()),
            ProfessionalTransition::NoOp
        );
        assert_eq!(professional.name().as_str(), "Dr. Lee");
        assert_eq!(
            professional.rename(ProfessionalName::try_from("Dr. Li").unwrap()),
            ProfessionalTransition::Renamed
        );
        assert_eq!(professional.name().as_str(), "Dr. Li");
        assert_eq!(
            professional.deactivate(),
            ProfessionalTransition::Deactivated
        );
        assert!(!professional.is_active());
        assert_eq!(professional.deactivate(), ProfessionalTransition::NoOp);
        assert!(!professional.is_active());
        assert_eq!(
            professional.reactivate(),
            ProfessionalTransition::Reactivated
        );
        assert!(professional.is_active());
        assert_eq!(professional.reactivate(), ProfessionalTransition::NoOp);
        assert!(professional.is_active());
        assert_eq!(professional.id(), professional_id());
        assert_eq!(professional.clinic_id(), clinic_id());
    }

    #[test]
    fn inactive_professional_can_be_rehydrated() {
        let professional = Professional::rehydrate(
            professional_id(),
            clinic_id(),
            ProfessionalName::try_from("Dr. Lee").unwrap(),
            false,
        );
        assert!(!professional.is_active());
        assert_eq!(professional.name().as_str(), "Dr. Lee");
        assert_eq!(professional.id(), professional_id());
        assert_eq!(professional.clinic_id(), clinic_id());
    }

    #[test]
    fn active_professional_can_be_rehydrated() {
        let professional = Professional::rehydrate(
            professional_id(),
            clinic_id(),
            ProfessionalName::try_from("Dr. Lee").unwrap(),
            true,
        );
        assert!(professional.is_active());
    }

    #[test]
    fn invalid_name_does_not_change_existing_aggregate() {
        let (professional, _) = Professional::new(
            professional_id(),
            clinic_id(),
            ProfessionalName::try_from("Dr. Lee").unwrap(),
        );
        let original = professional.clone();
        let invalid = ProfessionalName::try_from("  ");
        assert_eq!(invalid, Err(ProfessionalValueError::EmptyName));
        assert_eq!(professional, original);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClinicName(String);

impl ClinicName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for ClinicName {
    type Error = ClinicValueError;
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        if value.trim().is_empty() {
            return Err(ClinicValueError::new("name", "must not be empty"));
        }
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClinicSlug(String);

impl ClinicSlug {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for ClinicSlug {
    type Error = ClinicValueError;
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let valid = !value.is_empty()
            && value
                .as_bytes()
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
            && !value.starts_with('-')
            && !value.ends_with('-')
            && !value.contains("--");
        if !valid {
            return Err(ClinicValueError::new(
                "slug",
                "must match the PostgreSQL clinic slug format",
            ));
        }
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClinicTimezone(String);

impl ClinicTimezone {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for ClinicTimezone {
    type Error = ClinicValueError;
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        if TimeZone::get(value).is_err() {
            return Err(ClinicValueError::new(
                "timezone",
                "must be a valid IANA timezone",
            ));
        }
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClinicPublicationStatus {
    Draft,
    Published,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clinic {
    id: ClinicId,
    name: ClinicName,
    slug: ClinicSlug,
    timezone: ClinicTimezone,
    publication_status: ClinicPublicationStatus,
    created_at: Option<DateTime<Utc>>,
}

impl Clinic {
    pub fn new(id: ClinicId, name: ClinicName, slug: ClinicSlug, timezone: ClinicTimezone) -> Self {
        Self {
            id,
            name,
            slug,
            timezone,
            publication_status: ClinicPublicationStatus::Draft,
            created_at: None,
        }
    }
    pub fn rehydrate(
        id: ClinicId,
        name: ClinicName,
        slug: ClinicSlug,
        timezone: ClinicTimezone,
        publication_status: ClinicPublicationStatus,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            name,
            slug,
            timezone,
            publication_status,
            created_at: Some(created_at),
        }
    }
    pub fn id(&self) -> ClinicId {
        self.id
    }
    pub fn name(&self) -> &ClinicName {
        &self.name
    }
    pub fn slug(&self) -> &ClinicSlug {
        &self.slug
    }
    pub fn timezone(&self) -> &ClinicTimezone {
        &self.timezone
    }
    pub fn publication_status(&self) -> ClinicPublicationStatus {
        self.publication_status
    }
    pub fn publish(&mut self) {
        self.publication_status = ClinicPublicationStatus::Published;
    }
    pub fn unpublish(&mut self) {
        self.publication_status = ClinicPublicationStatus::Draft;
    }
    pub fn created_at(&self) -> Option<DateTime<Utc>> {
        self.created_at
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClinicRole {
    Owner,
    Secretary,
    Professional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipStatus {
    Active,
    Inactive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClinicMembership {
    clinic_id: ClinicId,
    user_id: UserId,
    roles: Vec<ClinicRole>,
    status: MembershipStatus,
}

impl ClinicMembership {
    pub fn new(
        clinic_id: ClinicId,
        user_id: UserId,
        roles: Vec<ClinicRole>,
        status: MembershipStatus,
    ) -> Result<Self, MembershipError> {
        if status == MembershipStatus::Active && roles.is_empty() {
            return Err(MembershipError::ActiveWithoutRole);
        }
        if status == MembershipStatus::Inactive && !roles.is_empty() {
            return Err(MembershipError::InactiveWithRoles);
        }
        let mut unique = roles.clone();
        unique.sort_by_key(|role| *role as u8);
        unique.dedup();
        if unique.len() != roles.len() {
            return Err(MembershipError::DuplicateRole);
        }
        unique.sort_by_key(|role| *role as u8);
        Ok(Self {
            clinic_id,
            user_id,
            roles: unique,
            status,
        })
    }
    pub fn clinic_id(&self) -> ClinicId {
        self.clinic_id
    }
    pub fn user_id(&self) -> UserId {
        self.user_id
    }
    pub fn status(&self) -> MembershipStatus {
        self.status
    }
    pub fn roles(&self) -> &[ClinicRole] {
        &self.roles
    }
    pub fn has_role_in(&self, clinic_id: ClinicId, role: ClinicRole) -> bool {
        self.clinic_id == clinic_id
            && self.status == MembershipStatus::Active
            && self.roles.contains(&role)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClinicValueError {
    field: &'static str,
    reason: &'static str,
}
impl ClinicValueError {
    const fn new(field: &'static str, reason: &'static str) -> Self {
        Self { field, reason }
    }
}
impl fmt::Display for ClinicValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "clinic {} {}", self.field, self.reason)
    }
}
impl std::error::Error for ClinicValueError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipError {
    ActiveWithoutRole,
    DuplicateRole,
    InactiveWithRoles,
}
impl fmt::Display for MembershipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for MembershipError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProfessionalId(Uuid);

impl ProfessionalId {
    pub const fn new(value: Uuid) -> Self {
        Self(value)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfessionalName(String);

impl ProfessionalName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn from_persisted(value: &str) -> Result<Self, ProfessionalValueError> {
        if value.trim().is_empty() {
            return Err(ProfessionalValueError::EmptyName);
        }
        if value.trim() != value {
            return Err(ProfessionalValueError::NonCanonicalName);
        }
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfessionalValueError {
    EmptyName,
    NonCanonicalName,
}

impl fmt::Display for ProfessionalValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid professional name: {self:?}")
    }
}

impl std::error::Error for ProfessionalValueError {}

impl TryFrom<&str> for ProfessionalName {
    type Error = ProfessionalValueError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let normalized = value.trim();
        if normalized.is_empty() {
            return Err(ProfessionalValueError::EmptyName);
        }
        Ok(Self(normalized.to_owned()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfessionalTransition {
    Created,
    Renamed,
    Deactivated,
    Reactivated,
    NoOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Professional {
    id: ProfessionalId,
    clinic_id: ClinicId,
    name: ProfessionalName,
    active: bool,
}

impl Professional {
    pub fn new(
        id: ProfessionalId,
        clinic_id: ClinicId,
        name: ProfessionalName,
    ) -> (Self, ProfessionalTransition) {
        (
            Self {
                id,
                clinic_id,
                name,
                active: true,
            },
            ProfessionalTransition::Created,
        )
    }

    pub fn rehydrate(
        id: ProfessionalId,
        clinic_id: ClinicId,
        name: ProfessionalName,
        active: bool,
    ) -> Self {
        Self {
            id,
            clinic_id,
            name,
            active,
        }
    }

    pub fn id(&self) -> ProfessionalId {
        self.id
    }
    pub fn clinic_id(&self) -> ClinicId {
        self.clinic_id
    }
    pub fn name(&self) -> &ProfessionalName {
        &self.name
    }
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn rename(&mut self, name: ProfessionalName) -> ProfessionalTransition {
        if self.name == name {
            ProfessionalTransition::NoOp
        } else {
            self.name = name;
            ProfessionalTransition::Renamed
        }
    }

    pub fn deactivate(&mut self) -> ProfessionalTransition {
        if !self.active {
            ProfessionalTransition::NoOp
        } else {
            self.active = false;
            ProfessionalTransition::Deactivated
        }
    }

    pub fn reactivate(&mut self) -> ProfessionalTransition {
        if self.active {
            ProfessionalTransition::NoOp
        } else {
            self.active = true;
            ProfessionalTransition::Reactivated
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ServiceId(Uuid);

impl ServiceId {
    pub const fn new(value: Uuid) -> Self {
        Self(value)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceName(String);

impl ServiceName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn from_persisted(value: &str) -> Result<Self, ServiceValueError> {
        if value.trim().is_empty() {
            return Err(ServiceValueError::EmptyName);
        }
        if value.trim() != value {
            return Err(ServiceValueError::NonCanonicalName);
        }
        Ok(Self(value.to_owned()))
    }
}

impl TryFrom<&str> for ServiceName {
    type Error = ServiceValueError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let normalized = value.trim();
        if normalized.is_empty() {
            return Err(ServiceValueError::EmptyName);
        }
        Ok(Self(normalized.to_owned()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceValueError {
    EmptyName,
    NonCanonicalName,
    InvalidDuration,
    InvalidPrice,
}

impl fmt::Display for ServiceValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid service value: {self:?}")
    }
}

impl std::error::Error for ServiceValueError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceTransition {
    Created,
    Updated,
    Deactivated,
    Reactivated,
    NoOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    id: ServiceId,
    clinic_id: ClinicId,
    name: ServiceName,
    duration_minutes: i32,
    price_cents: i32,
    active: bool,
}

impl Service {
    pub fn new(
        id: ServiceId,
        clinic_id: ClinicId,
        name: ServiceName,
        duration_minutes: i32,
        price_cents: i32,
    ) -> Result<(Self, ServiceTransition), ServiceValueError> {
        Self::validate_numbers(duration_minutes, price_cents)?;
        Ok((
            Self {
                id,
                clinic_id,
                name,
                duration_minutes,
                price_cents,
                active: true,
            },
            ServiceTransition::Created,
        ))
    }

    pub fn rehydrate(
        id: ServiceId,
        clinic_id: ClinicId,
        name: ServiceName,
        duration_minutes: i32,
        price_cents: i32,
        active: bool,
    ) -> Result<Self, ServiceValueError> {
        Self::validate_numbers(duration_minutes, price_cents)?;
        Ok(Self {
            id,
            clinic_id,
            name,
            duration_minutes,
            price_cents,
            active,
        })
    }

    fn validate_numbers(duration_minutes: i32, price_cents: i32) -> Result<(), ServiceValueError> {
        if duration_minutes <= 0 {
            return Err(ServiceValueError::InvalidDuration);
        }
        if price_cents < 0 {
            return Err(ServiceValueError::InvalidPrice);
        }
        Ok(())
    }

    pub fn id(&self) -> ServiceId {
        self.id
    }
    pub fn clinic_id(&self) -> ClinicId {
        self.clinic_id
    }
    pub fn name(&self) -> &ServiceName {
        &self.name
    }
    pub fn duration_minutes(&self) -> i32 {
        self.duration_minutes
    }
    pub fn price_cents(&self) -> i32 {
        self.price_cents
    }
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn update_details(
        &mut self,
        name: ServiceName,
        duration_minutes: i32,
        price_cents: i32,
    ) -> Result<ServiceTransition, ServiceValueError> {
        Self::validate_numbers(duration_minutes, price_cents)?;
        if self.name == name
            && self.duration_minutes == duration_minutes
            && self.price_cents == price_cents
        {
            return Ok(ServiceTransition::NoOp);
        }
        self.name = name;
        self.duration_minutes = duration_minutes;
        self.price_cents = price_cents;
        Ok(ServiceTransition::Updated)
    }

    pub fn deactivate(&mut self) -> ServiceTransition {
        if !self.active {
            ServiceTransition::NoOp
        } else {
            self.active = false;
            ServiceTransition::Deactivated
        }
    }

    pub fn reactivate(&mut self) -> ServiceTransition {
        if self.active {
            ServiceTransition::NoOp
        } else {
            self.active = true;
            ServiceTransition::Reactivated
        }
    }
}

#[cfg(test)]
mod service_tests {
    use super::*;

    fn clinic_id() -> ClinicId {
        ClinicId::new(Uuid::from_u128(20))
    }
    fn service_id() -> ServiceId {
        ServiceId::new(Uuid::from_u128(21))
    }
    fn name(value: &str) -> ServiceName {
        ServiceName::try_from(value).unwrap()
    }

    #[test]
    fn service_validates_business_attributes_and_normalizes_name() {
        let (service, transition) = Service::new(
            service_id(),
            clinic_id(),
            name("  Consultation  "),
            30,
            12500,
        )
        .unwrap();
        assert_eq!(transition, ServiceTransition::Created);
        assert_eq!(service.name().as_str(), "Consultation");
        assert_eq!(service.duration_minutes(), 30);
        assert_eq!(service.price_cents(), 12500);
        assert_eq!(
            ServiceName::from_persisted("Á  Service"),
            Ok(name("Á  Service"))
        );
        assert_eq!(
            ServiceName::from_persisted(" Service"),
            Err(ServiceValueError::NonCanonicalName)
        );
        assert_eq!(
            ServiceName::from_persisted("   "),
            Err(ServiceValueError::EmptyName)
        );
        assert_eq!(
            ServiceName::try_from("  "),
            Err(ServiceValueError::EmptyName)
        );
        assert_eq!(
            Service::new(service_id(), clinic_id(), name("Service"), 0, 1),
            Err(ServiceValueError::InvalidDuration)
        );
        assert_eq!(
            Service::new(service_id(), clinic_id(), name("Service"), 1, -1),
            Err(ServiceValueError::InvalidPrice)
        );
    }

    #[test]
    fn service_preserves_identity_tenant_and_lifecycle_state() {
        let (mut service, _) =
            Service::new(service_id(), clinic_id(), name("Consultation"), 30, 12500).unwrap();
        assert_eq!(service.id(), service_id());
        assert_eq!(service.clinic_id(), clinic_id());
        assert!(service.is_active());
        assert_eq!(
            service
                .update_details(name("Consultation"), 30, 12500)
                .unwrap(),
            ServiceTransition::NoOp
        );
        assert_eq!(
            service.update_details(name("Extended"), 45, 15000).unwrap(),
            ServiceTransition::Updated
        );
        assert_eq!(service.name().as_str(), "Extended");
        assert_eq!(service.duration_minutes(), 45);
        assert_eq!(service.price_cents(), 15000);
        assert_eq!(
            service.update_details(name("Extended"), 45, 0).unwrap(),
            ServiceTransition::Updated
        );
        assert_eq!(service.price_cents(), 0);
        assert_eq!(service.deactivate(), ServiceTransition::Deactivated);
        assert_eq!(service.deactivate(), ServiceTransition::NoOp);
        assert_eq!(service.reactivate(), ServiceTransition::Reactivated);
        assert_eq!(service.reactivate(), ServiceTransition::NoOp);
    }

    #[test]
    fn inactive_service_rehydrates_without_changing_identity_or_tenant() {
        let service = Service::rehydrate(
            service_id(),
            clinic_id(),
            name("Consultation"),
            30,
            12500,
            false,
        )
        .unwrap();
        assert_eq!(service.id(), service_id());
        assert_eq!(service.clinic_id(), clinic_id());
        assert!(!service.is_active());
        assert_eq!(
            Service::rehydrate(service_id(), clinic_id(), name("Service"), 0, 1, true),
            Err(ServiceValueError::InvalidDuration)
        );
        assert_eq!(
            Service::rehydrate(service_id(), clinic_id(), name("Service"), 1, -1, true),
            Err(ServiceValueError::InvalidPrice)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn clinic_id() -> ClinicId {
        ClinicId::new(Uuid::from_u128(1))
    }
    fn user_id() -> UserId {
        UserId::new(Uuid::from_u128(2))
    }

    #[test]
    fn valid_clinic_creation_defaults_to_draft() {
        let c = Clinic::new(
            clinic_id(),
            ClinicName::try_from("Centro").unwrap(),
            ClinicSlug::try_from("centro").unwrap(),
            ClinicTimezone::try_from("America/Argentina/Buenos_Aires").unwrap(),
        );
        assert_eq!(c.publication_status(), ClinicPublicationStatus::Draft);
    }
    #[test]
    fn empty_or_invalid_clinic_names_are_rejected() {
        assert!(ClinicName::try_from(" ").is_err());
    }
    #[test]
    fn invalid_clinic_slugs_are_rejected() {
        for s in ["Centro", "-centro", "centro-", "centro--sur", ""] {
            assert!(ClinicSlug::try_from(s).is_err());
        }
    }
    #[test]
    fn valid_iana_timezone_identifiers_are_accepted_without_filesystem_access() {
        for timezone in [
            "UTC",
            "Etc/UTC",
            "America/Argentina/Buenos_Aires",
            "America/Buenos_Aires",
            "Europe/Madrid",
        ] {
            assert!(ClinicTimezone::try_from(timezone).is_ok(), "{timezone}");
        }
    }
    #[test]
    fn invalid_timezone_identifiers_are_rejected() {
        for timezone in [
            "Mars/Olympus",
            "zone.tab",
            "tzdata.zi",
            "iso3166.tab",
            "",
            "../UTC",
            "Etc/../UTC",
            "/usr/share/zoneinfo/UTC",
        ] {
            assert!(ClinicTimezone::try_from(timezone).is_err(), "{timezone}");
        }
    }
    #[test]
    fn active_membership_accepts_valid_roles() {
        assert!(
            ClinicMembership::new(
                clinic_id(),
                user_id(),
                vec![ClinicRole::Owner],
                MembershipStatus::Active
            )
            .is_ok()
        );
    }
    #[test]
    fn active_membership_requires_a_role() {
        assert_eq!(
            ClinicMembership::new(clinic_id(), user_id(), vec![], MembershipStatus::Active),
            Err(MembershipError::ActiveWithoutRole)
        );
    }
    #[test]
    fn inactive_membership_without_roles_is_valid() {
        assert!(
            ClinicMembership::new(clinic_id(), user_id(), vec![], MembershipStatus::Inactive,)
                .is_ok()
        );
    }
    #[test]
    fn inactive_membership_with_owner_role_is_rejected() {
        assert_eq!(
            ClinicMembership::new(
                clinic_id(),
                user_id(),
                vec![ClinicRole::Owner],
                MembershipStatus::Inactive,
            ),
            Err(MembershipError::InactiveWithRoles)
        );
    }
    #[test]
    fn inactive_membership_with_multiple_roles_is_rejected() {
        assert_eq!(
            ClinicMembership::new(
                clinic_id(),
                user_id(),
                vec![ClinicRole::Owner, ClinicRole::Professional],
                MembershipStatus::Inactive,
            ),
            Err(MembershipError::InactiveWithRoles)
        );
    }
    #[test]
    fn membership_supports_multiple_distinct_roles() {
        let m = ClinicMembership::new(
            clinic_id(),
            user_id(),
            vec![ClinicRole::Owner, ClinicRole::Professional],
            MembershipStatus::Active,
        )
        .unwrap();
        assert!(m.has_role_in(clinic_id(), ClinicRole::Owner));
        assert!(m.has_role_in(clinic_id(), ClinicRole::Professional));
    }
    #[test]
    fn duplicate_role_assignment_is_rejected() {
        assert_eq!(
            ClinicMembership::new(
                clinic_id(),
                user_id(),
                vec![ClinicRole::Owner, ClinicRole::Owner],
                MembershipStatus::Active
            ),
            Err(MembershipError::DuplicateRole)
        );
    }
    #[test]
    fn inactive_membership_denies_role_privileges() {
        let m = ClinicMembership::new(clinic_id(), user_id(), vec![], MembershipStatus::Inactive)
            .unwrap();
        assert!(!m.has_role_in(clinic_id(), ClinicRole::Owner));
    }
    #[test]
    fn contextual_role_check_denies_another_clinic() {
        let m = ClinicMembership::new(
            clinic_id(),
            user_id(),
            vec![ClinicRole::Secretary],
            MembershipStatus::Active,
        )
        .unwrap();
        assert!(!m.has_role_in(ClinicId::new(Uuid::from_u128(3)), ClinicRole::Secretary));
    }
    #[test]
    fn contextual_role_check_denies_inactive_membership() {
        let m = ClinicMembership::new(clinic_id(), user_id(), vec![], MembershipStatus::Inactive)
            .unwrap();
        assert!(!m.has_role_in(clinic_id(), ClinicRole::Owner));
    }
    #[test]
    fn equivalent_role_sets_have_canonical_order() {
        let first = ClinicMembership::new(
            clinic_id(),
            user_id(),
            vec![
                ClinicRole::Professional,
                ClinicRole::Owner,
                ClinicRole::Secretary,
            ],
            MembershipStatus::Active,
        )
        .unwrap();
        let second = ClinicMembership::new(
            clinic_id(),
            user_id(),
            vec![
                ClinicRole::Secretary,
                ClinicRole::Professional,
                ClinicRole::Owner,
            ],
            MembershipStatus::Active,
        )
        .unwrap();
        assert_eq!(first.roles(), second.roles());
        assert_eq!(
            first.roles(),
            &[
                ClinicRole::Owner,
                ClinicRole::Secretary,
                ClinicRole::Professional
            ]
        );
    }
    #[test]
    fn contextual_role_check_denies_secretary_owner_privilege() {
        let m = ClinicMembership::new(
            clinic_id(),
            user_id(),
            vec![ClinicRole::Secretary],
            MembershipStatus::Active,
        )
        .unwrap();
        assert!(!m.has_role_in(clinic_id(), ClinicRole::Owner));
    }
    #[test]
    fn multiple_roles_allow_applicable_roles_only_in_their_clinic() {
        let m = ClinicMembership::new(
            clinic_id(),
            user_id(),
            vec![ClinicRole::Secretary, ClinicRole::Professional],
            MembershipStatus::Active,
        )
        .unwrap();
        assert!(m.has_role_in(clinic_id(), ClinicRole::Secretary));
        assert!(m.has_role_in(clinic_id(), ClinicRole::Professional));
        let other_clinic = ClinicId::new(Uuid::from_u128(3));
        assert!(!m.has_role_in(other_clinic, ClinicRole::Secretary));
        assert!(!m.has_role_in(other_clinic, ClinicRole::Professional));
    }
    #[test]
    fn membership_reuses_internal_user_id() {
        let id = user_id();
        let m = ClinicMembership::new(
            clinic_id(),
            id,
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        )
        .unwrap();
        assert_eq!(m.user_id(), id);
    }
}
