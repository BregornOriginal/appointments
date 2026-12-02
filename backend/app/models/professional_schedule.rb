# frozen_string_literal: true

class ProfessionalSchedule < ApplicationRecord
  belongs_to :professional

  validates :day_of_week, presence: true, inclusion: { in: 0..6 }
  validates :start_time, :end_time, presence: true
  validate :end_time_after_start_time

  private

  def end_time_after_start_time
    return unless start_time && end_time
    return if end_time > start_time

    errors.add(:end_time, "must be after start_time")
  end
end
