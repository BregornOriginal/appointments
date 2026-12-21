# frozen_string_literal: true

require_relative 'boot'

require 'rails'
require 'active_model/railtie'
require 'active_record/railtie'
require 'action_controller/railtie'
require 'action_mailer/railtie'

Bundler.require(*Rails.groups)

module BookflowApi
  class Application < Rails::Application
    config.load_defaults 8.1
    config.api_only = true

    # Preserve PostgreSQL check constraints, partial unique indexes, and exclusion constraints
    config.active_record.schema_format = :sql

    # Normalize application and database timestamps to UTC (ADR-0007)
    config.time_zone = 'UTC'
    config.active_record.default_timezone = :utc

    # Internationalization foundation (initial UI/locale: es-AR)
    config.i18n.available_locales = %i[es-AR en]
    config.i18n.default_locale = :'es-AR'
    config.i18n.fallbacks = %i[es-AR en]

    # Cookie & server-side session middleware foundation for Phase 1.2-1.3 (ADR-0008).
    # Authentication and revocable user_sessions are NOT implemented in Phase 1.0.
    config.middleware.use ActionDispatch::Cookies
    config.middleware.use ActionDispatch::Session::CookieStore,
                          key: '_appointments_session',
                          httponly: true,
                          same_site: :lax,
                          secure: Rails.env.production? || Rails.env.staging?

    config.autoload_paths << Rails.root.join('app/services')
    config.autoload_paths << Rails.root.join('app/serializers')
  end
end
