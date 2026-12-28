# frozen_string_literal: true

module Availability
  class BuildClinicCalendar
    MAX_RANGE_DAYS = 31

    def self.call(...)
      new(...).call
    end

    def initialize(clinic:, start_date:, end_date:, professional_public_id: nil)
      @clinic = clinic
      @start_date = parse_date(start_date)
      @end_date = parse_date(end_date)
      @professional_public_id = professional_public_id.to_s.strip.presence
    end

    def call
      validate_range!

      tzinfo = TimezoneWindow.tzinfo_for(@clinic.timezone)
      professionals = load_professionals
      prof_ids = professionals.map(&:id)

      schedules_by_prof_day = ProfessionalSchedule
                                .active
                                .where(professional_id: prof_ids)
                                .order(:start_time)
                                .group_by { |s| [s.professional_id, s.day_of_week] }

      range_start_utc, = TimezoneWindow.day_bounds_utc(tzinfo, @start_date)
      _, range_end_utc = TimezoneWindow.day_bounds_utc(tzinfo, @end_date)

      time_offs_by_prof = ProfessionalTimeOff
                            .where(professional_id: prof_ids)
                            .overlapping_interval(range_start_utc, range_end_utc)
                            .order(:starts_at)
                            .group_by(&:professional_id)

      days = (@start_date..@end_date).map do |civil_date|
        day_start_utc, day_end_utc = TimezoneWindow.day_bounds_utc(tzinfo, civil_date)

        working_blocks = []
        time_off_blocks = []

        professionals.each do |prof|
          Array(schedules_by_prof_day[[prof.id, civil_date.wday]]).each do |sched|
            start_utc = TimezoneWindow.local_seconds_to_utc(tzinfo, civil_date, sched.start_seconds, boundary: :start)
            end_utc = TimezoneWindow.local_seconds_to_utc(tzinfo, civil_date, sched.end_seconds, boundary: :end)
            next unless end_utc > start_utc

            working_blocks << {
              schedule_public_id: sched.public_id,
              professional_public_id: prof.public_id,
              professional_name: prof.full_name,
              specialty: prof.specialty,
              day_of_week: sched.day_of_week,
              start_time: sched.start_hhmm,
              end_time: sched.end_hhmm,
              starts_at: start_utc.iso8601,
              ends_at: end_utc.iso8601
            }
          end

          Array(time_offs_by_prof[prof.id]).each do |to|
            next unless to.starts_at < day_end_utc && to.ends_at > day_start_utc

            time_off_blocks << {
              public_id: to.public_id,
              professional_public_id: prof.public_id,
              professional_name: prof.full_name,
              starts_at: to.starts_at.utc.iso8601,
              ends_at: to.ends_at.utc.iso8601,
              reason: to.reason
            }
          end
        end

        {
          date: civil_date.iso8601,
          day_of_week: civil_date.wday,
          working_blocks: working_blocks.sort_by { |b| [b[:starts_at], b[:professional_name]] },
          time_offs: time_off_blocks.sort_by { |b| [b[:starts_at], b[:professional_name]] }
        }
      end

      {
        clinic_public_id: @clinic.public_id,
        clinic_name: @clinic.name,
        timezone: @clinic.timezone,
        slot_interval_minutes: @clinic.slot_interval_minutes,
        availability_horizon_days: @clinic.availability_horizon_days,
        start_date: @start_date.iso8601,
        end_date: @end_date.iso8601,
        days: days
      }
    end

    private

    def parse_date(value)
      value.is_a?(Date) ? value : Date.iso8601(value.to_s)
    rescue Date::Error
      raise ArgumentError, "Invalid ISO date: #{value}"
    end

    def validate_range!
      raise ArgumentError, 'end_date must be on or after start_date' if @end_date < @start_date
      return unless (@end_date - @start_date).to_i + 1 > MAX_RANGE_DAYS

      raise ArgumentError, "Calendar range cannot exceed #{MAX_RANGE_DAYS} days"
    end

    def load_professionals
      scope = @clinic.professionals.active.order(:last_name, :first_name)
      if @professional_public_id
        prof = scope.find_by!(public_id: @professional_public_id)
        [prof]
      else
        scope.to_a
      end
    end
  end
end
