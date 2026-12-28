# frozen_string_literal: true

class OrganizationMembership < ApplicationRecord
  enum :role, {
    owner: 'owner',
    secretary: 'secretary'
  }, validate: true

  enum :status, {
    active: 'active',
    suspended: 'suspended',
    revoked: 'revoked'
  }, validate: true

  belongs_to :user, inverse_of: :organization_memberships
  belongs_to :organization, inverse_of: :organization_memberships

  before_validation :assign_public_id, on: :create

  validates :public_id, presence: true, uniqueness: true
  validate :user_must_be_clinic_staff
  validate :public_id_immutable, on: :update

  def revoke!
    raise ArgumentError, 'Cannot revoke the active owner membership in MVP' if owner? && active?

    # Non-destructive revocation (BR-025): user account and other memberships stay untouched.
    update!(status: 'revoked', revoked_at: Time.current.utc)
  end

  private

  def assign_public_id
    self.public_id ||= SecureRandom.uuid
  end

  def user_must_be_clinic_staff
    return if user.blank? || user.clinic_staff?

    errors.add(:user, 'must have account_type clinic_staff')
  end

  def public_id_immutable
    return unless will_save_change_to_public_id?

    errors.add(:public_id, 'cannot be changed after creation')
  end
end
