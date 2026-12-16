# frozen_string_literal: true

module Appointments
  class SlotUnavailableError < StandardError
    attr_reader :professional_id, :starts_at, :ends_at

    def initialize(professional_id:, starts_at:, ends_at:, message: 'The selected time slot is no longer available.')
      @professional_id = professional_id
      @starts_at = starts_at
      @ends_at = ends_at
      super(message)
    end

    def to_error_payload
      {
        error: {
          code: 'slot_unavailable',
          message: message,
          details: error_details
        }
      }
    end

    private

    def error_details
      {
        professional_id: professional_id,
        starts_at: starts_at&.utc&.iso8601,
        ends_at: ends_at&.utc&.iso8601
      }
    end
  end
end
