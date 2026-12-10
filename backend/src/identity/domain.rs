use serde::{Deserialize, Serialize};
use std::fmt;

use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UserId(Uuid);

impl UserId {
    pub const fn new(value: Uuid) -> Self {
        Self(value)
    }

    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityValueError {
    field: &'static str,
}

impl fmt::Display for IdentityValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} must not be empty", self.field)
    }
}

impl std::error::Error for IdentityValueError {}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdentityIssuer(String);

impl IdentityIssuer {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for IdentityIssuer {
    type Error = IdentityValueError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        if value.trim().is_empty() {
            return Err(IdentityValueError { field: "issuer" });
        }
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdentitySubject(String);

impl IdentitySubject {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for IdentitySubject {
    type Error = IdentityValueError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        if value.trim().is_empty() {
            return Err(IdentityValueError { field: "subject" });
        }
        Ok(Self(value.to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExternalIdentity {
    issuer: IdentityIssuer,
    subject: IdentitySubject,
}

impl ExternalIdentity {
    pub fn new(issuer: IdentityIssuer, subject: IdentitySubject) -> Self {
        Self { issuer, subject }
    }
    pub fn issuer(&self) -> &IdentityIssuer {
        &self.issuer
    }
    pub fn subject(&self) -> &IdentitySubject {
        &self.subject
    }
}

#[cfg(test)]
mod tests {
    use super::{ExternalIdentity, IdentityIssuer, IdentitySubject, UserId};
    use uuid::Uuid;

    #[test]
    fn user_id_preserves_the_original_uuid() {
        let uuid = Uuid::new_v4();
        assert_eq!(UserId::new(uuid).as_uuid(), uuid);
    }

    #[test]
    fn issuer_rejects_empty_and_whitespace_values() {
        assert!(IdentityIssuer::try_from("").is_err());
        assert!(IdentityIssuer::try_from("   ").is_err());
    }

    #[test]
    fn subject_rejects_empty_and_whitespace_values() {
        assert!(IdentitySubject::try_from("").is_err());
        assert!(IdentitySubject::try_from("   ").is_err());
    }

    #[test]
    fn external_identity_preserves_issuer_and_subject() {
        let identity = ExternalIdentity::new(
            IdentityIssuer::try_from("https://issuer.example").unwrap(),
            IdentitySubject::try_from("subject-123").unwrap(),
        );
        assert_eq!(identity.issuer().as_str(), "https://issuer.example");
        assert_eq!(identity.subject().as_str(), "subject-123");
    }

    #[test]
    fn external_identity_preserves_case_and_spaces_without_normalization() {
        let identity = ExternalIdentity::new(
            IdentityIssuer::try_from("  HTTPS://Issuer.Example/ABC  ").unwrap(),
            IdentitySubject::try_from("  Subject-ABC  ").unwrap(),
        );
        assert_eq!(identity.issuer().as_str(), "  HTTPS://Issuer.Example/ABC  ");
        assert_eq!(identity.subject().as_str(), "  Subject-ABC  ");
    }

    #[test]
    fn same_subject_with_different_issuers_are_different() {
        let subject = IdentitySubject::try_from("subject-123").unwrap();
        let first = ExternalIdentity::new(
            IdentityIssuer::try_from("https://first.example").unwrap(),
            subject.clone(),
        );
        let second = ExternalIdentity::new(
            IdentityIssuer::try_from("https://second.example").unwrap(),
            subject,
        );
        assert_ne!(first, second);
    }

    #[test]
    fn equivalent_external_identities_compare_equal() {
        let first = ExternalIdentity::new(
            IdentityIssuer::try_from("https://issuer.example").unwrap(),
            IdentitySubject::try_from("subject-123").unwrap(),
        );
        let second = ExternalIdentity::new(
            IdentityIssuer::try_from("https://issuer.example").unwrap(),
            IdentitySubject::try_from("subject-123").unwrap(),
        );
        assert_eq!(first, second);
    }
}
