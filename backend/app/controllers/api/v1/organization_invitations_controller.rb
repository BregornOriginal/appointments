# frozen_string_literal: true

module Api
  module V1
    class OrganizationInvitationsController < BaseController
      rate_limit to: 20, within: 1.minute, only: %i[create accept],
                 by: -> { request.remote_ip },
                 with: -> { render_too_many_requests }

      before_action :authenticate_user!, except: :preview
      after_action :verify_authorized, only: %i[index create revoke]

      def index
        organization = Organization.find_by!(public_id: params[:organization_public_id])
        authorize organization, :list_invitations?

        invitations = organization.organization_invitations.order(created_at: :desc)
        render json: {
          data: invitations.map { |inv| Iam::OrganizationSerializer.render_invitation(inv) }
        }, status: :ok
      end

      def create
        organization = Organization.find_by!(public_id: params[:organization_public_id])
        authorize organization, :create_invitation?

        email = invitation_params[:email].to_s.strip.downcase
        existing_active = organization.organization_memberships.joins(:user).where(
          status: 'active',
          users: { email: email }
        ).exists?

        if existing_active
          return render json: {
            error: {
              code: 'already_member',
              message: 'Ese correo ya pertenece a un miembro activo de la organización.'
            }
          }, status: :unprocessable_content
        end

        invitation, raw_token = OrganizationInvitation.issue!(
          organization: organization,
          invited_by: current_user,
          email: email
        )

        OrganizationMailer.secretary_invitation(invitation, raw_token).deliver_now

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'organization_invitation.created',
          outcome: 'success',
          target: invitation,
          request_id: request.request_id,
          metadata: { 'role' => invitation.role }
        )

        render json: { data: Iam::OrganizationSerializer.render_invitation(invitation) }, status: :created
      rescue ActiveRecord::RecordNotUnique
        render json: {
          error: {
            code: 'invitation_already_pending',
            message: 'Ya existe una invitación pendiente para ese correo en esta organización.'
          }
        }, status: :conflict
      end

      def revoke
        organization = Organization.find_by!(public_id: params[:organization_public_id])
        authorize organization, :revoke_invitation?

        invitation = organization.organization_invitations.find_by!(public_id: params[:public_id])
        invitation.revoke!

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'organization_invitation.revoked',
          outcome: 'success',
          target: invitation,
          request_id: request.request_id
        )

        render json: { data: Iam::OrganizationSerializer.render_invitation(invitation) }, status: :ok
      end

      def preview
        invitation = OrganizationInvitation.includes(:organization).find_by_raw_token(params[:token].to_s.strip)
        unless invitation
          return render json: {
            error: {
              code: 'invalid_invitation',
              message: 'La invitación no es válida.'
            }
          }, status: :not_found
        end

        render json: {
          data: {
            organization_display_name: invitation.organization.display_name,
            role: invitation.role,
            status: invitation.status_label,
            usable: invitation.usable?,
            expires_at: invitation.expires_at.iso8601
          }
        }, status: :ok
      end

      def accept
        unless current_user.clinic_staff? && current_user.active? && current_user.confirmed?
          return render_forbidden
        end

        token = params.require(:token).to_s.strip
        invitation = OrganizationInvitation.includes(:organization).find_by_raw_token(token)

        if invitation.nil? || !invitation.usable?
          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            action: 'organization_invitation.accepted',
            outcome: 'failure',
            request_id: request.request_id,
            metadata: { 'reason' => 'invalid_or_expired_invitation' }
          )
          return render json: {
            error: {
              code: 'invalid_invitation',
              message: 'La invitación es inválida, expiró, fue revocada o la organización no está operativa.'
            }
          }, status: :unprocessable_content
        end

        unless invitation.email == current_user.email
          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            organization: invitation.organization,
            action: 'organization_invitation.accepted',
            outcome: 'denied',
            target: invitation,
            request_id: request.request_id,
            metadata: { 'reason' => 'email_mismatch' }
          )
          return render json: {
            error: {
              code: 'email_mismatch',
              message: 'Debés iniciar sesión con la cuenta institucional cuyo correo coincide con la invitación.'
            }
          }, status: :forbidden
        end

        membership = nil
        ActiveRecord::Base.transaction do
          invitation.lock!
          unless invitation.usable?
            raise ActiveRecord::RecordNotUnique, 'Invitation already consumed'
          end

          membership = OrganizationMembership.create!(
            user: current_user,
            organization: invitation.organization,
            role: invitation.role,
            status: 'active'
          )

          invitation.update!(
            accepted_at: Time.current.utc,
            accepted_by_user: current_user
          )

          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            organization: invitation.organization,
            action: 'organization_invitation.accepted',
            outcome: 'success',
            target: membership,
            request_id: request.request_id,
            metadata: { 'role' => membership.role }
          )
        end

        render json: {
          data: {
            membership: Iam::OrganizationSerializer.render_membership(membership),
            organization: Iam::OrganizationSerializer.render(invitation.organization, membership: membership)
          }
        }, status: :ok
      rescue ActiveRecord::RecordNotUnique
        render json: {
          error: {
            code: 'invitation_conflict',
            message: 'La invitación ya fue utilizada o ya tenés una membresía activa en esta organización.'
          }
        }, status: :conflict
      end

      private

      def invitation_params
        params.require(:invitation).permit(:email)
      end
    end
  end
end
