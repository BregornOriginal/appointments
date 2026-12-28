# frozen_string_literal: true

class AppointmentSerializer
  def self.render(appointment)
    association_attributes(appointment).merge(schedule_attributes(appointment))
  end

  def self.association_attributes(appointment)
    {
      id: appointment.id,
      clinic_id: appointment.clinic_id,
      clinic_timezone: appointment.clinic.timezone,
      patient_id: appointment.patient_id,
      professional_id: appointment.professional_id,
      service_id: appointment.service_id
    }
  end

  def self.schedule_attributes(appointment)
    {
      starts_at: appointment.starts_at.utc.iso8601,
      ends_at: appointment.ends_at.utc.iso8601,
      status: appointment.status,
      duration_minutes_snapshot: appointment.duration_minutes_snapshot,
      price_cents_snapshot: appointment.price_cents_snapshot
    }
  end

  private_class_method :association_attributes, :schedule_attributes
end
