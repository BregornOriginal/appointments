//! Authorization policy for account provisioning.
//!
//! This is deliberately independent of HTTP and Keycloak so every provisioning
//! entry point can apply the same closed role matrix.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountRole {
    ClinicOwner,
    Professional,
    Secretary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorRole {
    GlobalAdmin,
    ClinicOwner,
    Professional,
    Secretary,
    Patient,
}

pub fn can_create_account(actor: ActorRole, target: AccountRole) -> bool {
    matches!(
        (actor, target),
        (ActorRole::GlobalAdmin, AccountRole::ClinicOwner)
            | (ActorRole::ClinicOwner, AccountRole::Professional)
            | (ActorRole::ClinicOwner, AccountRole::Secretary)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_the_closed_account_creation_matrix() {
        assert!(can_create_account(
            ActorRole::GlobalAdmin,
            AccountRole::ClinicOwner
        ));
        assert!(!can_create_account(
            ActorRole::GlobalAdmin,
            AccountRole::Professional
        ));
        assert!(!can_create_account(
            ActorRole::GlobalAdmin,
            AccountRole::Secretary
        ));
        assert!(can_create_account(
            ActorRole::ClinicOwner,
            AccountRole::Professional
        ));
        assert!(can_create_account(
            ActorRole::ClinicOwner,
            AccountRole::Secretary
        ));
        for actor in [
            ActorRole::Professional,
            ActorRole::Secretary,
            ActorRole::Patient,
        ] {
            for target in [
                AccountRole::ClinicOwner,
                AccountRole::Professional,
                AccountRole::Secretary,
            ] {
                assert!(!can_create_account(actor, target));
            }
        }
    }
}
