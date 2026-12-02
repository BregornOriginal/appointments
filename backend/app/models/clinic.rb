# frozen_string_literal: true

class Clinic < ApplicationRecord
  enum status: {
    draft: "draft",
    published: "published"
  }

  belongs_to :admin_user, class_name: "User", inverse_of: :managed_clinic
  has_many :professionals, dependent: :destroy
  has_many :services, dependent: :destroy
  has_many :appointments, dependent: :restrict_with_exception

  validates :name, presence: true
  validates :slug, presence: true, uniqueness: true, format: { with: /\A[a-z0-9]+(?:-[a-z0-9]+)*\z/ }
  validates :timezone, presence: true
  validates :status, presence: true, inclusion: { in: statuses.keys }
  validate :timezone_must_be_valid_iana

  def time_zone_instance
    ActiveSupport::TimeZone[timezone] || TZInfo::Timezone.get(timezone)
  end

  private

  def timezone_must_be_valid_iana
    return if timezone.blank?

    TZInfo::Timezone.get(timezone)
  rescue TZInfo::InvalidTimezoneIdentifier
    errors.add(:timezone, "is not a valid IANA timezone")
  end
end
