# frozen_string_literal: true

class CreateAuditEvents < ActiveRecord::Migration[8.1]
  def up
    create_table :audit_events, id: :bigint do |t|
      t.references :actor_user, null: true, foreign_key: { to_table: :users, on_delete: :restrict }, index: true
      t.string :action, limit: 100, null: false
      t.string :outcome, limit: 32, null: false
      t.string :request_id, limit: 128
      t.string :target_type, limit: 100
      t.bigint :target_id
      t.jsonb :metadata, null: false, default: {}
      t.timestamptz :occurred_at, null: false, default: -> { 'CURRENT_TIMESTAMP' }
      t.timestamptz :created_at, null: false
    end

    add_index :audit_events, %i[target_type target_id], where: 'target_type IS NOT NULL'
    add_index :audit_events, :request_id, where: 'request_id IS NOT NULL'
    add_index :audit_events, %i[action outcome occurred_at], name: 'index_audit_events_on_action_outcome_occurred_at'
    add_index :audit_events, :occurred_at

    add_check_constraint :audit_events, 'length(btrim(action)) > 0', name: 'audit_events_action_not_blank'
    add_check_constraint :audit_events, "outcome IN ('success', 'failure', 'denied')", name: 'audit_events_outcome_check'
    add_check_constraint :audit_events,
                         'request_id IS NULL OR length(btrim(request_id)) > 0',
                         name: 'audit_events_request_id_not_blank'
    add_check_constraint :audit_events,
                         '(target_type IS NULL AND target_id IS NULL) OR ' \
                         '(target_type IS NOT NULL AND target_id IS NOT NULL AND length(btrim(target_type)) > 0)',
                         name: 'audit_events_target_parity_check'
    add_check_constraint :audit_events,
                         "jsonb_typeof(metadata) = 'object'",
                         name: 'audit_events_metadata_object_check'

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_audit_events_no_update()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        RAISE EXCEPTION 'audit_events cannot be updated'
          USING ERRCODE = 'check_violation';
      END;
      $$;

      CREATE TRIGGER trg_audit_events_no_update
      BEFORE UPDATE ON audit_events
      FOR EACH ROW
      EXECUTE FUNCTION enforce_audit_events_no_update();

      CREATE OR REPLACE FUNCTION enforce_audit_events_controlled_delete()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF current_setting('appointments.allow_audit_event_purge', true) IS DISTINCT FROM 'on' THEN
          RAISE EXCEPTION 'audit_events cannot be deleted during normal operation'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN OLD;
      END;
      $$;

      CREATE TRIGGER trg_audit_events_controlled_delete
      BEFORE DELETE ON audit_events
      FOR EACH ROW
      EXECUTE FUNCTION enforce_audit_events_controlled_delete();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_audit_events_controlled_delete ON audit_events;
      DROP FUNCTION IF EXISTS enforce_audit_events_controlled_delete();
      DROP TRIGGER IF EXISTS trg_audit_events_no_update ON audit_events;
      DROP FUNCTION IF EXISTS enforce_audit_events_no_update();
    SQL

    drop_table :audit_events
  end
end
