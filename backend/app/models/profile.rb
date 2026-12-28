# frozen_string_literal: true

class Profile < ApplicationRecord
  belongs_to :user, inverse_of: :profile

  normalizes :first_name, :last_name, with: ->(value) { value.to_s.strip }
  normalizes :phone, with: ->(value) { value.to_s.strip.presence }

  validates :user_id, uniqueness: true
  validates :first_name, presence: true, length: { maximum: 100 }
  validates :last_name, presence: true, length: { maximum: 100 }
  validates :phone, length: { maximum: 30 }, allow_nil: true
end
