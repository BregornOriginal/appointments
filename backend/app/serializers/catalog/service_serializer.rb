# frozen_string_literal: true

module Catalog
  class ServiceSerializer
    def self.render(service)
      {
        public_id: service.public_id,
        name: service.name,
        description: service.description,
        duration_minutes: service.duration_minutes,
        price_cents: service.price_cents,
        currency: service.currency,
        active: service.active,
        created_at: service.created_at&.iso8601,
        updated_at: service.updated_at&.iso8601
      }
    end

    def self.render_public(service)
      {
        public_id: service.public_id,
        name: service.name,
        description: service.description,
        duration_minutes: service.duration_minutes,
        price_cents: service.price_cents,
        currency: service.currency
      }
    end
  end
end
