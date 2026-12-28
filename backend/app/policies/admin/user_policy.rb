# frozen_string_literal: true

module Admin
  class UserPolicy < ApplicationPolicy
    def index?
      active_platform_admin?
    end

    def suspend?
      governance_admin? && record != user
    end

    def reactivate?
      governance_admin?
    end

    class Scope < Scope
      def resolve
        return scope.none unless user.present? && user.active? && user.confirmed? &&
                                   user.platform_staff? && user.platform_membership&.active?

        scope.all
      end
    end

    private

    def governance_admin?
      active_platform_admin? &&
        (user.platform_membership.super_admin? || user.platform_membership.operations_admin?)
    end
  end
end
