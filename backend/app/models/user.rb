# frozen_string_literal: true

class User < ApplicationRecord
  has_secure_password

  enum role: {
    patient: "patient",
    clinic_admin: "clinic_admin"
  }

  has_one :managed_clinic, class_name: "Clinic", foreign_key: :admin_user_id, dependent: :restrict_with_exception,
                           inverse_of: :admin_user
  has_many :appointments, foreign_key: :patient_id, dependent: :restrict_with_exception, inverse_of: :patient

  before_validation :normalize_email

  validates :email, presence: true, uniqueness: { case_sensitive: false }
  validates :full_name, presence: true
  validates :role, presence: true, inclusion: { in: roles.keys }

  private

  def normalize_email
    self.email = email.to_s.strip.downcase
  end
end
