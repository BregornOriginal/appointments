# frozen_string_literal: true

# Same-origin routing (Vite /api proxy in dev, reverse proxy in staging/prod)
# is preferred to avoid unnecessary CORS complexity (ADR-0008).
# When an explicit cross-origin FRONTEND_ORIGIN is configured, restrict methods
# and enable credentials strictly for that origin.
Rails.application.config.middleware.insert_before 0, Rack::Cors do
  allow do
    origins ENV.fetch('FRONTEND_ORIGIN', 'http://localhost:5173')

    resource '/api/*',
             headers: :any,
             methods: %i[get post put patch delete options head],
             credentials: true
  end
end
