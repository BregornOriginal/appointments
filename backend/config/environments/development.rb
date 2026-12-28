# frozen_string_literal: true

require 'active_support/core_ext/integer/time'

Rails.application.configure do
  config.enable_reloading = true
  config.eager_load = false
  config.consider_all_requests_local = true
  config.cache_store = :memory_store
  config.active_record.migration_error = :page_load
  config.active_record.verbose_query_logs = true

  # Action Mailer: capture emails locally with Letter Opener (no external delivery)
  config.action_mailer.delivery_method = :letter_opener
  config.action_mailer.perform_deliveries = true
  config.action_mailer.raise_delivery_errors = true
  config.action_mailer.default_url_options = {
    host: ENV.fetch('APP_HOST', 'localhost:3000'),
    protocol: 'http'
  }
end
