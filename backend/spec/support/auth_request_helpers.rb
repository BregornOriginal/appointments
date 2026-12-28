# frozen_string_literal: true

module AuthRequestHelpers
  def fetch_csrf_token
    get '/api/v1/auth/csrf'
    response.parsed_body.dig('data', 'csrf_token')
  end

  def csrf_headers(token = nil)
    { 'X-CSRF-Token' => (token || fetch_csrf_token) }
  end

  def sign_in_as(user, password: 'SyntheticPass!1234')
    token = fetch_csrf_token
    post '/api/v1/auth/sessions',
         params: {
           session: {
             email: user.email,
             password: password,
             account_type: user.account_type
           }
         },
         headers: { 'X-CSRF-Token' => token },
         as: :json

    expect(response).to have_http_status(:ok)
    response.parsed_body.dig('data', 'csrf_token')
  end
end
