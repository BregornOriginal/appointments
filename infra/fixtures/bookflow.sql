-- Disposable business fixtures only. Identity rows are created by OIDC provisioning.
INSERT INTO clinics (id, slug, name, timezone, publication_status)
VALUES ('11111111-1111-1111-1111-111111111111', 'bookflow-demo', 'BookFlow Demo Clinic', 'UTC', 'published')
ON CONFLICT (id) DO NOTHING;
INSERT INTO professionals (id, clinic_id, display_name, active)
VALUES ('22222222-2222-2222-2222-222222222222', '11111111-1111-1111-1111-111111111111', 'Dra. Ana Demo', true)
ON CONFLICT (id) DO NOTHING;
INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active)
VALUES ('33333333-3333-3333-3333-333333333333', '11111111-1111-1111-1111-111111111111', 'Consulta general', 30, 2500, true)
ON CONFLICT (id) DO NOTHING;
INSERT INTO professional_services (professional_id, clinic_id, service_id)
VALUES ('22222222-2222-2222-2222-222222222222', '11111111-1111-1111-1111-111111111111', '33333333-3333-3333-3333-333333333333')
ON CONFLICT DO NOTHING;
INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time)
VALUES ('55555555-5555-5555-5555-555555555555', '22222222-2222-2222-2222-222222222222', 4, '09:00', '17:00')
ON CONFLICT (id) DO NOTHING;
