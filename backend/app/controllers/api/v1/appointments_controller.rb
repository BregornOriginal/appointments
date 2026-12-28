# frozen_string_literal: true

module Api
  module V1
    class AppointmentsController < BaseController
      before_action :require_patient!

      def index
        appointments = current_user.appointments.includes(:clinic).order(:starts_at)
        render json: { data: appointments.map { |a| AppointmentSerializer.render(a) } }, status: :ok
      end

      def create
        permitted = appointment_params
        clinic = Clinic.published.find(permitted[:clinic_id])

        appointment = Appointments::Book.call(
          patient: current_user,
          clinic: clinic,
          professional_id: permitted[:professional_id],
          service_id: permitted[:service_id],
          starts_at: permitted[:starts_at]
        )

        render json: { data: AppointmentSerializer.render(appointment) }, status: :created
      end

      private

      # patient_id is intentionally excluded; patient identity always comes from current_user.
      def appointment_params
        params.require(:appointment).permit(:clinic_id, :professional_id, :service_id, :starts_at)
      end
    end
  end
end
