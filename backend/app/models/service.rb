# frozen_string_literal: true

class Service < ApplicationRecord
  belongs_to :clinic
  has_many :professional_services, dependent: :destroy
  has_many :professionals, through: :professional_services
  has_many :appointments, dependent: :restrict_with_exception

  scope :active, -> { where(active: true) }

  validates :name, presence: true
  validates :duration_minutes, presence: true, numericality: { only_integer: true, greater_than: 0 }
  validates :price_cents, presence: true, numericality: { only_integer: true, greater_than_or_equal_to: 0 }
end
