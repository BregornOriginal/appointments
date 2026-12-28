# frozen_string_literal: true

module Api
  module V1
    module Me
      class PasswordsController < BaseController
        before_action :authenticate_user!

        def update
          permitted = password_params

          unless current_user.valid_password?(permitted[:current_password].to_s)
            AuditEvent.record!(
              actor_user: current_user,
              actor_session: current_session,
              action: 'me.password_changed',
              outcome: 'failure',
              target: current_user,
              request_id: request.request_id,
              metadata: { 'reason' => 'invalid_current_password' }
            )
            return render json: {
              error: {
                code: 'invalid_current_password',
                message: 'La contraseña actual es incorrecta.'
              }
            }, status: :unprocessable_entity
          end

          new_session = nil
          raw_token = nil

          ActiveRecord::Base.transaction do
            current_user.update!(
              password: permitted[:password],
              password_confirmation: permitted[:password_confirmation]
            )
            # Invalidate all existing sessions and rotate current session on password change (SEC-002).
            UserSession.revoke_all_for!(current_user)
            new_session, raw_token = UserSession.issue!(user: current_user, request: request)

            AuditEvent.record!(
              actor_user: current_user,
              actor_session: new_session,
              action: 'me.password_changed',
              outcome: 'success',
              target: current_user,
              request_id: request.request_id
            )
          end

          set_session_cookie!(raw_token, expires_at: new_session.expires_at)
          csrf_token = issue_csrf_cookie!

          render json: {
            data: {
              message: 'Contraseña actualizada correctamente. Tus demás sesiones fueron cerradas.',
              csrf_token: csrf_token
            }
          }, status: :ok
        end

        private

        def password_params
          params.require(:password_change).permit(:current_password, :password, :password_confirmation)
        end
      end
    end
  end
end
