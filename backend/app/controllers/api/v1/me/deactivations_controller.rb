# frozen_string_literal: true

module Api
  module V1
    module Me
      class DeactivationsController < BaseController
        before_action :authenticate_user!

        def create
          # Per permissions-matrix.md: patients may request controlled self-deactivation;
          # platform_staff accounts are admin-managed only.
          unless current_user.patient?
            return render_forbidden
          end

          user = current_user
          session_record = current_session

          user.deactivate!
          clear_session_cookie!
          issue_csrf_cookie!

          AuditEvent.record!(
            actor_user: user,
            actor_session: session_record,
            action: 'me.account_deactivated',
            outcome: 'success',
            target: user,
            request_id: request.request_id
          )

          render json: {
            data: {
              status: 'deactivated',
              message: 'Tu cuenta fue desactivada correctamente.'
            }
          }, status: :ok
        end
      end
    end
  end
end
