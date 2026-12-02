# frozen_string_literal: true

module Api
  module V1
    class BaseController < ApplicationController
      rescue_from ActiveRecord::RecordNotFound, with: :render_not_found
      rescue_from ActiveRecord::RecordInvalid, with: :render_unprocessable_entity
      rescue_from ActionController::ParameterMissing, with: :render_bad_request
      rescue_from ArgumentError, with: :render_bad_request
      rescue_from Appointments::SlotUnavailableError, with: :render_slot_unavailable

      private

      def current_user
        return @current_user if defined?(@current_user)

        token = extract_bearer_token
        @current_user = Auth::TokenService.verify(token)
      end

      def authenticate_user!
        return if current_user.present?

        render json: {
          error: {
            code: "unauthorized",
            message: "Authentication is required."
          }
        }, status: :unauthorized
      end

      def require_patient!
        authenticate_user!
        return if performed? || current_user.patient?

        render json: {
          error: {
            code: "forbidden",
            message: "Patient role is required."
          }
        }, status: :forbidden
      end

      def extract_bearer_token
        header = request.headers["Authorization"].to_s
        return nil unless header.start_with?("Bearer ")

        header.delete_prefix("Bearer ").strip
      end

      def render_not_found(_error)
        render json: {
          error: {
            code: "not_found",
            message: "Resource not found."
          }
        }, status: :not_found
      end

      def render_bad_request(error)
        render json: {
          error: {
            code: "bad_request",
            message: error.message
          }
        }, status: :bad_request
      end

      def render_unprocessable_entity(error)
        render json: {
          error: {
            code: "validation_error",
            message: "Validation failed.",
            details: error.record.errors.messages
          }
        }, status: :unprocessable_entity
      end

      def render_slot_unavailable(error)
        render json: error.to_error_payload, status: :conflict
      end
    end
  end
end
