# frozen_string_literal: true

class ClinicPolicy < ApplicationPolicy
  def show?
    active_member_of?(organization)
  end

  def create?
    active_owner_of?(organization) && !organization.closed? && !organization.suspended?
  end

  def update?
    active_owner_of?(organization) && !organization.closed? && !organization.suspended?
  end

  def publish?
    active_owner_of?(organization) && organization.approved?
  end

  def unpublish?
    active_owner_of?(organization)
  end

  private

  def organization
    record.is_a?(Organization) ? record : record.organization
  end
end
