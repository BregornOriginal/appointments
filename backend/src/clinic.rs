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
