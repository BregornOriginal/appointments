# frozen_string_literal: true

class CreateProfessionalsAndServices < ActiveRecord::Migration[8.1]
  def up
    create_table :professionals, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.references :clinic, null: false, foreign_key: { on_delete: :restrict }, index: true
      t.string :first_name, limit: 100, null: false
      t.string :last_name, limit: 100, null: false
      t.string :specialty, limit: 120, null: false
      t.string :license_number, limit: 64
      t.text :bio
      t.boolean :active, null: false, default: true

      t.timestamps
    end

    add_index :professionals, :public_id, unique: true
    add_index :professionals, %i[clinic_id active]

    add_check_constraint :professionals,
                         'length(btrim(first_name)) > 0 AND length(btrim(last_name)) > 0 AND length(btrim(specialty)) > 0',
                         name: 'professionals_required_fields_not_blank_check'

    create_table :services, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.references :clinic, null: false, foreign_key: { on_delete: :restrict }, index: true
      t.string :name, limit: 160, null: false
      t.text :description
      t.integer :duration_minutes, null: false
      t.integer :price_cents, null: false, default: 0
      t.string :currency, limit: 3, null: false, default: 'ARS'
      t.boolean :active, null: false, default: true

      t.timestamps
    end

    add_index :services, :public_id, unique: true
    add_index :services, 'clinic_id, lower(name)', unique: true, name: 'index_services_on_clinic_and_lower_name'
    add_index :services, %i[clinic_id active]

    add_check_constraint :services, 'length(btrim(name)) > 0', name: 'services_name_not_blank_check'
    add_check_constraint :services, 'duration_minutes > 0 AND duration_minutes <= 480', name: 'services_duration_range_check'
    add_check_constraint :services, 'price_cents >= 0', name: 'services_price_non_negative_check'
    add_check_constraint :services, "currency ~ '^[A-Z]{3}$'", name: 'services_currency_format_check'

    create_table :professional_services, id: :bigint do |t|
      t.references :professional, null: false, foreign_key: { on_delete: :cascade }, index: false
      t.references :service, null: false, foreign_key: { on_delete: :cascade }, index: true
      t.timestamptz :created_at, null: false
    end

    add_index :professional_services,
              %i[professional_id service_id],
              unique: true,
              name: 'index_professional_services_unique_pair'

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_professionals_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'professionals.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        IF NEW.clinic_id IS DISTINCT FROM OLD.clinic_id THEN
          RAISE EXCEPTION 'professionals.clinic_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_professionals_immutability
      BEFORE UPDATE ON professionals
      FOR EACH ROW
      EXECUTE FUNCTION enforce_professionals_immutability();

      CREATE OR REPLACE FUNCTION enforce_services_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'services.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        IF NEW.clinic_id IS DISTINCT FROM OLD.clinic_id THEN
          RAISE EXCEPTION 'services.clinic_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_services_immutability
      BEFORE UPDATE ON services
      FOR EACH ROW
      EXECUTE FUNCTION enforce_services_immutability();

      CREATE OR REPLACE FUNCTION enforce_professional_service_same_clinic()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      DECLARE
        prof_clinic_id bigint;
        svc_clinic_id bigint;
      BEGIN
        SELECT clinic_id INTO prof_clinic_id FROM professionals WHERE id = NEW.professional_id;
        SELECT clinic_id INTO svc_clinic_id FROM services WHERE id = NEW.service_id;

        IF prof_clinic_id IS NULL OR svc_clinic_id IS NULL OR prof_clinic_id <> svc_clinic_id THEN
          RAISE EXCEPTION 'professional and service must belong to the same clinic'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_professional_services_same_clinic
      BEFORE INSERT OR UPDATE ON professional_services
      FOR EACH ROW
      EXECUTE FUNCTION enforce_professional_service_same_clinic();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_professional_services_same_clinic ON professional_services;
      DROP FUNCTION IF EXISTS enforce_professional_service_same_clinic();
      DROP TRIGGER IF EXISTS trg_services_immutability ON services;
      DROP FUNCTION IF EXISTS enforce_services_immutability();
      DROP TRIGGER IF EXISTS trg_professionals_immutability ON professionals;
      DROP FUNCTION IF EXISTS enforce_professionals_immutability();
    SQL

    drop_table :professional_services
    drop_table :services
    drop_table :professionals
  end
end
