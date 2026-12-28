# frozen_string_literal: true

class Appointment < ApplicationRecord
  OCCUPYING_STATUSES = %w[confirmed completed].freeze

  enum status: {
    confirmed: 'confirmed',
    completed: 'completed',
    cancelled: 'cancelled'
  }

  belongs_to :clinic
  belongs_to :patient, class_name: 'User', inverse_of: :appointments
  belongs_to :professional
  belongs_to :service

  scope :occupying_availability, -> { where(status: OCCUPYING_STATUSES) }
  scope :overlapping_interval, lambda { |starts_at, ends_at|
    where('starts_at < ? AND ends_at > ?', ends_at, starts_at)
  }

  before_validation :assign_service_snapshots_and_end_time, on: :create

  validates :starts_at, :ends_at, presence: true
  validates :status, presence: true, inclusion: { in: statuses.keys }
  validates :duration_minutes_snapshot, presence: true, numericality: { only_integer: true, greater_than: 0 }
  validates :price_cents_snapshot, presence: true, numericality: { only_integer: true, greater_than_or_equal_to: 0 }

  validate :ends_at_after_starts_at
  validate :resources_belong_to_same_clinic
  validate :professional_offers_selected_service
  validate :no_overlapping_occupying_appointments

  def occupies_availability?
    OCCUPYING_STATUSES.include?(status)
  end

  private

  def assign_service_snapshots_and_end_time
    return unless service

    self.duration_minutes_snapshot ||= service.duration_minutes
    self.price_cents_snapshot ||= service.price_cents
    self.ends_at = starts_at + service.duration_minutes.minutes if starts_at.present?
  end

  def ends_at_after_starts_at
    return unless starts_at && ends_at
    return if ends_at > starts_at

    errors.add(:ends_at, 'must be after starts_at')
  end

  def resources_belong_to_same_clinic
    return unless clinic_id

    if professional && professional.clinic_id != clinic_id
      errors.add(:professional, 'must belong to the appointment clinic')
    end

    return unless service && service.clinic_id != clinic_id

    errors.add(:service, 'must belong to the appointment clinic')
  end

  def professional_offers_selected_service
    return unless professional && service
    return if professional.offers_service?(service)

    errors.add(:service, 'is not offered by the selected professional')
  end

  def no_overlapping_occupying_appointments
    return unless occupies_availability? && professional_id && starts_at && ends_at
    return unless overlapping_occupying_appointments.exists?

    errors.add(:base, :slot_unavailable, message: 'The selected time slot is no longer available.')
  end

  def overlapping_occupying_appointments
    relation = Appointment.where(professional_id: professional_id)
                          .occupying_availability
                          .overlapping_interval(starts_at, ends_at)
    persisted? ? relation.where.not(id: id) : relation
  end
end
