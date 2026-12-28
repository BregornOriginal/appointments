# frozen_string_literal: true

require 'rails_helper'

RSpec.describe Availability::ListSlots, type: :service do
  let!(:clinic) do
    create(:clinic, :published,
           timezone: 'America/Argentina/Buenos_Aires',
           slot_interval_minutes: 15,
           availability_horizon_days: 30)
  end
  let!(:professional) { create(:professional, clinic: clinic) }
  let!(:service) { create(:service, clinic: clinic, duration_minutes: 45) }

  before do
    professional.services << service
  end

  it 'steps slots by configurable slot_interval_minutes independent of service duration and enforces full fit' do
    # Monday 2026-12-28 (wday = 1), 09:00-10:30 ART = 12:00-13:30 UTC
    create(:professional_schedule, professional: professional, day_of_week: 1, start_time: '09:00', end_time: '10:30')

    result = described_class.call(
      clinic: clinic,
      professional: professional,
      service: service,
      date: Date.new(2026, 12, 28),
      now: Time.utc(2026, 12, 27, 12, 0, 0)
    )

    expect(result[:within_horizon]).to be(true)
    expect(result[:slot_interval_minutes]).to eq(15)
    expect(result[:duration_minutes]).to eq(45)
    # 09:00-09:45, 09:15-10:00, 09:30-10:15, 09:45-10:30 (10:00-10:45 excluded!)
    expect(result[:slots]).to eq([
      { starts_at: '2026-12-28T12:00:00Z', ends_at: '2026-12-28T12:45:00Z' },
      { starts_at: '2026-12-28T12:15:00Z', ends_at: '2026-12-28T13:00:00Z' },
      { starts_at: '2026-12-28T12:30:00Z', ends_at: '2026-12-28T13:15:00Z' },
      { starts_at: '2026-12-28T12:45:00Z', ends_at: '2026-12-28T13:30:00Z' }
    ])
  end

  it 'merges contiguous schedules on the same day AND split overnight schedules across midnight' do
    # Contiguous same-day: Monday 09:00-10:00 + 10:00-11:00 -> allows 09:30-10:15
    create(:professional_schedule, professional: professional, day_of_week: 1, start_time: '09:00', end_time: '10:00')
    create(:professional_schedule, professional: professional, day_of_week: 1, start_time: '10:00', end_time: '11:00')
    # Split overnight: Monday 23:00-24:00 + Tuesday 00:00-01:00 -> allows Mon 23:30-00:15 ART (Tue 02:30-03:15 UTC)
    Scheduling::CreateSchedule.call(professional: professional, day_of_week: 1, start_time: '23:00', end_time: '01:00')

    result = described_class.call(
      clinic: clinic,
      professional: professional,
      service: service,
      date: Date.new(2026, 12, 28),
      now: Time.utc(2026, 12, 27, 12, 0, 0)
    )

    starts = result[:slots].map { |s| s[:starts_at] }
    expect(starts).to include('2026-12-28T12:30:00Z') # 09:30 ART crossing 10:00 boundary
    expect(starts).to include('2026-12-29T02:30:00Z') # 23:30 ART crossing midnight into Tuesday
    expect(starts).not_to include('2026-12-29T03:00:00Z') # 00:00 ART belongs to Tuesday, not Monday
  end

  it 'excludes partial-day, full-day, multi-day time-offs and injected Phase 5 occupied intervals' do
    create(:professional_schedule, professional: professional, day_of_week: 1, start_time: '09:00', end_time: '12:00')
    # Partial-day time-off 09:30-10:30 ART (12:30-13:30 UTC)
    create(:professional_time_off,
           professional: professional,
           starts_at: Time.utc(2026, 12, 28, 12, 30),
           ends_at: Time.utc(2026, 12, 28, 13, 30),
           reason: 'Secret internal note')

    # Injected Phase 5 occupied appointment: 11:00-11:45 ART (14:00-14:45 UTC)
    injected = [[Time.utc(2026, 12, 28, 14, 0), Time.utc(2026, 12, 28, 14, 45)]]

    result = described_class.call(
      clinic: clinic,
      professional: professional,
      service: service,
      date: Date.new(2026, 12, 28),
      now: Time.utc(2026, 12, 27, 12, 0, 0),
      occupied_intervals: injected
    )

    expect(result.to_json).not_to include('Secret internal note')
    # Only 10:30-11:15? No, overlaps 11:00! Wait: 09:00-09:45 overlaps 09:30!
    # Free intervals: [09:00, 09:30) (30m < 45m), [10:30, 11:00) (30m < 45m), [11:45, 12:00) (15m < 45m) -> 0 slots!
    expect(result[:slots]).to be_empty

    # With 30-min service, 09:00-09:30 and 10:30-11:00 fit cleanly!
    short_service = create(:service, clinic: clinic, name: 'Control 30m', duration_minutes: 30)
    professional.services << short_service
    res_short = described_class.call(
      clinic: clinic,
      professional: professional,
      service: short_service,
      date: Date.new(2026, 12, 28),
      now: Time.utc(2026, 12, 27, 12, 0, 0),
      occupied_intervals: injected
    )
    expect(res_short[:slots]).to eq([
      { starts_at: '2026-12-28T12:00:00Z', ends_at: '2026-12-28T12:30:00Z' },
      { starts_at: '2026-12-28T13:30:00Z', ends_at: '2026-12-28T14:00:00Z' }
    ])

    # Multi-day time-off wipes out the whole day
    create(:professional_time_off,
           professional: professional,
           starts_at: Time.utc(2026, 12, 27, 3, 0),
           ends_at: Time.utc(2026, 12, 30, 3, 0))
    res_multiday = described_class.call(
      clinic: clinic,
      professional: professional,
      service: short_service,
      date: Date.new(2026, 12, 28),
      now: Time.utc(2026, 12, 27, 12, 0, 0)
    )
    expect(res_multiday[:slots]).to be_empty
  end

  it 'enforces availability_horizon_days and filters past slots on clinic civil today (Q2)' do
    clinic.update!(availability_horizon_days: 7, slot_interval_minutes: 30)
    short_service = create(:service, clinic: clinic, name: 'Evaluacion 30m', duration_minutes: 30)
    professional.services << short_service
    # Sunday (0) & Monday (1)
    create(:professional_schedule, professional: professional, day_of_week: 0, start_time: '09:00', end_time: '11:00')
    create(:professional_schedule, professional: professional, day_of_week: 1, start_time: '09:00', end_time: '11:00')

    # Now is Sunday 2026-12-27 09:45 ART (12:45 UTC)
    now = Time.utc(2026, 12, 27, 12, 45, 0)

    today_result = described_class.call(clinic: clinic, professional: professional, service: short_service, date: Date.new(2026, 12, 27), now: now)
    expect(today_result[:slots].map { |s| s[:starts_at] }).to eq(['2026-12-27T13:00:00Z', '2026-12-27T13:30:00Z'])

    # Exact horizon date (+7 days = 2027-01-03 Sunday) is within horizon
    horizon_result = described_class.call(clinic: clinic, professional: professional, service: short_service, date: Date.new(2027, 1, 3), now: now)
    expect(horizon_result[:within_horizon]).to be(true)
    expect(horizon_result[:slots]).not_to be_empty

    # Horizon + 1 day (2027-01-04 Monday) is outside horizon
    beyond_result = described_class.call(clinic: clinic, professional: professional, service: short_service, date: Date.new(2027, 1, 4), now: now)
    expect(beyond_result[:within_horizon]).to be(false)
    expect(beyond_result[:slots]).to be_empty

    # Past date is outside horizon
    past_result = described_class.call(clinic: clinic, professional: professional, service: short_service, date: Date.new(2026, 12, 26), now: now)
    expect(past_result[:within_horizon]).to be(false)
    expect(past_result[:slots]).to be_empty
  end

  it 'handles DST spring-forward and fall-back transitions cleanly without errors' do
    ny_clinic = create(:clinic, :published,
                       timezone: 'America/New_York',
                       slot_interval_minutes: 30,
                       availability_horizon_days: 365)
    ny_prof = create(:professional, clinic: ny_clinic)
    ny_service = create(:service, clinic: ny_clinic, duration_minutes: 30)
    ny_prof.services << ny_service

    # Sunday 01:00-04:00 local covers both spring-forward (2026-03-08 02:00->03:00) and fall-back (2026-11-01 02:00->01:00)
    create(:professional_schedule, professional: ny_prof, day_of_week: 0, start_time: '01:00', end_time: '04:00')

    # Spring-forward: 01:00 EST (06:00Z) to 04:00 EDT (08:00Z) = 2 real hours (4 x 30m slots)
    spring = described_class.call(
      clinic: ny_clinic,
      professional: ny_prof,
      service: ny_service,
      date: Date.new(2026, 3, 8),
      now: Time.utc(2026, 3, 1, 0, 0),
      enforce_horizon: false
    )
    expect(spring[:slots].size).to eq(4)
    expect(spring[:slots].first[:starts_at]).to eq('2026-03-08T06:00:00Z')
    expect(spring[:slots].last[:ends_at]).to eq('2026-03-08T08:00:00Z')

    # Fall-back: 01:00 EDT (05:00Z) to 04:00 EST (09:00Z) = 4 real hours (8 x 30m slots)
    fall = described_class.call(
      clinic: ny_clinic,
      professional: ny_prof,
      service: ny_service,
      date: Date.new(2026, 11, 1),
      now: Time.utc(2026, 10, 20, 0, 0),
      enforce_horizon: false
    )
    expect(fall[:slots].size).to eq(8)
    expect(fall[:slots].first[:starts_at]).to eq('2026-11-01T05:00:00Z')
    expect(fall[:slots].last[:ends_at]).to eq('2026-11-01T09:00:00Z')
  end
end
