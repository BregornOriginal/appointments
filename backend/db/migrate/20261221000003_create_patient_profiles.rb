# frozen_string_literal: true

class CreatePatientProfiles < ActiveRecord::Migration[8.1]
  def up
    create_table :patient_profiles, id: :bigint do |t|
      t.references :user, null: false, foreign_key: { on_delete: :restrict }, index: { unique: true }
      t.date :birth_date, null: false
      t.string :document_type, limit: 20
      t.string :document_number, limit: 32
      t.string :document_country, limit: 2

      t.timestamps
    end

    add_check_constraint :patient_profiles,
                         "birth_date >= DATE '1900-01-01' AND " \
                         "birth_date <= ((CURRENT_TIMESTAMP AT TIME ZONE 'America/Argentina/Buenos_Aires')::date " \
                         "- INTERVAL '18 years')::date",
                         name: 'patient_profiles_adult_birth_date_check'

    add_check_constraint :patient_profiles,
                         '(document_type IS NULL AND document_number IS NULL AND document_country IS NULL) OR ' \
                         "(document_type IS NOT NULL AND document_number IS NOT NULL AND document_country IS NOT NULL AND " \
                         "document_type IN ('dni', 'passport', 'other') AND " \
                         'length(btrim(document_number)) > 0 AND ' \
                         "document_country ~ '^[A-Z]{2}$')",
                         name: 'patient_profiles_document_parity_check'

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_patient_profile_user_account_type()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NOT EXISTS (
          SELECT 1
          FROM users
          WHERE id = NEW.user_id
            AND account_type = 'patient'
        ) THEN
          RAISE EXCEPTION 'patient_profiles can only belong to patient users'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_patient_profiles_user_account_type
      BEFORE INSERT OR UPDATE OF user_id ON patient_profiles
      FOR EACH ROW
      EXECUTE FUNCTION enforce_patient_profile_user_account_type();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_patient_profiles_user_account_type ON patient_profiles;
      DROP FUNCTION IF EXISTS enforce_patient_profile_user_account_type();
    SQL

    drop_table :patient_profiles
  end
end
