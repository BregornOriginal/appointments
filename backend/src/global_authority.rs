use crate::identity::UserId;
use chrono::{DateTime, Utc};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalAdministratorStatus {
    Active,
    Inactive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalAdministrator {
    user_id: UserId,
    status: GlobalAdministratorStatus,
    created_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum GlobalAdministratorError {
    #[error("active authority cannot have a revocation timestamp")]
    ActiveWithRevokedAt,
    #[error("inactive authority requires a revocation timestamp")]
    InactiveWithoutRevokedAt,
    #[error("revocation timestamp cannot precede creation timestamp")]
    RevokedBeforeCreated,
}

impl GlobalAdministrator {
    pub fn active(user_id: UserId, created_at: DateTime<Utc>) -> Self {
        Self {
            user_id,
            status: GlobalAdministratorStatus::Active,
            created_at,
            revoked_at: None,
        }
    }

    pub fn rehydrate(
        user_id: UserId,
        status: GlobalAdministratorStatus,
        created_at: DateTime<Utc>,
        revoked_at: Option<DateTime<Utc>>,
    ) -> Result<Self, GlobalAdministratorError> {
        match status {
            GlobalAdministratorStatus::Active if revoked_at.is_some() => {
                Err(GlobalAdministratorError::ActiveWithRevokedAt)
            }
            GlobalAdministratorStatus::Inactive if revoked_at.is_none() => {
                Err(GlobalAdministratorError::InactiveWithoutRevokedAt)
            }
            _ if revoked_at.is_some_and(|value| value < created_at) => {
                Err(GlobalAdministratorError::RevokedBeforeCreated)
            }
            _ => Ok(Self {
                user_id,
                status,
                created_at,
                revoked_at,
            }),
        }
    }

    pub fn user_id(&self) -> UserId {
        self.user_id
    }
    pub fn status(&self) -> GlobalAdministratorStatus {
        self.status
    }
    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
    pub fn revoked_at(&self) -> Option<DateTime<Utc>> {
        self.revoked_at
    }
    pub fn is_active(&self) -> bool {
        self.status == GlobalAdministratorStatus::Active
    }

    pub fn revoke(&self, revoked_at: DateTime<Utc>) -> Result<Self, GlobalAdministratorError> {
        if !self.is_active() {
            return Ok(self.clone());
        }
        Self::rehydrate(
            self.user_id,
            GlobalAdministratorStatus::Inactive,
            self.created_at,
            Some(revoked_at),
        )
    }

    pub fn reactivate(&self) -> Self {
        Self::active(self.user_id, self.created_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    fn user() -> UserId {
        UserId::new(Uuid::from_u128(7))
    }
    fn created() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }
    fn later() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-01-02T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn active_is_the_only_eligible_status() {
        let active = GlobalAdministrator::active(user(), created());
        assert!(active.is_active());
        assert!(!active.revoke(later()).unwrap().is_active());
    }

    #[test]
    fn lifecycle_preserves_creation_and_reactivation_clears_revocation() {
        let active = GlobalAdministrator::active(user(), created());
        let inactive = active.revoke(later()).unwrap();
        let reactivated = inactive.reactivate();
        assert_eq!(reactivated.created_at(), created());
        assert_eq!(reactivated.revoked_at(), None);
    }

    #[test]
    fn invalid_timestamp_combinations_are_rejected() {
        assert_eq!(
            GlobalAdministrator::rehydrate(
                user(),
                GlobalAdministratorStatus::Active,
                created(),
                Some(later())
            ),
            Err(GlobalAdministratorError::ActiveWithRevokedAt)
        );
        assert_eq!(
            GlobalAdministrator::rehydrate(
                user(),
                GlobalAdministratorStatus::Inactive,
                created(),
                None
            ),
            Err(GlobalAdministratorError::InactiveWithoutRevokedAt)
        );
        assert_eq!(
            GlobalAdministrator::rehydrate(
                user(),
                GlobalAdministratorStatus::Inactive,
                later(),
                Some(created())
            ),
            Err(GlobalAdministratorError::RevokedBeforeCreated)
        );
    }

    #[test]
    fn equivalent_reactivation_is_idempotent() {
        let active = GlobalAdministrator::active(user(), created());
        let reactivated = active.reactivate();
        assert_eq!(active, reactivated);
    }

    #[test]
    fn repeated_revocation_preserves_the_original_inactive_state() {
        let inactive = GlobalAdministrator::active(user(), created())
            .revoke(later())
            .unwrap();
        let repeated = inactive
            .revoke(
                DateTime::parse_from_rfc3339("2026-01-03T00:00:00Z")
                    .unwrap()
                    .with_timezone(&Utc),
            )
            .unwrap();
        assert_eq!(repeated, inactive);
    }

    #[test]
    fn effective_revocation_after_reactivation_records_a_new_timestamp() {
        let revoked_at = DateTime::parse_from_rfc3339("2026-01-03T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let revoked = GlobalAdministrator::active(user(), created())
            .revoke(later())
            .unwrap()
            .reactivate()
            .revoke(revoked_at)
            .unwrap();
        assert_eq!(revoked.revoked_at(), Some(revoked_at));
    }
}
