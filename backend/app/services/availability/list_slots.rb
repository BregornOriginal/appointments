# frozen_string_literal: true

module Availability
  # Centralized availability engine (Phase 4).
  # Reusable by Phase 5: pass existing occupying appointments via `occupied_intervals`
  # (array of [starts_at_utc, ends_at_utc] pairs) or extend `default_occupied_intervals`.
  class ListSlots
    def self.call(...)
      new(...).call
    end

    def initialize(
      clinic:,
      professional:,
      service:,
      date:,
      now: Time.current.utc,
      occupied_intervals: nil,
      enforce_horizon: true,
      filter_past: true
    )
      @clinic = clinic
      @professional = professional
      @service = service
      @date = date.is_a?(Date) ? date : Date.iso8601(date.to_s)
      @now = now.utc
      @injected_occupied = occupied_intervals
      @enforce_horizon = enforce_horizon
      @filter_past = filter_past
    end

    def call
      validate_scope!

      tzinfo = TimezoneWindow.tzinfo_for(@clinic.timezone)
      clinic_today = tzinfo.utc_to_local(@now).to_date
      max_date = clinic_today + @clinic.availability_horizon_days.days

      if @enforce_horizon && (@date < clinic_today || @date > max_date)
        return build_response(within_horizon: false, max_date: max_date, slots: [])
      end

      continuous_windows = build_continuous_working_windows(tzinfo)
      return build_response(within_horizon: true, max_date: max_date, slots: []) if continuous_windows.empty?

      day_start_utc, day_end_utc = TimezoneWindow.day_bounds_utc(tzinfo, @date)
      overall_start = [continuous_windows.first[0], day_start_utc].min
      overall_end = [continuous_windows.last[1], day_end_utc].max

      occupied = collect_occupied_intervals(overall_start, overall_end)
      slots = generate_slots(continuous_windows, occupied, day_start_utc, day_end_utc)

      build_response(within_horizon: true, max_date: max_date, slots: slots)
    end

    private

    def validate_scope!
      raise ArgumentError, 'Professional does not belong to clinic' if @professional.clinic_id != @clinic.id
      raise ArgumentError, 'Service does not belong to clinic' if @service.clinic_id != @clinic.id
      raise ArgumentError, 'Professional is not active' unless @professional.active?
      raise ArgumentError, 'Service is not active' unless @service.active?
      raise ArgumentError, 'Professional does not offer service' unless @professional.offers_service?(@service)
    end

    def build_continuous_working_windows(tzinfo)
      today_schedules = @professional.professional_schedules
                                     .active
                                     .where(day_of_week: @date.wday)
                                     .order(:start_time)
                                     .to_a
      return [] if today_schedules.empty?

      raw_intervals = today_schedules.filter_map do |sched|
        schedule_to_utc_interval(tzinfo, @date, sched)
      end

      # Include contiguous overnight continuation on date + 1 starting at 00:00
      # so services starting near midnight can fit across split overnight schedules.
      if today_schedules.any? { |s| s.end_seconds == 86_400 }
        next_date = @date + 1.day
        next_day_schedules = @professional.professional_schedules
                                          .active
                                          .where(day_of_week: next_date.wday)
                                          .order(:start_time)
                                          .to_a
        next_day_schedules.each do |sched|
          interval = schedule_to_utc_interval(tzinfo, next_date, sched)
          raw_intervals << interval if interval
        end
      end

      TimezoneWindow.merge_contiguous_intervals(raw_intervals)
    end

    def schedule_to_utc_interval(tzinfo, civil_date, schedule)
      start_utc = TimezoneWindow.local_seconds_to_utc(tzinfo, civil_date, schedule.start_seconds, boundary: :start)
      end_utc = TimezoneWindow.local_seconds_to_utc(tzinfo, civil_date, schedule.end_seconds, boundary: :end)
      return nil unless end_utc > start_utc

      [start_utc, end_utc]
    end

    def collect_occupied_intervals(window_start, window_end)
      time_off_intervals = @professional.professional_time_offs
                                        .overlapping_interval(window_start, window_end)
                                        .pluck(:starts_at, :ends_at)
                                        .map { |s, e| [s.utc, e.utc] }

      extra = Array(@injected_occupied).map { |s, e| [s.utc, e.utc] }
      TimezoneWindow.merge_contiguous_intervals(time_off_intervals + extra)
    end

    def generate_slots(continuous_windows, occupied, day_start_utc, day_end_utc)
      interval_step = @clinic.slot_interval_minutes.minutes
      service_duration = @service.duration_minutes.minutes
      slots = []

      continuous_windows.each do |work_start, work_end|
        cursor = work_start

        while cursor + service_duration <= work_end
          slot_end = cursor + service_duration

          if cursor >= day_start_utc && cursor < day_end_utc &&
             (!@filter_past || cursor > @now) &&
             !overlaps_any?(cursor, slot_end, occupied)
            slots << {
              starts_at: cursor.iso8601,
              ends_at: slot_end.iso8601
            }
          end

          cursor += interval_step
        end
      end

      slots
    end

    def overlaps_any?(slot_start, slot_end, occupied_ranges)
      occupied_ranges.any? do |occ_start, occ_end|
        slot_start < occ_end && slot_end > occ_start
      end
    end

    def build_response(within_horizon:, max_date:, slots:)
      {
        clinic_public_id: @clinic.public_id,
        clinic_slug: @clinic.slug,
        timezone: @clinic.timezone,
        professional_public_id: @professional.public_id,
        service_public_id: @service.public_id,
        date: @date.iso8601,
        slot_interval_minutes: @clinic.slot_interval_minutes,
        duration_minutes: @service.duration_minutes,
        availability_horizon_days: @clinic.availability_horizon_days,
        max_available_date: max_date.iso8601,
        within_horizon: within_horizon,
        slots: slots
      }
    end
  end
end
