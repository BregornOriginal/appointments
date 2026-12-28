# frozen_string_literal: true

class PatientProfile < ApplicationRecord
  ARGENTINA_TIMEZONE = 'America/Argentina/Buenos_Aires'
  MINIMUM_ADULT_AGE = 18
  MINIMUM_BIRTH_DATE = Date.new(1900, 1, 1)
  DOCUMENT_TYPES = %w[dni passport other].freeze
  COUNTRY_CODE_FORMAT = /\A[A-Z]{2}\z/

  belongs_to :user, inverse_of: :patient_profile

  normalizes :document_type, with: ->(value) { value.to_s.strip.downcase.presence }
  normalizes :document_number, with: ->(value) { value.to_s.strip.presence }
  normalizes :document_country, with: ->(value) { value.to_s.strip.upcase.presence }

  validates :user_id, uniqueness: true
  validates :birth_date, presence: true

  validate :user_must_be_patient
  validate :birth_date_must_satisfy_adult_eligibility
  validate :identification_fields_parity

  private

  def user_must_be_patient
    return if user.blank? || user.patient?

    errors.add(:user, 'must have account_type patient')
  end

  def birth_date_must_satisfy_adult_eligibility
    return if birth_date.blank?

    reference_date = Time.current.in_time_zone(ARGENTINA_TIMEZONE).to_date
    cutoff_date = reference_date.prev_year(MINIMUM_ADULT_AGE)

    if birth_date < MINIMUM_BIRTH_DATE
      errors.add(:birth_date, 'is outside the allowed range')
    elsif birth_date > cutoff_date
      errors.add(:birth_date, 'must belong to an adult (at least 18 years old)')
    end
  end

  def identification_fields_parity
    fields = [document_type, document_number, document_country]
    return if fields.all?(&:nil?)

    if fields.any?(&:nil?)
      errors.add(:base, 'document_type, document_number, and document_country must all be provided together')
      return
    end

    errors.add(:document_type, 'is not included in the list') unless DOCUMENT_TYPES.include?(document_type)
    errors.add(:document_number, 'is too long (maximum is 32 characters)') if document_number.length > 32
    errors.add(:document_country, 'must be a valid ISO 3166-1 alpha-2 country code') unless document_country.match?(COUNTRY_CODE_FORMAT)
  end
end
