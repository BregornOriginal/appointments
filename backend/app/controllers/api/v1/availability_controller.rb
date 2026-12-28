# frozen_string_literal: true

module Api
  module V1
    class AvailabilityController < BaseController
      def index
        slots = Availability::ListSlots.call(
          clinic: clinic,
          professional: professional,
          service: service,
          date: requested_date
        )

        render json: { data: availability_payload(slots) }, status: :ok
      end

      private

      def clinic
        @clinic ||= Clinic.published.find_by!(slug: params[:clinic_slug])
      end

      def professional
        @professional ||= clinic.professionals.active.find(params.require(:professional_id))
      end

      def service
        @service ||= clinic.services.active.find(params.require(:service_id))
      end

      def requested_date
        @requested_date ||= params.require(:date)
      end

      def availability_payload(slots)
        {
          clinic_id: clinic.id,
          timezone: clinic.timezone,
          professional_id: professional.id,
          service_id: service.id,
          duration_minutes: service.duration_minutes,
          date: requested_date,
          slots: slots
        }
      end
    end
  end
end
