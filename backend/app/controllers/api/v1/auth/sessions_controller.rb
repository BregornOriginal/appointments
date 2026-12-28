# frozen_string_literal: true

module Api
  module V1
    module Auth
      class SessionsController < BaseController
        rate_limit to: 20, within: 1.minute, only: :create,
                   by: -> { request.remote_ip },
                   with: -> { render_too_many_requests }

        before_action :authenticate_user!, only: %i[show destroy index revoke revoke_all]

        def create
          permitted = login_params
          email = permitted[:email].to_s.strip.downcase
          account_type = permitted[:account_type].to_s.strip
          password = permitted[:password].to_s

          user = User.find_for_database_authentication(email: email, account_type: account_type)

          unless user&.valid_password?(password)
            AuditEvent.record!(
              action: 'auth.login',
              outcome: 'failure',
              request_id: request.request_id,
              metadata: { 'account_type' => account_type, 'reason' => 'invalid_credentials' }
            )
            return render json: {
              error: {
                code: 'invalid_credentials',
                message: 'Correo electrónico o contraseña inválidos.'
              }
            }, status: :unauthorized
          end

          unless user.confirmed?
            AuditEvent.record!(
              actor_user: user,
              action: 'auth.login',
              outcome: 'denied',
              target: user,
              request_id: request.request_id,
              metadata: { 'reason' => 'email_unverified' }
            )
            return render json: {
              error: {
                code: 'email_unverified',
                message: 'Debés verificar tu correo electrónico antes de iniciar sesión.'
              }
            }, status: :forbidden
          end

          unless user.active?
            AuditEvent.record!(
              actor_user: user,
              action: 'auth.login',
              outcome: 'denied',
              target: user,
              request_id: request.request_id,
              metadata: { 'reason' => "account_#{user.status}" }
            )
            return render json: {
              error: {
                code: 'account_inactive',
                message: 'Tu cuenta no se encuentra activa.'
              }
            }, status: :forbidden
          end

          # Rotate session & CSRF tokens upon authentication (SEC-002).
          current_session&.revoke!
          session_record, raw_token = UserSession.issue!(user: user, request: request)
          set_session_cookie!(raw_token, expires_at: session_record.expires_at)
          csrf_token = issue_csrf_cookie!

          AuditEvent.record!(
            actor_user: user,
            actor_session: session_record,
            action: 'auth.login',
            outcome: 'success',
            target: user,
            request_id: request.request_id,
            metadata: { 'account_type' => user.account_type }
          )

          render json: {
            data: {
              user: Iam::UserSerializer.render(user, current_session: session_record),
              csrf_token: csrf_token
            }
          }, status: :ok
        end

        def show
          csrf_token = ensure_csrf_cookie!
          render json: {
            data: {
              user: Iam::UserSerializer.render(current_user, current_session: current_session),
              csrf_token: csrf_token
            }
          }, status: :ok
        end

        def destroy
          session_record = current_session
          user = current_user

          session_record.revoke!
          clear_session_cookie!
          issue_csrf_cookie!

          AuditEvent.record!(
            actor_user: user,
            actor_session: session_record,
            action: 'auth.logout',
            outcome: 'success',
            target: user,
            request_id: request.request_id
          )

          head :no_content
        end

        def index
          sessions = current_user.user_sessions.active.order(last_seen_at: :desc)
          render json: {
            data: sessions.map { |s| Iam::SessionSerializer.render(s, current_session: current_session) }
          }, status: :ok
        end

        def revoke
          target_session = current_user.user_sessions.active.find_by!(public_id: params[:public_id])
          target_session.revoke!
          clear_session_cookie! if target_session.id == current_session.id

          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            action: 'auth.session_revoked',
            outcome: 'success',
            target: target_session,
            request_id: request.request_id
          )

          head :no_content
        end

        def revoke_all
          include_current = ActiveModel::Type::Boolean.new.cast(params[:include_current])
          UserSession.revoke_all_for!(current_user, except: include_current ? nil : current_session)
          clear_session_cookie! if include_current

          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            action: 'auth.sessions_bulk_revoked',
            outcome: 'success',
            target: current_user,
            request_id: request.request_id,
            metadata: { 'include_current' => include_current }
          )

          head :no_content
        end

        private

        def login_params
          params.require(:session).permit(:email, :password, :account_type)
        end
      end
    end
  end
end
