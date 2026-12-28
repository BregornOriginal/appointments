# frozen_string_literal: true

module Catalog
  class ProfessionalSerializer
    def self.render(professional)
      {
        public_id: professional.public_id,
        first_name: professional.first_name,
        last_name: professional.last_name,
        full_name: professional.full_name,
        specialty: professional.specialty,
        license_number: professional.license_number,
        bio: professional.bio,
        active: professional.active,
        service_public_ids: professional.services.map(&:public_id),
        created_at: professional.created_at&.iso8601,
        updated_at: professional.updated_at&.iso8601
      }
    end

    def self.render_public(professional)
      {
        public_id: professional.public_id,
        full_name: professional.full_name,
        specialty: professional.specialty,
        license_number: professional.license_number,
        bio: professional.bio,
        service_public_ids: professional.services.select(&:active?).map(&:public_id)
      }
    end
  end
end
