# frozen_string_literal: true

require 'rails_helper'

RSpec.describe Appointments::Book do
  let(:admin) do
    User.create!(email: 'admin2@clinic.test', password: 'password123', full_name: 'Admin', role: 'clinic_admin')
  end
  let(:patient) do
    User.create!(email: 'patient2@test.com', password: 'password123', full_name: 'Patient', role: 'patient')
  end
  let(:clinic) do
    Clinic.create!(admin_user: admin, name: 'North Clinic', slug: 'north-clinic',
                   timezone: 'America/Argentina/Buenos_Aires', status: 'published')
  end
  let(:professional) { Professional.create!(clinic: clinic, full_name: 'Dr. Luis') }
  let(:service) { Service.create!(clinic: clinic, name: 'Checkup', duration_minutes: 30, price_cents: 10_000) }

  before do
    ProfessionalService.create!(professional: professional, service: service)
  end

  it 'creates a confirmed appointment and raises SlotUnavailableError on conflict' do
    starts_at = '2026-12-10T15:00:00Z'

    created = described_class.call(
      patient: patient,
      clinic: clinic,
      professional_id: professional.id,
      service_id: service.id,
      starts_at: starts_at
    )
    expect(created).to be_confirmed

    expect do
      described_class.call(
        patient: patient,
        clinic: clinic,
        professional_id: professional.id,
        service_id: service.id,
        starts_at: '2026-12-10T15:15:00Z'
      )
    end.to raise_error(Appointments::SlotUnavailableError)
  end

  it 'translates PostgreSQL exclusion violation into SlotUnavailableError for concurrent races' do
    allow_any_instance_of(Appointment).to receive(:no_overlapping_occupying_appointments)

    described_class.call(
      patient: patient,
      clinic: clinic,
      professional_id: professional.id,
      service_id: service.id,
      starts_at: '2026-12-10T16:00:00Z'
    )

    expect do
      described_class.call(
        patient: patient,
        clinic: clinic,
        professional_id: professional.id,
        service_id: service.id,
        starts_at: '2026-12-10T16:10:00Z'
      )
    end.to raise_error(Appointments::SlotUnavailableError)
  end
end
