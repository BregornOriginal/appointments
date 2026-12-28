# frozen_string_literal: true

class CreatePlatformMemberships < ActiveRecord::Migration[8.1]
  def up
    create_table :platform_memberships, id: :bigint do |t|
      t.references :user, null: false, foreign_key: { on_delete: :restrict }, index: { unique: true }
      t.string :role, limit: 32, null: false
      t.string :status, limit: 32, null: false, default: 'active'
      t.references :granted_by_user, null: true, foreign_key: { to_table: :users, on_delete: :restrict }, index: true

      t.timestamps
    end

    add_check_constraint :platform_memberships,
                         "role IN ('super_admin', 'operations_admin', 'support_admin')",
                         name: 'platform_memberships_role_check'
    add_check_constraint :platform_memberships,
                         "status IN ('active', 'suspended', 'revoked')",
                         name: 'platform_memberships_status_check'

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_platform_membership_user_type()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NOT EXISTS (
          SELECT 1
          FROM users
          WHERE id = NEW.user_id
            AND account_type = 'platform_staff'
        ) THEN
          RAISE EXCEPTION 'platform_memberships require platform_staff users'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_platform_memberships_user_type
      BEFORE INSERT OR UPDATE OF user_id ON platform_memberships
      FOR EACH ROW
      EXECUTE FUNCTION enforce_platform_membership_user_type();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_platform_memberships_user_type ON platform_memberships;
      DROP FUNCTION IF EXISTS enforce_platform_membership_user_type();
    SQL

    drop_table :platform_memberships
  end
end
