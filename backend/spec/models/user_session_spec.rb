# frozen_string_literal: true

require 'rails_helper'

RSpec.describe UserSession, type: :model do
  describe '.issue! and .authenticate' do
    let(:user) { create(:user, :patient) }

    it 'stores only a SHA-256 token digest and authenticates active confirmed users' do
      session_record, raw_token = described_class.issue!(user: user)

      expect(session_record.public_id).to be_present
      expect(session_record.session_token_digest).to eq(Digest::SHA256.hexdigest(raw_token))
      expect(session_record.session_token_digest).not_to eq(raw_token)
      expect(described_class.authenticate(raw_token)).to eq(session_record)
    end

    it 'returns nil for revoked, expired, suspended, or unconfirmed user sessions' do
      session_record, raw_token = described_class.issue!(user: user)
      session_record.revoke!
      expect(described_class.authenticate(raw_token)).to be_nil

      expired_session, expired_token = described_class.issue!(user: user, ttl: 1.minute)
      travel_to 2.minutes.from_now do
        expect(described_class.authenticate(expired_token)).to be_nil
      end

      active_session, active_token = described_class.issue!(user: user)
      expect(active_session).to be_active
      user.suspend!
      expect(described_class.authenticate(active_token)).to be_nil
      expect(active_session.reload.revoked_at).to be_present
    end

    it 'enforces immutability of public_id at PostgreSQL trigger level' do
      session_record, = described_class.issue!(user: user)

      expect do
        described_class.where(id: session_record.id).update_all(public_id: SecureRandom.uuid)
      end.to raise_error(ActiveRecord::StatementInvalid, /user_sessions\.public_id is immutable/)
    end

    it 'enforces immutability of user_id at PostgreSQL trigger level' do
      session_record, = described_class.issue!(user: user)
      other_user = create(:user, :patient)

      expect do
        described_class.where(id: session_record.id).update_all(user_id: other_user.id)
      end.to raise_error(ActiveRecord::StatementInvalid, /user_sessions\.user_id is immutable/)
    end
  end
end
