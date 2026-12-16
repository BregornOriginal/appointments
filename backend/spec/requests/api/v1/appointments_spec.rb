# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Api::V1::Appointments', type: :request do
  let(:admin) do
    User.create!(email: 'admin3@clinic.test', password: 'password123', full_name: 'Admin', role: 'clinic_admin')
  end
  let(:patient) do
    User.create!(email: 'patient3@test.com', password: 'password123', full_name: 'Patient A', role: 'patient')
  end
  let(:other_patient) do
    User.create!(email: 'patient4@test.com', password: 'password123', full_name: 'Patient B', role: 'patient')
  end
  let(:clinic) do
    Clinic.create!(admin_user: admin, name: 'South Clinic', slug: 'south-clinic',
                   timezone: 'America/Argentina/Buenos_Aires', status: 'published')
  end
  let(:professional) { Professional.create!(clinic: clinic, full_name: 'Dr. Sofia') }
  let(:service) { Service.create!(clinic: clinic, name: 'Visit', duration_minutes: 30, price_cents: 12_000) }
  let(:auth_headers) { { 'Authorization' => "Bearer #{Auth::TokenService.issue(patient)}" } }

  before do
    ProfessionalService.create!(professional: professional, service: service)
  end

  describe 'POST /api/v1/appointments' do
    it 'ignores client patient_id and derives patient identity from authenticated user' do
      post '/api/v1/appointments',
           params: {
             appointment: {
               clinic_id: clinic.id,
               patient_id: other_patient.id,
               professional_id: professional.id,
               service_id: service.id,
               starts_at: '2026-12-10T12:00:00Z'
             }
           },
           headers: auth_headers,
           as: :json

      expect(response).to have_http_status(:created)
      body = JSON.parse(response.body)
      expect(body.dig('data', 'patient_id')).to eq(patient.id)
      expect(body.dig('data', 'status')).to eq('confirmed')
    end

    it 'returns HTTP 409 with a stable slot_unavailable payload on booking conflict' do
      Appointment.create!(
        clinic: clinic,
        patient: other_patient,
        professional: professional,
        service: service,
        starts_at: Time.iso8601('2026-12-10T12:00:00Z')
      )

      post '/api/v1/appointments',
           params: {
             appointment: {
               clinic_id: clinic.id,
               professional_id: professional.id,
               service_id: service.id,
               starts_at: '2026-12-10T12:15:00Z'
             }
           },
           headers: auth_headers,
           as: :json

      expect(response).to have_http_status(:conflict)
      body = JSON.parse(response.body)
      expect(body.dig('error', 'code')).to eq('slot_unavailable')
      expect(body.dig('error', 'details', 'professional_id')).to eq(professional.id)
    end

    it 'returns 401 without authentication and 403 for clinic_admin role' do
      post '/api/v1/appointments', params: { appointment: { clinic_id: clinic.id } }, as: :json
      expect(response).to have_http_status(:unauthorized)

      admin_headers = { 'Authorization' => "Bearer #{Auth::TokenService.issue(admin)}" }
      post '/api/v1/appointments', params: { appointment: { clinic_id: clinic.id } }, headers: admin_headers, as: :json
      expect(response).to have_http_status(:forbidden)
    end
  end

  describe 'GET /api/v1/appointments' do
    it "returns only the authenticated patient's appointments" do
      own = Appointment.create!(
        clinic: clinic,
        patient: patient,
        professional: professional,
        service: service,
        starts_at: Time.iso8601('2026-12-10T12:00:00Z')
      )
      Appointment.create!(
        clinic: clinic,
        patient: other_patient,
        professional: professional,
        service: service,
        starts_at: Time.iso8601('2026-12-10T13:00:00Z')
      )

      get '/api/v1/appointments', headers: auth_headers
      expect(response).to have_http_status(:ok)
      ids = JSON.parse(response.body).fetch('data').map { |item| item['id'] }
      expect(ids).to eq([own.id])
    end
  end
end
