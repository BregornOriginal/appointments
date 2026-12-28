# frozen_string_literal: true

module Api
  module V1
    module Public
      class AvailabilityController < BaseController
        def index
          clinic = Clinic.publicly_visible.find_by!(slug: params[:clinic_slug].to_s.strip.downcase)
          prof_id = require_scalar_param(:professional_public_id)
          service_id = require_scalar_param(:service_public_id)
          date = require_scalar_param(:date)

          professional = clinic.professionals.active.find_by!(public_id: prof_id)
          service = clinic.services.active.find_by!(public_id: service_id)

          result = Availability::ListSlots.call(
            clinic: clinic,
            professional: professional,
            service: service,
            date: date,
            enforce_horizon: true,
            filter_past: true
          )

          render json: { data: result }, status: :ok
        end

        private

        def require_scalar_param(key)
          value = params.require(key)
          raise ArgumentError, "#{key} must be a string" unless value.is_a?(String)

          value.strip
        end
      end
    end
  end
end
