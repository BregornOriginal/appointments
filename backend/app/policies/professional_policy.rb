# frozen_string_literal: true

class ProfessionalPolicy < ApplicationPolicy
  def index?
    active_member_of?(organization)
  end

  def show?
    active_member_of?(organization)
  end

  def create?
    operational_member?
  end

  def update?
    operational_member?
  end

  def update_services?
    operational_member?
  end

  private

  def organization
    if record.is_a?(Organization)
      record
    elsif record.is_a?(Clinic)
      record.organization
    else
      record.clinic.organization
    end
  end

  # Enforces full 8-step institutional pipeline (permissions-matrix.md):
  # active confirmed clinic_staff + active membership (owner/secretary) + approved org.
  def operational_member?
    active_member_of?(organization) && organization.approved?
  end
end
