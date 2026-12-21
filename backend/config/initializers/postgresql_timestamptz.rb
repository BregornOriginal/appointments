# frozen_string_literal: true

# Explicitly configure PostgreSQL adapter to store temporal instants as
# TIMESTAMPTZ (timestamp with time zone) by default (ADR-0007).
ActiveSupport.on_load(:active_record) do
  require 'active_record/connection_adapters/postgresql_adapter'
  ActiveRecord::ConnectionAdapters::PostgreSQLAdapter.datetime_type = :timestamptz
end
