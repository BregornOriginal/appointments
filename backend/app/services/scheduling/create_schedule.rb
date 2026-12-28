# frozen_string_literal: true

module Scheduling
  class CreateSchedule
    def self.call(**kwargs)
      new(**kwargs).call
    end

    def initialize(professional:, day_of_week:, start_time:, end_time:, active: true, split_overnight: true)
      @professional = professional
      raise ArgumentError, 'day_of_week is required' if day_of_week.nil? || day_of_week.to_s.strip.empty?

      @day_of_week = Integer(day_of_week.to_s.strip, 10)
      @start_time = LocalWallTimeType.new.cast(start_time)
      @end_time = LocalWallTimeType.new.cast(end_time)
      raise ArgumentError, 'active must be a boolean' if active.nil?

      @active = active
      @split_overnight = split_overnight
    end

    def call
      start_sec = LocalWallTimeType.to_seconds(@start_time)
      end_sec = LocalWallTimeType.to_seconds(@end_time)

      # Support HTML <input type="time"> ending at midnight (e.g. 22:00 -> 00:00 => 22:00 -> 24:00).
      if start_sec && end_sec && start_sec.positive? && end_sec.zero? && @split_overnight
        return [create_single!(@day_of_week, @start_time, '24:00:00')]
      end

      if start_sec && end_sec && start_sec > end_sec && end_sec.positive? && @split_overnight
        create_split_overnight!
      else
        [create_single!(@day_of_week, @start_time, @end_time)]
      end
    rescue ActiveRecord::StatementInvalid => e
      raise ScheduleOverlapError, 'El horario se solapa con otro bloque activo del profesional.' if overlap_violation?(e)

      raise
    end

    private

    def create_split_overnight!
      next_day = (@day_of_week + 1) % 7
      created = []

      ActiveRecord::Base.transaction do
        created << create_single!(@day_of_week, @start_time, '24:00:00')
        created << create_single!(next_day, '00:00:00', @end_time)
      end

      created
    end

    def create_single!(day_of_week, start_time, end_time)
      @professional.professional_schedules.create!(
        day_of_week: day_of_week,
        start_time: start_time,
        end_time: end_time,
        active: @active
      )
    end

    def overlap_violation?(error)
      error.cause.is_a?(PG::ExclusionViolation) || error.message.include?('professional_schedules_no_overlap')
    end
  end
end
