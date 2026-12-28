# frozen_string_literal: true

module Api
  module V1
    module Auth
      class ConfirmationsController < BaseController
        rate_limit to: 20, within: 1.minute, only: %i[create resend],
                   by: -> { request.remote_ip },
                   with: -> { render_too_many_requests }

        GENERIC_RESEND_MESSAGE = 'Si existe una cuenta pendiente de verificación con esos datos, reenviamos el correo de confirmación.'

        def create
          token = params.require(:token).to_s.strip
          user = User.find_by_raw_confirmation_token(token)

          if user.nil? || !user.active? || !user.confirmation_token_valid?
            AuditEvent.record!(
              actor_user: user,
              action: 'auth.email_confirmation',
              outcome: 'failure',
              request_id: request.request_id,
              metadata: { 'reason' => 'invalid_or_expired_token' }
            )
            return render json: {
              error: {
                code: 'invalid_token',
                message: 'El enlace de verificación es inválido o expiró.'
              }
            }, status: :unprocessable_entity
          end

          user.verify_email!
          AuditEvent.record!(
            actor_user: user,
            action: 'auth.email_confirmation',
            outcome: 'success',
            target: user,
            request_id: request.request_id
          )

          render json: {
            data: {
              verified: true,
              account_type: user.account_type,
              message: 'Tu correo electrónico fue verificado correctamente. Ya podés iniciar sesión.'
            }
          }, status: :ok
        end

        def resend
          email = params.require(:email).to_s.strip.downcase
          account_type = params.require(:account_type).to_s.strip

          if %w[patient clinic_staff].include?(account_type)
            user = User.find_by(email: email, account_type: account_type)
            if user&.pending_verification?
              raw_token = user.issue_confirmation_token!
              AuthMailer.confirmation_instructions(user, raw_token).deliver_now
              AuditEvent.record!(
                actor_user: user,
                action: 'auth.confirmation_resend',
                outcome: 'success',
                target: user,
                request_id: request.request_id
              )
            end
          end

          render json: { data: { message: GENERIC_RESEND_MESSAGE } }, status: :accepted
        end
      end
    end
  end
end
