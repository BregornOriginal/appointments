# frozen_string_literal: true

class CreateUsers < ActiveRecord::Migration[8.1]
  def up
    create_table :users, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.string :account_type, limit: 32, null: false
      t.string :email, limit: 255, null: false
      t.string :status, limit: 32, null: false, default: 'active'

      # Devise :database_authenticatable
      t.string :encrypted_password, limit: 255, null: false, default: ''

      # Devise :confirmable
      t.string :confirmation_token, limit: 255
      t.timestamptz :confirmed_at
      t.timestamptz :confirmation_sent_at
      t.string :unconfirmed_email, limit: 255

      # Devise :recoverable
      t.string :reset_password_token, limit: 255
      t.timestamptz :reset_password_sent_at

      # Lifecycle timestamps
      t.timestamptz :suspended_at
      t.timestamptz :deactivated_at

      t.timestamps
    end

    add_index :users, :public_id, unique: true
    add_index :users, 'lower(email), account_type', unique: true, name: 'index_users_on_lower_email_and_account_type'
    add_index :users, :confirmation_token, unique: true, where: 'confirmation_token IS NOT NULL'
    add_index :users, :reset_password_token, unique: true, where: 'reset_password_token IS NOT NULL'
    add_index :users, %i[account_type status]

    add_check_constraint :users,
                         "account_type IN ('patient', 'clinic_staff', 'platform_staff')",
                         name: 'users_account_type_check'
    add_check_constraint :users,
                         "status IN ('active', 'suspended', 'deactivated')",
                         name: 'users_status_check'
    add_check_constraint :users,
                         'email = lower(btrim(email)) AND length(email) > 0',
                         name: 'users_email_normalized_check'

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_users_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'users.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        IF NEW.account_type IS DISTINCT FROM OLD.account_type THEN
          RAISE EXCEPTION 'users.account_type is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_users_immutability
      BEFORE UPDATE ON users
      FOR EACH ROW
      EXECUTE FUNCTION enforce_users_immutability();

      CREATE OR REPLACE FUNCTION enforce_users_email_exclusivity()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      DECLARE
        normalized_email text := lower(btrim(NEW.email));
      BEGIN
        -- Serialize concurrent writes sharing the same normalized email across transactions.
        PERFORM pg_advisory_xact_lock(hashtextextended(normalized_email, 0));

        IF NEW.account_type = 'platform_staff' THEN
          IF EXISTS (
            SELECT 1
            FROM users
            WHERE lower(email) = normalized_email
              AND id IS DISTINCT FROM NEW.id
          ) THEN
            RAISE EXCEPTION 'platform_staff email must be globally exclusive'
              USING ERRCODE = 'unique_violation',
                    CONSTRAINT = 'users_platform_staff_email_exclusivity';
          END IF;
        ELSE
          IF EXISTS (
            SELECT 1
            FROM users
            WHERE lower(email) = normalized_email
              AND account_type = 'platform_staff'
              AND id IS DISTINCT FROM NEW.id
          ) THEN
            RAISE EXCEPTION 'email is reserved by a platform_staff account'
              USING ERRCODE = 'unique_violation',
                    CONSTRAINT = 'users_platform_staff_email_exclusivity';
          END IF;
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_users_email_exclusivity
      BEFORE INSERT OR UPDATE OF email, account_type ON users
      FOR EACH ROW
      EXECUTE FUNCTION enforce_users_email_exclusivity();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_users_email_exclusivity ON users;
      DROP FUNCTION IF EXISTS enforce_users_email_exclusivity();
      DROP TRIGGER IF EXISTS trg_users_immutability ON users;
      DROP FUNCTION IF EXISTS enforce_users_immutability();
    SQL

    drop_table :users
  end
end
