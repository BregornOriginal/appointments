# frozen_string_literal: true

module Availability
  # Converts local wall-clock dates/times in a clinic's IANA timezone into exact
  # UTC instants while handling DST spring-forward gaps and fall-back overlaps
  # deterministically (ADR-0007).
  module TimezoneWindow
    module_function

    def tzinfo_for(timezone_name)
      TZInfo::Timezone.get(timezone_name)
    end

    # Resolves (civil_date, seconds_from_midnight) to an exact UTC Time.
    # Supports seconds_from_midnight == 86_400 (24:00:00 = midnight start of next day).
    # Consistently selects periods.first on DST fall-back ambiguous wall-clock times so
    # midnight boundaries never bleed into the next day and sub-hour blocks do not inflate.
    def local_seconds_to_utc(tzinfo, civil_date, seconds_from_midnight, boundary: :start)
      _unused = boundary
      target_date = civil_date
      secs = seconds_from_midnight.to_i

      if secs >= 86_400
        target_date = civil_date + 1.day
        secs -= 86_400
      end

      hour = secs / 3600
      minute = (secs % 3600) / 60
      second = secs % 60

      naive = Time.utc(target_date.year, target_date.month, target_date.day, hour, minute, second)

      tzinfo.local_to_utc(naive, &:first)
    rescue TZInfo::PeriodNotFound
      # Spring-forward DST gap: snap cleanly to the instant immediately after the DST jump.
      transitions = tzinfo.transitions_up_to(naive + 1.day, naive - 1.day)
      matching = transitions.find do |transition|
        local_before = transition.at.to_time.utc + transition.previous_offset.utc_total_offset
        local_after = transition.at.to_time.utc + transition.offset.utc_total_offset
        naive >= local_before && naive < local_after
      end
      matching ? matching.at.to_time.utc : tzinfo.local_to_utc(naive + 1.hour) { |p| p.first }
    end

    def day_bounds_utc(tzinfo, civil_date)
      day_start = local_seconds_to_utc(tzinfo, civil_date, 0, boundary: :start)
      day_end = local_seconds_to_utc(tzinfo, civil_date, 86_400, boundary: :start)
      [day_start, day_end]
    end

    # Merges overlapping or contiguous half-open UTC intervals [starts_at, ends_at).
    def merge_contiguous_intervals(intervals)
      valid = intervals.select { |s, e| s && e && e > s }.sort_by(&:first)
      return [] if valid.empty?

      merged = [valid.first.dup]
      valid.drop(1).each do |start_at, end_at|
        if start_at <= merged.last[1]
          merged.last[1] = [merged.last[1], end_at].max
        else
          merged << [start_at, end_at]
        end
      end
      merged
    end
  end
end
