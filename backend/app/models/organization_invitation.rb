# frozen_string_literal: true

require 'digest'
require 'securerandom'

class OrganizationInvitation < ApplicationRecord
  DEFAULT_TTL = 7.days
  SHA256_HEX_FORMAT = /\A[0-9a-f]{64}\z/

  belongs_to :organization, inverse_of: :organization_invitations
  belongs_to :invited_by_user, class_name: 'User'
  belongs_to :accepted_by_user, class_name: 'User', optional: true

  scope :pending, -> { where(accepted_at: nil, revoked_at: nil).where('expires_at > ?', Time.current) }

  normalizes :email, with: ->(v) { v.to_s.strip.downcase }

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validates :email, presence: true, format: { with: User::EMAIL_FORMAT }, length: { maximum: 255 }
  validates :role, presence: true, inclusion: { in: %w[secretary] }
  validates :token_digest, presence: true, uniqueness: true, format: { with: SHA256_HEX_FORMAT }
  validates :expires_at, presence: true
  validate :organization_must_be_approved, on: :create
  validate :public_id_immutable, on: :update

  def self.digest_token(raw_token)
    Digest::SHA256.hexdigest(raw_token.to_s)
  end

  def self.find_by_raw_token(raw_token)
    return nil if raw_token.blank?

    find_by(token_digest: digest_token(raw_token))
  end

  def self.issue!(organization:, invited_by:, email:, ttl: DEFAULT_TTL)
    raw_token = SecureRandom.urlsafe_base64(32)
    invitation = create!(
      organization: organization,
      invited_by_user: invited_by,
      email: email,
      role: 'secretary',
      token_digest: digest_token(raw_token),
      expires_at: Time.current.utc + ttl
    )
    [invitation, raw_token]
  end

  def status_label
    return 'accepted' if accepted_at.present?
    return 'revoked' if revoked_at.present?
    return 'expired' if expires_at <= Time.current

    'pending'
  end

  def usable?
    accepted_at.nil? && revoked_at.nil? && expires_at > Time.current && organization.approved?
  end

  def revoke!
    raise ArgumentError, 'Cannot revoke an accepted invitation' if accepted_at.present?
    return if revoked_at.present?

    update!(revoked_at: Time.current.utc)
  end

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def organization_must_be_approved
    return if organization.blank? || organization.approved?

    errors.add(:organization, 'must be approved before issuing invitations')
  end

  def public_id_immutable
    return unless will_save_change_to_public_id?

    errors.add(:public_id, 'cannot be changed after creation')
  end
end
