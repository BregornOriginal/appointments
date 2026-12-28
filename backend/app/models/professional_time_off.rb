# frozen_string_literal: true

class ProfessionalTimeOff < ApplicationRecord
  belongs_to :professional, inverse_of: :professional_time_offs

  scope :overlapping_interval, lambda { |window_start, window_end|
    where('starts_at < ? AND ends_at > ?', window_end, window_start)
  }

  normalizes :reason, with: ->(v) { v.to_s.strip.presence }

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validates :starts_at, :ends_at, presence: true
  validates :reason, length: { maximum: 160 }, allow_nil: true

  validate :ends_at_after_starts_at
  validate :immutable_identifiers, on: :update

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def ends_at_after_starts_at
    return unless starts_at && ends_at
    return if ends_at > starts_at

    errors.add(:ends_at, 'must be after starts_at')
  end

  def immutable_identifiers
    errors.add(:public_id, 'cannot be changed after creation') if will_save_change_to_public_id?
    errors.add(:professional_id, 'cannot be changed after creation') if will_save_change_to_professional_id?
  end
end
