# frozen_string_literal: true

module Appointments
  class Book
    EXCLUSION_VIOLATION_SQLSTATE = '23P01'

    def self.call(...)
      new(...).call
    end

    def initialize(patient:, clinic:, professional_id:, service_id:, starts_at:)
      @patient = patient
      @clinic = clinic
      @professional_id = professional_id
      @service_id = service_id
      @starts_at = parse_instant(starts_at)
    end

    def call
      raise ActiveRecord::RecordNotFound, 'Clinic not found' unless @clinic&.published?

      appointment = build_appointment
      persist_appointment(appointment)
    rescue ActiveRecord::StatementInvalid => e
      raise unless exclusion_violation?(e)

      raise_slot_unavailable!(appointment)
    end

    private

    def build_appointment
      Appointment.new(
        clinic: @clinic,
        patient: @patient,
        professional: Professional.find_by(id: @professional_id),
        service: Service.find_by(id: @service_id),
        starts_at: @starts_at,
        status: 'confirmed'
      )
    end

    def persist_appointment(appointment)
      if appointment.valid?
        appointment.save!
        appointment
      elsif appointment.errors.of_kind?(:base, :slot_unavailable)
        raise_slot_unavailable!(appointment)
      else
        raise ActiveRecord::RecordInvalid, appointment
      end
    end

    def parse_instant(value)
      return value.utc if value.respond_to?(:utc)
      return nil if value.blank?

      Time.iso8601(value.to_s).utc
    rescue ArgumentError
      nil
    end

    def exclusion_violation?(error)
      cause = error.cause
      return true if defined?(PG::ExclusionViolation) && cause.is_a?(PG::ExclusionViolation)

      sqlstate = cause.respond_to?(:result) ? cause.result&.result_error_field(PG::PG_DIAG_SQLSTATE) : nil
      sqlstate == EXCLUSION_VIOLATION_SQLSTATE
    end

    def raise_slot_unavailable!(appointment)
      raise SlotUnavailableError.new(
        professional_id: appointment&.professional_id || @professional_id,
        starts_at: appointment&.starts_at || @starts_at,
        ends_at: appointment&.ends_at
      )
    end
  end
end
