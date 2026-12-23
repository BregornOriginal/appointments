CREATE TYPE account_creation_type AS ENUM ('clinic_owner', 'professional', 'secretary');

CREATE TABLE account_creation_audit (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  actor_user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  target_user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  account_type account_creation_type NOT NULL,
  clinic_id UUID REFERENCES clinics(id) ON DELETE RESTRICT,
  external_subject TEXT NOT NULL CHECK (external_subject ~ '[^[:space:]]'),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT account_creation_audit_clinic_requirement CHECK (
    (account_type = 'clinic_owner' AND clinic_id IS NULL)
    OR (account_type IN ('professional', 'secretary') AND clinic_id IS NOT NULL)
  )
);
