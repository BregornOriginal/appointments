# frozen_string_literal: true

module Api
  module V1
    class AvailabilityController < BaseController
      def index
        clinic = Clinic.published.find_by!(slug: params[:clinic_slug])
        professional = clinic.professionals.active.find(params.require(:professional_id))
        service = clinic.services.active.find(params.require(:service_id))
        date = params.require(:date)

        slots = Availability::ListSlots.call(
          clinic: clinic,
          professional: professional,
          service: service,
          date: date
        )

        render json: {
          data: {
            clinic_id: clinic.id,
            timezone: clinic.timezone,
            professional_id: professional.id,
            service_id: service.id,
            duration_minutes: service.duration_minutes,
            date: date,
            slots: slots
          }
        }, status: :ok
      end
    end
  end
end
