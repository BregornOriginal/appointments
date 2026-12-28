# frozen_string_literal: true

module Api
  module V1
    module Admin
      class UsersController < BaseController
        before_action :authenticate_user!
        after_action :verify_authorized, except: :index
        after_action :verify_policy_scoped, only: :index

        def index
          authorize User, policy_class: ::Admin::UserPolicy
          scope = policy_scope(User, policy_scope_class: ::Admin::UserPolicy::Scope).includes(:profile)
          if params[:account_type].present? && User.account_types.key?(params[:account_type])
            scope = scope.where(account_type: params[:account_type])
          end
          scope = scope.where(status: params[:status]) if params[:status].present? && User.statuses.key?(params[:status])

          # Data minimization (BR-031): never expose patient birth_date or DNI in admin listing.
          data = scope.order(created_at: :desc).limit(100).map do |user|
            {
              public_id: user.public_id,
              account_type: user.account_type,
              email: user.email,
              status: user.status,
              confirmed_at: user.confirmed_at&.iso8601,
              first_name: user.profile&.first_name,
              last_name: user.profile&.last_name,
              created_at: user.created_at&.iso8601
            }
          end

          render json: { data: data }, status: :ok
        end

        def suspend
          target = User.find_by!(public_id: params[:public_id])
          authorize target, :suspend?, policy_class: ::Admin::UserPolicy

          target.suspend!

          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            action: 'admin.user.suspended',
            outcome: 'success',
            target: target,
            request_id: request.request_id,
            metadata: { 'target_account_type' => target.account_type }
          )

          render json: {
            data: { public_id: target.public_id, status: target.status, suspended_at: target.suspended_at&.iso8601 }
          }, status: :ok
        end

        def reactivate
          target = User.find_by!(public_id: params[:public_id])
          authorize target, :reactivate?, policy_class: ::Admin::UserPolicy

          target.reactivate!

          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            action: 'admin.user.reactivated',
            outcome: 'success',
            target: target,
            request_id: request.request_id,
            metadata: { 'target_account_type' => target.account_type }
          )

          render json: {
            data: { public_id: target.public_id, status: target.status }
          }, status: :ok
        end
      end
    end
  end
end
