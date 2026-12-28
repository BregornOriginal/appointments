# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Phase 1.4 & 1.5 Organizations, Invitations, Pundit AuthZ & Admin', type: :request do
  let!(:owner) { create(:user, :clinic_staff, email: 'owner@example.test') }
  let!(:owner_profile) { create(:profile, user: owner, first_name: 'Sofia', last_name: 'Owner') }
  let!(:secretary) { create(:user, :clinic_staff, email: 'secretary@example.test') }
  let!(:secretary_profile) { create(:profile, user: secretary, first_name: 'Pedro', last_name: 'Sec') }
  let!(:outsider_staff) { create(:user, :clinic_staff, email: 'outsider@example.test') }
  let!(:patient) { create(:user, :patient, email: 'patient@example.test') }
  let!(:patient_prof) { create(:patient_profile, :with_dni, user: patient) }
  let!(:admin) { create(:user, :platform_staff, email: 'admin@example.test') }
  let!(:admin_membership) { create(:platform_membership, user: admin, role: 'super_admin') }
  let!(:support_admin) { create(:user, :platform_staff, email: 'support@example.test') }
  let!(:support_membership) { create(:platform_membership, :support_admin, user: support_admin) }

  describe 'Full institutional onboarding, admin approval, invitation & role isolation' do
    it 'enforces BR-011, BR-012, BR-021, BR-022, BR-023, BR-024, BR-025 end-to-end' do
      # 1. Owner creates draft organization and submits for review
      owner_csrf = sign_in_as(owner)

      post '/api/v1/organizations',
           params: { organization: { legal_name: 'Rehab Sur S.A.', display_name: 'Rehab Sur', tax_id: '30-70000001-9' } },
           headers: { 'X-CSRF-Token' => owner_csrf },
           as: :json
      expect(response).to have_http_status(:created)
      org_id = response.parsed_body.dig('data', 'public_id')
      expect(response.parsed_body.dig('data', 'status')).to eq('draft')
      expect(response.parsed_body.dig('data', 'my_role')).to eq('owner')

      # Cannot invite secretary while org is still draft (BR-023)
      post "/api/v1/organizations/#{org_id}/invitations",
           params: { invitation: { email: secretary.email } },
           headers: { 'X-CSRF-Token' => owner_csrf },
           as: :json
      expect(response).to have_http_status(:forbidden)

      # Submit for review
      post "/api/v1/organizations/#{org_id}/submit_review",
           headers: { 'X-CSRF-Token' => owner_csrf }
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.dig('data', 'status')).to eq('pending_review')

      # 2. Support admin cannot approve; super_admin approves (audited)
      support_csrf = sign_in_as(support_admin)
      post "/api/v1/admin/organizations/#{org_id}/approve",
           headers: { 'X-CSRF-Token' => support_csrf }
      expect(response).to have_http_status(:forbidden)

      admin_csrf = sign_in_as(admin)
      post "/api/v1/admin/organizations/#{org_id}/approve",
           headers: { 'X-CSRF-Token' => admin_csrf }
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.dig('data', 'status')).to eq('approved')

      # 3. Owner invites secretary now that org is approved
      owner_csrf = sign_in_as(owner)
      post "/api/v1/organizations/#{org_id}/invitations",
           params: { invitation: { email: secretary.email } },
           headers: { 'X-CSRF-Token' => owner_csrf },
           as: :json
      expect(response).to have_http_status(:created)
      expect(ActionMailer::Base.deliveries.size).to eq(1)

      raw_token = CGI.unescape(ActionMailer::Base.deliveries.last.body.decoded[/token=([^\s]+)/, 1])

      # Preview works without auth
      get "/api/v1/invitations/#{raw_token}"
      expect(response).to have_http_status(:ok)
      expect(response.parsed_body.dig('data', 'usable')).to be(true)

      # Outsider with mismatched email cannot accept (BR-024)
      outsider_csrf = sign_in_as(outsider_staff)
      post '/api/v1/invitations/accept',
           params: { token: raw_token },
           headers: { 'X-CSRF-Token' => outsider_csrf },
           as: :json
      expect(response).to have_http_status(:forbidden)
      expect(response.parsed_body.dig('error', 'code')).to eq('email_mismatch')

      # Invited secretary accepts successfully
      sec_csrf = sign_in_as(secretary)
      post '/api/v1/invitations/accept',
           params: { token: raw_token },
           headers: { 'X-CSRF-Token' => sec_csrf },
           as: :json
      expect(response).to have_http_status(:ok)
      sec_membership_id = response.parsed_body.dig('data', 'membership', 'public_id')

      # Single-use: second accept fails
      post '/api/v1/invitations/accept',
           params: { token: raw_token },
           headers: { 'X-CSRF-Token' => sec_csrf },
           as: :json
      expect(response).to have_http_status(:unprocessable_content)

      # 4. Secretary restrictions (BR-022): can view org, cannot update protected org data or invite
      get "/api/v1/organizations/#{org_id}"
      expect(response).to have_http_status(:ok)

      patch "/api/v1/organizations/#{org_id}",
            params: { organization: { legal_name: 'Tampered S.A.' } },
            headers: { 'X-CSRF-Token' => sec_csrf },
            as: :json
      expect(response).to have_http_status(:forbidden)

      post "/api/v1/organizations/#{org_id}/invitations",
           params: { invitation: { email: 'another@example.test' } },
           headers: { 'X-CSRF-Token' => sec_csrf },
           as: :json
      expect(response).to have_http_status(:forbidden)

      # Cross-tenant isolation: outsider cannot view org
      sign_in_as(outsider_staff)
      get "/api/v1/organizations/#{org_id}"
      expect(response).to have_http_status(:forbidden)

      # 5. Owner revokes secretary membership non-destructively (BR-025)
      owner_csrf = sign_in_as(owner)
      post "/api/v1/organizations/#{org_id}/memberships/#{sec_membership_id}/revoke",
           headers: { 'X-CSRF-Token' => owner_csrf }
      expect(response).to have_http_status(:ok)
      expect(secretary.reload).to be_active

      # Revoked secretary loses access immediately
      sign_in_as(secretary)
      get "/api/v1/organizations/#{org_id}"
      expect(response).to have_http_status(:forbidden)
    end
  end

  describe 'Admin governance, non-cascading suspension (BR-015), PII minimization (BR-031) & session revocation' do
    it 'suspends organization without suspending members, suspends user revoking sessions, and minimizes admin PII' do
      org = create(:organization, :approved)
      create(:organization_membership, organization: org, user: owner, role: 'owner')
      owner_session, owner_raw_token = UserSession.issue!(user: owner)
      patient_session, patient_raw_token = UserSession.issue!(user: patient)

      # Non-admin denied
      sign_in_as(patient)
      get '/api/v1/admin/organizations'
      expect(response).to have_http_status(:forbidden)

      # Admin suspends org -> owner stays active & session remains valid (BR-015)
      admin_csrf = sign_in_as(admin)
      post "/api/v1/admin/organizations/#{org.public_id}/suspend",
           headers: { 'X-CSRF-Token' => admin_csrf }
      expect(response).to have_http_status(:ok)
      expect(org.reload).to be_suspended
      expect(owner.reload).to be_active
      expect(UserSession.authenticate(owner_raw_token)).to eq(owner_session)

      # Admin lists users -> no patient birth_date or DNI exposed (BR-031)
      get '/api/v1/admin/users'
      expect(response).to have_http_status(:ok)
      patient_entry = response.parsed_body.fetch('data').find { |u| u['public_id'] == patient.public_id }
      expect(patient_entry).to be_present
      expect(patient_entry).not_to have_key('birth_date')
      expect(patient_entry).not_to have_key('document_number')

      # Admin suspends patient -> patient sessions immediately revoked (SEC-002)
      post "/api/v1/admin/users/#{patient.public_id}/suspend",
           headers: { 'X-CSRF-Token' => admin_csrf }
      expect(response).to have_http_status(:ok)
      expect(patient.reload).to be_suspended
      expect(patient_session.reload).not_to be_active
      expect(UserSession.authenticate(patient_raw_token)).to be_nil

      # Audit events queryable
      get '/api/v1/admin/audit_events'
      expect(response).to have_http_status(:ok)
      actions = response.parsed_body.fetch('data').map { |e| e['action'] }
      expect(actions).to include('admin.organization.suspended', 'admin.user.suspended')
    end
  end
end
