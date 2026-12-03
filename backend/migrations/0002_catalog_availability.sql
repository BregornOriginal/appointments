ALTER TABLE clinics ADD COLUMN slug TEXT;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM clinics WHERE slug IS NULL) THEN
    RAISE EXCEPTION 'Cannot add mandatory clinic slug: existing clinics require an approved slug';
  END IF;
END $$;
ALTER TABLE clinics ALTER COLUMN slug SET NOT NULL;
ALTER TABLE clinics ADD CONSTRAINT clinics_slug_format CHECK (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$');
CREATE UNIQUE INDEX clinics_slug_uidx ON clinics (slug);

ALTER TABLE professionals ADD COLUMN active BOOLEAN NOT NULL DEFAULT TRUE;
ALTER TABLE services ADD COLUMN active BOOLEAN NOT NULL DEFAULT TRUE;

CREATE TABLE professional_schedules (
  id UUID PRIMARY KEY,
  professional_id UUID NOT NULL REFERENCES professionals(id),
  day_of_week SMALLINT NOT NULL CHECK (day_of_week BETWEEN 0 AND 6),
  start_time TIME NOT NULL,
  end_time TIME NOT NULL CHECK (end_time > start_time),
  UNIQUE (professional_id, day_of_week, start_time, end_time)
);
CREATE INDEX professional_schedules_lookup_idx
  ON professional_schedules (professional_id, day_of_week, start_time);
