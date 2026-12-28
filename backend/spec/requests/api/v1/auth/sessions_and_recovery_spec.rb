# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Phase 1.3 Sessions, Password Recovery & Self-Service Profile', type: :request do
  let!(:patient) { create(:user, :patient, email: 'dual@example.test') }
  let!(:patient_profile_base) { create(:profile, user: patient, first_name: 'Laura', last_name: 'Diaz') }
  let!(:patient_profile) { create(:patient_profile, user: patient) }
  let!(:staff) { create(:user, :clinic_staff, email: 'dual@example.test') }
  let!(:staff_profile) { create(:profile, user: staff, first_name: 'Laura', last_name: 'Staff') }

  describe 'POST /api/v1/auth/sessions, GET /api/v1/auth/session, DELETE /api/v1/auth/session' do
    it 'authenticates scoped by account_type, sets HttpOnly cookie, and revokes on logout' do
      csrf = sign_in_as(patient)

      expect(response.cookies['_appointments_sid']).to be_present
      set_cookie_header = Array(response.headers['Set-Cookie']).join("\n")
      expect(set_cookie_header).to match(/_appointments_sid=.*httponly/i)
      expect(response.parsed_body.dig('data', 'user', 'public_id')).to eq(patient.public_id)
      expect(response.parsed_body.dig('data', 'user', 'account_type')).to eq('patient')
      expect(response.parsed_body.dig('data', 'user')).not_to have_key('id')

      get '/api/v1/auth/session'
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.dig('data', 'user', 'public_id')).to eq(patient.public_id)

      delete '/api/v1/auth/session', headers: { 'X-CSRF-Token' => csrf }
      expect(response).to have_http_status(:no_content)

      get '/api/v1/auth/session'
      expect(response).to have_http_status(:unauthorized)
    end

    it 'authenticates clinic_staff independently from patient sharing the same email (BR-003)' do
      sign_in_as(staff)

      expect(response.parsed_body.dig('data', 'user', 'public_id')).to eq(staff.public_id)
      expect(response.parsed_body.dig('data', 'user', 'account_type')).to eq('clinic_staff')
    end

    it 'blocks login for unconfirmed or suspended users' do
      unconfirmed = create(:user, :patient, :unconfirmed)
      suspended = create(:user, :patient, :suspended)
      headers = csrf_headers

      post '/api/v1/auth/sessions',
           params: { session: { email: unconfirmed.email, password: 'SyntheticPass!1234', account_type: 'patient' } },
           headers: headers,
           as: :json
      expect(response).to have_http_status(:forbidden)
      expect(response.parsed_body.dig('error', 'code')).to eq('email_unverified')

      post '/api/v1/auth/sessions',
           params: { session: { email: suspended.email, password: 'SyntheticPass!1234', account_type: 'patient' } },
           headers: headers,
           as: :json
      expect(response).to have_http_status(:forbidden)
      expect(response.parsed_body.dig('error', 'code')).to eq('account_inactive')
    end

    it 'lists active sessions and allows individual and bulk revocation without cross-user access' do
      other_session, = UserSession.issue!(user: patient)
      foreign_session, = UserSession.issue!(user: staff)
      csrf = sign_in_as(patient)

      get '/api/v1/auth/sessions'
      expect(response).to have_http_status(:ok)
      session_ids = response.parsed_body.fetch('data').map { |s| s['public_id'] }
      expect(session_ids).to include(other_session.public_id)
      expect(session_ids).not_to include(foreign_session.public_id)

      # Cannot revoke another user's session
      delete "/api/v1/auth/sessions/#{foreign_session.public_id}", headers: { 'X-CSRF-Token' => csrf }
      expect(response).to have_http_status(:not_found)
      expect(foreign_session.reload).to be_active

      # Revoke own other session
      delete "/api/v1/auth/sessions/#{other_session.public_id}", headers: { 'X-CSRF-Token' => csrf }
      expect(response).to have_http_status(:no_content)
      expect(other_session.reload).not_to be_active

      # Bulk revoke other sessions keeps current session alive
      third_session, = UserSession.issue!(user: patient)
      delete '/api/v1/auth/sessions', headers: { 'X-CSRF-Token' => csrf }
      expect(response).to have_http_status(:no_content)
      expect(third_session.reload).not_to be_active

      get '/api/v1/auth/session'
      expect(response).to have_http_status(:ok)
    end
  end

  describe 'Password reset & authenticated password change (SEC-002)' do
    it 'sends reset email, updates password, and immediately revokes all active sessions' do
      existing_session, existing_raw_token = UserSession.issue!(user: patient)
      headers = csrf_headers

      post '/api/v1/auth/password_resets',
           params: { password_reset: { email: patient.email, account_type: 'patient' } },
           headers: headers,
           as: :json

      expect(response).to have_http_status(:accepted)
      expect(ActionMailer::Base.deliveries.size).to eq(1)

      mail_body = ActionMailer::Base.deliveries.last.body.decoded
      raw_token = CGI.unescape(mail_body[/token=([^\s]+)/, 1])

      put '/api/v1/auth/password_resets',
          params: {
            password_reset: {
              token: raw_token,
              password: 'NewStrongPassword!2026',
              password_confirmation: 'NewStrongPassword!2026'
            }
          },
          headers: headers,
          as: :json

      expect(response).to have_http_status(:ok)
      expect(existing_session.reload).not_to be_active
      expect(UserSession.authenticate(existing_raw_token)).to be_nil
      expect(patient.reload.valid_password?('NewStrongPassword!2026')).to be(true)
    end

    it 'rotates current session and revokes other sessions on authenticated password change' do
      other_session, = UserSession.issue!(user: patient)
      csrf = sign_in_as(patient)
      old_cookie = response.cookies['_appointments_sid']

      put '/api/v1/me/password',
          params: {
            password_change: {
              current_password: 'SyntheticPass!1234',
              password: 'RotatedPassword!2026',
              password_confirmation: 'RotatedPassword!2026'
            }
          },
          headers: { 'X-CSRF-Token' => csrf },
          as: :json

      expect(response).to have_http_status(:ok)
      expect(other_session.reload).not_to be_active
      expect(UserSession.authenticate(old_cookie)).to be_nil

      get '/api/v1/auth/session'
      expect(response).to have_http_status(:ok)
    end
  end

  describe 'Profile, legal acceptances & self-deactivation (/api/v1/me)' do
    it 'allows patient to update own profile, optional DNI, record legal acceptance, and deactivate account' do
      doc = create(:legal_document, :data_consent, version: '2.0')
      csrf = sign_in_as(patient)

      patch '/api/v1/me/profile',
            params: {
              profile: { first_name: 'Laura Sofia', phone: '+54 9 11 4444-5555' },
              patient_profile: { document_type: 'dni', document_number: '31222333', document_country: 'AR' }
            },
            headers: { 'X-CSRF-Token' => csrf },
            as: :json

      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.dig('data', 'profile', 'first_name')).to eq('Laura Sofia')
      expect(response.parsed_body.dig('data', 'patient_profile', 'document_number')).to eq('31222333')

      post '/api/v1/me/legal_acceptances',
           params: { legal_document_id: doc.id },
           headers: { 'X-CSRF-Token' => csrf },
           as: :json
      expect(response).to have_http_status(:created)

      get '/api/v1/me/legal_acceptances'
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.fetch('data').map { |a| a['legal_document_id'] }).to include(doc.id)

      post '/api/v1/me/deactivate', headers: { 'X-CSRF-Token' => csrf }
      expect(response).to have_http_status(:ok)
      expect(patient.reload).to be_deactivated

      get '/api/v1/auth/session'
      expect(response).to have_http_status(:unauthorized)
    end

    it 'forbids platform_staff self-deactivation (permissions-matrix.md)' do
      admin = create(:user, :platform_staff)
      csrf = sign_in_as(admin)

      post '/api/v1/me/deactivate', headers: { 'X-CSRF-Token' => csrf }
      expect(response).to have_http_status(:forbidden)
      expect(admin.reload).to be_active
    end
  end

  describe 'Rate limiting on login (SEC-003)' do
    it 'returns 429 Too Many Requests after exceeding login threshold' do
      headers = csrf_headers

      20.times do
        post '/api/v1/auth/sessions',
             params: { session: { email: patient.email, password: 'WrongPassword!123', account_type: 'patient' } },
             headers: headers,
             as: :json
        expect(response).to have_http_status(:unauthorized)
      end

      post '/api/v1/auth/sessions',
           params: { session: { email: patient.email, password: 'WrongPassword!123', account_type: 'patient' } },
           headers: headers,
           as: :json
      expect(response).to have_http_status(:too_many_requests)
      expect(response.parsed_body.dig('error', 'code')).to eq('rate_limited')
    end
  end
end
