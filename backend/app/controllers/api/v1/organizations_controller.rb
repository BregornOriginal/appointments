# frozen_string_literal: true

module Api
  module V1
    class OrganizationsController < BaseController
      before_action :authenticate_user!
      after_action :verify_authorized, except: :index
      after_action :verify_policy_scoped, only: :index

      def index
        authorize Organization
        organizations = policy_scope(Organization).includes(:organization_memberships).order(created_at: :desc)

        data = organizations.map do |org|
          membership = org.organization_memberships.find { |m| m.user_id == current_user.id && m.active? }
          Iam::OrganizationSerializer.render(org, membership: membership)
        end

        render json: { data: data }, status: :ok
      end

      def show
        organization = Organization.find_by!(public_id: params[:public_id])
        authorize organization

        membership = organization.organization_memberships.find_by(user: current_user, status: 'active')
        render json: { data: Iam::OrganizationSerializer.render(organization, membership: membership) }, status: :ok
      end

      def create
        authorize Organization

        organization = nil
        membership = nil

        ActiveRecord::Base.transaction do
          organization = Organization.create!(organization_params)
          # Initial representative automatically becomes active owner (BR-011).
          membership = OrganizationMembership.create!(
            user: current_user,
            organization: organization,
            role: 'owner',
            status: 'active'
          )

          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            organization: organization,
            action: 'organization.created',
            outcome: 'success',
            target: organization,
            request_id: request.request_id
          )
        end

        render json: {
          data: Iam::OrganizationSerializer.render(organization, membership: membership)
        }, status: :created
      end

      def update
        organization = Organization.find_by!(public_id: params[:public_id])
        authorize organization

        organization.update!(organization_params)

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'organization.updated',
          outcome: 'success',
          target: organization,
          request_id: request.request_id
        )

        membership = organization.organization_memberships.find_by(user: current_user, status: 'active')
        render json: {
          data: Iam::OrganizationSerializer.render(organization, membership: membership)
        }, status: :ok
      end

      def submit_review
        organization = Organization.find_by!(public_id: params[:public_id])
        authorize organization, :submit_review?

        organization.submit_for_review!

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'organization.submitted_for_review',
          outcome: 'success',
          target: organization,
          request_id: request.request_id
        )

        membership = organization.organization_memberships.find_by(user: current_user, status: 'active')
        render json: {
          data: Iam::OrganizationSerializer.render(organization, membership: membership)
        }, status: :ok
      end

      private

      def organization_params
        params.require(:organization).permit(:legal_name, :display_name, :tax_id, :contact_email, :contact_phone)
      end
    end
  end
end
