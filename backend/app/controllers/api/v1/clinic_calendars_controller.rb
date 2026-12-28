# frozen_string_literal: true

module Api
  module V1
    class ClinicCalendarsController < BaseController
      before_action :authenticate_user!
      after_action :verify_authorized

      def show
        organization = Organization.find_by!(public_id: params[:organization_public_id].to_s)
        authorize organization, :show?, policy_class: ClinicCalendarPolicy

        clinic = organization.clinic || raise(ActiveRecord::RecordNotFound, 'Clinic not found')
        tzinfo = Availability::TimezoneWindow.tzinfo_for(clinic.timezone)
        today_local = tzinfo.utc_to_local(Time.current.utc).to_date
        start_date = params[:start_date].presence || today_local.iso8601
        end_date = params[:end_date].presence || (Date.iso8601(start_date.to_s) + 6.days).iso8601
        prof_id = params[:professional_public_id]
        raise ArgumentError, 'Invalid professional_public_id' if prof_id.present? && !prof_id.is_a?(String)

        calendar = Availability::BuildClinicCalendar.call(
          clinic: clinic,
          start_date: start_date,
          end_date: end_date,
          professional_public_id: prof_id
        )

        render json: { data: calendar }, status: :ok
      end
    end
  end
end
