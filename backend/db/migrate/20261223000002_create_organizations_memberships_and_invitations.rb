# frozen_string_literal: true

class CreateOrganizationsMembershipsAndInvitations < ActiveRecord::Migration[8.1]
  def up
    create_table :organizations, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.string :legal_name, limit: 200, null: false
      t.string :display_name, limit: 200, null: false
      t.string :tax_id, limit: 32
      t.string :contact_email, limit: 255
      t.string :contact_phone, limit: 30
      t.string :status, limit: 32, null: false, default: 'draft'
      t.timestamptz :submitted_at
      t.timestamptz :approved_at
      t.timestamptz :rejected_at
      t.timestamptz :suspended_at
      t.timestamptz :closed_at
      t.text :rejection_reason

      t.timestamps
    end

    add_index :organizations, :public_id, unique: true
    add_index :organizations, :status

    add_check_constraint :organizations,
                         "status IN ('draft', 'pending_review', 'approved', 'rejected', 'suspended', 'closed')",
                         name: 'organizations_status_check'
    add_check_constraint :organizations,
                         'length(btrim(legal_name)) > 0 AND length(btrim(display_name)) > 0',
                         name: 'organizations_names_not_blank_check'
    add_check_constraint :organizations,
                         'contact_email IS NULL OR (contact_email = lower(btrim(contact_email)) AND length(contact_email) > 0)',
                         name: 'organizations_contact_email_normalized_check'

    create_table :organization_memberships, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.references :user, null: false, foreign_key: { on_delete: :restrict }, index: true
      t.references :organization, null: false, foreign_key: { on_delete: :restrict }, index: true
      t.string :role, limit: 32, null: false
      t.string :status, limit: 32, null: false, default: 'active'
      t.timestamptz :revoked_at

      t.timestamps
    end

    add_index :organization_memberships, :public_id, unique: true
    add_index :organization_memberships,
              %i[user_id organization_id],
              unique: true,
              where: "status IN ('active', 'suspended')",
              name: 'index_org_memberships_unique_non_revoked_user_org'
    add_index :organization_memberships,
              :organization_id,
              unique: true,
              where: "role = 'owner' AND status = 'active'",
              name: 'index_org_memberships_single_active_owner'

    add_check_constraint :organization_memberships,
                         "role IN ('owner', 'secretary')",
                         name: 'organization_memberships_role_check'
    add_check_constraint :organization_memberships,
                         "status IN ('active', 'suspended', 'revoked')",
                         name: 'organization_memberships_status_check'

    create_table :organization_invitations, id: :bigint do |t|
      t.uuid :public_id, null: false, default: -> { 'gen_random_uuid()' }
      t.references :organization, null: false, foreign_key: { on_delete: :restrict }, index: true
      t.references :invited_by_user, null: false, foreign_key: { to_table: :users, on_delete: :restrict }, index: true
      t.string :email, limit: 255, null: false
      t.string :role, limit: 32, null: false, default: 'secretary'
      t.string :token_digest, limit: 64, null: false
      t.timestamptz :expires_at, null: false
      t.timestamptz :accepted_at
      t.references :accepted_by_user, null: true, foreign_key: { to_table: :users, on_delete: :restrict }, index: true
      t.timestamptz :revoked_at

      t.timestamps
    end

    add_index :organization_invitations, :public_id, unique: true
    add_index :organization_invitations, :token_digest, unique: true
    add_index :organization_invitations,
              'organization_id, lower(email)',
              unique: true,
              where: 'accepted_at IS NULL AND revoked_at IS NULL',
              name: 'index_org_invitations_unique_pending_org_email'

    add_check_constraint :organization_invitations,
                         "role = 'secretary'",
                         name: 'organization_invitations_role_check'
    add_check_constraint :organization_invitations,
                         'email = lower(btrim(email)) AND length(email) > 0',
                         name: 'organization_invitations_email_normalized_check'
    add_check_constraint :organization_invitations,
                         "token_digest ~ '^[0-9a-f]{64}$'",
                         name: 'organization_invitations_token_digest_format_check'
    add_check_constraint :organization_invitations,
                         'accepted_at IS NULL OR revoked_at IS NULL',
                         name: 'organization_invitations_exclusive_resolution_check'

    add_reference :audit_events,
                  :organization,
                  null: true,
                  foreign_key: { to_table: :organizations, on_delete: :restrict },
                  index: true

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_organizations_public_id_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'organizations.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_organizations_public_id_immutability
      BEFORE UPDATE ON organizations
      FOR EACH ROW
      EXECUTE FUNCTION enforce_organizations_public_id_immutability();

      CREATE OR REPLACE FUNCTION enforce_org_membership_integrity()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF TG_OP = 'UPDATE' AND NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'organization_memberships.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        IF NOT EXISTS (
          SELECT 1
          FROM users
          WHERE id = NEW.user_id
            AND account_type = 'clinic_staff'
        ) THEN
          RAISE EXCEPTION 'organization_memberships require clinic_staff users'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_organization_memberships_integrity
      BEFORE INSERT OR UPDATE ON organization_memberships
      FOR EACH ROW
      EXECUTE FUNCTION enforce_org_membership_integrity();

      CREATE OR REPLACE FUNCTION enforce_org_invitation_preconditions()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF TG_OP = 'INSERT' THEN
          IF NOT EXISTS (
            SELECT 1
            FROM organizations
            WHERE id = NEW.organization_id
              AND status = 'approved'
          ) THEN
            RAISE EXCEPTION 'invitations can only be issued for approved organizations'
              USING ERRCODE = 'check_violation';
          END IF;

          IF NOT EXISTS (
            SELECT 1
            FROM organization_memberships
            WHERE organization_id = NEW.organization_id
              AND user_id = NEW.invited_by_user_id
              AND role = 'owner'
              AND status = 'active'
          ) THEN
            RAISE EXCEPTION 'invitations can only be issued by an active owner'
              USING ERRCODE = 'check_violation';
          END IF;
        END IF;

        IF TG_OP = 'UPDATE' AND NEW.public_id IS DISTINCT FROM OLD.public_id THEN
          RAISE EXCEPTION 'organization_invitations.public_id is immutable'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_organization_invitations_preconditions
      BEFORE INSERT OR UPDATE ON organization_invitations
      FOR EACH ROW
      EXECUTE FUNCTION enforce_org_invitation_preconditions();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_organization_invitations_preconditions ON organization_invitations;
      DROP FUNCTION IF EXISTS enforce_org_invitation_preconditions();
      DROP TRIGGER IF EXISTS trg_organization_memberships_integrity ON organization_memberships;
      DROP FUNCTION IF EXISTS enforce_org_membership_integrity();
      DROP TRIGGER IF EXISTS trg_organizations_public_id_immutability ON organizations;
      DROP FUNCTION IF EXISTS enforce_organizations_public_id_immutability();
    SQL

    remove_reference :audit_events, :organization, foreign_key: { to_table: :organizations }
    drop_table :organization_invitations
    drop_table :organization_memberships
    drop_table :organizations
  end
end
