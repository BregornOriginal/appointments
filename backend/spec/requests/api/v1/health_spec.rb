# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'GET /api/v1/health', type: :request do
  it 'returns HTTP 200 with ok status' do
    get '/api/v1/health'

    expect(response).to have_http_status(:ok)
    expect(response.parsed_body).to eq('status' => 'ok')
  end
end
