# frozen_string_literal: true

module Api
  module V1
    class ClinicsController < BaseController
      def index
        clinics = Clinic.published.order(:name)
        render json: { data: clinics.map { |c| ClinicSerializer.summary(c) } }, status: :ok
      end

      # High-Level Goal: validar que solo se muestren las clínicas publicadas
      def show
        clinic = Clinic.published.find_by!(slug: params[:slug])
        render json: { data: ClinicSerializer.detail(clinic) }, status: :ok
      end
    end
  end
end
