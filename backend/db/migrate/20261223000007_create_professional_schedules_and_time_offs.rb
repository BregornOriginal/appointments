# frozen_string_literal: true

class CreateProfessionalSchedulesAndTimeOffs < ActiveRecord::Migration[8.1]
  def up
    enable_extension 'btree_gist' unless extension_enabled?('btree_gist')

    create_table :professional_schedules, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.references :professional, null: false, foreign_key: { on_delete: :cascade }, index: true
      t.integer :day_of_week, limit: 2, null: false
      t.time :start_time, null: false
      t.time :end_time, null: false
      t.boolean :active, null: false, default: true

      t.timestamps
    end

    add_index :professional_schedules, :public_id, unique: true
    add_index :professional_schedules, %i[professional_id day_of_week active], name: 'index_prof_schedules_lookup'

    add_check_constraint :professional_schedules,
                         'day_of_week BETWEEN 0 AND 6',
                         name: 'professional_schedules_day_of_week_check'
    add_check_constraint :professional_schedules,
                         'end_time > start_time',
                         name: 'professional_schedules_end_after_start_check'

    execute <<~SQL
      ALTER TABLE professional_schedules
      ADD CONSTRAINT professional_schedules_no_overlap
      EXCLUDE USING gist (
        professional_id WITH =,
        day_of_week WITH =,
        int4range(
          EXTRACT(EPOCH FROM start_time)::integer,
          EXTRACT(EPOCH FROM end_time)::integer,
          '[)'
        ) WITH &&
      )
      WHERE (active = TRUE);

      CREATE OR REPLACE FUNCTION enforce_professional_schedules_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'professional_schedules.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        IF NEW.professional_id IS DISTINCT FROM OLD.professional_id THEN
          RAISE EXCEPTION 'professional_schedules.professional_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_professional_schedules_immutability
      BEFORE UPDATE ON professional_schedules
      FOR EACH ROW
      EXECUTE FUNCTION enforce_professional_schedules_immutability();
    SQL

    create_table :professional_time_offs, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.references :professional, null: false, foreign_key: { on_delete: :cascade }, index: true
      t.timestamptz :starts_at, null: false
      t.timestamptz :ends_at, null: false
      t.string :reason, limit: 160

      t.timestamps
    end

    add_index :professional_time_offs, :public_id, unique: true
    add_index :professional_time_offs, %i[professional_id starts_at ends_at], name: 'index_prof_time_offs_window'

    add_check_constraint :professional_time_offs,
                         'ends_at > starts_at',
                         name: 'professional_time_offs_ends_after_starts_check'
    add_check_constraint :professional_time_offs,
                         'reason IS NULL OR length(btrim(reason)) > 0',
                         name: 'professional_time_offs_reason_not_blank_check'

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_professional_time_offs_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'professional_time_offs.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        IF NEW.professional_id IS DISTINCT FROM OLD.professional_id THEN
          RAISE EXCEPTION 'professional_time_offs.professional_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_professional_time_offs_immutability
      BEFORE UPDATE ON professional_time_offs
      FOR EACH ROW
      EXECUTE FUNCTION enforce_professional_time_offs_immutability();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_professional_time_offs_immutability ON professional_time_offs;
      DROP FUNCTION IF EXISTS enforce_professional_time_offs_immutability();
    SQL
    drop_table :professional_time_offs

    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_professional_schedules_immutability ON professional_schedules;
      DROP FUNCTION IF EXISTS enforce_professional_schedules_immutability();
    SQL
    drop_table :professional_schedules
  end
end
