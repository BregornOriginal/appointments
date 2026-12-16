use thiserror::Error;

use crate::{
    clinic::{ClinicId, ClinicMembership, ClinicRole, Professional, ProfessionalId},
    identity::UserId,
};

/// The explicit account relationship for one professional resource.
///
/// The optional user is intentionally an internal `UserId`; provider issuer,
/// subject, email, username, and display name are not part of this aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfessionalAccountLinkage {
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    linked_user_id: Option<UserId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkageTransition {
    Linked,
    Unlinked,
    NoOp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LinkageError {
    #[error("professional identity does not match the linkage")]
    IdentityMismatch,
    #[error("inactive professional cannot be linked")]
    InactiveProfessional,
    #[error("professional account requires an active clinic membership")]
    MembershipRequired,
    #[error("membership belongs to another clinic")]
    MembershipWrongClinic,
    #[error("membership must include the professional role")]
    ProfessionalRoleRequired,
    #[error("professional is already linked to another account")]
    DifferentAccountAlreadyLinked,
    #[error("requested account is not the linked account")]
    WrongLinkedAccount,
}

impl ProfessionalAccountLinkage {
    pub fn unlinked(professional: &Professional) -> Self {
        Self {
            clinic_id: professional.clinic_id(),
            professional_id: professional.id(),
            linked_user_id: None,
        }
    }

    pub fn rehydrate(
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
        linked_user_id: Option<UserId>,
    ) -> Self {
        Self {
            clinic_id,
            professional_id,
            linked_user_id,
        }
    }

    pub fn clinic_id(&self) -> ClinicId {
        self.clinic_id
    }

    pub fn professional_id(&self) -> ProfessionalId {
        self.professional_id
    }

    pub fn linked_user_id(&self) -> Option<UserId> {
        self.linked_user_id
    }

    pub fn link(
        &mut self,
        professional: &Professional,
        user_id: UserId,
        membership: &ClinicMembership,
    ) -> Result<LinkageTransition, LinkageError> {
        validate_membership(professional.clinic_id(), user_id, membership)?;
        match self.linked_user_id {
            None => {
                self.validate_professional(professional)?;
                self.linked_user_id = Some(user_id);
                Ok(LinkageTransition::Linked)
            }
            Some(current) if current == user_id => {
                // D30: an existing valid link remains a NoOp after
                // professional deactivation; current membership is still
                // required and was validated above.
                if self.validate_professional_identity(professional).is_err() {
                    return Err(LinkageError::IdentityMismatch);
                }
                Ok(LinkageTransition::NoOp)
            }
            Some(_) => Err(LinkageError::DifferentAccountAlreadyLinked),
        }
    }

    pub fn unlink(&mut self) -> LinkageTransition {
        if self.linked_user_id.take().is_some() {
            LinkageTransition::Unlinked
        } else {
            LinkageTransition::NoOp
        }
    }

    pub fn unlink_for_user(&mut self, user_id: UserId) -> Result<LinkageTransition, LinkageError> {
        match self.linked_user_id {
            None => Ok(LinkageTransition::NoOp),
            Some(current) if current == user_id => Ok(self.unlink()),
            Some(_) => Err(LinkageError::WrongLinkedAccount),
        }
    }

    /// Membership mutation integration must call this in the same transaction
    /// when the linked user's Professional eligibility is revoked.
    pub fn unlink_for_membership_loss(&mut self, user_id: UserId) -> LinkageTransition {
        if self.linked_user_id == Some(user_id) {
            self.unlink()
        } else {
            LinkageTransition::NoOp
        }
    }

    pub fn requires_unlink_for_membership_change(
        &self,
        current: &ClinicMembership,
        proposed: &ClinicMembership,
    ) -> bool {
        let Some(linked_user_id) = self.linked_user_id else {
            return false;
        };
        current.has_role_in(self.clinic_id, ClinicRole::Professional)
            && current.user_id() == linked_user_id
            && (!proposed.has_role_in(self.clinic_id, ClinicRole::Professional)
                || proposed.user_id() != linked_user_id)
    }

    fn validate_professional(&self, professional: &Professional) -> Result<(), LinkageError> {
        self.validate_professional_identity(professional)?;
        if !professional.is_active() {
            return Err(LinkageError::InactiveProfessional);
        }
        Ok(())
    }

    fn validate_professional_identity(
        &self,
        professional: &Professional,
    ) -> Result<(), LinkageError> {
        if professional.clinic_id() != self.clinic_id || professional.id() != self.professional_id {
            return Err(LinkageError::IdentityMismatch);
        }
        Ok(())
    }
}

fn validate_membership(
    clinic_id: ClinicId,
    user_id: UserId,
    membership: &ClinicMembership,
) -> Result<(), LinkageError> {
    if membership.clinic_id() != clinic_id || membership.user_id() != user_id {
        return Err(LinkageError::MembershipWrongClinic);
    }
    if membership.status() != crate::clinic::MembershipStatus::Active {
        return Err(LinkageError::MembershipRequired);
    }
    if !membership.roles().contains(&ClinicRole::Professional) {
        return Err(LinkageError::ProfessionalRoleRequired);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clinic::{ClinicRole, MembershipStatus, ProfessionalName};
    use uuid::Uuid;

    fn clinic(value: u128) -> ClinicId {
        ClinicId::new(Uuid::from_u128(value))
    }

    fn user(value: u128) -> UserId {
        UserId::new(Uuid::from_u128(value))
    }

    fn professional(active: bool) -> Professional {
        Professional::rehydrate(
            ProfessionalId::new(Uuid::from_u128(10)),
            clinic(1),
            ProfessionalName::try_from("Dr. Link").unwrap(),
            active,
        )
    }

    fn membership(
        clinic_id: ClinicId,
        user_id: UserId,
        roles: Vec<ClinicRole>,
        status: MembershipStatus,
    ) -> ClinicMembership {
        ClinicMembership::new(clinic_id, user_id, roles, status).unwrap()
    }

    #[test]
    fn unlinked_professional_has_immutable_identity_and_no_account() {
        let linkage = ProfessionalAccountLinkage::unlinked(&professional(true));
        assert_eq!(linkage.clinic_id(), clinic(1));
        assert_eq!(
            linkage.professional_id(),
            ProfessionalId::new(Uuid::from_u128(10))
        );
        assert_eq!(linkage.linked_user_id(), None);
    }

    #[test]
    fn initial_linkage_requires_active_professional_membership() {
        let professional = professional(true);
        let eligible = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let mut linkage = ProfessionalAccountLinkage::unlinked(&professional);
        assert_eq!(
            linkage.link(&professional, user(2), &eligible),
            Ok(LinkageTransition::Linked)
        );
        assert_eq!(linkage.linked_user_id(), Some(user(2)));
    }

    #[test]
    fn equivalent_linkage_is_a_noop_and_different_account_is_a_conflict() {
        let professional = professional(true);
        let first = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let second = membership(
            clinic(1),
            user(3),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let mut linkage = ProfessionalAccountLinkage::unlinked(&professional);
        linkage.link(&professional, user(2), &first).unwrap();
        assert_eq!(
            linkage.link(&professional, user(2), &first),
            Ok(LinkageTransition::NoOp)
        );
        let before = linkage.clone();
        assert_eq!(
            linkage.link(&professional, user(3), &second),
            Err(LinkageError::DifferentAccountAlreadyLinked)
        );
        assert_eq!(linkage, before);
    }

    #[test]
    fn explicit_and_repeated_unlinking_are_safe() {
        let professional = professional(true);
        let eligible = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let mut linkage = ProfessionalAccountLinkage::unlinked(&professional);
        linkage.link(&professional, user(2), &eligible).unwrap();
        assert_eq!(
            linkage.unlink_for_user(user(2)),
            Ok(LinkageTransition::Unlinked)
        );
        assert_eq!(linkage.unlink(), LinkageTransition::NoOp);
    }

    #[test]
    fn invalid_unlink_target_preserves_complete_state() {
        let professional = professional(true);
        let eligible = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let mut linkage = ProfessionalAccountLinkage::unlinked(&professional);
        linkage.link(&professional, user(2), &eligible).unwrap();
        let before = linkage.clone();
        assert_eq!(
            linkage.unlink_for_user(user(3)),
            Err(LinkageError::WrongLinkedAccount)
        );
        assert_eq!(linkage, before);
    }

    #[test]
    fn inactive_professional_or_membership_and_missing_role_are_rejected() {
        let inactive_professional = professional(false);
        let eligible = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let mut inactive_linkage = ProfessionalAccountLinkage::unlinked(&inactive_professional);
        assert_eq!(
            inactive_linkage.link(&inactive_professional, user(2), &eligible),
            Err(LinkageError::InactiveProfessional)
        );
        let professional = professional(true);
        let mut linkage = ProfessionalAccountLinkage::unlinked(&professional);
        let inactive = membership(clinic(1), user(2), vec![], MembershipStatus::Inactive);
        assert_eq!(
            linkage.link(&professional, user(2), &inactive),
            Err(LinkageError::MembershipRequired)
        );
        let secretary = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Secretary],
            MembershipStatus::Active,
        );
        assert_eq!(
            linkage.link(&professional, user(2), &secretary),
            Err(LinkageError::ProfessionalRoleRequired)
        );
    }

    #[test]
    fn wrong_clinic_and_wrong_professional_identity_are_rejected_without_mutation() {
        let professional = professional(true);
        let eligible = membership(
            clinic(2),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let mut linkage = ProfessionalAccountLinkage::unlinked(&professional);
        let before = linkage.clone();
        assert_eq!(
            linkage.link(&professional, user(2), &eligible),
            Err(LinkageError::MembershipWrongClinic)
        );
        let other = Professional::rehydrate(
            ProfessionalId::new(Uuid::from_u128(11)),
            clinic(1),
            ProfessionalName::try_from("Other").unwrap(),
            true,
        );
        let eligible = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        assert_eq!(
            linkage.link(&other, user(2), &eligible),
            Err(LinkageError::IdentityMismatch)
        );
        assert_eq!(linkage, before);
    }

    #[test]
    fn owner_with_professional_role_is_eligible_and_cross_clinic_user_reuse_is_valid() {
        let professional = professional(true);
        let owner_professional = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Owner, ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let mut linkage = ProfessionalAccountLinkage::unlinked(&professional);
        assert_eq!(
            linkage.link(&professional, user(2), &owner_professional),
            Ok(LinkageTransition::Linked)
        );
        let other_professional = Professional::rehydrate(
            ProfessionalId::new(Uuid::from_u128(11)),
            clinic(2),
            ProfessionalName::try_from("Other").unwrap(),
            true,
        );
        let other_membership = membership(
            clinic(2),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let mut other_linkage = ProfessionalAccountLinkage::unlinked(&other_professional);
        assert_eq!(
            other_linkage.link(&other_professional, user(2), &other_membership),
            Ok(LinkageTransition::Linked)
        );
    }

    #[test]
    fn membership_loss_requires_unlink_but_eligibility_preservation_does_not() {
        let professional = professional(true);
        let current = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        );
        let union = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Professional, ClinicRole::Secretary],
            MembershipStatus::Active,
        );
        let revoked = membership(
            clinic(1),
            user(2),
            vec![ClinicRole::Secretary],
            MembershipStatus::Active,
        );
        let inactive = membership(clinic(1), user(2), vec![], MembershipStatus::Inactive);
        let mut linkage = ProfessionalAccountLinkage::unlinked(&professional);
        linkage.link(&professional, user(2), &current).unwrap();
        assert!(!linkage.requires_unlink_for_membership_change(&current, &union));
        assert!(linkage.requires_unlink_for_membership_change(&current, &revoked));
        assert!(linkage.requires_unlink_for_membership_change(&current, &inactive));
        assert_eq!(
            linkage.unlink_for_membership_loss(user(2)),
            LinkageTransition::Unlinked
        );
        assert_eq!(linkage.linked_user_id(), None);
        assert_eq!(
            linkage.link(&professional, user(2), &union),
            Ok(LinkageTransition::Linked)
        );
    }
}
