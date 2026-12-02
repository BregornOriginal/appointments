# frozen_string_literal: true

require_relative "boot"

require "rails"
require "active_model/railtie"
require "active_record/railtie"
require "action_controller/railtie"

Bundler.require(*Rails.groups)

module BookflowApi
  class Application < Rails::Application
    config.load_defaults 7.1
    config.api_only = true

    # Preserve PostgreSQL exclusion constraints and check constraints accurately
    config.active_record.schema_format = :sql
    config.time_zone = "UTC"
    config.active_record.default_timezone = :utc

    config.autoload_paths << Rails.root.join("app/services")
    config.autoload_paths << Rails.root.join("app/serializers")
  end
end
