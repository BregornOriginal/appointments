# frozen_string_literal: true

require 'securerandom'

module Api
  module V1
    class BaseController < ApplicationController
      include ActionController::Cookies
      include Pundit::Authorization

      SESSION_COOKIE_NAME = '_appointments_sid'
      CSRF_COOKIE_NAME = '_appointments_csrf'
      CSRF_HEADER_NAME = 'X-CSRF-Token'
      MUTATING_METHODS = %w[POST PUT PATCH DELETE].freeze

      before_action :verify_csrf_token!, if: :csrf_protected_request?

      rescue_from ActiveRecord::RecordNotFound, with: :render_not_found
      rescue_from ActiveRecord::RecordInvalid, with: :render_unprocessable_entity
      rescue_from ActionController::ParameterMissing, with: :render_bad_request
      rescue_from ArgumentError, with: :render_bad_request
      rescue_from Date::Error, with: :render_bad_request
      rescue_from Pundit::NotAuthorizedError, with: :render_forbidden
      rescue_from Scheduling::ScheduleOverlapError, with: :render_schedule_overlap

      private

      def current_session
        return @current_session if defined?(@current_session)

        @current_session = UserSession.authenticate(cookies[SESSION_COOKIE_NAME])
      end

      def current_user
        current_session&.user
      end

      def authenticate_user!
        return if current_user.present?

        render json: {
          error: {
            code: 'unauthorized',
            message: 'Authentication is required.'
          }
        }, status: :unauthorized
      end

      def set_session_cookie!(raw_token, expires_at:)
        cookies[SESSION_COOKIE_NAME] = {
          value: raw_token,
          httponly: true,
          same_site: :lax,
          secure: secure_cookie?,
          path: '/',
          expires: expires_at
        }
      end

      def clear_session_cookie!
        cookies.delete(SESSION_COOKIE_NAME, path: '/')
      end

      def issue_csrf_cookie!
        token = SecureRandom.urlsafe_base64(32)
        cookies[CSRF_COOKIE_NAME] = {
          value: token,
          httponly: false,
          same_site: :lax,
          secure: secure_cookie?,
          path: '/'
        }
        token
      end

      def ensure_csrf_cookie!
        cookies[CSRF_COOKIE_NAME].presence || issue_csrf_cookie!
      end

      def secure_cookie?
        Rails.env.production? || Rails.env.staging?
      end

      def csrf_protected_request?
        MUTATING_METHODS.include?(request.request_method)
      end

      def verify_csrf_token!
        cookie_token = cookies[CSRF_COOKIE_NAME].to_s
        header_token = request.headers[CSRF_HEADER_NAME].to_s

        valid = cookie_token.present? &&
                header_token.present? &&
                cookie_token.bytesize == header_token.bytesize &&
                ActiveSupport::SecurityUtils.secure_compare(cookie_token, header_token)

        return if valid

        render json: {
          error: {
            code: 'csrf_invalid',
            message: 'Invalid or missing CSRF token.'
          }
        }, status: :forbidden
      end

      def render_not_found(_error)
        render json: {
          error: {
            code: 'not_found',
            message: 'Resource not found.'
          }
        }, status: :not_found
      end

      def render_forbidden(_error = nil)
        render json: {
          error: {
            code: 'forbidden',
            message: 'You are not authorized to perform this action.'
          }
        }, status: :forbidden
      end

      def render_bad_request(error)
        render json: {
          error: {
            code: 'bad_request',
            message: error.message
          }
        }, status: :bad_request
      end

      def render_unprocessable_entity(error)
        render json: {
          error: {
            code: 'validation_error',
            message: 'Validation failed.',
            details: error.record.errors.messages
          }
        }, status: :unprocessable_content
      end

      def render_schedule_overlap(error)
        render json: {
          error: {
            code: 'schedule_overlap',
            message: error.message
          }
        }, status: :conflict
      end

      def render_too_many_requests
        render json: {
          error: {
            code: 'rate_limited',
            message: 'Too many requests. Please try again later.'
          }
        }, status: :too_many_requests
      end
    end
  end
end
