# frozen_string_literal: true

class Organization < ApplicationRecord
  enum :status, {
    draft: 'draft',
    pending_review: 'pending_review',
    approved: 'approved',
    rejected: 'rejected',
    suspended: 'suspended',
    closed: 'closed'
  }, validate: true

  has_one :clinic, dependent: :restrict_with_exception, inverse_of: :organization
  has_many :organization_memberships, dependent: :restrict_with_exception, inverse_of: :organization
  has_many :members, through: :organization_memberships, source: :user
  has_many :organization_invitations, dependent: :restrict_with_exception, inverse_of: :organization
  has_many :audit_events, dependent: :restrict_with_exception, inverse_of: :organization

  normalizes :legal_name, :display_name, with: ->(v) { v.to_s.strip }
  normalizes :tax_id, :contact_phone, with: ->(v) { v.to_s.strip.presence }
  normalizes :contact_email, with: ->(v) { v.to_s.strip.downcase.presence }

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validates :legal_name, presence: true, length: { maximum: 200 }
  validates :display_name, presence: true, length: { maximum: 200 }
  validates :tax_id, length: { maximum: 32 }, allow_nil: true
  validates :contact_email, format: { with: User::EMAIL_FORMAT }, length: { maximum: 255 }, allow_nil: true
  validates :contact_phone, length: { maximum: 30 }, allow_nil: true
  validate :public_id_immutable, on: :update

  def active_owner_membership
    organization_memberships.find_by(role: 'owner', status: 'active')
  end

  def operational?
    approved?
  end

  def submit_for_review!
    unless draft? || rejected?
      raise ArgumentError, "Cannot submit organization from status '#{status}'"
    end

    update!(status: 'pending_review', submitted_at: Time.current.utc, rejection_reason: nil)
  end

  def approve!
    raise ArgumentError, "Cannot approve organization from status '#{status}'" unless pending_review?

    update!(status: 'approved', approved_at: Time.current.utc, rejected_at: nil, rejection_reason: nil)
  end

  def reject!(reason:)
    raise ArgumentError, "Cannot reject organization from status '#{status}'" unless pending_review?
    raise ArgumentError, 'Rejection reason is required' if reason.to_s.strip.empty?

    update!(status: 'rejected', rejected_at: Time.current.utc, rejection_reason: reason.to_s.strip)
  end

  def suspend!
    raise ArgumentError, "Cannot suspend organization from status '#{status}'" unless approved?

    # Non-cascading suspension (BR-015): never suspend member user accounts.
    update!(status: 'suspended', suspended_at: Time.current.utc)
  end

  def reinstate!
    raise ArgumentError, "Cannot reinstate organization from status '#{status}'" unless suspended?

    update!(status: 'approved', suspended_at: nil)
  end

  def close!
    unless approved? || suspended?
      raise ArgumentError, "Cannot close organization from status '#{status}'"
    end

    update!(status: 'closed', closed_at: Time.current.utc)
  end

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def public_id_immutable
    return unless will_save_change_to_public_id?

    errors.add(:public_id, 'cannot be changed after creation')
  end
end
