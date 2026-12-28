# frozen_string_literal: true

module Api
  module V1
    class ServicesController < BaseController
      before_action :authenticate_user!
      after_action :verify_authorized

      def index
        clinic = find_clinic
        authorize clinic, :index?, policy_class: ServicePolicy

        services = clinic.services.order(:name)
        render json: {
          data: services.map { |svc| Catalog::ServiceSerializer.render(svc) }
        }, status: :ok
      end

      def create
        clinic = find_clinic
        authorize clinic, :create?, policy_class: ServicePolicy

        service = clinic.services.create!(service_params)

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: clinic.organization,
          action: 'service.created',
          outcome: 'success',
          target: service,
          request_id: request.request_id
        )

        render json: { data: Catalog::ServiceSerializer.render(service) }, status: :created
      end

      def update
        clinic = find_clinic
        service = clinic.services.find_by!(public_id: params[:public_id])
        authorize service, :update?

        service.update!(service_params)

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: clinic.organization,
          action: 'service.updated',
          outcome: 'success',
          target: service,
          request_id: request.request_id
        )

        render json: { data: Catalog::ServiceSerializer.render(service.reload) }, status: :ok
      end

      private

      def find_clinic
        organization = Organization.find_by!(public_id: params[:organization_public_id])
        organization.clinic || raise(ActiveRecord::RecordNotFound, 'Clinic not found')
      end

      def service_params
        params.require(:service).permit(:name, :description, :duration_minutes, :price_cents, :currency, :active)
      end
    end
  end
end
