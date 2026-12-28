# frozen_string_literal: true

class Professional < ApplicationRecord
  belongs_to :clinic, inverse_of: :professionals
  has_many :professional_services, dependent: :destroy, inverse_of: :professional
  has_many :services, through: :professional_services
  has_many :professional_schedules, dependent: :destroy, inverse_of: :professional
  has_many :professional_time_offs, dependent: :destroy, inverse_of: :professional

  scope :active, -> { where(active: true) }

  normalizes :first_name, :last_name, :specialty, with: ->(v) { v.to_s.strip }
  normalizes :license_number, :bio, with: ->(v) { v.to_s.strip.presence }

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validates :first_name, :last_name, presence: true, length: { maximum: 100 }
  validates :specialty, presence: true, length: { maximum: 120 }
  validates :license_number, length: { maximum: 64 }, allow_nil: true
  validate :immutable_identifiers, on: :update

  def full_name
    "#{first_name} #{last_name}".strip
  end

  def offers_service?(service)
    return false unless service

    professional_services.exists?(service_id: service.id)
  end

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def immutable_identifiers
    errors.add(:public_id, 'cannot be changed after creation') if will_save_change_to_public_id?
    errors.add(:clinic_id, 'cannot be changed after creation') if will_save_change_to_clinic_id?
  end
end
