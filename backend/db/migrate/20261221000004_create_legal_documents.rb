# frozen_string_literal: true

class CreateLegalDocuments < ActiveRecord::Migration[8.1]
  def up
    create_table :legal_documents, id: :bigint do |t|
      t.string :document_type, limit: 40, null: false
      t.string :version, limit: 32, null: false
      t.string :locale, limit: 16, null: false, default: 'es-AR'
      t.string :title, limit: 255, null: false
      t.text :content, null: false
      t.string :content_digest, limit: 64, null: false
      t.timestamptz :published_at
      t.timestamptz :effective_at, null: false

      t.timestamps
    end

    add_index :legal_documents,
              %i[document_type version locale],
              unique: true,
              name: 'index_legal_documents_on_type_version_locale'
    add_index :legal_documents,
              %i[document_type locale effective_at],
              name: 'index_legal_documents_on_type_locale_effective_at'

    add_check_constraint :legal_documents,
                         "document_type IN ('terms_of_service', 'privacy_notice', 'data_consent')",
                         name: 'legal_documents_type_check'
    add_check_constraint :legal_documents,
                         'length(btrim(version)) > 0 AND length(btrim(locale)) > 0 AND ' \
                         'length(btrim(title)) > 0 AND length(btrim(content)) > 0',
                         name: 'legal_documents_non_blank_fields_check'
    add_check_constraint :legal_documents,
                         "content_digest ~ '^[0-9a-f]{64}$'",
                         name: 'legal_documents_content_digest_format_check'
    add_check_constraint :legal_documents,
                         "content_digest = encode(sha256(convert_to(content, 'UTF8')), 'hex')",
                         name: 'legal_documents_content_digest_integrity_check'
    add_check_constraint :legal_documents,
                         'published_at IS NULL OR effective_at >= published_at',
                         name: 'legal_documents_effective_at_check'

    execute <<~SQL
      CREATE OR REPLACE FUNCTION enforce_legal_documents_published_immutability()
      RETURNS trigger
      LANGUAGE plpgsql
      AS $$
      BEGIN
        IF OLD.published_at IS NOT NULL THEN
          RAISE EXCEPTION 'published legal_documents are immutable and cannot be modified or deleted'
            USING ERRCODE = 'check_violation';
        END IF;

        IF TG_OP = 'DELETE' THEN
          RETURN OLD;
        END IF;

        RETURN NEW;
      END;
      $$;

      CREATE TRIGGER trg_legal_documents_published_immutability
      BEFORE UPDATE OR DELETE ON legal_documents
      FOR EACH ROW
      EXECUTE FUNCTION enforce_legal_documents_published_immutability();
    SQL
  end

  def down
    execute <<~SQL
      DROP TRIGGER IF EXISTS trg_legal_documents_published_immutability ON legal_documents;
      DROP FUNCTION IF EXISTS enforce_legal_documents_published_immutability();
    SQL

    drop_table :legal_documents
  end
end
