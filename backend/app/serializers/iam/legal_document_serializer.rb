# frozen_string_literal: true

module Iam
  class LegalDocumentSerializer
    def self.render(doc)
      {
        id: doc.id,
        document_type: doc.document_type,
        version: doc.version,
        locale: doc.locale,
        title: doc.title,
        content: doc.content,
        content_digest: doc.content_digest,
        published_at: doc.published_at&.iso8601,
        effective_at: doc.effective_at&.iso8601
      }
    end
  end
end
