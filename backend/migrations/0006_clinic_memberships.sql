CREATE TYPE clinic_membership_status AS ENUM ('active', 'inactive');
CREATE TYPE clinic_membership_role AS ENUM ('owner', 'secretary', 'professional');

ALTER TABLE clinic_memberships RENAME TO clinic_memberships_legacy;

CREATE TABLE clinic_memberships (
  clinic_id UUID NOT NULL REFERENCES clinics(id) ON DELETE RESTRICT,
  user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  status clinic_membership_status NOT NULL,
  PRIMARY KEY (clinic_id, user_id)
);

CREATE TABLE clinic_membership_roles (
  clinic_id UUID NOT NULL,
  user_id UUID NOT NULL,
  role clinic_membership_role NOT NULL,
  PRIMARY KEY (clinic_id, user_id, role),
  FOREIGN KEY (clinic_id, user_id)
    REFERENCES clinic_memberships(clinic_id, user_id) ON DELETE CASCADE
);

CREATE TABLE clinic_membership_legacy_roles (
  clinic_id UUID NOT NULL REFERENCES clinics(id) ON DELETE RESTRICT,
  user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  legacy_role TEXT NOT NULL CHECK (legacy_role IN ('owner', 'admin')),
  source_migration TEXT NOT NULL DEFAULT '0001_initial',
  migrated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (clinic_id, user_id)
);

CREATE INDEX clinic_memberships_user_id_idx
  ON clinic_memberships (user_id, clinic_id);
CREATE INDEX clinic_membership_roles_role_lookup_idx
  ON clinic_membership_roles (clinic_id, role, user_id);
CREATE INDEX clinic_membership_legacy_roles_user_id_idx
  ON clinic_membership_legacy_roles (user_id, clinic_id);

INSERT INTO clinic_membership_legacy_roles (clinic_id, user_id, legacy_role)
SELECT clinic_id, user_id, role
FROM clinic_memberships_legacy;

INSERT INTO clinic_memberships (clinic_id, user_id, status)
SELECT clinic_id, user_id,
       CASE WHEN role = 'owner' THEN 'active'::clinic_membership_status
            ELSE 'inactive'::clinic_membership_status END
FROM clinic_memberships_legacy;

INSERT INTO clinic_membership_roles (clinic_id, user_id, role)
SELECT clinic_id, user_id, 'owner'::clinic_membership_role
FROM clinic_memberships_legacy
WHERE role = 'owner';

DO $$
DECLARE
  legacy_count bigint;
  membership_count bigint;
  provenance_count bigint;
  owner_role_count bigint;
  invalid_admin_count bigint;
  mismatch_count bigint;
BEGIN
  SELECT count(*) INTO legacy_count FROM clinic_memberships_legacy;
  SELECT count(*) INTO membership_count FROM clinic_memberships;
  SELECT count(*) INTO provenance_count FROM clinic_membership_legacy_roles;
  SELECT count(*) INTO owner_role_count
    FROM clinic_membership_roles WHERE role = 'owner';
  SELECT count(*) INTO invalid_admin_count
    FROM clinic_memberships m
    JOIN clinic_membership_legacy_roles l USING (clinic_id, user_id)
    LEFT JOIN clinic_membership_roles r USING (clinic_id, user_id)
    WHERE l.legacy_role = 'admin' AND (m.status <> 'inactive' OR r.user_id IS NOT NULL);
  SELECT count(*) INTO mismatch_count
    FROM (
      SELECT l.clinic_id, l.user_id, l.role AS legacy_role,
             p.legacy_role, m.status::text,
             (r.user_id IS NOT NULL) AS has_role
      FROM clinic_memberships_legacy l
      LEFT JOIN clinic_membership_legacy_roles p USING (clinic_id, user_id)
      LEFT JOIN clinic_memberships m USING (clinic_id, user_id)
      LEFT JOIN clinic_membership_roles r
        ON r.clinic_id = l.clinic_id AND r.user_id = l.user_id
       AND r.role = 'owner'
      WHERE p.clinic_id IS NULL
         OR m.clinic_id IS NULL
         OR p.legacy_role <> l.role
         OR (l.role = 'owner' AND (m.status::text <> 'active' OR NOT (r.user_id IS NOT NULL)))
         OR (l.role = 'admin' AND (m.status::text <> 'inactive' OR r.user_id IS NOT NULL))
      UNION ALL
      SELECT p.clinic_id, p.user_id, NULL, p.legacy_role, m.status::text, FALSE
      FROM clinic_membership_legacy_roles p
      LEFT JOIN clinic_memberships_legacy l USING (clinic_id, user_id)
      LEFT JOIN clinic_memberships m USING (clinic_id, user_id)
      WHERE l.clinic_id IS NULL
    ) mismatches;

  IF legacy_count <> membership_count
     OR legacy_count <> provenance_count
     OR owner_role_count <> (SELECT count(*) FROM clinic_memberships_legacy WHERE role = 'owner')
     OR invalid_admin_count <> 0
     OR mismatch_count <> 0 THEN
    RAISE EXCEPTION 'clinic membership migration verification failed';
  END IF;
END $$;

DROP TABLE clinic_memberships_legacy;
