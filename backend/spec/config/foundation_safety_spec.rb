# frozen_string_literal: true

require 'rails_helper'
require 'erb'

RSpec.describe 'Phase 1.1 configuration and eager_load safety' do
  describe 'backend/config/database.yml' do
    let(:template_path) { Rails.root.join('config/database.yml') }

    it 'contains no fallback to postgres superuser credentials' do
      raw = File.read(template_path)

      expect(raw).not_to match(/postgres:\/\/postgres/i)
      expect(raw).not_to match(/username:\s*postgres/i)
      expect(raw).not_to match(/password:\s*postgres/i)
    end

    it 'fails fast when required credentials for the active environment are missing' do
      original_env = ENV.to_h
      ENV['RAILS_ENV'] = 'production'
      ENV.delete('DATABASE_URL')

      expect do
        ERB.new(File.read(template_path)).result
      end.to raise_error(KeyError, /Missing required PostgreSQL environment variable: DATABASE_URL/)
    ensure
      ENV.replace(original_env)
    end
  end

  describe 'Zeitwerk eager_load isolation' do
    it 'eager loads active application classes without raising Rails 8 legacy errors' do
      expect { Rails.application.eager_load! }.not_to raise_error
    end
  end
end
