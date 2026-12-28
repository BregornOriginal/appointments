# frozen_string_literal: true

module Api
  module V1
    module Auth
      class PasswordResetsController < BaseController
        rate_limit to: 15, within: 1.minute, only: %i[create update],
                   by: -> { request.remote_ip },
                   with: -> { render_too_many_requests }

        GENERIC_RESET_MESSAGE = 'Si existe una cuenta activa con esos datos, enviamos instrucciones para restablecer tu contraseña.'

        def create
          permitted = request_params
          email = permitted[:email].to_s.strip.downcase
          account_type = permitted[:account_type].to_s.strip

          user = User.find_for_database_authentication(email: email, account_type: account_type)
          if user&.active? && user.confirmed?
            raw_token = user.issue_reset_password_token!
            AuthMailer.reset_password_instructions(user, raw_token).deliver_now
            AuditEvent.record!(
              actor_user: user,
              action: 'auth.password_reset_requested',
              outcome: 'success',
              target: user,
              request_id: request.request_id
            )
          end

          render json: { data: { message: GENERIC_RESET_MESSAGE } }, status: :accepted
        end

        def update
          permitted = reset_params
          user = User.find_by_raw_reset_password_token(permitted[:token].to_s.strip)

          if user.nil? || !user.active? || !user.reset_password_token_valid?
            AuditEvent.record!(
              actor_user: user,
              action: 'auth.password_reset_completed',
              outcome: 'failure',
              request_id: request.request_id,
              metadata: { 'reason' => 'invalid_or_expired_token' }
            )
            return render json: {
              error: {
                code: 'invalid_token',
                message: 'El enlace de recuperación es inválido o expiró.'
              }
            }, status: :unprocessable_entity
          end

          ActiveRecord::Base.transaction do
            user.update!(
              password: permitted[:password],
              password_confirmation: permitted[:password_confirmation],
              reset_password_token: nil,
              reset_password_sent_at: nil
            )
            # Immediately invalidate all active sessions on password recovery (SEC-002).
            UserSession.revoke_all_for!(user)

            AuditEvent.record!(
              actor_user: user,
              action: 'auth.password_reset_completed',
              outcome: 'success',
              target: user,
              request_id: request.request_id
            )
          end

          clear_session_cookie!

          render json: {
            data: {
              message: 'Contraseña actualizada correctamente. Iniciá sesión con tu nueva contraseña.'
            }
          }, status: :ok
        end

        private

        def request_params
          params.require(:password_reset).permit(:email, :account_type)
        end

        def reset_params
          params.require(:password_reset).permit(:token, :password, :password_confirmation)
        end
      end
    end
  end
end
