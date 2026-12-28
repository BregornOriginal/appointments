# frozen_string_literal: true

module Admin
  class AuditEventPolicy < ApplicationPolicy
    def index?
      active_platform_admin?
    end

    class Scope < Scope
      def resolve
        return scope.none unless user.present? && user.active? && user.confirmed? &&
                                   user.platform_staff? && user.platform_membership&.active?

        scope.all
      end
    end
  end
end
