# frozen_string_literal: true

require 'rails_helper'

RSpec.describe User, type: :model do
  describe 'database schema' do
    it 'uses BIGINT PK, native UUID public_id, and TIMESTAMPTZ timestamps' do
      columns = described_class.columns_hash

      expect(columns['id'].sql_type).to match(/bigint/i)
      expect(columns['public_id'].type).to eq(:uuid)
      expect(columns['public_id'].null).to be(false)
      expect(columns['confirmed_at'].sql_type).to match(/timestamp(?:\(\d+\))? with time zone/i)
      expect(columns['created_at'].sql_type).to match(/timestamp(?:\(\d+\))? with time zone/i)
      expect(columns['updated_at'].sql_type).to match(/timestamp(?:\(\d+\))? with time zone/i)
    end
  end

  describe 'validations and normalization' do
    it 'normalizes email by stripping whitespace and downcasing' do
      user = create(:user, email: '  Patient.One@Example.TEST  ')

      expect(user.email).to eq('patient.one@example.test')
    end

    it 'generates a valid UUID v4 public_id automatically' do
      user = create(:user)

      expect(user.public_id).to match(/\A[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\z/i)
    end

    it 'supports patient, clinic_staff, and platform_staff account types' do
      expect(build(:user, :patient)).to be_valid
      expect(build(:user, :clinic_staff)).to be_valid
      expect(build(:user, :platform_staff)).to be_valid
    end

    it 'rejects unsupported account types at model and database levels' do
      user = build(:user)
      user.account_type = 'superadmin'
      expect(user).not_to be_valid

      expect do
        described_class.connection.execute(<<~SQL.squish)
          INSERT INTO users (account_type, email, status, encrypted_password, created_at, updated_at)
          VALUES ('superadmin', 'invalid-role@example.test', 'active', 'hash', NOW(), NOW())
        SQL
      end.to raise_error(ActiveRecord::StatementInvalid, /users_account_type_check/)
    end

    it 'rejects unnormalized email at database level' do
      expect do
        described_class.connection.execute(<<~SQL.squish)
          INSERT INTO users (account_type, email, status, encrypted_password, created_at, updated_at)
          VALUES ('patient', 'UPPER@Example.test', 'active', 'hash', NOW(), NOW())
        SQL
      end.to raise_error(ActiveRecord::StatementInvalid, /users_email_normalized_check/)
    end

    it 'reports pending_verification? only when active and unconfirmed' do
      expect(build(:user, :unconfirmed, status: 'active').pending_verification?).to be(true)
      expect(build(:user, status: 'active', confirmed_at: Time.current).pending_verification?).to be(false)
      expect(build(:user, :unconfirmed, :deactivated).pending_verification?).to be(false)
    end
  end

  describe 'immutability of public_id and account_type' do
    let!(:user) { create(:user, :patient) }

    it 'rejects changing account_type at model and database levels' do
      user.account_type = 'clinic_staff'
      expect(user).not_to be_valid
      expect(user.errors[:account_type]).to be_present

      expect do
        described_class.where(id: user.id).update_all(account_type: 'clinic_staff')
      end.to raise_error(ActiveRecord::StatementInvalid, /users\.account_type is immutable/)
    end

    it 'rejects changing public_id at model and database levels' do
      user.public_id = SecureRandom.uuid
      expect(user).not_to be_valid
      expect(user.errors[:public_id]).to be_present

      expect do
        described_class.where(id: user.id).update_all(public_id: SecureRandom.uuid)
      end.to raise_error(ActiveRecord::StatementInvalid, /users\.public_id is immutable/)
    end
  end

  describe 'email uniqueness and platform_staff exclusivity (BR-002)' do
    it 'allows the same normalized email for patient and clinic_staff' do
      patient = create(:user, :patient, email: 'shared@example.test')
      staff = create(:user, :clinic_staff, email: 'SHARED@Example.TEST')

      expect(patient).to be_persisted
      expect(staff).to be_persisted
      expect(patient.email).to eq(staff.email)
    end

    it 'rejects duplicate email within the same account_type at model and database levels' do
      create(:user, :patient, email: 'dup@example.test')

      duplicate = build(:user, :patient, email: 'DUP@example.test')
      expect(duplicate).not_to be_valid

      expect do
        duplicate.save(validate: false)
      end.to raise_error(ActiveRecord::RecordNotUnique)
    end

    it 'forbids creating platform_staff with an email already used by patient or clinic_staff' do
      create(:user, :patient, email: 'taken@example.test')

      admin = build(:user, :platform_staff, email: 'taken@example.test')
      expect(admin).not_to be_valid

      expect do
        admin.save(validate: false)
      end.to raise_error(ActiveRecord::RecordNotUnique)
    end

    it 'forbids creating patient or clinic_staff with an email already used by platform_staff' do
      create(:user, :platform_staff, email: 'admin@example.test')

      patient = build(:user, :patient, email: 'admin@example.test')
      staff = build(:user, :clinic_staff, email: 'admin@example.test')

      expect(patient).not_to be_valid
      expect(staff).not_to be_valid

      expect { patient.save(validate: false) }.to raise_error(ActiveRecord::RecordNotUnique)
      expect { staff.save(validate: false) }.to raise_error(ActiveRecord::RecordNotUnique)
    end
  end

  describe 'Devise integration (BR-003)' do
    it 'hashes passwords via Devise and enforces minimum password length' do
      short_user = build(:user, password: 'short')
      expect(short_user).not_to be_valid

      user = create(:user, password: 'StrongPassword!2026')
      expect(user.encrypted_password).to be_present
      expect(user.valid_password?('StrongPassword!2026')).to be(true)
      expect(user.valid_password?('WrongPassword!2026')).to be(false)
    end

    it 'scopes find_for_database_authentication by email and account_type' do
      patient = create(:user, :patient, email: 'dual@example.test')
      staff = create(:user, :clinic_staff, email: 'dual@example.test')

      found_patient = described_class.find_for_database_authentication(email: 'DUAL@example.test', account_type: 'patient')
      found_staff = described_class.find_for_database_authentication(email: 'dual@example.test', account_type: 'clinic_staff')

      expect(found_patient).to eq(patient)
      expect(found_staff).to eq(staff)
    end
  end

  describe 'concurrent PostgreSQL transactions for email exclusivity' do
    self.use_transactional_tests = false

    def run_overlapping_inserts(email:, first_type:, second_type:)
      tx1_inserted = Queue.new
      backend_pids = Queue.new
      results = Queue.new

      t1 = Thread.new do
        ActiveRecord::Base.connection_pool.with_connection do |conn|
          ActiveRecord::Base.transaction do
            backend_pids << conn.select_value('SELECT pg_backend_pid()').to_i

            user = described_class.new(
              account_type: first_type,
              email: email,
              status: 'active',
              password: 'ConcurrentPass!123'
            )
            user.save!(validate: false)

            # Signal tx2 while tx1 still holds pg_advisory_xact_lock uncommitted
            tx1_inserted << true
            sleep 0.15
          end
          results << [first_type, :ok]
        rescue ActiveRecord::RecordNotUnique => e
          results << [first_type, e.class]
        end
      end

      t2 = Thread.new do
        ActiveRecord::Base.connection_pool.with_connection do |conn|
          tx1_inserted.pop
          ActiveRecord::Base.transaction do
            backend_pids << conn.select_value('SELECT pg_backend_pid()').to_i

            user = described_class.new(
              account_type: second_type,
              email: email,
              status: 'active',
              password: 'ConcurrentPass!123'
            )
            user.save!(validate: false)
          end
          results << [second_type, :ok]
        rescue ActiveRecord::RecordNotUnique => e
          results << [second_type, e.class]
        end
      end

      [t1, t2].each(&:join)

      {
        pids: Array.new(2) { backend_pids.pop },
        outcomes: Array.new(2) { results.pop }.to_h
      }
    end

    it 'uses two distinct PostgreSQL connections and rejects platform_staff when patient inserts concurrently' do
      email = "race-p-to-admin-#{SecureRandom.hex(6)}@example.test"

      run = run_overlapping_inserts(email: email, first_type: 'patient', second_type: 'platform_staff')

      expect(run[:pids].uniq.size).to eq(2)
      expect(run[:outcomes]).to eq('patient' => :ok, 'platform_staff' => ActiveRecord::RecordNotUnique)
      expect(described_class.where(email: email).pluck(:account_type)).to eq(['patient'])
    ensure
      described_class.where(email: email).delete_all
    end

    it 'uses two distinct PostgreSQL connections and rejects patient when platform_staff inserts concurrently' do
      email = "race-admin-to-p-#{SecureRandom.hex(6)}@example.test"

      run = run_overlapping_inserts(email: email, first_type: 'platform_staff', second_type: 'patient')

      expect(run[:pids].uniq.size).to eq(2)
      expect(run[:outcomes]).to eq('platform_staff' => :ok, 'patient' => ActiveRecord::RecordNotUnique)
      expect(described_class.where(email: email).pluck(:account_type)).to eq(['platform_staff'])
    ensure
      described_class.where(email: email).delete_all
    end

    it 'allows concurrent patient and clinic_staff inserts on separate connections to both commit' do
      email = "race-shared-#{SecureRandom.hex(6)}@example.test"

      run = run_overlapping_inserts(email: email, first_type: 'patient', second_type: 'clinic_staff')

      expect(run[:pids].uniq.size).to eq(2)
      expect(run[:outcomes]).to eq('patient' => :ok, 'clinic_staff' => :ok)
      expect(described_class.where(email: email).pluck(:account_type)).to contain_exactly('patient', 'clinic_staff')
    ensure
      described_class.where(email: email).delete_all
    end

    it 'rejects one of two concurrent inserts with the same email and account_type on separate connections' do
      email = "race-same-#{SecureRandom.hex(6)}@example.test"

      ready = Queue.new
      go = Queue.new
      pids = Queue.new
      outcomes = Queue.new

      threads = Array.new(2) do
        Thread.new do
          ActiveRecord::Base.connection_pool.with_connection do |conn|
            ready << true
            go.pop
            ActiveRecord::Base.transaction do
              pids << conn.select_value('SELECT pg_backend_pid()').to_i
              user = described_class.new(
                account_type: 'patient',
                email: email,
                status: 'active',
                password: 'ConcurrentPass!123'
              )
              user.save!(validate: false)
            end
            outcomes << :ok
          rescue ActiveRecord::RecordNotUnique => e
            outcomes << e.class
          end
        end
      end

      2.times { ready.pop }
      2.times { go << true }
      threads.each(&:join)

      expect(Array.new(2) { pids.pop }.uniq.size).to eq(2)
      expect(Array.new(2) { outcomes.pop }).to contain_exactly(:ok, ActiveRecord::RecordNotUnique)
      expect(described_class.where(email: email).count).to eq(1)
    ensure
      described_class.where(email: email).delete_all
    end
  end
end
