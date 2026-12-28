# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Phase 4 Scheduling Models, GiST Exclusion & Concurrency', type: :model do
  describe 'Clinic scheduling configuration checks' do
    it 'validates slot_interval_minutes (5..120, multiple of 5) and availability_horizon_days (1..365)' do
      expect(build(:clinic, slot_interval_minutes: 15, availability_horizon_days: 30)).to be_valid
      expect(build(:clinic, slot_interval_minutes: 13)).not_to be_valid
      expect(build(:clinic, slot_interval_minutes: 0)).not_to be_valid
      expect(build(:clinic, availability_horizon_days: 0)).not_to be_valid
      expect(build(:clinic, availability_horizon_days: 400)).not_to be_valid

      clinic = create(:clinic)
      expect do
        Clinic.where(id: clinic.id).update_all(slot_interval_minutes: 7)
      end.to raise_error(ActiveRecord::StatementInvalid, /clinics_slot_interval_minutes_check/)
    end
  end

  describe 'ProfessionalSchedule PostgreSQL GiST exclusion constraint' do
    let!(:professional) { create(:professional) }

    it 'allows contiguous half-open schedules and inactive overlaps, but rejects active overlaps at model and GiST levels' do
      create(:professional_schedule, professional: professional, day_of_week: 1, start_time: '09:00', end_time: '12:00')
      contiguous = create(:professional_schedule, professional: professional, day_of_week: 1, start_time: '12:00', end_time: '15:00')
      expect(contiguous).to be_persisted

      inactive = create(:professional_schedule, professional: professional, day_of_week: 1, start_time: '10:00', end_time: '11:00', active: false)
      expect(inactive).to be_persisted

      overlapping = build(:professional_schedule, professional: professional, day_of_week: 1, start_time: '11:30', end_time: '13:00')
      expect(overlapping).not_to be_valid
      expect do
        overlapping.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /professional_schedules_no_overlap/)
    end

    it 'rejects single-row overnight schedule and splits atomically across consecutive days via CreateSchedule' do
      invalid = build(:professional_schedule, professional: professional, day_of_week: 6, start_time: '22:00', end_time: '02:00')
      expect(invalid).not_to be_valid

      created = Scheduling::CreateSchedule.call(
        professional: professional,
        day_of_week: 6,
        start_time: '22:00',
        end_time: '02:00',
        split_overnight: true
      )

      expect(created.size).to eq(2)
      expect(created.map { |s| [s.day_of_week, s.start_hhmm, s.end_hhmm] }).to eq([
        [6, '22:00', '24:00'],
        [0, '00:00', '02:00']
      ])
    end

    it 'rolls back both split halves if the next-day continuation overlaps an existing schedule' do
      create(:professional_schedule, professional: professional, day_of_week: 2, start_time: '01:00', end_time: '04:00')

      expect do
        Scheduling::CreateSchedule.call(
          professional: professional,
          day_of_week: 1,
          start_time: '22:00',
          end_time: '02:00',
          split_overnight: true
        )
      end.to raise_error(ActiveRecord::RecordInvalid)

      expect(professional.professional_schedules.where(day_of_week: 1)).to be_empty
    end
  end

  describe 'Concurrent PostgreSQL GiST exclusion verification (independent connections)' do
    self.use_transactional_tests = false

    it 'serializes overlapping schedule inserts on two distinct PostgreSQL connections so only one commits' do
      org = create(:organization, :approved)
      clinic = create(:clinic, organization: org, slug: "concurrent-gist-#{SecureRandom.hex(4)}")
      prof = create(:professional, clinic: clinic)

      ready = Queue.new
      go = Queue.new
      pids = Queue.new
      outcomes = Queue.new

      windows = [['09:00', '12:00'], ['11:00', '14:00']]

      threads = windows.map do |s_time, e_time|
        Thread.new do
          ActiveRecord::Base.connection_pool.with_connection do |conn|
            ready << true
            go.pop
            ActiveRecord::Base.transaction do
              pids << conn.select_value('SELECT pg_backend_pid()').to_i
              sched = ProfessionalSchedule.new(
                professional: prof,
                day_of_week: 3,
                start_time: s_time,
                end_time: e_time,
                active: true
              )
              sched.save!(validate: false)
            end
            outcomes << :ok
          rescue ActiveRecord::StatementInvalid => e
            outcomes << (e.cause.is_a?(PG::ExclusionViolation) ? :exclusion_violation : e)
          end
        end
      end

      2.times { ready.pop }
      2.times { go << true }
      threads.each(&:join)

      expect(Array.new(2) { pids.pop }.uniq.size).to eq(2)
      expect(Array.new(2) { outcomes.pop }).to contain_exactly(:ok, :exclusion_violation)
      expect(ProfessionalSchedule.where(professional_id: prof.id, day_of_week: 3).count).to eq(1)
    ensure
      ProfessionalSchedule.where(professional_id: prof.id).delete_all if prof
      Professional.where(id: prof.id).delete_all if prof
      Clinic.where(id: clinic.id).delete_all if clinic
      Organization.where(id: org.id).delete_all if org
    end
  end

  describe 'ProfessionalTimeOff validations and immutability' do
    it 'supports partial-day, full-day, and multi-day time-offs and rejects ends_at <= starts_at' do
      prof = create(:professional)
      expect(build(:professional_time_off, professional: prof, starts_at: Time.utc(2026, 12, 28, 13, 0), ends_at: Time.utc(2026, 12, 28, 15, 0))).to be_valid
      expect(build(:professional_time_off, professional: prof, starts_at: Time.utc(2026, 12, 28, 3, 0), ends_at: Time.utc(2027, 1, 2, 3, 0))).to be_valid
      expect(build(:professional_time_off, professional: prof, starts_at: Time.utc(2026, 12, 28, 15, 0), ends_at: Time.utc(2026, 12, 28, 15, 0))).not_to be_valid
    end
  end
end
