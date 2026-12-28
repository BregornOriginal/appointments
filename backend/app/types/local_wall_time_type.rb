# frozen_string_literal: true

class LocalWallTimeType < ActiveModel::Type::Value
  TIME_PATTERN = /\A(?<hour>\d{1,2}):(?<min>\d{2})(?::(?<sec>\d{2}))?\z/

  def type
    :local_wall_time
  end

  def cast(value)
    return nil if value.nil?
    return format('%02d:%02d:%02d', value.hour, value.min, value.sec) if value.respond_to?(:hour) && value.respond_to?(:min)

    str = value.to_s.strip
    return nil if str.empty?

    match = TIME_PATTERN.match(str)
    return str unless match

    hour = match[:hour].to_i
    min = match[:min].to_i
    sec = (match[:sec] || '0').to_i

    return str unless valid_components?(hour, min, sec)

    format('%02d:%02d:%02d', hour, min, sec)
  end

  def serialize(value)
    cast(value)
  end

  def self.to_seconds(value)
    return nil if value.blank?

    match = TIME_PATTERN.match(value.to_s.strip)
    return nil unless match

    hour = match[:hour].to_i
    min = match[:min].to_i
    sec = (match[:sec] || '0').to_i
    return nil unless (hour == 24 && min.zero? && sec.zero?) || (hour.between?(0, 23) && min.between?(0, 59) && sec.between?(0, 59))

    (hour * 3600) + (min * 60) + sec
  end

  def self.to_hhmm(value)
    return nil if value.blank?

    match = TIME_PATTERN.match(value.to_s.strip)
    return value.to_s unless match

    format('%02d:%02d', match[:hour].to_i, match[:min].to_i)
  end

  private

  def valid_components?(hour, min, sec)
    (hour == 24 && min.zero? && sec.zero?) ||
      (hour.between?(0, 23) && min.between?(0, 59) && sec.between?(0, 59))
  end
end
