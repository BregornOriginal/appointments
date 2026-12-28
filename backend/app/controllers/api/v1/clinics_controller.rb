# frozen_string_literal: true

module Api
  module V1
    class ClinicsController < BaseController
      before_action :authenticate_user!
      after_action :verify_authorized

      def show
        organization = find_organization
        authorize organization, :show?, policy_class: ClinicPolicy

        clinic = organization.clinic
        return render json: { data: nil }, status: :ok unless clinic

        render json: { data: Catalog::ClinicSerializer.render_institutional(clinic) }, status: :ok
      end

      def create
        organization = find_organization
        authorize organization, :create?, policy_class: ClinicPolicy

        if organization.clinic.present?
          return render json: {
            error: {
              code: 'clinic_limit_reached',
              message: 'Cada organización puede gestionar hasta una clínica en el MVP.'
            }
          }, status: :conflict
        end

        clinic = organization.build_clinic(clinic_params)
        clinic.published = false
        clinic.save!

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'clinic.created',
          outcome: 'success',
          target: clinic,
          request_id: request.request_id
        )

        render json: { data: Catalog::ClinicSerializer.render_institutional(clinic) }, status: :created
      end

      def update
        organization = find_organization
        clinic = organization.clinic
        raise ActiveRecord::RecordNotFound, 'Clinic not found' unless clinic

        authorize clinic, :update?
        clinic.update!(clinic_params)

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'clinic.updated',
          outcome: 'success',
          target: clinic,
          request_id: request.request_id
        )

        render json: { data: Catalog::ClinicSerializer.render_institutional(clinic) }, status: :ok
      end

      def publish
        organization = find_organization
        clinic = organization.clinic
        raise ActiveRecord::RecordNotFound, 'Clinic not found' unless clinic

        authorize clinic, :publish?
        clinic.publish!

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'clinic.published',
          outcome: 'success',
          target: clinic,
          request_id: request.request_id
        )

        render json: { data: Catalog::ClinicSerializer.render_institutional(clinic) }, status: :ok
      end

      def unpublish
        organization = find_organization
        clinic = organization.clinic
        raise ActiveRecord::RecordNotFound, 'Clinic not found' unless clinic

        authorize clinic, :unpublish?
        clinic.unpublish!

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'clinic.unpublished',
          outcome: 'success',
          target: clinic,
          request_id: request.request_id
        )

        render json: { data: Catalog::ClinicSerializer.render_institutional(clinic) }, status: :ok
      end

      private

      def find_organization
        Organization.find_by!(public_id: params[:organization_public_id])
      end

      def clinic_params
        params.require(:clinic).permit(
          :name,
          :slug,
          :description,
          :address_line,
          :city,
          :province,
          :postal_code,
          :phone,
          :timezone,
          :confirmation_mode,
          :slot_interval_minutes,
          :availability_horizon_days
        )
      end
    end
  end
end
