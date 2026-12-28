# frozen_string_literal: true

class Service < ApplicationRecord
  CURRENCY_FORMAT = /\A[A-Z]{3}\z/

  belongs_to :clinic, inverse_of: :services
  has_many :professional_services, dependent: :destroy, inverse_of: :service
  has_many :professionals, through: :professional_services

  scope :active, -> { where(active: true) }

  normalizes :name, with: ->(v) { v.to_s.strip }
  normalizes :description, with: ->(v) { v.to_s.strip.presence }
  normalizes :currency, with: ->(v) { v.to_s.strip.upcase }

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validates :name, presence: true, length: { maximum: 160 }, uniqueness: { scope: :clinic_id, case_sensitive: false }
  validates :duration_minutes, presence: true, numericality: { only_integer: true, greater_than: 0, less_than_or_equal_to: 480 }
  validates :price_cents, presence: true, numericality: { only_integer: true, greater_than_or_equal_to: 0 }
  validates :currency, presence: true, format: { with: CURRENCY_FORMAT }
  validate :immutable_identifiers, on: :update

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def immutable_identifiers
    errors.add(:public_id, 'cannot be changed after creation') if will_save_change_to_public_id?
    errors.add(:clinic_id, 'cannot be changed after creation') if will_save_change_to_clinic_id?
  end
end
