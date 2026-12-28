# frozen_string_literal: true

class OrganizationPolicy < ApplicationPolicy
  def index?
    active_clinic_staff?
  end

  def create?
    active_clinic_staff?
  end

  def show?
    active_member_of?(record)
  end

  def update?
    active_owner_of?(record) && !record.closed?
  end

  def submit_review?
    active_owner_of?(record) && (record.draft? || record.rejected?)
  end

  def list_memberships?
    active_member_of?(record)
  end

  def revoke_membership?
    active_owner_of?(record)
  end

  def list_invitations?
    active_owner_of?(record)
  end

  def create_invitation?
    active_owner_of?(record) && record.approved?
  end

  def revoke_invitation?
    active_owner_of?(record)
  end

  class Scope < Scope
    def resolve
      return scope.none unless user.present? && user.active? && user.confirmed? && user.clinic_staff?

      scope
        .joins(:organization_memberships)
        .where(organization_memberships: { user_id: user.id, status: 'active' })
        .distinct
    end
  end
end
