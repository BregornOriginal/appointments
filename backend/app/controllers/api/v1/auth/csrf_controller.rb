# frozen_string_literal: true

module Api
  module V1
    module Auth
      class CsrfController < BaseController
        def show
          token = ensure_csrf_cookie!
          render json: { data: { csrf_token: token } }, status: :ok
        end
      end
    end
  end
end
