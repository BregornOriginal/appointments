# frozen_string_literal: true

require 'rails_helper'

RSpec.describe AuditEvent, type: :model do
  describe 'validations and metadata hygiene (SEC-007)' do
    it 'is valid with actor, action, outcome, request_id, target, and sanitized metadata' do
      expect(build(:audit_event)).to be_valid
      expect(build(:audit_event, :system_event)).to be_valid
      expect(build(:audit_event, :without_target)).to be_valid
    end

    it 'validates outcome values at model and database levels' do
      %w[success failure denied].each do |valid_outcome|
        expect(build(:audit_event, outcome: valid_outcome)).to be_valid
      end

      invalid = build(:audit_event, outcome: 'unknown')
      expect(invalid).not_to be_valid
      expect do
        invalid.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /audit_events_outcome_check/)
    end

    it 'enforces target_type and target_id parity at model and database levels' do
      partial_type = build(:audit_event, target_type: 'User', target_id: nil)
      partial_id = build(:audit_event, target_type: nil, target_id: 42)

      expect(partial_type).not_to be_valid
      expect(partial_id).not_to be_valid

      expect do
        partial_type.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /audit_events_target_parity_check/)
    end

    it 'rejects forbidden sensitive keys in top-level and nested metadata' do
      forbidden_payloads = [
        { 'password' => 'secret' },
        { 'session_token' => 'abc' },
        { 'cookie' => 'sid=123' },
        { 'authorization' => 'Bearer xyz' },
        { 'nested' => { 'document_number' => '30123456' } },
        { 'nested' => { 'birth_date' => '1990-01-01' } }
      ]

      forbidden_payloads.each do |payload|
        event = build(:audit_event, metadata: payload)
        expect(event).not_to be_valid
        expect(event.errors[:metadata]).to be_present
      end
    end

    it 'rejects non-object JSONB metadata at database level' do
      expect do
        described_class.connection.execute(<<~SQL.squish)
          INSERT INTO audit_events (action, outcome, metadata, occurred_at, created_at)
          VALUES ('system.check', 'success', '["not-an-object"]'::jsonb, NOW(), NOW())
        SQL
      end.to raise_error(ActiveRecord::StatementInvalid, /audit_events_metadata_object_check/)
    end
  end

  describe 'append-only immutability with controlled future retention purge' do
    it 'always blocks updates at model and database levels' do
      event = create(:audit_event)

      expect { event.update!(action: 'tampered.action') }.to raise_error(ActiveRecord::ReadOnlyRecord)
      expect do
        described_class.where(id: event.id).update_all(action: 'tampered.action')
      end.to raise_error(ActiveRecord::StatementInvalid, /audit_events cannot be updated/)
    end

    it 'blocks deletion during normal operation at model and database levels' do
      event = create(:audit_event)

      expect { event.destroy! }.to raise_error(ActiveRecord::ReadOnlyRecord)
      expect do
        described_class.where(id: event.id).delete_all
      end.to raise_error(ActiveRecord::StatementInvalid, /PG::InsufficientPrivilege/)
    end

    it 'blocks deletion by the application role even when SET LOCAL purge flag is attempted' do
      event = create(:audit_event)

      expect do
        ActiveRecord::Base.transaction(requires_new: true) do
          described_class.connection.execute("SET LOCAL appointments.allow_audit_event_purge = 'on'")
          described_class.where(id: event.id).delete_all
        end
      end.to raise_error(
        ActiveRecord::StatementInvalid,
        /audit_events deletion requires an authorized database retention role/
      )

      expect(described_class.exists?(event.id)).to be(true)
    end
  end
end
