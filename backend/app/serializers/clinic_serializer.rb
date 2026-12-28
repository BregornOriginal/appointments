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
      services: active_services(clinic),
      professionals: active_professionals(clinic)
    )
  end

  def self.active_services(clinic)
    clinic.services.active.order(:name).map { |service| serialize_service(service) }
  end

  def self.active_professionals(clinic)
    clinic.professionals.active.includes(:professional_services).order(:full_name).map do |prof|
      serialize_professional(prof)
    end
  end

  def self.serialize_service(service)
    {
      id: service.id,
      name: service.name,
      duration_minutes: service.duration_minutes,
      price_cents: service.price_cents,
      active: service.active
    }
  end

  def self.serialize_professional(professional)
    {
      id: professional.id,
      full_name: professional.full_name,
      specialty: professional.specialty,
      active: professional.active,
      service_ids: professional.professional_services.map(&:service_id)
    }
  end

  private_class_method :active_services, :active_professionals, :serialize_service, :serialize_professional
end
