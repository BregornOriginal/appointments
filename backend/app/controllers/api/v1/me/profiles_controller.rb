# frozen_string_literal: true

module Api
  module V1
    module Me
      class ProfilesController < BaseController
        before_action :authenticate_user!

        def show
          render json: {
            data: Iam::UserSerializer.render(current_user, current_session: current_session)
          }, status: :ok
        end

        def update
          ActiveRecord::Base.transaction do
            profile = current_user.profile || current_user.build_profile
            profile.update!(profile_params) if profile_params.present?

            if current_user.patient? && patient_profile_params.present?
              patient_profile = current_user.patient_profile
              raise ActiveRecord::RecordNotFound, 'Patient profile not found' unless patient_profile

              patient_profile.update!(patient_profile_params)
            end

            AuditEvent.record!(
              actor_user: current_user,
              actor_session: current_session,
              action: 'me.profile_updated',
              outcome: 'success',
              target: current_user,
              request_id: request.request_id
            )
          end

          render json: {
            data: Iam::UserSerializer.render(current_user.reload, current_session: current_session)
          }, status: :ok
        end

        private

        def profile_params
          params.fetch(:profile, {}).permit(:first_name, :last_name, :phone)
        end

        def patient_profile_params
          params.fetch(:patient_profile, {}).permit(:document_type, :document_number, :document_country)
        end
      end
    end
  end
end
