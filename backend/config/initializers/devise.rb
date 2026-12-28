# frozen_string_literal: true

# Minimal Devise 5.0 configuration for Phase 1.1 IAM persistence foundation.
# Authentication endpoints and routes (devise_for) are intentionally deferred to Phase 1.2 (ADR-0008).
Devise.setup do |config|
  config.mailer_sender = ENV.fetch('MAILER_FROM_ADDRESS', 'no-reply@appointments.local')

  require 'devise/orm/active_record'

  # Scope authentication and recovery explicitly by account_type (BR-003, ADR-0003).
  config.authentication_keys = %i[email account_type]
  config.reset_password_keys = %i[email account_type]
  config.confirmation_keys = %i[email account_type]

  config.case_insensitive_keys = [:email]
  config.strip_whitespace_keys = [:email]

  config.skip_session_storage = [:http_auth]
  config.stretches = Rails.env.test? ? 1 : 12

  config.reconfirmable = true
  config.confirm_within = 24.hours
  config.reset_password_within = 2.hours

  # Prevent account enumeration via generic responses (SEC-003).
  config.paranoid = true

  # API-only application (no HTML navigational redirects).
  config.navigational_formats = []
end
