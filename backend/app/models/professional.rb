# frozen_string_literal: true

class Professional < ApplicationRecord
  belongs_to :clinic
  has_many :professional_services, dependent: :destroy
  has_many :services, through: :professional_services
  has_many :professional_schedules, dependent: :destroy
  has_many :appointments, dependent: :restrict_with_exception

  scope :active, -> { where(active: true) }

  validates :full_name, presence: true

  def offers_service?(service)
    return false unless service

    professional_services.exists?(service_id: service.id)
  end
end
