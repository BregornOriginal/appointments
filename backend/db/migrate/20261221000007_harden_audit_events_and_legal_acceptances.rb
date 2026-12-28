# frozen_string_literal: true

class HardenAuditEventsAndLegalAcceptances < ActiveRecord::Migration[8.1]
  def up
    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_audit_events_controlled_delete()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      DECLARE
        is_authorized_purger boolean := false;
      BEGIN
        -- Deny-by-default authorization (SEC-004):
        -- Only a PostgreSQL superuser or a member of a dedicated non-application
        -- retention role (`appointments_audit_purger`) may delete audit_events,
        -- and only when explicitly opted in via transaction-local GUC.
        -- No runtime application role (regardless of environment/name) can enable purge.
        SELECT (
          r.rolsuper
          OR (
            EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'appointments_audit_purger')
            AND pg_has_role(current_user, 'appointments_audit_purger', 'MEMBER')
          )
        )
        INTO is_authorized_purger
        FROM pg_roles r
        WHERE r.rolname = current_user;

        IF NOT COALESCE(is_authorized_purger, false)
           OR current_setting('appointments.allow_audit_event_purge', true) IS DISTINCT FROM 'on' THEN
          RAISE EXCEPTION 'audit_events deletion requires an authorized database retention role'
            USING ERRCODE = 'insufficient_privilege';
        END IF;

        RETURN OLD;
      END;
      $$;

      CREATE OR REPLACE FUNCTION enforce_legal_acceptance_document_validity()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NEW.accepted_at > clock_timestamp() THEN
          RAISE EXCEPTION 'accepted_at cannot be in the future'
            USING ERRCODE = 'check_violation';
        END IF;

        IF NOT EXISTS (
          SELECT 1
          FROM legal_documents
          WHERE id = NEW.legal_document_id
            AND published_at IS NOT NULL
            AND effective_at <= NEW.accepted_at
        ) THEN
          RAISE EXCEPTION 'legal_document must be published and effective at accepted_at'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;
    SQL
  end

  def down
    execute <<~SQL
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

      CREATE OR REPLACE FUNCTION enforce_legal_acceptance_document_validity()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF NOT EXISTS (
          SELECT 1
          FROM legal_documents
          WHERE id = NEW.legal_document_id
            AND published_at IS NOT NULL
            AND effective_at <= NEW.accepted_at
        ) THEN
          RAISE EXCEPTION 'legal_document must be published and effective at accepted_at'
            USING ERRCODE = 'check_violation';
        END IF;

        RETURN NEW;
      END;
      $$;
    SQL
  end
end
