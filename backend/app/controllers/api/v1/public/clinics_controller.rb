# frozen_string_literal: true

module Api
  module V1
    module Public
      class ClinicsController < BaseController
        def index
          scope = Clinic.publicly_visible.order(:name)

          if params[:q].present?
            pattern = "%#{ActiveRecord::Base.sanitize_sql_like(params[:q].to_s.strip)}%"
            scope = scope.where('clinics.name ILIKE ? OR clinics.city ILIKE ? OR clinics.province ILIKE ?', pattern, pattern, pattern)
          end

          render json: {
            data: scope.map { |clinic| Catalog::ClinicSerializer.render_public_summary(clinic) }
          }, status: :ok
        end

        def show
          clinic = Clinic.publicly_visible.find_by!(slug: params[:slug].to_s.strip.downcase)
          render json: { data: Catalog::ClinicSerializer.render_public_detail(clinic) }, status: :ok
        end
      end
    end
  end
end
