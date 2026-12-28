# frozen_string_literal: true

require 'rails_helper'

RSpec.describe UserLegalAcceptance, type: :model do
  describe 'validity against legal document publication and effective_at' do
    it 'creates an acceptance for a published and currently effective document' do
      acceptance = create(:user_legal_acceptance)

      expect(acceptance).to be_persisted
      expect(acceptance.accepted_at).to be_present
    end

    it 'rejects accepting an unpublished draft document at model and database levels' do
      draft = create(:legal_document, :draft, effective_at: 1.day.ago.utc)
      acceptance = build(:user_legal_acceptance, legal_document: draft, accepted_at: Time.current.utc)

      expect(acceptance).not_to be_valid
      expect do
        acceptance.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /legal_document must be published and effective/)
    end

    it 'rejects accepting a published document before its effective_at timestamp' do
      future_doc = create(:legal_document, :published_future_effective)
      acceptance = build(:user_legal_acceptance, legal_document: future_doc, accepted_at: Time.current.utc)

      expect(acceptance).not_to be_valid
      expect do
        acceptance.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /legal_document must be published and effective/)
    end

    it 'rejects backdated acceptances earlier than a published document effective_at' do
      doc = create(:legal_document, published_at: 2.days.ago.utc, effective_at: 1.day.ago.utc)
      acceptance = build(:user_legal_acceptance, legal_document: doc, accepted_at: 3.days.ago.utc)

      expect(acceptance).not_to be_valid
      expect do
        acceptance.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /legal_document must be published and effective/)
    end

    it 'rejects acceptances with a future accepted_at timestamp at model and database levels' do
      doc = create(:legal_document)
      acceptance = build(:user_legal_acceptance, legal_document: doc, accepted_at: 5.minutes.from_now.utc)

      expect(acceptance).not_to be_valid
      expect(acceptance.errors[:accepted_at]).to be_present
      expect do
        acceptance.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /accepted_at cannot be in the future/)
    end
  end

  describe 'duplicate prevention and immutability' do
    it 'prevents duplicate acceptances of the same legal document version' do
      existing = create(:user_legal_acceptance)
      duplicate = build(:user_legal_acceptance, user: existing.user, legal_document: existing.legal_document)

      expect(duplicate).not_to be_valid
      expect { duplicate.save(validate: false) }.to raise_error(ActiveRecord::RecordNotUnique)
    end

    it 'blocks updates at model and PostgreSQL trigger levels' do
      acceptance = create(:user_legal_acceptance)

      expect { acceptance.update!(accepted_at: 1.hour.ago) }.to raise_error(ActiveRecord::ReadOnlyRecord)

      expect do
        described_class.where(id: acceptance.id).update_all(accepted_at: 1.hour.ago)
      end.to raise_error(ActiveRecord::StatementInvalid, /user_legal_acceptances are immutable/)
    end

    it 'blocks deletes at model and PostgreSQL trigger levels' do
      acceptance = create(:user_legal_acceptance)

      expect { acceptance.destroy! }.to raise_error(ActiveRecord::ReadOnlyRecord)

      expect do
        described_class.where(id: acceptance.id).delete_all
      end.to raise_error(ActiveRecord::StatementInvalid, /user_legal_acceptances are immutable/)
    end
  end
end
