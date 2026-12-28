# frozen_string_literal: true

module Api
  module V1
    class ProfessionalTimeOffsController < BaseController
      ISO_TIMESTAMP_WITH_OFFSET = /\A\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:?\d{2})\z/i

      before_action :authenticate_user!
      after_action :verify_authorized

      def index
        organization = find_organization
        authorize organization, :index?, policy_class: ProfessionalTimeOffPolicy
        professional = find_professional(organization)

        scope = professional.professional_time_offs.order(starts_at: :asc)
        render json: {
          data: scope.map { |to| Scheduling::ScheduleSerializer.render_time_off(to) }
        }, status: :ok
      end

      def create
        organization = find_organization
        authorize organization, :create?, policy_class: ProfessionalTimeOffPolicy
        professional = find_professional(organization)

        starts_at, ends_at = resolve_time_off_bounds(professional.clinic)
        time_off = professional.professional_time_offs.create!(
          starts_at: starts_at,
          ends_at: ends_at,
          reason: time_off_params[:reason]
        )

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'professional_time_off.created',
          outcome: 'success',
          target: time_off,
          request_id: request.request_id
        )

        render json: { data: Scheduling::ScheduleSerializer.render_time_off(time_off) }, status: :created
      end

      def destroy
        organization = find_organization
        authorize organization, :destroy?, policy_class: ProfessionalTimeOffPolicy
        professional = find_professional(organization)
        time_off = professional.professional_time_offs.find_by!(public_id: params[:public_id].to_s)

        time_off_id = time_off.id
        time_off.destroy!

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'professional_time_off.deleted',
          outcome: 'success',
          target_type: 'ProfessionalTimeOff',
          target_id: time_off_id,
          request_id: request.request_id
        )

        head :no_content
      end

      private

      def find_organization
        Organization.find_by!(public_id: params[:organization_public_id].to_s)
      end

      def find_professional(organization)
        clinic = organization.clinic || raise(ActiveRecord::RecordNotFound, 'Clinic not found')
        clinic.professionals.find_by!(public_id: params[:professional_public_id].to_s)
      end

      def time_off_params
        params.require(:time_off).permit(
          :starts_at,
          :ends_at,
          :start_date,
          :end_date,
          :start_time,
          :end_time,
          :all_day,
          :reason
        )
      end

      def resolve_time_off_bounds(clinic)
        permitted = time_off_params
        if permitted[:starts_at].present? || permitted[:ends_at].present?
          starts_raw = permitted[:starts_at].to_s.strip
          ends_raw = permitted[:ends_at].to_s.strip
          unless starts_raw.match?(ISO_TIMESTAMP_WITH_OFFSET) && ends_raw.match?(ISO_TIMESTAMP_WITH_OFFSET)
            raise ArgumentError, 'starts_at and ends_at must be ISO-8601 timestamps with explicit timezone offset'
          end

          return [Time.iso8601(starts_raw).utc, Time.iso8601(ends_raw).utc]
        end

        tzinfo = Availability::TimezoneWindow.tzinfo_for(clinic.timezone)
        start_date_raw = permitted[:start_date].to_s.strip
        raise ArgumentError, 'start_date is required' if start_date_raw.empty?

        start_date = Date.iso8601(start_date_raw)
        end_date = Date.iso8601((permitted[:end_date].presence || start_date).to_s)
        all_day = ActiveModel::Type::Boolean.new.cast(permitted[:all_day])

        if all_day
          start_utc = Availability::TimezoneWindow.local_seconds_to_utc(tzinfo, start_date, 0)
          end_utc = Availability::TimezoneWindow.local_seconds_to_utc(tzinfo, end_date, 86_400)
          return [start_utc, end_utc]
        end

        start_sec = LocalWallTimeType.to_seconds(permitted[:start_time])
        end_sec = LocalWallTimeType.to_seconds(permitted[:end_time])
        raise ArgumentError, 'start_time and end_time are required for partial-day time-offs' unless start_sec && end_sec

        start_utc = Availability::TimezoneWindow.local_seconds_to_utc(tzinfo, start_date, start_sec)
        end_utc = Availability::TimezoneWindow.local_seconds_to_utc(tzinfo, end_date, end_sec)
        [start_utc, end_utc]
      end
    end
  end
end
