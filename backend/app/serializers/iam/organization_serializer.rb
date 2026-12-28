# frozen_string_literal: true

module Iam
  class OrganizationSerializer
    def self.render(organization, membership: nil)
      payload = {
        public_id: organization.public_id,
        legal_name: organization.legal_name,
        display_name: organization.display_name,
        tax_id: organization.tax_id,
        contact_email: organization.contact_email,
        contact_phone: organization.contact_phone,
        status: organization.status,
        submitted_at: organization.submitted_at&.iso8601,
        approved_at: organization.approved_at&.iso8601,
        rejected_at: organization.rejected_at&.iso8601,
        suspended_at: organization.suspended_at&.iso8601,
        closed_at: organization.closed_at&.iso8601,
        rejection_reason: organization.rejection_reason,
        created_at: organization.created_at&.iso8601
      }

      payload[:my_role] = membership.role if membership
      if organization.respond_to?(:clinic) && organization.clinic
        payload[:clinic] = {
          public_id: organization.clinic.public_id,
          name: organization.clinic.name,
          slug: organization.clinic.slug,
          published: organization.clinic.published
        }
      end

      payload
    end

    def self.render_membership(membership)
      {
        public_id: membership.public_id,
        role: membership.role,
        status: membership.status,
        revoked_at: membership.revoked_at&.iso8601,
        created_at: membership.created_at&.iso8601,
        user: {
          public_id: membership.user.public_id,
          email: membership.user.email,
          status: membership.user.status,
          first_name: membership.user.profile&.first_name,
          last_name: membership.user.profile&.last_name
        }
      }
    end

    def self.render_invitation(invitation)
      {
        public_id: invitation.public_id,
        email: invitation.email,
        role: invitation.role,
        status: invitation.status_label,
        expires_at: invitation.expires_at&.iso8601,
        accepted_at: invitation.accepted_at&.iso8601,
        revoked_at: invitation.revoked_at&.iso8601,
        created_at: invitation.created_at&.iso8601
      }
    end
  end
end
