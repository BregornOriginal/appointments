# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Phase 2 & 3 Clinics, Professionals, Services & Public Visibility API', type: :request do
  let!(:org) { create(:organization, :approved) }
  let!(:other_org) { create(:organization, :approved) }
  let!(:owner) { create(:user, :clinic_staff, email: 'clinic-owner@example.test') }
  let!(:secretary) { create(:user, :clinic_staff, email: 'clinic-sec@example.test') }
  let!(:other_owner) { create(:user, :clinic_staff, email: 'other-owner@example.test') }
  let!(:patient) { create(:user, :patient, email: 'clinic-patient@example.test') }

  before do
    create(:organization_membership, organization: org, user: owner, role: 'owner')
    create(:organization_membership, :secretary, organization: org, user: secretary)
    create(:organization_membership, organization: other_org, user: other_owner, role: 'owner')
  end

  describe 'Clinic configuration, publication & public visibility (Phase 2)' do
    it 'lets owner configure, publish/unpublish clinic, enforces secretary restrictions, and exposes public view' do
      owner_csrf = sign_in_as(owner)

      # Owner creates clinic (initially unpublished)
      post "/api/v1/organizations/#{org.public_id}/clinic",
           params: {
             clinic: {
               name: 'Kineo Palermo',
               slug: 'kineo-palermo',
               description: 'Rehabilitacion integral.',
               address_line: 'Av. Coronel Diaz 1800',
               city: 'Buenos Aires',
               province: 'CABA',
               phone: '+54 11 4555-8888',
               timezone: 'America/Argentina/Buenos_Aires',
               confirmation_mode: 'automatic'
             }
           },
           headers: { 'X-CSRF-Token' => owner_csrf },
           as: :json
      expect(response).to have_http_status(:created)
      expect(response.parsed_body.dig('data', 'published')).to be(false)

      # Second clinic in same org blocked (MVP max 1)
      post "/api/v1/organizations/#{org.public_id}/clinic",
           params: { clinic: { name: 'Sucursal 2', slug: 'sucursal-2' } },
           headers: { 'X-CSRF-Token' => owner_csrf },
           as: :json
      expect(response).to have_http_status(:conflict)

      # Unpublished clinic is NOT visible publicly
      get '/api/v1/public/clinics'
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.fetch('data')).to be_empty

      get '/api/v1/public/clinics/kineo-palermo'
      expect(response).to have_http_status(:not_found)

      # Secretary can view clinic but cannot edit or publish it
      sec_csrf = sign_in_as(secretary)
      get "/api/v1/organizations/#{org.public_id}/clinic"
      expect(response).to have_http_status(:ok)

      post "/api/v1/organizations/#{org.public_id}/clinic/publish",
           headers: { 'X-CSRF-Token' => sec_csrf }
      expect(response).to have_http_status(:forbidden)

      # Owner publishes clinic -> becomes publicly visible
      owner_csrf = sign_in_as(owner)
      post "/api/v1/organizations/#{org.public_id}/clinic/publish",
           headers: { 'X-CSRF-Token' => owner_csrf }
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.dig('data', 'published')).to be(true)

      get '/api/v1/public/clinics', params: { q: 'Palermo' }
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.fetch('data').map { |c| c['slug'] }).to eq(['kineo-palermo'])

      # Unpublish hides clinic again
      post "/api/v1/organizations/#{org.public_id}/clinic/unpublish",
           headers: { 'X-CSRF-Token' => owner_csrf }
      expect(response).to have_http_status(:ok)

      get '/api/v1/public/clinics/kineo-palermo'
      expect(response).to have_http_status(:not_found)
    end
  end

  describe 'Professionals, Services & Associations (Phase 3)' do
    let!(:clinic) { create(:clinic, :published, organization: org, slug: 'rehab-norte') }
    let!(:other_clinic) { create(:clinic, :published, organization: other_org, slug: 'rehab-oeste') }
    let!(:foreign_service) { create(:service, clinic: other_clinic, name: 'Foreign Service') }

    it 'lets secretary and owner manage professionals, services, and associations while blocking cross-tenant access' do
      # Secretary (operational member of approved org) creates service & professional and links them
      sec_csrf = sign_in_as(secretary)

      post "/api/v1/organizations/#{org.public_id}/clinic/services",
           params: {
             service: {
               name: 'Kinesiologia Deportiva',
               description: 'Recuperacion funcional.',
               duration_minutes: 45,
               price_cents: 2_500_000,
               currency: 'ARS'
             }
           },
           headers: { 'X-CSRF-Token' => sec_csrf },
           as: :json
      expect(response).to have_http_status(:created)
      service_public_id = response.parsed_body.dig('data', 'public_id')

      post "/api/v1/organizations/#{org.public_id}/clinic/professionals",
           params: {
             professional: {
               first_name: 'Julieta',
               last_name: 'Ramos',
               specialty: 'Kinesiologia Deportiva',
               license_number: 'MN-44210',
               bio: '10 años de experiencia.'
             }
           },
           headers: { 'X-CSRF-Token' => sec_csrf },
           as: :json
      expect(response).to have_http_status(:created)
      prof_public_id = response.parsed_body.dig('data', 'public_id')

      # Reject assigning a service from another clinic
      put "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof_public_id}/services",
          params: { service_public_ids: [foreign_service.public_id] },
          headers: { 'X-CSRF-Token' => sec_csrf },
          as: :json
      expect(response).to have_http_status(:unprocessable_content)

      # Assign same-clinic service succeeds
      put "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof_public_id}/services",
          params: { service_public_ids: [service_public_id] },
          headers: { 'X-CSRF-Token' => sec_csrf },
          as: :json
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.dig('data', 'service_public_ids')).to eq([service_public_id])

      # Public clinic detail reflects active professionals, services & linkage
      get '/api/v1/public/clinics/rehab-norte'
      expect(response).to have_http_status(:ok)
      body = response.parsed_body.fetch('data')
      expect(body['professionals'].first['full_name']).to eq('Julieta Ramos')
      expect(body['professionals'].first['service_public_ids']).to eq([service_public_id])
      expect(body['services'].first['name']).to eq('Kinesiologia Deportiva')

      # Cross-tenant owner and patient are forbidden
      other_csrf = sign_in_as(other_owner)
      post "/api/v1/organizations/#{org.public_id}/clinic/services",
           params: { service: { name: 'Intrusion', duration_minutes: 30, price_cents: 100 } },
           headers: { 'X-CSRF-Token' => other_csrf },
           as: :json
      expect(response).to have_http_status(:forbidden)

      sign_in_as(patient)
      get "/api/v1/organizations/#{org.public_id}/clinic/professionals"
      expect(response).to have_http_status(:forbidden)
    end
  end
end
