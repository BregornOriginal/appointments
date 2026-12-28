# frozen_string_literal: true

require 'rails_helper'

RSpec.describe LegalDocument, type: :model do
  describe 'validations and content integrity' do
    it 'distinguishes terms_of_service, privacy_notice, and data_consent' do
      expect(build(:legal_document, document_type: 'terms_of_service')).to be_valid
      expect(build(:legal_document, :privacy_notice)).to be_valid
      expect(build(:legal_document, :data_consent)).to be_valid
      expect(build(:legal_document, document_type: 'marketing_opt_in')).not_to be_valid
    end

    it 'preserves exact content and computes matching SHA-256 content_digest' do
      text = 'Synthetic exact version content v1.0.'
      doc = create(:legal_document, content: text)

      expect(doc.content).to eq(text)
      expect(doc.content_digest).to eq(Digest::SHA256.hexdigest(text))
    end

    it 'rejects mismatched content_digest at PostgreSQL check constraint level' do
      wrong_digest = '0' * 64

      expect do
        described_class.connection.execute(<<~SQL.squish)
          INSERT INTO legal_documents (document_type, version, locale, title, content, content_digest, effective_at, created_at, updated_at)
          VALUES ('terms_of_service', '9.9.9', 'es-AR', 'Test', 'Synthetic text', '#{wrong_digest}', NOW(), NOW(), NOW())
        SQL
      end.to raise_error(ActiveRecord::StatementInvalid, /legal_documents_content_digest_integrity_check/)
    end

    it 'enforces unique (document_type, version, locale) at model and database levels' do
      create(:legal_document, document_type: 'terms_of_service', version: '1.0', locale: 'es-AR')

      duplicate = build(:legal_document, document_type: 'terms_of_service', version: '1.0', locale: 'es-AR')
      expect(duplicate).not_to be_valid
      expect { duplicate.save(validate: false) }.to raise_error(ActiveRecord::RecordNotUnique)
    end

    it 'requires effective_at to be greater than or equal to published_at when published' do
      now = Time.current.utc
      invalid_doc = build(:legal_document, published_at: now, effective_at: now - 1.hour)

      expect(invalid_doc).not_to be_valid
      expect do
        invalid_doc.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /legal_documents_effective_at_check/)
    end
  end

  describe 'immutability upon publication' do
    it 'allows updating and deleting unpublished drafts' do
      draft = create(:legal_document, :draft, title: 'Draft Title')

      expect(draft.update(title: 'Updated Draft Title')).to be(true)
      expect(draft.reload.title).to eq('Updated Draft Title')

      expect { draft.destroy! }.to change(described_class, :count).by(-1)
    end

    it 'allows transitioning a draft to published, then freezes it immediately' do
      draft = create(:legal_document, :draft, effective_at: 2.days.from_now.utc)
      expect(draft.update(published_at: Time.current.utc)).to be(true)

      expect(draft.published?).to be(true)
      expect { draft.update!(title: 'Tampered Title') }.to raise_error(ActiveRecord::ReadOnlyRecord)
      expect { draft.destroy! }.to raise_error(ActiveRecord::ReadOnlyRecord)
    end

    it 'blocks direct SQL UPDATE on published documents even without acceptances' do
      published = create(:legal_document)

      expect do
        described_class.where(id: published.id).update_all(title: 'Tampered')
      end.to raise_error(ActiveRecord::StatementInvalid, /published legal_documents are immutable/)
    end

    it 'blocks direct SQL DELETE on published documents even without acceptances' do
      published = create(:legal_document)

      expect do
        described_class.where(id: published.id).delete_all
      end.to raise_error(ActiveRecord::StatementInvalid, /published legal_documents are immutable/)
    end
  end
end
