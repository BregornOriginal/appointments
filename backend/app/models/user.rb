# frozen_string_literal: true

class User < ApplicationRecord
  EMAIL_FORMAT = /\A[^@\s]+@[^@\s]+\z/
  PASSWORD_LENGTH_RANGE = (12..128)

  # Devise modules for Phase 1.1 persistence baseline (ADR-0008).
  # :validatable is intentionally excluded because it enforces global email uniqueness,
  # which conflicts with BR-002 (patient and clinic_staff may share a normalized email).
  # :rememberable and :trackable are excluded per ADR-0008 and ADR-0011.
  devise :database_authenticatable, :confirmable, :recoverable

  enum :account_type, {
    patient: 'patient',
    clinic_staff: 'clinic_staff',
    platform_staff: 'platform_staff'
  }, validate: true

  enum :status, {
    active: 'active',
    suspended: 'suspended',
    deactivated: 'deactivated'
  }, validate: true

  has_one :profile, dependent: :restrict_with_exception, inverse_of: :user
  has_one :patient_profile, dependent: :restrict_with_exception, inverse_of: :user
  has_one :platform_membership, dependent: :restrict_with_exception, inverse_of: :user
  has_many :user_sessions, dependent: :restrict_with_exception, inverse_of: :user
  has_many :organization_memberships, dependent: :restrict_with_exception, inverse_of: :user
  has_many :organizations, through: :organization_memberships
  has_many :user_legal_acceptances, dependent: :restrict_with_exception, inverse_of: :user
  has_many :legal_documents, through: :user_legal_acceptances
  has_many :audit_events, foreign_key: :actor_user_id, dependent: :restrict_with_exception, inverse_of: :actor_user

  normalizes :email, with: ->(value) { value.to_s.strip.downcase }

  before_validation :assign_public_id, on: :create
  # Confirmation email delivery and Devise routes are deferred to Phase 1.2.
  before_create :skip_confirmation_notification!

  validates :public_id, presence: true, uniqueness: true
  validates :email,
            presence: true,
            length: { maximum: 255 },
            format: { with: EMAIL_FORMAT },
            uniqueness: { scope: :account_type, case_sensitive: false }
  validates :password,
            presence: true,
            length: { in: PASSWORD_LENGTH_RANGE },
            if: :password_required?
  validates :password, confirmation: true, if: -> { password.present? }

  validate :platform_staff_email_exclusivity
  validate :account_type_immutable, on: :update
  validate :public_id_immutable, on: :update

  def pending_verification?
    active? && !confirmed?
  end

  def issue_confirmation_token!
    raw_token, digested_token = Devise.token_generator.generate(self.class, :confirmation_token)
    update!(
      confirmation_token: digested_token,
      confirmation_sent_at: Time.current.utc
    )
    raw_token
  end

  def self.find_by_raw_confirmation_token(raw_token)
    return nil if raw_token.blank?

    digested_token = Devise.token_generator.digest(self, :confirmation_token, raw_token)
    find_by(confirmation_token: digested_token)
  end

  def confirmation_token_valid?
    confirmation_token.present? &&
      confirmation_sent_at.present? &&
      confirmation_sent_at >= Devise.confirm_within.ago
  end

  def verify_email!
    update!(
      confirmed_at: Time.current.utc,
      confirmation_token: nil,
      unconfirmed_email: nil
    )
  end

  def issue_reset_password_token!
    raw_token, digested_token = Devise.token_generator.generate(self.class, :reset_password_token)
    update!(
      reset_password_token: digested_token,
      reset_password_sent_at: Time.current.utc
    )
    raw_token
  end

  def self.find_by_raw_reset_password_token(raw_token)
    return nil if raw_token.blank?

    digested_token = Devise.token_generator.digest(self, :reset_password_token, raw_token)
    find_by(reset_password_token: digested_token)
  end

  def reset_password_token_valid?
    reset_password_token.present? &&
      reset_password_sent_at.present? &&
      reset_password_sent_at >= Devise.reset_password_within.ago
  end

  def suspend!
    transaction do
      update!(status: 'suspended', suspended_at: Time.current.utc)
      UserSession.revoke_all_for!(self)
    end
  end

  def reactivate!
    update!(status: 'active', suspended_at: nil)
  end

  def deactivate!
    transaction do
      update!(status: 'deactivated', deactivated_at: Time.current.utc)
      UserSession.revoke_all_for!(self)
    end
  end

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def password_required?
    new_record? || password.present? || password_confirmation.present?
  end

  def platform_staff_email_exclusivity
    return if email.blank? || account_type.blank?

    scope = self.class.where('lower(email) = ?', email.downcase)
    scope = scope.where.not(id: id) if persisted?

    if platform_staff?
      errors.add(:email, 'must be globally exclusive for platform_staff accounts') if scope.exists?
    elsif scope.where(account_type: 'platform_staff').exists?
      errors.add(:email, 'is already reserved by a platform_staff account')
    end
  end

  def account_type_immutable
    return unless will_save_change_to_account_type?

    errors.add(:account_type, 'cannot be changed after creation')
  end

  def public_id_immutable
    return unless will_save_change_to_public_id?

    errors.add(:public_id, 'cannot be changed after creation')
  end
end
