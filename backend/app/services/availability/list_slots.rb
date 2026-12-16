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

      schedules = day_schedules
      return [] if schedules.empty?

      occupied = occupied_ranges
      schedules.flat_map { |schedule| slots_for_schedule(schedule, occupied) }
    end

    private

    def validate_scope!
      raise ArgumentError, 'Professional does not belong to clinic' if @professional.clinic_id != @clinic.id
      raise ArgumentError, 'Service does not belong to clinic' if @service.clinic_id != @clinic.id
      raise ArgumentError, 'Professional does not offer service' unless @professional.offers_service?(@service)
    end

    def clinic_timezone
      @clinic_timezone ||= @clinic.time_zone_instance
    end

    def day_schedules
      @professional.professional_schedules.where(day_of_week: @date.wday).order(:start_time)
    end

    def day_bounds
      day_start = clinic_timezone.local(@date.year, @date.month, @date.day, 0, 0, 0).utc
      day_end = clinic_timezone.local(@date.year, @date.month, @date.day, 23, 59, 59).utc + 1.second
      [day_start, day_end]
    end

    def occupied_ranges
      day_start, day_end = day_bounds

      @professional.appointments
                   .occupying_availability
                   .overlapping_interval(day_start, day_end)
                   .pluck(:starts_at, :ends_at)
    end

    def slots_for_schedule(schedule, occupied)
      cursor = build_local_instant(clinic_timezone, schedule.start_time).utc
      window_end = build_local_instant(clinic_timezone, schedule.end_time).utc
      duration = @service.duration_minutes.minutes

      collect_available_slots(cursor, window_end, duration, occupied)
    end

    def collect_available_slots(cursor, window_end, duration, occupied)
      slots = []

      while cursor + duration <= window_end
        slot_end = cursor + duration
        unless overlaps_any?(cursor, slot_end, occupied)
          slots << { starts_at: cursor.iso8601, ends_at: slot_end.iso8601 }
        end
        cursor = slot_end
      end

      slots
    end

    def build_local_instant(timezone, time_value)
      timezone.local(@date.year, @date.month, @date.day, time_value.hour, time_value.min, time_value.sec)
    end

    def overlaps_any?(slot_start, slot_end, occupied_ranges)
      occupied_ranges.any? do |occ_start, occ_end|
        slot_start < occ_end && slot_end > occ_start
      end
    end
  end
end
