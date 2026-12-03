CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TYPE clinic_publication_status AS ENUM ('draft', 'published');
CREATE TYPE appointment_status AS ENUM ('confirmed', 'completed', 'cancelled');

CREATE TABLE users (
  id UUID PRIMARY KEY,
  external_subject TEXT NOT NULL UNIQUE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE clinics (
  id UUID PRIMARY KEY,
  name TEXT NOT NULL,
  timezone TEXT NOT NULL CHECK (timezone <> ''),
  publication_status clinic_publication_status NOT NULL DEFAULT 'draft',
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE clinic_memberships (
  clinic_id UUID NOT NULL REFERENCES clinics(id),
  user_id UUID NOT NULL REFERENCES users(id),
  role TEXT NOT NULL CHECK (role IN ('owner', 'admin')),
  PRIMARY KEY (clinic_id, user_id)
);
CREATE TABLE professionals (
  id UUID PRIMARY KEY,
  clinic_id UUID NOT NULL REFERENCES clinics(id),
  display_name TEXT NOT NULL,
  UNIQUE (id, clinic_id)
);
CREATE TABLE services (
  id UUID PRIMARY KEY,
  clinic_id UUID NOT NULL REFERENCES clinics(id),
  name TEXT NOT NULL,
  duration_minutes INTEGER NOT NULL CHECK (duration_minutes > 0),
  price_cents INTEGER NOT NULL CHECK (price_cents >= 0),
  UNIQUE (id, clinic_id)
);
CREATE TABLE professional_services (
  professional_id UUID NOT NULL,
  clinic_id UUID NOT NULL,
  service_id UUID NOT NULL,
  PRIMARY KEY (professional_id, service_id),
  FOREIGN KEY (professional_id, clinic_id) REFERENCES professionals(id, clinic_id),
  FOREIGN KEY (service_id, clinic_id) REFERENCES services(id, clinic_id)
);
CREATE TABLE appointments (
  id UUID PRIMARY KEY,
  clinic_id UUID NOT NULL REFERENCES clinics(id),
  patient_id UUID NOT NULL REFERENCES users(id),
  professional_id UUID NOT NULL,
  service_id UUID NOT NULL,
  starts_at TIMESTAMPTZ NOT NULL,
  ends_at TIMESTAMPTZ NOT NULL CHECK (ends_at > starts_at),
  status appointment_status NOT NULL DEFAULT 'confirmed',
  appointment_range TSTZRANGE GENERATED ALWAYS AS (tstzrange(starts_at, ends_at, '[)')) STORED,
  FOREIGN KEY (professional_id, clinic_id) REFERENCES professionals(id, clinic_id),
  FOREIGN KEY (service_id, clinic_id) REFERENCES services(id, clinic_id),
  CONSTRAINT appointments_no_overlapping_availability
    EXCLUDE USING gist (professional_id WITH =, appointment_range WITH &&)
    WHERE (status IN ('confirmed', 'completed'))
);
CREATE INDEX appointments_clinic_starts_at_idx ON appointments (clinic_id, starts_at);
