# frozen_string_literal: true

class ProfessionalSchedulePolicy < ApplicationPolicy
  def index?
    active_member_of?(organization)
  end

  def create?
    operational_member?
  end

  def update?
    operational_member?
  end

  def destroy?
    operational_member?
  end

  private

  def organization
    case record
    when Organization then record
    when Clinic then record.organization
    when Professional then record.clinic.organization
    else record.professional.clinic.organization
    end
  end

  def operational_member?
    active_member_of?(organization) && organization.approved?
  end
end
