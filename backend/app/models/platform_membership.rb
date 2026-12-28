# frozen_string_literal: true

class PlatformMembership < ApplicationRecord
  enum :role, {
    super_admin: 'super_admin',
    operations_admin: 'operations_admin',
    support_admin: 'support_admin'
  }, validate: true

  enum :status, {
    active: 'active',
    suspended: 'suspended',
    revoked: 'revoked'
  }, validate: true

  belongs_to :user, inverse_of: :platform_membership
  belongs_to :granted_by_user, class_name: 'User', optional: true

  validates :user_id, uniqueness: true
  validate :user_must_be_platform_staff

  private

  def user_must_be_platform_staff
    return if user.blank? || user.platform_staff?

    errors.add(:user, 'must have account_type platform_staff')
  end
end
