# frozen_string_literal: true

require 'digest'
require 'securerandom'

class UserSession < ApplicationRecord
  SESSION_TTL = 7.days
  LAST_SEEN_TOUCH_INTERVAL = 5.minutes
  SHA256_HEX_FORMAT = /\A[0-9a-f]{64}\z/

  belongs_to :user, inverse_of: :user_sessions

  scope :active, -> { where(revoked_at: nil).where('expires_at > ?', Time.current) }

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validates :session_token_digest, presence: true, uniqueness: true, format: { with: SHA256_HEX_FORMAT }
  validates :last_seen_at, :expires_at, presence: true

  validate :public_id_immutable, on: :update
  validate :user_id_immutable, on: :update

  def self.digest_token(raw_token)
    Digest::SHA256.hexdigest(raw_token.to_s)
  end

  def self.issue!(user:, request: nil, ttl: SESSION_TTL)
    raw_token = SecureRandom.urlsafe_base64(32)
    now = Time.current.utc

    session = create!(
      user: user,
      session_token_digest: digest_token(raw_token),
      user_agent: request&.user_agent.to_s.truncate(255).presence,
      ip_address: request&.remote_ip.to_s.truncate(45).presence,
      last_seen_at: now,
      expires_at: now + ttl
    )

    [session, raw_token]
  end

  def self.authenticate(raw_token)
    return nil if raw_token.blank?

    session = includes(:user).active.find_by(session_token_digest: digest_token(raw_token))
    return nil unless session
    return nil unless session.user&.active? && session.user.confirmed?

    if session.last_seen_at < LAST_SEEN_TOUCH_INTERVAL.ago
      session.update_column(:last_seen_at, Time.current.utc) # rubocop:disable Rails/SkipsModelValidations
    end

    session
  end

  def self.revoke_all_for!(user, except: nil)
    scope = active.where(user_id: user.id)
    scope = scope.where.not(id: except.id) if except
    scope.update_all(revoked_at: Time.current.utc, updated_at: Time.current.utc) # rubocop:disable Rails/SkipsModelValidations
  end

  def active?
    revoked_at.nil? && expires_at > Time.current
  end

  def revoke!
    return if revoked_at.present?

    update!(revoked_at: Time.current.utc)
  end

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def public_id_immutable
    return unless will_save_change_to_public_id?

    errors.add(:public_id, 'cannot be changed after creation')
  end

  def user_id_immutable
    return unless will_save_change_to_user_id?

    errors.add(:user_id, 'cannot be changed after creation')
  end
end
