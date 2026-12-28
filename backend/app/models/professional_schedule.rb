# frozen_string_literal: true

class ProfessionalSchedule < ApplicationRecord
  attribute :start_time, LocalWallTimeType.new
  attribute :end_time, LocalWallTimeType.new

  belongs_to :professional, inverse_of: :professional_schedules

  scope :active, -> { where(active: true) }

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validates :day_of_week, presence: true, inclusion: { in: 0..6 }
  validates :start_time, :end_time, presence: true
  validates :active, inclusion: { in: [true, false] }

  validate :valid_wall_time_values
  validate :end_time_after_start_time
  validate :no_overlapping_active_schedules
  validate :immutable_identifiers, on: :update

  def start_seconds
    LocalWallTimeType.to_seconds(start_time)
  end

  def end_seconds
    LocalWallTimeType.to_seconds(end_time)
  end

  def start_hhmm
    LocalWallTimeType.to_hhmm(start_time)
  end

  def end_hhmm
    LocalWallTimeType.to_hhmm(end_time)
  end

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def valid_wall_time_values
    if start_time.present? && (start_seconds.nil? || start_seconds >= 86_400)
      errors.add(:start_time, 'must be a valid wall-clock time between 00:00 and 23:59')
    end

    return unless end_time.present? && (end_seconds.nil? || end_seconds <= 0 || end_seconds > 86_400)

    errors.add(:end_time, 'must be a valid wall-clock time between 00:01 and 24:00')
  end

  def end_time_after_start_time
    return unless start_seconds && end_seconds
    return if end_seconds > start_seconds

    errors.add(:end_time, 'must be after start_time (overnight schedules must be split across consecutive days)')
  end

  def no_overlapping_active_schedules
    return unless active? && professional_id && day_of_week && start_seconds && end_seconds && end_seconds > start_seconds

    scope = self.class.active
                .where(professional_id: professional_id, day_of_week: day_of_week)
                .where('start_time < ? AND end_time > ?', end_time, start_time)
    scope = scope.where.not(id: id) if persisted?

    return unless scope.exists?

    errors.add(:base, 'overlaps with an existing active schedule for this professional on the same day')
  end

  def immutable_identifiers
    errors.add(:public_id, 'cannot be changed after creation') if will_save_change_to_public_id?
    errors.add(:professional_id, 'cannot be changed after creation') if will_save_change_to_professional_id?
  end
end
