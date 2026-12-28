# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Phase 4 Scheduling, Time-Offs, Centralized Calendar & Public Availability API', type: :request do
  let!(:org) { create(:organization, :approved) }
  let!(:other_org) { create(:organization, :approved) }
  let!(:draft_org) { create(:organization, status: 'draft') }

  let!(:owner) { create(:user, :clinic_staff, email: 'sched-owner@example.test') }
  let!(:secretary) { create(:user, :clinic_staff, email: 'sched-sec@example.test') }
  let!(:other_owner) { create(:user, :clinic_staff, email: 'sched-other@example.test') }
  let!(:draft_owner) { create(:user, :clinic_staff, email: 'sched-draft@example.test') }
  let!(:patient) { create(:user, :patient, email: 'sched-patient@example.test') }

  let!(:clinic) { create(:clinic, :published, organization: org, slug: 'kine-agenda', slot_interval_minutes: 15, availability_horizon_days: 30) }
  let!(:draft_clinic) { create(:clinic, organization: draft_org, slug: 'kine-borrador', published: false) }
  let!(:prof) { create(:professional, clinic: clinic, first_name: 'Ana', last_name: 'Kine') }
  let!(:draft_prof) { create(:professional, clinic: draft_clinic) }
  let!(:service) { create(:service, clinic: clinic, name: 'Rehab 30m', duration_minutes: 30) }

  before do
    create(:organization_membership, organization: org, user: owner, role: 'owner')
    create(:organization_membership, :secretary, organization: org, user: secretary)
    create(:organization_membership, organization: other_org, user: other_owner, role: 'owner')
    create(:organization_membership, organization: draft_org, user: draft_owner, role: 'owner')
    prof.services << service
  end

  it 'allows owner and secretary to manage schedules, overnight splits, time-offs, calendar, and hides reasons publicly' do
    sec_csrf = sign_in_as(secretary)

    # Secretary creates recurring schedule
    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/schedules",
         params: { schedule: { day_of_week: 1, start_time: '09:00', end_time: '11:00' } },
         headers: { 'X-CSRF-Token' => sec_csrf },
         as: :json
    expect(response).to have_http_status(:created)
    sched_id = response.parsed_body.fetch('data').first['public_id']

    # Overlapping schedule returns 422 (model validation) or 409
    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/schedules",
         params: { schedule: { day_of_week: 1, start_time: '10:00', end_time: '12:00' } },
         headers: { 'X-CSRF-Token' => sec_csrf },
         as: :json
    expect(response).to have_http_status(:unprocessable_content)

    # Overnight split creates two schedules (Friday 22:00-24:00 + Saturday 00:00-02:00)
    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/schedules",
         params: { schedule: { day_of_week: 5, start_time: '22:00', end_time: '02:00', split_overnight: true } },
         headers: { 'X-CSRF-Token' => sec_csrf },
         as: :json
    expect(response).to have_http_status(:created)
    expect(response.parsed_body.fetch('data').size).to eq(2)

    # Create partial-day time-off on next Monday with private internal reason
    next_monday = Date.current.next_occurring(:monday)
    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/time_offs",
         params: {
           time_off: {
             start_date: next_monday.iso8601,
             end_date: next_monday.iso8601,
             start_time: '09:00',
             end_time: '10:00',
             all_day: false,
             reason: 'Motivo interno confidencial'
           }
         },
         headers: { 'X-CSRF-Token' => sec_csrf },
         as: :json
    expect(response).to have_http_status(:created)
    time_off_id = response.parsed_body.dig('data', 'public_id')

    # Centralized clinic calendar shows working blocks & internal time-off reason
    get "/api/v1/organizations/#{org.public_id}/clinic/calendar",
        params: { start_date: next_monday.iso8601, end_date: (next_monday + 6.days).iso8601 }
    expect(response).to have_http_status(:ok)
    monday_entry = response.parsed_body.dig('data', 'days').first
    expect(monday_entry['working_blocks'].size).to eq(1)
    expect(monday_entry['time_offs'].first['reason']).to eq('Motivo interno confidencial')

    # Public availability excludes blocked 09:00-10:00 window AND NEVER exposes reason or time_offs
    get '/api/v1/public/clinics/kine-agenda/availability',
        params: {
          professional_public_id: prof.public_id,
          service_public_id: service.public_id,
          date: next_monday.iso8601
        }
    expect(response).to have_http_status(:ok)
    expect(response.body).not_to include('Motivo interno confidencial')
    expect(response.parsed_body.fetch('data')).not_to have_key('time_offs')
    # Free 10:00-11:00 ART = 13:00-14:00 UTC with 15m step & 30m duration -> 13:00, 13:15, 13:30
    expect(response.parsed_body.dig('data', 'slots').map { |s| s['starts_at'] }).to eq([
      "#{next_monday.iso8601}T13:00:00Z",
      "#{next_monday.iso8601}T13:15:00Z",
      "#{next_monday.iso8601}T13:30:00Z"
    ])

    # Delete time-off & schedule cleanly
    delete "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/time_offs/#{time_off_id}",
           headers: { 'X-CSRF-Token' => sec_csrf }
    expect(response).to have_http_status(:no_content)

    delete "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/schedules/#{sched_id}",
           headers: { 'X-CSRF-Token' => sec_csrf }
    expect(response).to have_http_status(:no_content)
  end

  it 'enforces tenant isolation, unapproved org restrictions, and hides unpublished clinics publicly' do
    # Cross-tenant owner blocked
    other_csrf = sign_in_as(other_owner)
    get "/api/v1/organizations/#{org.public_id}/clinic/calendar"
    expect(response).to have_http_status(:forbidden)

    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/schedules",
         params: { schedule: { day_of_week: 2, start_time: '09:00', end_time: '12:00' } },
         headers: { 'X-CSRF-Token' => other_csrf },
         as: :json
    expect(response).to have_http_status(:forbidden)

    # Draft org cannot create schedules
    draft_csrf = sign_in_as(draft_owner)
    post "/api/v1/organizations/#{draft_org.public_id}/clinic/professionals/#{draft_prof.public_id}/schedules",
         params: { schedule: { day_of_week: 2, start_time: '09:00', end_time: '12:00' } },
         headers: { 'X-CSRF-Token' => draft_csrf },
         as: :json
    expect(response).to have_http_status(:forbidden)

    # Patient blocked on institutional calendar
    sign_in_as(patient)
    get "/api/v1/organizations/#{org.public_id}/clinic/calendar"
    expect(response).to have_http_status(:forbidden)

    # Public availability returns 404 for unpublished clinic
    get '/api/v1/public/clinics/kine-borrador/availability',
        params: { professional_public_id: draft_prof.public_id, service_public_id: service.public_id, date: Date.current.iso8601 }
    expect(response).to have_http_status(:not_found)
  end

  it 'prevents 404/403 cross-tenant existence oracles and handles malformed inputs without 500 errors' do
    # Cross-tenant probing a nonexistent professional UUID still returns 403 (authorized on org first)
    sign_in_as(other_owner)
    get "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{SecureRandom.uuid}/schedules"
    expect(response).to have_http_status(:forbidden)

    # Malformed hash query parameter on public availability returns 400 (not 500)
    get '/api/v1/public/clinics/kine-agenda/availability',
        params: { professional_public_id: { bad: '1' }, service_public_id: service.public_id, date: Date.current.iso8601 }
    expect(response).to have_http_status(:bad_request)

    # Missing keys, null day_of_week, null active, offset-less ISO timestamps return 400/422 (never 500)
    sec_csrf = sign_in_as(secretary)

    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/schedules",
         params: { schedule: { day_of_week: nil, start_time: '09:00', end_time: '12:00' } },
         headers: { 'X-CSRF-Token' => sec_csrf },
         as: :json
    expect(response).to have_http_status(:bad_request)

    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/schedules",
         params: { schedule: { day_of_week: 2, start_time: '09:00', end_time: '12:00', active: nil } },
         headers: { 'X-CSRF-Token' => sec_csrf },
         as: :json
    expect(response).to have_http_status(:bad_request)

    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/time_offs",
         params: { time_off: { starts_at: '2026-12-28T10:00:00', ends_at: '2026-12-28T12:00:00' } },
         headers: { 'X-CSRF-Token' => sec_csrf },
         as: :json
    expect(response).to have_http_status(:bad_request)

    # HTML <input type="time"> midnight end (22:00 -> 00:00) cleanly saves 22:00-24:00
    post "/api/v1/organizations/#{org.public_id}/clinic/professionals/#{prof.public_id}/schedules",
         params: { schedule: { day_of_week: 4, start_time: '22:00', end_time: '00:00' } },
         headers: { 'X-CSRF-Token' => sec_csrf },
         as: :json
    expect(response).to have_http_status(:created)
    expect(response.parsed_body.fetch('data').first['end_time']).to eq('24:00')
  end
end
