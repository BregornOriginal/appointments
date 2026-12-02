# frozen_string_literal: true

module Availability
  class ListSlots
    def self.call(...)
      new(...).call
    end

    def initialize(clinic:, professional:, service:, date:)
      @clinic = clinic
      @professional = professional
      @service = service
      @date = Date.iso8601(date.to_s)
    end

    def call
      validate_scope!

      tz = @clinic.time_zone_instance
      schedules = @professional.professional_schedules.where(day_of_week: @date.wday).order(:start_time)
      return [] if schedules.empty?

      day_start = tz.local(@date.year, @date.month, @date.day, 0, 0, 0).utc
      day_end = tz.local(@date.year, @date.month, @date.day, 23, 59, 59).utc + 1.second

      occupied = @professional.appointments
                              .occupying_availability
                              .overlapping_interval(day_start, day_end)
                              .pluck(:starts_at, :ends_at)

      duration = @service.duration_minutes.minutes
      slots = []

      schedules.each do |schedule|
        window_start = build_local_instant(tz, schedule.start_time).utc
        window_end = build_local_instant(tz, schedule.end_time).utc
        cursor = window_start

        while cursor + duration <= window_end
          slot_end = cursor + duration
          unless overlaps_any?(cursor, slot_end, occupied)
            slots << { starts_at: cursor.iso8601, ends_at: slot_end.iso8601 }
          end
          cursor = slot_end
        end
      end

      slots
    end

    private

    def validate_scope!
      raise ArgumentError, "Professional does not belong to clinic" if @professional.clinic_id != @clinic.id
      raise ArgumentError, "Service does not belong to clinic" if @service.clinic_id != @clinic.id
      raise ArgumentError, "Professional does not offer service" unless @professional.offers_service?(@service)
    end

    def build_local_instant(tz, time_value)
      tz.local(@date.year, @date.month, @date.day, time_value.hour, time_value.min, time_value.sec)
    end

    def overlaps_any?(slot_start, slot_end, occupied_ranges)
      occupied_ranges.any? do |occ_start, occ_end|
        slot_start < occ_end && slot_end > occ_start
      end
    end
  end
end
