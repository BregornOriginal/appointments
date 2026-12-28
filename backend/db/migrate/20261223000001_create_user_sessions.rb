# frozen_string_literal: true

class CreateUserSessions < ActiveRecord::Migration[8.1]
  def up
    create_table :user_sessions, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.references :user, null: false, foreign_key: { on_delete: :restrict }, index: true
      t.string :session_token_digest, limit: 64, null: false
      t.string :user_agent, limit: 255
      t.string :ip_address, limit: 45
      t.timestamptz :last_seen_at, null: false
      t.timestamptz :expires_at, null: false
      t.timestamptz :revoked_at

      t.timestamps
    end

    add_index :user_sessions, :public_id, unique: true
    add_index :user_sessions, :session_token_digest, unique: true
    add_index :user_sessions, %i[user_id revoked_at expires_at], name: 'index_user_sessions_on_user_active_window'

    add_check_constraint :user_sessions,
                         "session_token_digest ~ '^[0-9a-f]{64}$'",
                         name: 'user_sessions_token_digest_format_check'
    add_check_constraint :user_sessions,
                         'expires_at > created_at',
                         name: 'user_sessions_expires_after_created_check'

    add_reference :audit_events,
                  :actor_session,
                  null: true,
                  foreign_key: { to_table: :user_sessions, on_delete: :restrict },
                  index: true

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_user_sessions_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'user_sessions.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        IF NEW.user_id IS DISTINCT FROM OLD.user_id THEN
          RAISE EXCEPTION 'user_sessions.user_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_user_sessions_immutability
      BEFORE UPDATE ON user_sessions
      FOR EACH ROW
      EXECUTE FUNCTION enforce_user_sessions_immutability();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_user_sessions_immutability ON user_sessions;
      DROP FUNCTION IF EXISTS enforce_user_sessions_immutability();
    SQL

    remove_reference :audit_events, :actor_session, foreign_key: { to_table: :user_sessions }
    drop_table :user_sessions
  end
end
