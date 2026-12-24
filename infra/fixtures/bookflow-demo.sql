-- Explicit, local-only demo fixture. It is never loaded by the default runtime.
-- The caller must provide the configured issuer as the psql variable :issuer.
BEGIN;

SELECT set_config('bookflow.demo_issuer', :'issuer', false);

DO $$
DECLARE
  v_clinic_id UUID := '11111111-1111-1111-1111-111111111111';
  v_professional_id UUID := '22222222-2222-2222-2222-222222222222';
  v_service_id UUID := '33333333-3333-3333-3333-333333333333';
  v_schedule_id UUID := '55555555-5555-5555-5555-555555555555';
  v_owner_id UUID;
  v_secretary_id UUID;
  v_professional_user_id UUID;
BEGIN
  SELECT u.id INTO v_owner_id
  FROM users u JOIN user_auth_identities i ON i.user_id = u.id
  WHERE i.issuer = current_setting('bookflow.demo_issuer') AND i.subject = '10000000-0000-4000-8000-000000000003';
  SELECT u.id INTO v_secretary_id
  FROM users u JOIN user_auth_identities i ON i.user_id = u.id
  WHERE i.issuer = current_setting('bookflow.demo_issuer') AND i.subject = '10000000-0000-4000-8000-000000000004';
  SELECT u.id INTO v_professional_user_id
  FROM users u JOIN user_auth_identities i ON i.user_id = u.id
  WHERE i.issuer = current_setting('bookflow.demo_issuer') AND i.subject = '10000000-0000-4000-8000-000000000005';

  IF v_owner_id IS NULL OR v_secretary_id IS NULL OR v_professional_user_id IS NULL THEN
    RAISE EXCEPTION 'BookFlow demo requires administrative bootstrap identity mappings for issuer %', current_setting('bookflow.demo_issuer');
  END IF;

  INSERT INTO clinics (id, slug, name, timezone, publication_status)
  VALUES (v_clinic_id, 'bookflow-demo', 'BookFlow Demo Clinic', 'UTC', 'published')
  ON CONFLICT (id) DO NOTHING;
  IF NOT EXISTS (SELECT 1 FROM clinics WHERE id = v_clinic_id AND slug = 'bookflow-demo' AND name = 'BookFlow Demo Clinic' AND timezone = 'UTC' AND publication_status = 'published') THEN
    RAISE EXCEPTION 'Existing BookFlow demo clinic is inconsistent';
  END IF;

  INSERT INTO professionals (id, clinic_id, display_name, active)
  VALUES (v_professional_id, v_clinic_id, 'Dra. Ana Demo', true)
  ON CONFLICT (id) DO NOTHING;
  IF NOT EXISTS (SELECT 1 FROM professionals WHERE id = v_professional_id AND clinic_id = v_clinic_id AND display_name = 'Dra. Ana Demo' AND active) THEN
    RAISE EXCEPTION 'Existing BookFlow demo professional is inconsistent';
  END IF;

  INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active)
  VALUES (v_service_id, v_clinic_id, 'Consulta general', 30, 2500, true)
  ON CONFLICT (id) DO NOTHING;
  IF NOT EXISTS (SELECT 1 FROM services WHERE id = v_service_id AND clinic_id = v_clinic_id AND name = 'Consulta general' AND duration_minutes = 30 AND price_cents = 2500 AND active) THEN
    RAISE EXCEPTION 'Existing BookFlow demo service is inconsistent';
  END IF;

  INSERT INTO professional_services (professional_id, clinic_id, service_id)
  VALUES (v_professional_id, v_clinic_id, v_service_id)
  ON CONFLICT DO NOTHING;
  IF NOT EXISTS (SELECT 1 FROM professional_services WHERE professional_id = v_professional_id AND clinic_id = v_clinic_id AND service_id = v_service_id) THEN
    RAISE EXCEPTION 'Existing BookFlow demo professional-service association is inconsistent';
  END IF;

  INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time)
  VALUES (v_schedule_id, v_professional_id, 4, '09:00', '17:00')
  ON CONFLICT (id) DO NOTHING;
  IF NOT EXISTS (SELECT 1 FROM professional_schedules WHERE id = v_schedule_id AND professional_id = v_professional_id AND day_of_week = 4 AND start_time = '09:00' AND end_time = '17:00') THEN
    RAISE EXCEPTION 'Existing BookFlow demo schedule is inconsistent';
  END IF;

  INSERT INTO clinic_memberships (clinic_id, user_id, status)
  VALUES (v_clinic_id, v_owner_id, 'active'), (v_clinic_id, v_secretary_id, 'active'), (v_clinic_id, v_professional_user_id, 'active')
  ON CONFLICT (clinic_id, user_id) DO NOTHING;
  INSERT INTO clinic_membership_roles (clinic_id, user_id, role)
  VALUES (v_clinic_id, v_owner_id, 'owner'), (v_clinic_id, v_secretary_id, 'secretary'), (v_clinic_id, v_professional_user_id, 'professional')
  ON CONFLICT DO NOTHING;
  IF EXISTS (SELECT 1 FROM clinic_memberships WHERE clinic_id = v_clinic_id AND user_id IN (v_owner_id, v_secretary_id, v_professional_user_id) AND status <> 'active')
     OR NOT EXISTS (SELECT 1 FROM clinic_membership_roles WHERE clinic_id = v_clinic_id AND user_id = v_owner_id AND role = 'owner')
     OR NOT EXISTS (SELECT 1 FROM clinic_membership_roles WHERE clinic_id = v_clinic_id AND user_id = v_secretary_id AND role = 'secretary')
     OR NOT EXISTS (SELECT 1 FROM clinic_membership_roles WHERE clinic_id = v_clinic_id AND user_id = v_professional_user_id AND role = 'professional')
     OR EXISTS (SELECT 1 FROM clinic_membership_roles WHERE clinic_id = v_clinic_id AND ((user_id = v_owner_id AND role <> 'owner') OR (user_id = v_secretary_id AND role <> 'secretary') OR (user_id = v_professional_user_id AND role <> 'professional'))) THEN
    RAISE EXCEPTION 'Existing BookFlow demo memberships or roles are inconsistent';
  END IF;

  INSERT INTO professional_account_links (clinic_id, professional_id, user_id)
  VALUES (v_clinic_id, v_professional_id, v_professional_user_id)
  ON CONFLICT DO NOTHING;
  IF NOT EXISTS (SELECT 1 FROM professional_account_links WHERE clinic_id = v_clinic_id AND professional_id = v_professional_id AND user_id = v_professional_user_id) THEN
    RAISE EXCEPTION 'Existing BookFlow demo professional account linkage is inconsistent';
  END IF;
END $$;

COMMIT;
