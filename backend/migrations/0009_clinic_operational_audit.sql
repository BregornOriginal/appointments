CREATE TYPE clinic_operational_audit_operation AS ENUM (
  'professional_create',
  'professional_rename',
  'professional_deactivate',
  'professional_reactivate'
);

CREATE TYPE clinic_operational_audit_target AS ENUM ('professional');

CREATE TABLE clinic_operational_audit (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  actor_user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  clinic_id UUID NOT NULL REFERENCES clinics(id) ON DELETE RESTRICT,
  operation clinic_operational_audit_operation NOT NULL,
  target_type clinic_operational_audit_target NOT NULL,
  target_id UUID NOT NULL,
  previous_state JSONB,
  resulting_state JSONB NOT NULL,
  occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (target_id, clinic_id) REFERENCES professionals(id, clinic_id) ON DELETE RESTRICT,
  CONSTRAINT clinic_operational_audit_state_consistency CHECK (
    (operation = 'professional_create' AND previous_state IS NULL)
    OR (operation <> 'professional_create' AND previous_state IS NOT NULL)
  ),
  CONSTRAINT clinic_operational_audit_target_consistency CHECK (
    target_type = 'professional'
  )
);

CREATE INDEX clinic_operational_audit_clinic_time_idx
  ON clinic_operational_audit (clinic_id, occurred_at, id);
CREATE INDEX clinic_operational_audit_target_idx
  ON clinic_operational_audit (target_type, target_id, occurred_at, id);
