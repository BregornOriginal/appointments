# frozen_string_literal: true

require 'rails_helper'

RSpec.describe PatientProfile, type: :model do
  describe 'database schema' do
    it 'uses DATE for birth_date and BIGINT for keys' do
      columns = described_class.columns_hash

      expect(columns['id'].sql_type).to match(/bigint/i)
      expect(columns['user_id'].sql_type).to match(/bigint/i)
      expect(columns['birth_date'].type).to eq(:date)
    end
  end

  describe 'adult eligibility validation in Argentina civil date (BR-004)' do
    it 'accepts a patient on their exact 18th birthday' do
      travel_to Time.find_zone('America/Argentina/Buenos_Aires').local(2026, 12, 21, 10, 0, 0) do
        expect(build(:patient_profile, birth_date: Date.new(2008, 12, 21))).to be_valid
      end
    end

    it 'rejects a patient one day before their 18th birthday' do
      travel_to Time.find_zone('America/Argentina/Buenos_Aires').local(2026, 12, 20, 10, 0, 0) do
        profile = build(:patient_profile, birth_date: Date.new(2008, 12, 21))

        expect(profile).not_to be_valid
        expect(profile.errors[:birth_date]).to be_present
      end
    end

    it 'uses Argentina civil date rather than UTC date near midnight' do
      # 2026-12-20 22:30 ART is already 2026-12-21 01:30 UTC
      travel_to Time.find_zone('America/Argentina/Buenos_Aires').local(2026, 12, 20, 22, 30, 0) do
        profile = build(:patient_profile, birth_date: Date.new(2008, 12, 21))

        expect(profile).not_to be_valid
      end
    end

    it 'handles leap-day birthdays (Feb 29) accurately across non-leap years' do
      travel_to Time.find_zone('America/Argentina/Buenos_Aires').local(2026, 2, 28, 12, 0, 0) do
        expect(build(:patient_profile, birth_date: Date.new(2008, 2, 29))).not_to be_valid
      end

      travel_to Time.find_zone('America/Argentina/Buenos_Aires').local(2026, 3, 1, 12, 0, 0) do
        expect(build(:patient_profile, birth_date: Date.new(2008, 2, 29))).to be_valid
      end
    end

    it 'enforces adult age at the PostgreSQL check constraint level' do
      patient = create(:user, :patient)
      underage_date = (Time.current.in_time_zone('America/Argentina/Buenos_Aires').to_date - 17.years).iso8601

      expect do
        described_class.connection.execute(<<~SQL.squish)
          INSERT INTO patient_profiles (user_id, birth_date, created_at, updated_at)
          VALUES (#{patient.id}, DATE '#{underage_date}', NOW(), NOW())
        SQL
      end.to raise_error(ActiveRecord::StatementInvalid, /patient_profiles_adult_birth_date_check/)
    end
  end

  describe 'account type enforcement' do
    it 'rejects non-patient users at model and database trigger levels' do
      staff = create(:user, :clinic_staff)
      admin = create(:user, :platform_staff)

      expect(build(:patient_profile, user: staff)).not_to be_valid
      expect(build(:patient_profile, user: admin)).not_to be_valid

      expect do
        described_class.connection.execute(<<~SQL.squish)
          INSERT INTO patient_profiles (user_id, birth_date, created_at, updated_at)
          VALUES (#{staff.id}, DATE '1990-01-01', NOW(), NOW())
        SQL
      end.to raise_error(ActiveRecord::StatementInvalid, /patient_profiles can only belong to patient users/)
    end
  end

  describe 'optional identification parity (PD-004)' do
    it 'allows all three identification fields to be nil' do
      expect(build(:patient_profile, document_type: nil, document_number: nil, document_country: nil)).to be_valid
    end

    it 'allows all three identification fields when complete and normalizes country/number' do
      profile = create(:patient_profile, document_type: ' DNI ', document_number: ' 30123456 ', document_country: ' ar ')

      expect(profile.document_type).to eq('dni')
      expect(profile.document_number).to eq('30123456')
      expect(profile.document_country).to eq('AR')
    end

    it 'rejects partially populated identification fields at model and database levels' do
      partial_combinations = [
        { document_type: 'dni', document_number: '30123456', document_country: nil },
        { document_type: 'dni', document_number: nil, document_country: 'AR' },
        { document_type: nil, document_number: '30123456', document_country: 'AR' },
        { document_type: nil, document_number: nil, document_country: 'AR' }
      ]

      partial_combinations.each do |attrs|
        profile = build(:patient_profile, **attrs)
        expect(profile).not_to be_valid
        expect do
          profile.save(validate: false)
        end.to raise_error(ActiveRecord::StatementInvalid, /patient_profiles_document_parity_check/)
      end
    end

    it 'rejects invalid document_country format and unsupported document_type' do
      expect(build(:patient_profile, document_type: 'dni', document_number: '30123456', document_country: 'ARG')).not_to be_valid
      expect(build(:patient_profile, document_type: 'license', document_number: '30123456', document_country: 'AR')).not_to be_valid
    end
  end
end
