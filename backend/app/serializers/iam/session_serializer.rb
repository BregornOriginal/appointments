# frozen_string_literal: true

module Iam
  class SessionSerializer
    def self.render(session, current_session: nil)
      {
        public_id: session.public_id,
        user_agent: session.user_agent,
        ip_address: session.ip_address,
        last_seen_at: session.last_seen_at&.iso8601,
        expires_at: session.expires_at&.iso8601,
        created_at: session.created_at&.iso8601,
        current: current_session.present? && session.id == current_session.id
      }
    end
  end
end
