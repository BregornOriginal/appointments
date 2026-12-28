# frozen_string_literal: true

module Api
  module V1
    module Me
      class LegalAcceptancesController < BaseController
        before_action :authenticate_user!

        def index
          acceptances = current_user.user_legal_acceptances.includes(:legal_document).order(accepted_at: :desc)
          render json: {
            data: acceptances.map do |acc|
              {
                legal_document_id: acc.legal_document_id,
                document_type: acc.legal_document.document_type,
                version: acc.legal_document.version,
                locale: acc.legal_document.locale,
                title: acc.legal_document.title,
                accepted_at: acc.accepted_at.iso8601
              }
            end
          }, status: :ok
        end

        def create
          doc = LegalDocument.find(params.require(:legal_document_id))
          acceptance = current_user.user_legal_acceptances.create!(
            legal_document: doc,
            accepted_at: Time.current.utc
          )

          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            action: 'me.legal_document_accepted',
            outcome: 'success',
            target: acceptance,
            request_id: request.request_id,
            metadata: { 'document_type' => doc.document_type, 'version' => doc.version }
          )

          render json: {
            data: {
              legal_document_id: acceptance.legal_document_id,
              document_type: doc.document_type,
              version: doc.version,
              accepted_at: acceptance.accepted_at.iso8601
            }
          }, status: :created
        end
      end
    end
  end
end
