# frozen_string_literal: true

class ApplicationPolicy
  attr_reader :user, :record

  def initialize(user, record)
    @user = user
    @record = record
  end

  def index?
    false
  end

  def show?
    false
  end

  def create?
    false
  end

  def update?
    false
  end

  def destroy?
    false
  end

  class Scope
    attr_reader :user, :scope

    def initialize(user, scope)
      @user = user
      @scope = scope
    end

    def resolve
      raise NotImplementedError, "You must define #resolve in #{self.class}"
    end
  end

  private

  def active_confirmed_user?
    user.present? && user.active? && user.confirmed?
  end

  def active_clinic_staff?
    active_confirmed_user? && user.clinic_staff?
  end

  def active_platform_admin?
    active_confirmed_user? &&
      user.platform_staff? &&
      user.platform_membership&.active? == true
  end

  def active_membership_for(organization)
    return nil unless active_clinic_staff? && organization.present?

    @membership_cache ||= {}
    @membership_cache[organization.id] ||= OrganizationMembership.find_by(
      user_id: user.id,
      organization_id: organization.id,
      status: 'active'
    )
  end

  def active_owner_of?(organization)
    active_membership_for(organization)&.owner? == true
  end

  def active_member_of?(organization)
    active_membership_for(organization).present?
  end
end
