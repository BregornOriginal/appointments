use std::sync::Arc;

use thiserror::Error;

use crate::{
    clinic::{ClinicId, ClinicMembership, ClinicRole, MembershipStatus},
    clinic_persistence::{ClinicMembershipRepository, ClinicPersistenceError},
    identity::UserId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    ReadClinic,
    ListClinicMemberships,
    ManageMemberships,
    ManageRoles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorizationGrant {
    pub actor_user_id: UserId,
    pub clinic_id: ClinicId,
    pub permission: Permission,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AuthorizationPolicyError {
    #[error("authorization denied")]
    Denied,
    #[error("authorization context is inconsistent")]
    InvalidContext,
    #[error("membership self-modification is prohibited")]
    SelfModification,
    #[error("owner membership cannot be modified")]
    OwnerMembershipProtected,
    #[error("owner role cannot be assigned")]
    OwnerRoleProhibited,
}

#[derive(Debug, Error)]
pub enum AuthorizationServiceError {
    #[error("authorization denied")]
    Denied(#[source] AuthorizationPolicyError),
    #[error("membership repository failed")]
    Repository(#[source] ClinicPersistenceError),
}

fn role_grants(role: ClinicRole, permission: Permission) -> bool {
    match role {
        ClinicRole::Owner => matches!(
            permission,
            Permission::ReadClinic
                | Permission::ListClinicMemberships
                | Permission::ManageMemberships
                | Permission::ManageRoles
        ),
        ClinicRole::Secretary => matches!(
            permission,
            Permission::ReadClinic | Permission::ListClinicMemberships
        ),
        ClinicRole::Professional => matches!(permission, Permission::ReadClinic),
    }
}

pub fn allows(membership: &ClinicMembership, permission: Permission) -> bool {
    membership.status() == MembershipStatus::Active
        && membership
            .roles()
            .iter()
            .copied()
            .any(|role| role_grants(role, permission))
}

pub fn authorize_permission(
    actor_user_id: UserId,
    clinic_id: ClinicId,
    actor_membership: Option<&ClinicMembership>,
    permission: Permission,
) -> Result<AuthorizationGrant, AuthorizationPolicyError> {
    let membership = actor_membership.ok_or(AuthorizationPolicyError::Denied)?;
    if membership.user_id() != actor_user_id || membership.clinic_id() != clinic_id {
        return Err(AuthorizationPolicyError::InvalidContext);
    }
    if !allows(membership, permission) {
        return Err(AuthorizationPolicyError::Denied);
    }
    Ok(AuthorizationGrant {
        actor_user_id,
        clinic_id,
        permission,
    })
}

fn role_set_changed(current: Option<&ClinicMembership>, proposed: &ClinicMembership) -> bool {
    current.is_none_or(|membership| membership.roles() != proposed.roles())
}

pub fn authorize_membership_change(
    actor_user_id: UserId,
    clinic_id: ClinicId,
    actor_membership: Option<&ClinicMembership>,
    current_target: Option<&ClinicMembership>,
    proposed_target: &ClinicMembership,
) -> Result<(), AuthorizationPolicyError> {
    let actor = actor_membership.ok_or(AuthorizationPolicyError::Denied)?;
    if actor.user_id() != actor_user_id || actor.clinic_id() != clinic_id {
        return Err(AuthorizationPolicyError::InvalidContext);
    }
    if actor.status() != MembershipStatus::Active {
        return Err(AuthorizationPolicyError::Denied);
    }
    if !allows(actor, Permission::ManageMemberships) {
        return Err(AuthorizationPolicyError::Denied);
    }
    if current_target.is_some_and(|target| target.user_id() == actor_user_id)
        || proposed_target.user_id() == actor_user_id
    {
        return Err(AuthorizationPolicyError::SelfModification);
    }
    if proposed_target.clinic_id() != clinic_id
        || current_target.is_some_and(|target| target.clinic_id() != clinic_id)
        || current_target.is_some_and(|target| target.user_id() != proposed_target.user_id())
    {
        return Err(AuthorizationPolicyError::InvalidContext);
    }
    if current_target.is_some_and(|target| target.roles().contains(&ClinicRole::Owner)) {
        return Err(AuthorizationPolicyError::OwnerMembershipProtected);
    }
    if proposed_target.roles().contains(&ClinicRole::Owner) {
        return Err(AuthorizationPolicyError::OwnerRoleProhibited);
    }
    if role_set_changed(current_target, proposed_target) && !allows(actor, Permission::ManageRoles)
    {
        return Err(AuthorizationPolicyError::Denied);
    }
    Ok(())
}

pub struct ClinicAuthorizationService {
    memberships: Arc<dyn ClinicMembershipRepository>,
}

impl ClinicAuthorizationService {
    pub fn new(memberships: Arc<dyn ClinicMembershipRepository>) -> Self {
        Self { memberships }
    }

    pub async fn authorize(
        &self,
        actor_user_id: UserId,
        clinic_id: ClinicId,
        permission: Permission,
    ) -> Result<AuthorizationGrant, AuthorizationServiceError> {
        let membership = self
            .memberships
            .get(clinic_id, actor_user_id)
            .await
            .map_err(AuthorizationServiceError::Repository)?;
        authorize_permission(actor_user_id, clinic_id, membership.as_ref(), permission)
            .map_err(AuthorizationServiceError::Denied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clinic_persistence::RepositoryFuture;
    use std::sync::Mutex;
    use uuid::Uuid;

    fn clinic(value: u128) -> ClinicId {
        ClinicId::new(Uuid::from_u128(value))
    }

    fn user(value: u128) -> UserId {
        UserId::new(Uuid::from_u128(value))
    }

    fn membership(
        clinic_id: ClinicId,
        user_id: UserId,
        roles: Vec<ClinicRole>,
        status: MembershipStatus,
    ) -> ClinicMembership {
        ClinicMembership::new(clinic_id, user_id, roles, status).unwrap()
    }

    fn owner() -> ClinicMembership {
        membership(
            clinic(1),
            user(1),
            vec![ClinicRole::Owner],
            MembershipStatus::Active,
        )
    }

    fn secretary() -> ClinicMembership {
        membership(
            clinic(1),
            user(1),
            vec![ClinicRole::Secretary],
            MembershipStatus::Active,
        )
    }

    fn professional() -> ClinicMembership {
        membership(
            clinic(1),
            user(1),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        )
    }

    fn non_owner_target(status: MembershipStatus, roles: Vec<ClinicRole>) -> ClinicMembership {
        membership(clinic(1), user(2), roles, status)
    }

    fn assert_allowed(membership: &ClinicMembership, permission: Permission) {
        assert!(allows(membership, permission));
    }

    fn assert_denied(membership: &ClinicMembership, permission: Permission) {
        assert!(!allows(membership, permission));
    }

    #[test]
    fn owner_has_all_supported_permissions() {
        for permission in [
            Permission::ReadClinic,
            Permission::ListClinicMemberships,
            Permission::ManageMemberships,
            Permission::ManageRoles,
        ] {
            assert_allowed(&owner(), permission);
        }
    }

    #[test]
    fn secretary_can_read_clinic() {
        assert_allowed(&secretary(), Permission::ReadClinic);
    }

    #[test]
    fn secretary_can_list_clinic_memberships() {
        assert_allowed(&secretary(), Permission::ListClinicMemberships);
    }

    #[test]
    fn secretary_cannot_manage_memberships() {
        assert_denied(&secretary(), Permission::ManageMemberships);
    }

    #[test]
    fn secretary_cannot_manage_roles() {
        assert_denied(&secretary(), Permission::ManageRoles);
    }

    #[test]
    fn professional_can_read_clinic() {
        assert_allowed(&professional(), Permission::ReadClinic);
    }

    #[test]
    fn professional_cannot_list_clinic_memberships() {
        assert_denied(&professional(), Permission::ListClinicMemberships);
    }

    #[test]
    fn professional_cannot_manage_memberships() {
        assert_denied(&professional(), Permission::ManageMemberships);
    }

    #[test]
    fn professional_cannot_manage_roles() {
        assert_denied(&professional(), Permission::ManageRoles);
    }

    #[test]
    fn multiple_roles_grant_explicit_permission_union() {
        let combined = membership(
            clinic(1),
            user(1),
            vec![ClinicRole::Secretary, ClinicRole::Professional],
            MembershipStatus::Active,
        );
        assert_allowed(&combined, Permission::ReadClinic);
        assert_allowed(&combined, Permission::ListClinicMemberships);
        assert_denied(&combined, Permission::ManageMemberships);
        assert_denied(&combined, Permission::ManageRoles);
    }

    #[test]
    fn authorization_denies_missing_membership() {
        assert!(matches!(
            authorize_permission(user(1), clinic(1), None, Permission::ReadClinic),
            Err(AuthorizationPolicyError::Denied)
        ));
    }

    #[test]
    fn authorization_denies_inactive_membership() {
        let inactive = membership(clinic(1), user(1), vec![], MembershipStatus::Inactive);
        assert!(
            authorize_permission(user(1), clinic(1), Some(&inactive), Permission::ReadClinic)
                .is_err()
        );
    }

    #[test]
    fn authorization_denies_actor_identity_mismatch() {
        let actor = owner();
        assert!(matches!(
            authorize_permission(user(9), clinic(1), Some(&actor), Permission::ReadClinic),
            Err(AuthorizationPolicyError::InvalidContext)
        ));
    }

    #[test]
    fn authorization_denies_cross_clinic_membership() {
        let actor = owner();
        assert!(matches!(
            authorize_permission(user(1), clinic(9), Some(&actor), Permission::ReadClinic),
            Err(AuthorizationPolicyError::InvalidContext)
        ));
    }

    #[test]
    fn owner_can_create_non_owner_membership() {
        let target = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Secretary]);
        assert!(
            authorize_membership_change(user(1), clinic(1), Some(&owner()), None, &target).is_ok()
        );
    }

    #[test]
    fn owner_can_replace_non_owner_roles() {
        let current = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Secretary]);
        let proposed = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Professional]);
        assert!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&owner()),
                Some(&current),
                &proposed
            )
            .is_ok()
        );
    }

    #[test]
    fn secretary_cannot_authorize_unchanged_membership() {
        let target = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Professional]);
        assert!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&secretary()),
                Some(&target),
                &target
            )
            .is_err()
        );
    }

    #[test]
    fn professional_cannot_authorize_unchanged_membership() {
        let target = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Secretary]);
        assert!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&professional()),
                Some(&target),
                &target
            )
            .is_err()
        );
    }

    #[test]
    fn owner_can_authorize_unchanged_non_owner_membership() {
        let target = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Secretary]);
        assert!(
            authorize_membership_change(user(1), clinic(1), Some(&owner()), Some(&target), &target)
                .is_ok()
        );
    }

    #[test]
    fn owner_can_deactivate_non_owner_membership() {
        let current = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Secretary]);
        let proposed = non_owner_target(MembershipStatus::Inactive, vec![]);
        assert!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&owner()),
                Some(&current),
                &proposed
            )
            .is_ok()
        );
    }

    #[test]
    fn owner_can_reactivate_non_owner_membership() {
        let current = non_owner_target(MembershipStatus::Inactive, vec![]);
        let proposed = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Professional]);
        assert!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&owner()),
                Some(&current),
                &proposed
            )
            .is_ok()
        );
    }

    #[test]
    fn owner_cannot_assign_owner_role() {
        let target = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Owner]);
        assert!(matches!(
            authorize_membership_change(user(1), clinic(1), Some(&owner()), None, &target),
            Err(AuthorizationPolicyError::OwnerRoleProhibited)
        ));
    }

    #[test]
    fn owner_cannot_remove_owner_role() {
        let current = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Owner],
            MembershipStatus::Active,
        );
        let proposed = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Secretary]);
        assert!(matches!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&owner()),
                Some(&current),
                &proposed
            ),
            Err(AuthorizationPolicyError::OwnerMembershipProtected)
        ));
    }

    #[test]
    fn owner_cannot_deactivate_another_owner() {
        let current = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Owner],
            MembershipStatus::Active,
        );
        let proposed = membership(clinic(1), user(2), vec![], MembershipStatus::Inactive);
        assert!(matches!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&owner()),
                Some(&current),
                &proposed
            ),
            Err(AuthorizationPolicyError::OwnerMembershipProtected)
        ));
    }

    #[test]
    fn owner_cannot_modify_other_roles_of_an_owner() {
        let current = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Owner, ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let proposed = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Owner, ClinicRole::Secretary],
            MembershipStatus::Active,
        );
        assert!(matches!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&owner()),
                Some(&current),
                &proposed
            ),
            Err(AuthorizationPolicyError::OwnerMembershipProtected)
        ));
    }

    #[test]
    fn owner_cannot_modify_own_membership() {
        let proposed = membership(
            clinic(1),
            user(1),
            vec![ClinicRole::Owner],
            MembershipStatus::Active,
        );
        assert!(matches!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&owner()),
                Some(&owner()),
                &proposed
            ),
            Err(AuthorizationPolicyError::SelfModification)
        ));
    }

    #[test]
    fn secretary_cannot_modify_memberships() {
        let target = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Professional]);
        assert!(
            authorize_membership_change(user(1), clinic(1), Some(&secretary()), None, &target)
                .is_err()
        );
    }

    #[test]
    fn professional_cannot_modify_memberships() {
        let target = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Professional]);
        assert!(
            authorize_membership_change(user(1), clinic(1), Some(&professional()), None, &target)
                .is_err()
        );
    }

    #[test]
    fn mutation_policy_denies_cross_clinic_target() {
        let target = membership(
            clinic(9),
            user(2),
            vec![ClinicRole::Secretary],
            MembershipStatus::Active,
        );
        assert!(matches!(
            authorize_membership_change(user(1), clinic(1), Some(&owner()), None, &target),
            Err(AuthorizationPolicyError::InvalidContext)
        ));
    }

    #[test]
    fn mutation_policy_denies_target_identity_mismatch() {
        let current = non_owner_target(MembershipStatus::Active, vec![ClinicRole::Secretary]);
        let proposed = membership(
            clinic(1),
            user(3),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        assert!(matches!(
            authorize_membership_change(
                user(1),
                clinic(1),
                Some(&owner()),
                Some(&current),
                &proposed
            ),
            Err(AuthorizationPolicyError::InvalidContext)
        ));
    }

    struct FakeMembershipRepository {
        membership: Option<ClinicMembership>,
        failure: bool,
        requested: Arc<Mutex<Vec<(ClinicId, UserId)>>>,
    }

    impl ClinicMembershipRepository for FakeMembershipRepository {
        fn get<'a>(
            &'a self,
            clinic_id: ClinicId,
            user_id: UserId,
        ) -> RepositoryFuture<'a, Option<ClinicMembership>> {
            self.requested.lock().unwrap().push((clinic_id, user_id));
            let membership = self.membership.clone();
            let failure = self.failure;
            Box::pin(async move {
                if failure {
                    Err(ClinicPersistenceError::Integrity("test failure".into()))
                } else {
                    Ok(membership.filter(|value| {
                        value.clinic_id() == clinic_id && value.user_id() == user_id
                    }))
                }
            })
        }
        fn list_for_clinic<'a>(
            &'a self,
            _: ClinicId,
        ) -> RepositoryFuture<'a, Vec<ClinicMembership>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn list_for_user<'a>(&'a self, _: UserId) -> RepositoryFuture<'a, Vec<ClinicMembership>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn save<'a>(&'a self, _: &'a ClinicMembership) -> RepositoryFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
    }

    fn service(repo: FakeMembershipRepository) -> ClinicAuthorizationService {
        ClinicAuthorizationService::new(Arc::new(repo))
    }

    #[tokio::test]
    async fn service_loads_membership_by_actor_and_clinic() {
        let requested = Arc::new(Mutex::new(Vec::new()));
        let repo = FakeMembershipRepository {
            membership: Some(owner()),
            failure: false,
            requested: requested.clone(),
        };
        service(repo)
            .authorize(user(1), clinic(1), Permission::ReadClinic)
            .await
            .unwrap();
        assert_eq!(*requested.lock().unwrap(), vec![(clinic(1), user(1))]);
    }

    #[tokio::test]
    async fn service_denies_missing_membership() {
        let repo = FakeMembershipRepository {
            membership: None,
            failure: false,
            requested: Arc::new(Mutex::new(Vec::new())),
        };
        assert!(matches!(
            service(repo)
                .authorize(user(1), clinic(1), Permission::ReadClinic)
                .await,
            Err(AuthorizationServiceError::Denied(_))
        ));
    }

    #[tokio::test]
    async fn service_denies_inactive_membership() {
        let repo = FakeMembershipRepository {
            membership: Some(membership(
                clinic(1),
                user(1),
                vec![],
                MembershipStatus::Inactive,
            )),
            failure: false,
            requested: Arc::new(Mutex::new(Vec::new())),
        };
        assert!(matches!(
            service(repo)
                .authorize(user(1), clinic(1), Permission::ReadClinic)
                .await,
            Err(AuthorizationServiceError::Denied(_))
        ));
    }

    #[tokio::test]
    async fn service_propagates_repository_failure() {
        let repo = FakeMembershipRepository {
            membership: None,
            failure: true,
            requested: Arc::new(Mutex::new(Vec::new())),
        };
        assert!(matches!(
            service(repo)
                .authorize(user(1), clinic(1), Permission::ReadClinic)
                .await,
            Err(AuthorizationServiceError::Repository(_))
        ));
    }

    #[tokio::test]
    async fn service_does_not_authorize_using_unrelated_membership() {
        let repo = FakeMembershipRepository {
            membership: Some(membership(
                clinic(9),
                user(1),
                vec![ClinicRole::Owner],
                MembershipStatus::Active,
            )),
            failure: false,
            requested: Arc::new(Mutex::new(Vec::new())),
        };
        assert!(matches!(
            service(repo)
                .authorize(user(1), clinic(1), Permission::ReadClinic)
                .await,
            Err(AuthorizationServiceError::Denied(_))
        ));
    }
}
