# frozen_string_literal: true

class Clinic < ApplicationRecord
  SLUG_FORMAT = /\A[a-z0-9]+(?:-[a-z0-9]+)*\z/

  enum :confirmation_mode, {
    automatic: 'automatic',
    manual: 'manual'
  }, validate: true

  belongs_to :organization, inverse_of: :clinic
  has_many :professionals, dependent: :restrict_with_exception, inverse_of: :clinic
  has_many :services, dependent: :restrict_with_exception, inverse_of: :clinic

  scope :publicly_visible, lambda {
    joins(:organization).where(published: true, organizations: { status: 'approved' })
  }

  normalizes :name, :timezone, with: ->(v) { v.to_s.strip }
  normalizes :slug, with: ->(v) { v.to_s.strip.downcase }
  normalizes :description, :address_line, :city, :province, :postal_code, :phone, with: ->(v) { v.to_s.strip.presence }

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validates :organization_id, uniqueness: true
  validates :name, presence: true, length: { maximum: 200 }
  validates :slug, presence: true, uniqueness: true, length: { maximum: 120 }, format: { with: SLUG_FORMAT }
  validates :timezone, presence: true, length: { maximum: 64 }
  validates :slot_interval_minutes,
            presence: true,
            numericality: { only_integer: true, greater_than_or_equal_to: 5, less_than_or_equal_to: 120 }
  validates :availability_horizon_days,
            presence: true,
            numericality: { only_integer: true, greater_than_or_equal_to: 1, less_than_or_equal_to: 365 }
  validates :address_line, length: { maximum: 255 }, allow_nil: true
  validates :city, :province, length: { maximum: 100 }, allow_nil: true
  validates :postal_code, length: { maximum: 20 }, allow_nil: true
  validates :phone, length: { maximum: 30 }, allow_nil: true

  validate :timezone_must_be_valid_iana
  validate :slot_interval_multiple_of_five
  validate :publication_preconditions
  validate :immutable_identifiers, on: :update

  def publicly_visible?
    published? && organization.approved?
  end

  def publish!
    update!(published: true, published_at: Time.current.utc)
  end

  def unpublish!
    update!(published: false)
  end

  def time_zone_instance
    ActiveSupport::TimeZone[timezone] || TZInfo::Timezone.get(timezone)
  end

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def timezone_must_be_valid_iana
    return if timezone.blank?

    TZInfo::Timezone.get(timezone)
  rescue TZInfo::InvalidTimezoneIdentifier
    errors.add(:timezone, 'is not a valid IANA timezone')
  end

  def slot_interval_multiple_of_five
    return if slot_interval_minutes.blank?
    return if (slot_interval_minutes % 5).zero?

    errors.add(:slot_interval_minutes, 'must be a multiple of 5 minutes')
  end

  def publication_preconditions
    return unless published?

    errors.add(:published, 'requires an approved organization') unless organization&.approved?
    errors.add(:address_line, 'is required before publishing') if address_line.blank?
    errors.add(:city, 'is required before publishing') if city.blank?
    errors.add(:province, 'is required before publishing') if province.blank?
  end

  def immutable_identifiers
    errors.add(:public_id, 'cannot be changed after creation') if will_save_change_to_public_id?
    errors.add(:organization_id, 'cannot be changed after creation') if will_save_change_to_organization_id?
  end
end
