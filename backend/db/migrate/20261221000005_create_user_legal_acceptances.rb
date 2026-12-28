# frozen_string_literal: true

class CreateUserLegalAcceptances < ActiveRecord::Migration[8.1]
  def up
    create_table :user_legal_acceptances, id: :bigint do |t|
      t.references :user, null: false, foreign_key: { on_delete: :restrict }, index: false
      t.references :legal_document, null: false, foreign_key: { on_delete: :restrict }, index: true
      t.timestamptz :accepted_at, null: false
      t.timestamptz :created_at, null: false
    end

    add_index :user_legal_acceptances,
              %i[user_id legal_document_id],
              unique: true,
              name: 'index_user_legal_acceptances_on_user_and_document'

    execute <<~SQL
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

      CREATE TRIGGER trg_user_legal_acceptances_document_validity
      BEFORE INSERT ON user_legal_acceptances
      FOR EACH ROW
      EXECUTE FUNCTION enforce_legal_acceptance_document_validity();

      CREATE OR REPLACE FUNCTION enforce_user_legal_acceptances_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        RAISE EXCEPTION 'user_legal_acceptances are immutable'
          USING ERRCODE = 'check_violation';
      END;
      $$;

      CREATE TRIGGER trg_user_legal_acceptances_immutability
      BEFORE UPDATE OR DELETE ON user_legal_acceptances
      FOR EACH ROW
      EXECUTE FUNCTION enforce_user_legal_acceptances_immutability();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_user_legal_acceptances_immutability ON user_legal_acceptances;
      DROP FUNCTION IF EXISTS enforce_user_legal_acceptances_immutability();
      DROP TRIGGER IF EXISTS trg_user_legal_acceptances_document_validity ON user_legal_acceptances;
      DROP FUNCTION IF EXISTS enforce_legal_acceptance_document_validity();
    SQL

    drop_table :user_legal_acceptances
  end
end
