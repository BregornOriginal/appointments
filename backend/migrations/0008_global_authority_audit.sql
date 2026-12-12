CREATE TYPE global_authority_audit_actor_type AS ENUM ('operator', 'authenticated_platform_administrator');

CREATE TABLE global_authority_audit (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  actor_type global_authority_audit_actor_type NOT NULL,
  operator_id TEXT,
  actor_user_id UUID REFERENCES users(id) ON DELETE RESTRICT,
  operation_type TEXT NOT NULL CHECK (operation_type IN ('grant', 'revoke', 'clinic_create', 'clinic_publish', 'clinic_unpublish', 'owner_assign', 'owner_revoke')),
  target_user_id UUID REFERENCES users(id) ON DELETE RESTRICT,
  target_clinic_id UUID REFERENCES clinics(id) ON DELETE RESTRICT,
  previous_state JSONB NOT NULL,
  resulting_state JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT global_authority_audit_actor_consistency CHECK (
    (actor_type = 'operator' AND operator_id IS NOT NULL AND operator_id ~ '[^[:space:]]' AND actor_user_id IS NULL)
    OR
    (actor_type = 'authenticated_platform_administrator' AND operator_id IS NULL AND actor_user_id IS NOT NULL)
  ),
  CONSTRAINT global_authority_audit_target_consistency CHECK (
    (operation_type IN ('grant', 'revoke') AND target_user_id IS NOT NULL AND target_clinic_id IS NULL)
    OR (operation_type IN ('clinic_create', 'clinic_publish', 'clinic_unpublish') AND target_user_id IS NULL AND target_clinic_id IS NOT NULL)
    OR (operation_type IN ('owner_assign', 'owner_revoke') AND target_user_id IS NOT NULL AND target_clinic_id IS NOT NULL)
  ),
  CONSTRAINT global_authority_audit_operation_actor_consistency CHECK (
    (operation_type IN ('grant', 'revoke') AND actor_type = 'operator')
    OR (operation_type IN ('clinic_create', 'clinic_publish', 'clinic_unpublish', 'owner_assign', 'owner_revoke') AND actor_type = 'authenticated_platform_administrator')
  )
);
