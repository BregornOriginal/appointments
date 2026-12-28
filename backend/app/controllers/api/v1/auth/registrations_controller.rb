# frozen_string_literal: true

module Api
  module V1
    module Auth
      class RegistrationsController < BaseController
        rate_limit to: 20, within: 1.minute, only: :create,
                   by: -> { request.remote_ip },
                   with: -> { render_too_many_requests }

        GENERIC_CONFIRMATION_MESSAGE = 'Si los datos son válidos, enviamos un correo electrónico para verificar tu cuenta.'

        def create
          result = Iam::RegisterUser.call(
            params: registration_params,
            request_id: request.request_id
          )

          case result.status
          when :created, :accepted_generic
            render json: {
              data: {
                status: 'pending_verification',
                message: GENERIC_CONFIRMATION_MESSAGE
              }
            }, status: :accepted
          else
            render json: {
              error: {
                code: 'validation_error',
                message: 'Validation failed.',
                details: result.errors
              }
            }, status: :unprocessable_entity
          end
        end

        private

        def registration_params
          params.require(:registration).permit(
            :account_type,
            :email,
            :password,
            :password_confirmation,
            :first_name,
            :last_name,
            :phone,
            :birth_date,
            :document_type,
            :document_number,
            :document_country,
            legal_document_ids: []
          )
        end
      end
    end
  end
end
