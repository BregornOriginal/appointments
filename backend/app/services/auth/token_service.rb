# frozen_string_literal: true

module Auth
  class TokenService
    PURPOSE = :api_auth
    EXPIRES_IN = 24.hours

    def self.issue(user)
      verifier.generate({ user_id: user.id }, expires_in: EXPIRES_IN, purpose: PURPOSE)
    end

    def self.verify(token)
      return nil if token.blank?

      payload = verifier.verified(token, purpose: PURPOSE)
      user_id = payload.is_a?(Hash) ? (payload["user_id"] || payload[:user_id]) : nil
      return nil unless user_id

      User.find_by(id: user_id)
    end

    def self.verifier
      Rails.application.message_verifier(PURPOSE)
    end
  end
end
