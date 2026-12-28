# frozen_string_literal: true

module Api
  module V1
    class LegalDocumentsController < BaseController
      def current
        locale = params[:locale].to_s.strip.presence || 'es-AR'
        now = Time.current.utc

        docs = LegalDocument::DOCUMENT_TYPES.filter_map do |doc_type|
          LegalDocument
            .where(document_type: doc_type, locale: locale)
            .where.not(published_at: nil)
            .where('effective_at <= ?', now)
            .order(effective_at: :desc, published_at: :desc)
            .first
        end

        render json: { data: docs.map { |doc| Iam::LegalDocumentSerializer.render(doc) } }, status: :ok
      end
    end
  end
end
