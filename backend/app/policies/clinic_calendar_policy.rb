# frozen_string_literal: true

class ClinicCalendarPolicy < ApplicationPolicy
  def show?
    org = record.is_a?(Organization) ? record : record.organization
    active_member_of?(org)
  end
end
