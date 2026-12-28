# frozen_string_literal: true

require 'spec_helper'
ENV['RAILS_ENV'] ||= 'test'
require_relative '../config/environment'

abort('The Rails environment is running in production mode!') if Rails.env.production?
require 'rspec/rails'

Rails.root.glob('spec/support/**/*.rb').sort.each { |f| require f }

begin
  # Use check_all_pending! instead of maintain_test_schema! so RSpec never invokes
  # db:test:purge (DROP/CREATE DATABASE), which requires CREATEDB privileges forbidden
  # by our least-privilege appointments_app role (ADR-0010, SEC-008).
  ActiveRecord::Migration.check_all_pending!
rescue ActiveRecord::PendingMigrationError => e
  abort e.to_s.strip
end

RSpec.configure do |config|
  config.include FactoryBot::Syntax::Methods
  config.include ActiveSupport::Testing::TimeHelpers
  config.include AuthRequestHelpers, type: :request
  config.use_transactional_fixtures = true
  config.infer_spec_type_from_file_location!
  config.filter_rails_from_backtrace!

  config.before do
    Rails.cache.clear
    ActionMailer::Base.deliveries.clear
  end
end
