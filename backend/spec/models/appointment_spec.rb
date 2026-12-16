# frozen_string_literal: true

require 'rails_helper'

RSpec.describe Appointment, type: :model do
  let(:admin) do
    User.create!(email: 'admin@clinic.test', password: 'password123', full_name: 'Admin', role: 'clinic_admin')
  end
  let(:patient) do
    User.create!(email: 'patient@test.com', password: 'password123', full_name: 'Patient', role: 'patient')
  end
  let(:clinic) do
    Clinic.create!(admin_user: admin, name: 'Central Clinic', slug: 'central-clinic',
                   timezone: 'America/Argentina/Buenos_Aires', status: 'published')
  end
  let(:professional) { Professional.create!(clinic: clinic, full_name: 'Dr. Ana', specialty: 'General') }
  let(:service) { Service.create!(clinic: clinic, name: 'Consultation', duration_minutes: 30, price_cents: 15_000) }

  before do
    ProfessionalService.create!(professional: professional, service: service)
  end

  it 'computes ends_at from service duration and snapshots price/duration' do
    starts_at = Time.iso8601('2026-12-10T12:00:00Z')
    appointment = described_class.create!(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: service,
      starts_at: starts_at
    )

    expect(appointment.ends_at).to eq(Time.iso8601('2026-12-10T12:30:00Z'))
    expect(appointment.duration_minutes_snapshot).to eq(30)
    expect(appointment.price_cents_snapshot).to eq(15_000)
    expect(appointment.status).to eq('confirmed')
  end

  it 'allows contiguous half-open intervals [start, end) without overlap' do
    described_class.create!(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: service,
      starts_at: Time.iso8601('2026-12-10T12:00:00Z')
    )

    contiguous = described_class.new(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: service,
      starts_at: Time.iso8601('2026-12-10T12:30:00Z')
    )

    expect(contiguous).to be_valid
  end

  it 'rejects partial overlaps at both model and PostgreSQL exclusion constraint levels' do
    described_class.create!(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: service,
      starts_at: Time.iso8601('2026-12-10T12:00:00Z')
    )

    overlapping = described_class.new(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: service,
      starts_at: Time.iso8601('2026-12-10T12:15:00Z'),
      ends_at: Time.iso8601('2026-12-10T12:45:00Z'),
      duration_minutes_snapshot: 30,
      price_cents_snapshot: 15_000
    )

    expect(overlapping).not_to be_valid
    expect(overlapping.errors.of_kind?(:base, :slot_unavailable)).to be(true)

    expect { overlapping.save!(validate: false) }.to raise_error(ActiveRecord::StatementInvalid)
  end

  it 'keeps completed appointments occupying the slot and frees cancelled slots' do
    first = described_class.create!(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: service,
      starts_at: Time.iso8601('2026-12-10T12:00:00Z')
    )

    first.update!(status: 'completed')
    blocked = described_class.new(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: service,
      starts_at: Time.iso8601('2026-12-10T12:00:00Z')
    )
    expect(blocked).not_to be_valid

    first.update!(status: 'cancelled')
    rebooked = described_class.new(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: service,
      starts_at: Time.iso8601('2026-12-10T12:00:00Z')
    )
    expect(rebooked).to be_valid
  end

  it 'rejects services not offered by the selected professional' do
    unassigned_service = Service.create!(clinic: clinic, name: 'Dermatology', duration_minutes: 45, price_cents: 25_000)

    appointment = described_class.new(
      clinic: clinic,
      patient: patient,
      professional: professional,
      service: unassigned_service,
      starts_at: Time.iso8601('2026-12-10T14:00:00Z')
    )

    expect(appointment).not_to be_valid
    expect(appointment.errors[:service]).to include('is not offered by the selected professional')
  end
end
