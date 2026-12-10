CREATE TABLE user_auth_identities (
  issuer TEXT NOT NULL CHECK (issuer ~ '[^[:space:]]'),
  subject TEXT NOT NULL CHECK (subject ~ '[^[:space:]]'),
  user_id UUID NOT NULL REFERENCES users(id),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (issuer, subject)
);

CREATE INDEX user_auth_identities_user_id_idx
  ON user_auth_identities (user_id);
