CREATE TYPE administrative_bootstrap_status AS ENUM ('pending', 'completed');

CREATE TABLE administrative_bootstrap_state (
  singleton_key TEXT PRIMARY KEY CHECK (singleton_key = 'global'),
  status administrative_bootstrap_status NOT NULL,
  user_id UUID REFERENCES users(id) ON DELETE RESTRICT,
  issuer TEXT,
  subject TEXT,
  completed_at TIMESTAMPTZ,
  CONSTRAINT administrative_bootstrap_state_consistency CHECK (
    (status = 'pending' AND user_id IS NULL AND issuer IS NULL AND subject IS NULL AND completed_at IS NULL)
    OR (status = 'completed' AND user_id IS NOT NULL AND issuer IS NOT NULL AND subject IS NOT NULL AND completed_at IS NOT NULL)
  )
);

INSERT INTO administrative_bootstrap_state(singleton_key, status) VALUES ('global', 'pending');
