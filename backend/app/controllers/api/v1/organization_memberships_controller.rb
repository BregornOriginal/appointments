# frozen_string_literal: true

module Api
  module V1
    class OrganizationMembershipsController < BaseController
      before_action :authenticate_user!
      after_action :verify_authorized

      def index
        organization = Organization.find_by!(public_id: params[:organization_public_id])
        authorize organization, :list_memberships?

        memberships = organization.organization_memberships.includes(user: :profile).order(created_at: :asc)
        render json: {
          data: memberships.map { |m| Iam::OrganizationSerializer.render_membership(m) }
        }, status: :ok
      end

      def revoke
        organization = Organization.find_by!(public_id: params[:organization_public_id])
        authorize organization, :revoke_membership?

        membership = organization.organization_memberships.find_by!(public_id: params[:public_id])
        membership.revoke!

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'organization_membership.revoked',
          outcome: 'success',
          target: membership,
          request_id: request.request_id,
          metadata: { 'revoked_role' => membership.role }
        )

        render json: { data: Iam::OrganizationSerializer.render_membership(membership) }, status: :ok
      end
    end
  end
end
