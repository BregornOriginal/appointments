# frozen_string_literal: true

class ProfessionalService < ApplicationRecord
  belongs_to :professional
  belongs_to :service

  validates :service_id, uniqueness: { scope: :professional_id }
  validate :same_clinic_membership

  private

  def same_clinic_membership
    return unless professional && service
    return if professional.clinic_id == service.clinic_id

    errors.add(:service, "must belong to the same clinic as the professional")
  end
end
