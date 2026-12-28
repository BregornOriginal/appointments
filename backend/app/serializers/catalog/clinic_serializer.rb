# frozen_string_literal: true

module Catalog
  class ClinicSerializer
    def self.render_institutional(clinic)
      {
        public_id: clinic.public_id,
        organization_public_id: clinic.organization.public_id,
        organization_status: clinic.organization.status,
        name: clinic.name,
        slug: clinic.slug,
        description: clinic.description,
        address_line: clinic.address_line,
        city: clinic.city,
        province: clinic.province,
        postal_code: clinic.postal_code,
        phone: clinic.phone,
        timezone: clinic.timezone,
        confirmation_mode: clinic.confirmation_mode,
        slot_interval_minutes: clinic.slot_interval_minutes,
        availability_horizon_days: clinic.availability_horizon_days,
        published: clinic.published,
        publicly_visible: clinic.publicly_visible?,
        published_at: clinic.published_at&.iso8601,
        created_at: clinic.created_at&.iso8601,
        updated_at: clinic.updated_at&.iso8601
      }
    end

    def self.render_public_summary(clinic)
      {
        public_id: clinic.public_id,
        name: clinic.name,
        slug: clinic.slug,
        description: clinic.description,
        address_line: clinic.address_line,
        city: clinic.city,
        province: clinic.province,
        phone: clinic.phone,
        timezone: clinic.timezone,
        confirmation_mode: clinic.confirmation_mode,
        slot_interval_minutes: clinic.slot_interval_minutes,
        availability_horizon_days: clinic.availability_horizon_days
      }
    end

    def self.render_public_detail(clinic)
      render_public_summary(clinic).merge(
        professionals: clinic.professionals.active.includes(:services).order(:last_name, :first_name).map do |prof|
          Catalog::ProfessionalSerializer.render_public(prof)
        end,
        services: clinic.services.active.order(:name).map do |svc|
          Catalog::ServiceSerializer.render_public(svc)
        end
      )
    end
  end
end
