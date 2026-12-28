# frozen_string_literal: true

class CreateClinics < ActiveRecord::Migration[8.1]
  def up
    create_table :clinics, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      # MVP enforces max 1 clinic per organization (BR-010, PD-006);
      # unique index can be relaxed when multi-branch support is enabled post-MVP.
      t.references :organization, null: false, foreign_key: { on_delete: :restrict }, index: { unique: true }
      t.string :name, limit: 200, null: false
      t.string :slug, limit: 120, null: false
      t.text :description
      t.string :address_line, limit: 255
      t.string :city, limit: 100
      t.string :province, limit: 100
      t.string :postal_code, limit: 20
      t.string :phone, limit: 30
      t.string :timezone, limit: 64, null: false, default: 'America/Argentina/Buenos_Aires'
      t.string :confirmation_mode, limit: 20, null: false, default: 'manual'
      t.boolean :published, null: false, default: false
      t.timestamptz :published_at

      t.timestamps
    end

    add_index :clinics, :public_id, unique: true
    add_index :clinics, :slug, unique: true
    add_index :clinics, :published

    add_check_constraint :clinics, 'length(btrim(name)) > 0', name: 'clinics_name_not_blank_check'
    add_check_constraint :clinics, "slug ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$'", name: 'clinics_slug_format_check'
    add_check_constraint :clinics,
                         "confirmation_mode IN ('automatic', 'manual')",
                         name: 'clinics_confirmation_mode_check'
    add_check_constraint :clinics, 'length(btrim(timezone)) > 0', name: 'clinics_timezone_not_blank_check'

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_clinics_integrity()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF TG_OP = 'UPDATE' THEN
          IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
            RAISE EXCEPTION 'clinics.public_id is immutable'
              USING ERRCODE = 'check_violation';
          END IF;

          IF NEW.organization_id IS DISTINCT FROM OLD.organization_id THEN
            RAISE EXCEPTION 'clinics.organization_id is immutable'
              USING ERRCODE = 'check_violation';
          END IF;
        END IF;

        IF NEW.published = TRUE THEN
          IF NOT EXISTS (
            SELECT 1
            FROM organizations
            WHERE id = NEW.organization_id
              AND status = 'approved'
          ) THEN
            RAISE EXCEPTION 'clinic can only be published when its organization is approved'
              USING ERRCODE = 'check_violation';
          END IF;

          IF NEW.address_line IS NULL OR length(btrim(NEW.address_line)) = 0
             OR NEW.city IS NULL OR length(btrim(NEW.city)) = 0
             OR NEW.province IS NULL OR length(btrim(NEW.province)) = 0 THEN
            RAISE EXCEPTION 'clinic requires address_line, city, and province before publication'
              USING ERRCODE = 'check_violation';
          END IF;
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_clinics_integrity
      BEFORE INSERT OR UPDATE ON clinics
      FOR EACH ROW
      EXECUTE FUNCTION enforce_clinics_integrity();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_clinics_integrity ON clinics;
      DROP FUNCTION IF EXISTS enforce_clinics_integrity();
    SQL

    drop_table :clinics
  end
end
