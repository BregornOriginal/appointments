# frozen_string_literal: true

module Scheduling
  class ScheduleSerializer
    def self.render_schedule(schedule)
      {
        public_id: schedule.public_id,
        day_of_week: schedule.day_of_week,
        start_time: schedule.start_hhmm,
        end_time: schedule.end_hhmm,
        active: schedule.active,
        created_at: schedule.created_at&.iso8601,
        updated_at: schedule.updated_at&.iso8601
      }
    end

    # Internal institutional representation only (includes reason).
    # Never expose ProfessionalTimeOff records or reasons via public endpoints.
    def self.render_time_off(time_off)
      {
        public_id: time_off.public_id,
        starts_at: time_off.starts_at&.utc&.iso8601,
        ends_at: time_off.ends_at&.utc&.iso8601,
        reason: time_off.reason,
        created_at: time_off.created_at&.iso8601
      }
    end
  end
end
