CREATE TYPE global_administrator_status AS ENUM ('active', 'inactive');

CREATE TABLE platform_authority_coordination (
  coordination_key TEXT PRIMARY KEY,
  CONSTRAINT platform_authority_coordination_singleton CHECK (coordination_key = 'global')
);

INSERT INTO platform_authority_coordination (coordination_key) VALUES ('global');

CREATE TABLE global_administrators (
  user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE RESTRICT,
  status global_administrator_status NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  revoked_at TIMESTAMPTZ,
  CONSTRAINT global_administrators_status_timestamps CHECK (
    (status = 'active' AND revoked_at IS NULL)
    OR (status = 'inactive' AND revoked_at IS NOT NULL AND revoked_at >= created_at)
  )
);
