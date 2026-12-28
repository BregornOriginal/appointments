# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Phase 1.2 Registration & Email Confirmation', type: :request do
  let!(:terms) { create(:legal_document, document_type: 'terms_of_service', version: '1.0', locale: 'es-AR') }
  let!(:privacy) { create(:legal_document, :privacy_notice, version: '1.0', locale: 'es-AR') }
  let!(:consent) { create(:legal_document, :data_consent, version: '1.0', locale: 'es-AR') }

  describe 'GET /api/v1/legal_documents/current' do
    it 'returns currently published and effective legal documents' do
      create(:legal_document, :draft, document_type: 'terms_of_service', version: '2.0', locale: 'es-AR')

      get '/api/v1/legal_documents/current', params: { locale: 'es-AR' }

      expect(response).to have_http_status(:ok)
      ids = response.parsed_body.fetch('data').map { |d| d['id'] }
      expect(ids).to contain_exactly(terms.id, privacy.id, consent.id)
    end
  end

  describe 'CSRF protection on mutating endpoints' do
    it 'rejects POST /api/v1/auth/registrations without a valid CSRF token' do
      post '/api/v1/auth/registrations',
           params: { registration: { account_type: 'patient', email: 'nocsrf@example.test' } },
           as: :json

      expect(response).to have_http_status(:forbidden)
      expect(response.parsed_body.dig('error', 'code')).to eq('csrf_invalid')
    end
  end

  describe 'POST /api/v1/auth/registrations' do
    it 'registers an adult patient, records legal acceptances, sends confirmation email, and allows confirmation' do
      headers = csrf_headers

      post '/api/v1/auth/registrations',
           params: {
             registration: {
               account_type: 'patient',
               email: '  New.Patient@Example.TEST  ',
               password: 'ValidPassword!2026',
               password_confirmation: 'ValidPassword!2026',
               first_name: 'Camila',
               last_name: 'Fernandez',
               phone: '+54 9 11 5555-1234',
               birth_date: '1992-07-10',
               legal_document_ids: [terms.id, privacy.id, consent.id]
             }
           },
           headers: headers,
           as: :json

      expect(response).to have_http_status(:accepted)
      expect(ActionMailer::Base.deliveries.size).to eq(1)

      user = User.find_by!(email: 'new.patient@example.test', account_type: 'patient')
      expect(user).to be_pending_verification
      expect(user.profile.first_name).to eq('Camila')
      expect(user.patient_profile.birth_date).to eq(Date.new(1992, 7, 10))
      expect(user.user_legal_acceptances.count).to eq(3)

      # Extract verification token from email body
      mail_body = ActionMailer::Base.deliveries.last.body.decoded
      raw_token = CGI.unescape(mail_body[/token=([^\s]+)/, 1])

      post '/api/v1/auth/confirmations',
           params: { token: raw_token },
           headers: headers,
           as: :json

      expect(response).to have_http_status(:ok)
      expect(user.reload).to be_confirmed
    end

    it 'registers a clinic_staff account sharing an email with an existing patient (BR-002)' do
      create(:user, :patient, email: 'shared@example.test')

      post '/api/v1/auth/registrations',
           params: {
             registration: {
               account_type: 'clinic_staff',
               email: 'shared@example.test',
               password: 'ValidPassword!2026',
               password_confirmation: 'ValidPassword!2026',
               first_name: 'Martin',
               last_name: 'Lopez',
               legal_document_ids: [terms.id, privacy.id]
             }
           },
           headers: csrf_headers,
           as: :json

      expect(response).to have_http_status(:accepted)
      expect(User.where(email: 'shared@example.test').pluck(:account_type)).to contain_exactly('patient', 'clinic_staff')
      expect(ActionMailer::Base.deliveries.size).to eq(1)
    end

    it 'rejects underage patients (< 18) with 422 (BR-004)' do
      post '/api/v1/auth/registrations',
           params: {
             registration: {
               account_type: 'patient',
               email: 'minor@example.test',
               password: 'ValidPassword!2026',
               password_confirmation: 'ValidPassword!2026',
               first_name: 'Minor',
               last_name: 'User',
               birth_date: (Date.current - 17.years).iso8601,
               legal_document_ids: [terms.id, privacy.id]
             }
           },
           headers: csrf_headers,
           as: :json

      expect(response).to have_http_status(:unprocessable_entity)
      expect(response.parsed_body.dig('error', 'details', 'birth_date')).to be_present
      expect(User.exists?(email: 'minor@example.test')).to be(false)
    end

    it 'blocks public platform_staff registration (BR-030)' do
      post '/api/v1/auth/registrations',
           params: {
             registration: {
               account_type: 'platform_staff',
               email: 'rogue-admin@example.test',
               password: 'ValidPassword!2026',
               password_confirmation: 'ValidPassword!2026',
               first_name: 'Rogue',
               last_name: 'Admin',
               legal_document_ids: [terms.id, privacy.id]
             }
           },
           headers: csrf_headers,
           as: :json

      expect(response).to have_http_status(:unprocessable_entity)
      expect(User.exists?(email: 'rogue-admin@example.test')).to be(false)
    end

    it 'rejects registration missing required legal documents' do
      post '/api/v1/auth/registrations',
           params: {
             registration: {
               account_type: 'clinic_staff',
               email: 'nolegal@example.test',
               password: 'ValidPassword!2026',
               password_confirmation: 'ValidPassword!2026',
               first_name: 'Ana',
               last_name: 'Rios',
               legal_document_ids: [terms.id]
             }
           },
           headers: csrf_headers,
           as: :json

      expect(response).to have_http_status(:unprocessable_entity)
      expect(response.parsed_body.dig('error', 'details', 'legal_document_ids')).to be_present
    end

    it 'returns generic accepted response without leaking duplicate or platform_staff emails (SEC-003)' do
      create(:user, :platform_staff, email: 'reserved@example.test')

      post '/api/v1/auth/registrations',
           params: {
             registration: {
               account_type: 'patient',
               email: 'reserved@example.test',
               password: 'ValidPassword!2026',
               password_confirmation: 'ValidPassword!2026',
               first_name: 'Test',
               last_name: 'User',
               birth_date: '1990-01-01',
               legal_document_ids: [terms.id, privacy.id]
             }
           },
           headers: csrf_headers,
           as: :json

      expect(response).to have_http_status(:accepted)
      expect(ActionMailer::Base.deliveries).to be_empty
      expect(User.where(email: 'reserved@example.test').count).to eq(1)
    end
  end

  describe 'POST /api/v1/auth/confirmations & resend' do
    it 'rejects invalid or expired confirmation tokens' do
      user = create(:user, :patient, :unconfirmed)
      raw_token = user.issue_confirmation_token!
      user.update_column(:confirmation_sent_at, 25.hours.ago) # rubocop:disable Rails/SkipsModelValidations

      post '/api/v1/auth/confirmations',
           params: { token: raw_token },
           headers: csrf_headers,
           as: :json

      expect(response).to have_http_status(:unprocessable_entity)
      expect(user.reload).not_to be_confirmed
    end

    it 'returns generic accepted on resend even for unknown emails and resends for pending accounts' do
      pending_user = create(:user, :patient, :unconfirmed, email: 'pending@example.test')
      headers = csrf_headers

      post '/api/v1/auth/confirmations/resend',
           params: { email: 'nonexistent@example.test', account_type: 'patient' },
           headers: headers,
           as: :json
      expect(response).to have_http_status(:accepted)
      expect(ActionMailer::Base.deliveries).to be_empty

      post '/api/v1/auth/confirmations/resend',
           params: { email: pending_user.email, account_type: 'patient' },
           headers: headers,
           as: :json
      expect(response).to have_http_status(:accepted)
      expect(ActionMailer::Base.deliveries.size).to eq(1)
    end
  end
end
