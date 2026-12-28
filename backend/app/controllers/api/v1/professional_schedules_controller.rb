# frozen_string_literal: true

module Api
  module V1
    class ProfessionalSchedulesController < BaseController
      before_action :authenticate_user!
      after_action :verify_authorized

      def index
        organization = find_organization
        authorize organization, :index?, policy_class: ProfessionalSchedulePolicy
        professional = find_professional(organization)

        schedules = professional.professional_schedules.order(:day_of_week, :start_time)
        render json: {
          data: schedules.map { |s| Scheduling::ScheduleSerializer.render_schedule(s) }
        }, status: :ok
      end

      def create
        organization = find_organization
        authorize organization, :create?, policy_class: ProfessionalSchedulePolicy
        professional = find_professional(organization)

        permitted = schedule_params
        split_overnight = permitted.key?(:split_overnight) ? ActiveModel::Type::Boolean.new.cast(permitted[:split_overnight]) : true
        active_val = permitted.key?(:active) ? ActiveModel::Type::Boolean.new.cast(permitted[:active]) : true

        created = Scheduling::CreateSchedule.call(
          professional: professional,
          day_of_week: permitted[:day_of_week],
          start_time: permitted[:start_time],
          end_time: permitted[:end_time],
          active: active_val,
          split_overnight: split_overnight
        )

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'professional_schedule.created',
          outcome: 'success',
          target: created.first,
          request_id: request.request_id,
          metadata: { 'split_count' => created.size }
        )

        render json: {
          data: created.map { |s| Scheduling::ScheduleSerializer.render_schedule(s) }
        }, status: :created
      end

      def update
        organization = find_organization
        authorize organization, :update?, policy_class: ProfessionalSchedulePolicy
        professional = find_professional(organization)
        schedule = professional.professional_schedules.find_by!(public_id: params[:public_id].to_s)

        begin
          schedule.update!(schedule_update_params)
        rescue ActiveRecord::StatementInvalid => e
          if e.cause.is_a?(PG::ExclusionViolation) || e.message.include?('professional_schedules_no_overlap')
            raise Scheduling::ScheduleOverlapError, 'El horario se solapa con otro bloque activo del profesional.'
          end

          raise
        end

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'professional_schedule.updated',
          outcome: 'success',
          target: schedule,
          request_id: request.request_id
        )

        render json: { data: Scheduling::ScheduleSerializer.render_schedule(schedule.reload) }, status: :ok
      end

      def destroy
        organization = find_organization
        authorize organization, :destroy?, policy_class: ProfessionalSchedulePolicy
        professional = find_professional(organization)
        schedule = professional.professional_schedules.find_by!(public_id: params[:public_id].to_s)

        schedule_id = schedule.id
        schedule.destroy!

        AuditEvent.record!(
          actor_user: current_user,
          actor_session: current_session,
          organization: organization,
          action: 'professional_schedule.deleted',
          outcome: 'success',
          target_type: 'ProfessionalSchedule',
          target_id: schedule_id,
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

      def schedule_params
        params.require(:schedule).permit(:day_of_week, :start_time, :end_time, :active, :split_overnight)
      end

      def schedule_update_params
        params.require(:schedule).permit(:day_of_week, :start_time, :end_time, :active)
      end
    end
  end
end
