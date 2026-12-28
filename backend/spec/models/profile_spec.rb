# frozen_string_literal: true

require 'rails_helper'

RSpec.describe Profile, type: :model do
  describe 'validations and normalization' do
    it 'is valid with required names and optional phone' do
      expect(build(:profile)).to be_valid
      expect(build(:profile, :without_phone)).to be_valid
    end

    it 'trims whitespace and normalizes blank phone to nil' do
      profile = create(:profile, first_name: '  Maria  ', last_name: '  Perez  ', phone: '   ')

      expect(profile.first_name).to eq('Maria')
      expect(profile.last_name).to eq('Perez')
      expect(profile.phone).to be_nil
    end

    it 'rejects blank first_name and last_name at model and database levels' do
      expect(build(:profile, first_name: '   ')).not_to be_valid
      expect(build(:profile, last_name: '')).not_to be_valid

      user = create(:user)
      expect do
        described_class.connection.execute(<<~SQL.squish)
          INSERT INTO profiles (user_id, first_name, last_name, created_at, updated_at)
          VALUES (#{user.id}, '   ', 'Perez', NOW(), NOW())
        SQL
      end.to raise_error(ActiveRecord::StatementInvalid, /profiles_first_name_not_blank/)
    end
  end

  describe 'uniqueness and referential integrity' do
    it 'enforces one profile per user at model and database levels' do
      user = create(:user)
      create(:profile, user: user)

      duplicate = build(:profile, user: user)
      expect(duplicate).not_to be_valid
      expect { duplicate.save(validate: false) }.to raise_error(ActiveRecord::RecordNotUnique)
    end

    it 'prevents deleting a user who has a profile (ON DELETE RESTRICT)' do
      profile = create(:profile)

      expect { profile.user.destroy! }.to raise_error(ActiveRecord::DeleteRestrictionError)
      expect do
        User.where(id: profile.user_id).delete_all
      end.to raise_error(ActiveRecord::StatementInvalid, /PG::RestrictViolation/)
    end
  end
end
