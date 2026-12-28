# frozen_string_literal: true

module Api
  module V1
    module Admin
      class OrganizationsController < BaseController
        before_action :authenticate_user!
        after_action :verify_authorized, except: :index
        after_action :verify_policy_scoped, only: :index

        def index
          authorize Organization, policy_class: ::Admin::OrganizationPolicy
          scope = policy_scope(Organization, policy_scope_class: ::Admin::OrganizationPolicy::Scope)
          scope = scope.where(status: params[:status]) if params[:status].present? && Organization.statuses.key?(params[:status])

          render json: {
            data: scope.order(created_at: :desc).map { |org| Iam::OrganizationSerializer.render(org) }
          }, status: :ok
        end

        def approve
          org = find_and_authorize(:approve?)
          org.approve!
          record_admin_audit('admin.organization.approved', org)
          render json: { data: Iam::OrganizationSerializer.render(org) }, status: :ok
        end

        def reject
          org = find_and_authorize(:reject?)
          reason = params.require(:rejection_reason).to_s.strip
          org.reject!(reason: reason)
          record_admin_audit('admin.organization.rejected', org, { 'rejection_reason_present' => true })
          render json: { data: Iam::OrganizationSerializer.render(org) }, status: :ok
        end

        def suspend
          org = find_and_authorize(:suspend?)
          org.suspend!
          record_admin_audit('admin.organization.suspended', org)
          render json: { data: Iam::OrganizationSerializer.render(org) }, status: :ok
        end

        def reinstate
          org = find_and_authorize(:reinstate?)
          org.reinstate!
          record_admin_audit('admin.organization.reinstated', org)
          render json: { data: Iam::OrganizationSerializer.render(org) }, status: :ok
        end

        def close
          org = find_and_authorize(:close?)
          org.close!
          record_admin_audit('admin.organization.closed', org)
          render json: { data: Iam::OrganizationSerializer.render(org) }, status: :ok
        end

        private

        def find_and_authorize(action)
          org = Organization.find_by!(public_id: params[:public_id])
          authorize org, action, policy_class: ::Admin::OrganizationPolicy
          org
        end

        def record_admin_audit(action, org, extra_metadata = {})
          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            organization: org,
            action: action,
            outcome: 'success',
            target: org,
            request_id: request.request_id,
            metadata: extra_metadata
          )
        end
      end
    end
  end
end
