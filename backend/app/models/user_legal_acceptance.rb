# frozen_string_literal: true

class UserLegalAcceptance < ApplicationRecord
  belongs_to :user, inverse_of: :user_legal_acceptances
  belongs_to :legal_document, inverse_of: :user_legal_acceptances

  validates :accepted_at, presence: true
  validates :legal_document_id, uniqueness: { scope: :user_id }

  validate :accepted_at_cannot_be_in_the_future
  validate :legal_document_must_be_published_and_effective

  def readonly?
    persisted?
  end

  private

  def accepted_at_cannot_be_in_the_future
    return if accepted_at.blank?
    return if accepted_at <= Time.current

    errors.add(:accepted_at, 'cannot be in the future')
  end

  def legal_document_must_be_published_and_effective
    return if legal_document.blank? || accepted_at.blank?

    unless legal_document.published?
      errors.add(:legal_document, 'must be published before acceptance')
      return
    end

    return if legal_document.effective_at <= accepted_at

    errors.add(:legal_document, 'is not yet effective at accepted_at')
  end
end
