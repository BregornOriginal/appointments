# frozen_string_literal: true

module Iam
  class UserSerializer
    def self.render(user, current_session: nil)
      payload = {
        public_id: user.public_id,
        account_type: user.account_type,
        email: user.email,
        status: user.status,
        confirmed_at: user.confirmed_at&.iso8601,
        pending_verification: user.pending_verification?,
        created_at: user.created_at&.iso8601
      }

      if user.profile
        payload[:profile] = {
          first_name: user.profile.first_name,
          last_name: user.profile.last_name,
          phone: user.profile.phone
        }
      end

      if user.patient? && user.patient_profile
        payload[:patient_profile] = {
          birth_date: user.patient_profile.birth_date&.iso8601,
          document_type: user.patient_profile.document_type,
          document_number: user.patient_profile.document_number,
          document_country: user.patient_profile.document_country
        }
      end

      if user.clinic_staff? && user.respond_to?(:organization_memberships)
        active_memberships = user.organization_memberships.includes(:organization).where(status: 'active')
        payload[:memberships] = active_memberships.map do |m|
          {
            public_id: m.public_id,
            role: m.role,
            status: m.status,
            organization: {
              public_id: m.organization.public_id,
              display_name: m.organization.display_name,
              legal_name: m.organization.legal_name,
              status: m.organization.status
            }
          }
        end
      end

      if user.platform_staff? && user.respond_to?(:platform_membership) && user.platform_membership
        payload[:platform_membership] = {
          role: user.platform_membership.role,
          status: user.platform_membership.status
        }
      end

      payload[:current_session_public_id] = current_session.public_id if current_session
      payload
    end
  end
end
