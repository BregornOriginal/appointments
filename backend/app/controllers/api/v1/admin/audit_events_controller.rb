# frozen_string_literal: true

module Api
  module V1
    module Admin
      class AuditEventsController < BaseController
        before_action :authenticate_user!
        after_action :verify_policy_scoped, only: :index

        def index
          authorize AuditEvent, policy_class: ::Admin::AuditEventPolicy
          scope = policy_scope(AuditEvent, policy_scope_class: ::Admin::AuditEventPolicy::Scope)
                    .includes(:actor_user, :organization)
                    .order(occurred_at: :desc)
                    .limit(100)

          scope = scope.where(action: params[:action_name]) if params[:action_name].present?
          scope = scope.where(outcome: params[:outcome]) if AuditEvent::OUTCOMES.include?(params[:outcome])

          data = scope.map do |ev|
            {
              id: ev.id,
              action: ev.action,
              outcome: ev.outcome,
              request_id: ev.request_id,
              target_type: ev.target_type,
              actor_user_public_id: ev.actor_user&.public_id,
              actor_email: ev.actor_user&.email,
              organization_public_id: ev.organization&.public_id,
              metadata: ev.metadata,
              occurred_at: ev.occurred_at.iso8601
            }
          end

          render json: { data: data }, status: :ok
        end
      end
    end
  end
end
