# frozen_string_literal: true

require 'digest'

class LegalDocument < ApplicationRecord
  DOCUMENT_TYPES = %w[terms_of_service privacy_notice data_consent].freeze
  SHA256_HEX_FORMAT = /\A[0-9a-f]{64}\z/

  has_many :user_legal_acceptances, dependent: :restrict_with_exception, inverse_of: :legal_document

  normalizes :document_type, with: ->(value) { value.to_s.strip.downcase }
  normalizes :version, :locale, :title, with: ->(value) { value.to_s.strip }

  before_validation :compute_content_digest

  validates :document_type, presence: true, inclusion: { in: DOCUMENT_TYPES }
  validates :version, presence: true, length: { maximum: 32 }, uniqueness: { scope: %i[document_type locale] }
  validates :locale, presence: true, length: { maximum: 16 }
  validates :title, presence: true, length: { maximum: 255 }
  validates :content, presence: true
  validates :content_digest, presence: true, format: { with: SHA256_HEX_FORMAT }
  validates :effective_at, presence: true

  validate :effective_at_not_before_published_at

  def published?
    published_at.present?
  end

  def effective_at?(instant = Time.current)
    published? && effective_at <= instant
  end

  def readonly?
    persisted? && published_at_in_database.present?
  end

  private

  def compute_content_digest
    return if content.blank?

    self.content_digest = Digest::SHA256.hexdigest(content)
  end

  def effective_at_not_before_published_at
    return if published_at.blank? || effective_at.blank?
    return if effective_at >= published_at

    errors.add(:effective_at, 'must be greater than or equal to published_at')
  end
end
