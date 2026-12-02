# frozen_string_literal: true

class ClinicSerializer
  def self.summary(clinic)
    {
      id: clinic.id,
      slug: clinic.slug,
      name: clinic.name,
      description: clinic.description,
      timezone: clinic.timezone,
      status: clinic.status
    }
  end

  def self.detail(clinic)
    summary(clinic).merge(
      services: clinic.services.active.order(:name).map do |service|
        {
          id: service.id,
          name: service.name,
          duration_minutes: service.duration_minutes,
          price_cents: service.price_cents,
          active: service.active
        }
      end,
      professionals: clinic.professionals.active.includes(:professional_services).order(:full_name).map do |prof|
        {
          id: prof.id,
          full_name: prof.full_name,
          specialty: prof.specialty,
          active: prof.active,
          service_ids: prof.professional_services.map(&:service_id)
        }
      end
    )
  end
end
