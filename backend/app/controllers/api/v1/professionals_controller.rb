# frozen_string_literal: true

module Api
  module V1
    class ProfessionalsController < BaseController
      before_action :authenticate_user!
      after_action :verify_authorized

      def index
        clinic = find_clinic
        authorize clinic, :index?, policy_class: ProfessionalPolicy

        professionals = clinic.professionals.includes(:services).order(:last_name, :first_name)
        render json: {
          data: professionals.map { |prof| Catalog::ProfessionalSerializer.render(prof) }
        }, status: :ok
      end

      def create
        clinic = find_clinic
        authorize clinic, :create?, policy_class: ProfessionalPolicy

        professional = clinic.professionals.create!(professional_params)

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: clinic.organization,
          action: 'professional.created',
          outcome: 'success',
          target: professional,
          request_id: request.request_id
        )

        render json: { data: Catalog::ProfessionalSerializer.render(professional) }, status: :created
      end

      def update
        clinic = find_clinic
        professional = clinic.professionals.find_by!(public_id: params[:public_id])
        authorize professional, :update?

        professional.update!(professional_params)

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: clinic.organization,
          action: 'professional.updated',
          outcome: 'success',
          target: professional,
          request_id: request.request_id
        )

        render json: { data: Catalog::ProfessionalSerializer.render(professional.reload) }, status: :ok
      end

      def update_services
        clinic = find_clinic
        professional = clinic.professionals.find_by!(public_id: params[:public_id])
        authorize professional, :update_services?

        requested_ids = Array(params[:service_public_ids]).map { |id| id.to_s.strip }.reject(&:empty?).uniq
        clinic_services = clinic.services.where(public_id: requested_ids).to_a

        if clinic_services.size != requested_ids.size
          return render json: {
            error: {
              code: 'invalid_services',
              message: 'Todos los servicios asignados deben pertenecer a la misma clínica.'
            }
          }, status: :unprocessable_content
        end

        ActiveRecord::Base.transaction do
          professional.services = clinic_services

          AuditEvent.record!(
            actor_user: current_user,
            actor_session: current_session,
            organization: clinic.organization,
            action: 'professional.services_updated',
            outcome: 'success',
            target: professional,
            request_id: request.request_id,
            metadata: { 'assigned_count' => clinic_services.size }
          )
        end

        render json: { data: Catalog::ProfessionalSerializer.render(professional.reload) }, status: :ok
      end

      private

      def find_clinic
        organization = Organization.find_by!(public_id: params[:organization_public_id])
        organization.clinic || raise(ActiveRecord::RecordNotFound, 'Clinic not found')
      end

      def professional_params
        params.require(:professional).permit(:first_name, :last_name, :specialty, :license_number, :bio, :active)
      end
    end
  end
end
