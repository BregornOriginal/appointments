CREATE TABLE patient_profiles (
  user_id UUID PRIMARY KEY REFERENCES users(id),
  first_name TEXT NOT NULL,
  last_name TEXT NOT NULL,
  document_type TEXT,
  document_number TEXT,
  birth_date DATE,
  contact_email TEXT,
  phone TEXT,
  province TEXT,
  city TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CHECK (length(trim(first_name)) > 0),
  CHECK (length(trim(last_name)) > 0),
  CHECK ((document_type IS NULL) = (document_number IS NULL))
);
