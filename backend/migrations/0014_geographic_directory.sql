CREATE TABLE georef_snapshots (
  snapshot_id TEXT PRIMARY KEY,
  schema_version INTEGER NOT NULL,
  admission_sequence BIGINT NOT NULL UNIQUE CHECK (admission_sequence > 0),
  provinces_sha256 TEXT NOT NULL CHECK (provinces_sha256 ~ '^[0-9a-f]{64}$'),
  localities_sha256 TEXT NOT NULL CHECK (localities_sha256 ~ '^[0-9a-f]{64}$'),
  imported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT georef_snapshots_id_nonblank CHECK (length(btrim(snapshot_id)) > 0),
  CONSTRAINT georef_snapshots_schema_version_v1 CHECK (schema_version = 1),
  CONSTRAINT georef_snapshots_content_identity_unique
    UNIQUE (schema_version, provinces_sha256, localities_sha256)
);

CREATE TABLE georef_catalog_state (
  singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
  active_snapshot_id TEXT REFERENCES georef_snapshots(snapshot_id) ON DELETE RESTRICT,
  activated_at TIMESTAMPTZ,
  CONSTRAINT georef_catalog_state_activation_pair CHECK
    ((active_snapshot_id IS NULL) = (activated_at IS NULL))
);

INSERT INTO georef_catalog_state (singleton, active_snapshot_id, activated_at)
VALUES (TRUE, NULL, NULL);

CREATE TABLE geographic_provinces (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  source TEXT NOT NULL,
  snapshot_id TEXT NOT NULL REFERENCES georef_snapshots(snapshot_id) ON DELETE RESTRICT,
  CONSTRAINT geographic_provinces_id_nonempty CHECK (length(btrim(id)) > 0),
  CONSTRAINT geographic_provinces_name_nonempty CHECK (length(btrim(name)) > 0),
  CONSTRAINT geographic_provinces_source_nonempty CHECK (length(btrim(source)) > 0)
);

CREATE TABLE geographic_localities (
  id TEXT PRIMARY KEY,
  province_id TEXT NOT NULL REFERENCES geographic_provinces(id) ON DELETE RESTRICT,
  name TEXT NOT NULL,
  department_id TEXT,
  department_name TEXT,
  category TEXT NOT NULL,
  source TEXT NOT NULL,
  last_seen_snapshot_id TEXT NOT NULL REFERENCES georef_snapshots(snapshot_id) ON DELETE RESTRICT,
  retired_in_snapshot_id TEXT REFERENCES georef_snapshots(snapshot_id) ON DELETE RESTRICT,
  available BOOLEAN NOT NULL DEFAULT TRUE,
  CONSTRAINT geographic_localities_id_nonempty CHECK (length(btrim(id)) > 0),
  CONSTRAINT geographic_localities_name_nonempty CHECK (length(btrim(name)) > 0),
  CONSTRAINT geographic_localities_category_nonempty CHECK (length(btrim(category)) > 0),
  CONSTRAINT geographic_localities_source_nonempty CHECK (length(btrim(source)) > 0),
  CONSTRAINT geographic_localities_department_pair CHECK (
    (department_id IS NULL) = (department_name IS NULL)
    AND (department_id IS NULL OR length(btrim(department_id)) > 0)
    AND (department_name IS NULL OR length(btrim(department_name)) > 0)
  ),
  CONSTRAINT geographic_localities_lifecycle CHECK
    (available = (retired_in_snapshot_id IS NULL))
);

CREATE INDEX geographic_localities_province_name_idx
  ON geographic_localities (province_id, name, id);

CREATE TABLE clinic_directory_profiles (
  clinic_id UUID PRIMARY KEY REFERENCES clinics(id) ON DELETE RESTRICT,
  locality_id TEXT REFERENCES geographic_localities(id) ON DELETE RESTRICT,
  address_line TEXT,
  postal_code TEXT,
  public_phone TEXT,
  public_email TEXT,
  website_url TEXT,
  short_description TEXT,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT clinic_directory_description_length
    CHECK (short_description IS NULL OR char_length(short_description) <= 1000),
  CONSTRAINT clinic_directory_field_lengths CHECK (
    (address_line IS NULL OR char_length(address_line) <= 250)
    AND (postal_code IS NULL OR char_length(postal_code) <= 20)
    AND (public_phone IS NULL OR char_length(public_phone) <= 50)
    AND (public_email IS NULL OR char_length(public_email) <= 254)
    AND (website_url IS NULL OR char_length(website_url) <= 2048)
  ),
  CONSTRAINT clinic_directory_nonempty_values CHECK (
    (address_line IS NULL OR length(btrim(address_line)) > 0)
    AND (postal_code IS NULL OR length(btrim(postal_code)) > 0)
    AND (public_phone IS NULL OR length(btrim(public_phone)) > 0)
    AND (public_email IS NULL OR length(btrim(public_email)) > 0)
    AND (website_url IS NULL OR length(btrim(website_url)) > 0)
    AND (short_description IS NULL OR length(btrim(short_description)) > 0)
  )
);

CREATE INDEX clinic_directory_profiles_locality_idx
  ON clinic_directory_profiles (locality_id);

CREATE FUNCTION georef_reject_snapshot_mutation() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'accepted georef snapshot metadata is immutable'
    USING ERRCODE = '55006', CONSTRAINT = 'georef_snapshots_immutable';
END;
$$;

CREATE FUNCTION georef_reject_truncate() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'geographic catalog tables cannot be truncated'
    USING ERRCODE = '55006', CONSTRAINT = 'geographic_catalog_truncate_protected';
END;
$$;

CREATE FUNCTION georef_guard_catalog_state() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  old_sequence BIGINT;
  new_sequence BIGINT;
BEGIN
  IF NEW.active_snapshot_id IS NOT DISTINCT FROM OLD.active_snapshot_id
     AND NEW.activated_at IS DISTINCT FROM OLD.activated_at THEN
    RAISE EXCEPTION 'activation timestamp cannot change without active snapshot change'
      USING ERRCODE = '55006', CONSTRAINT = 'georef_catalog_state_activation_immutable';
  END IF;
  IF OLD.active_snapshot_id IS NOT NULL AND NEW.active_snapshot_id IS NULL THEN
    RAISE EXCEPTION 'initialized catalog cannot be reset'
      USING ERRCODE = '55006', CONSTRAINT = 'georef_catalog_state_initialized';
  END IF;
  IF NEW.active_snapshot_id IS NOT NULL
     AND OLD.active_snapshot_id IS NOT NULL
     AND NEW.active_snapshot_id <> OLD.active_snapshot_id THEN
    SELECT admission_sequence INTO old_sequence FROM georef_snapshots
      WHERE snapshot_id = OLD.active_snapshot_id;
    SELECT admission_sequence INTO new_sequence FROM georef_snapshots
      WHERE snapshot_id = NEW.active_snapshot_id;
    IF new_sequence <= old_sequence THEN
      RAISE EXCEPTION 'active snapshot cannot move backward'
        USING ERRCODE = '55006', CONSTRAINT = 'georef_catalog_state_forward_only';
    END IF;
  END IF;
  RETURN NEW;
END;
$$;

CREATE FUNCTION georef_reject_catalog_delete() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'catalog singleton deletion is prohibited'
    USING ERRCODE = '55006', CONSTRAINT = 'georef_catalog_state_singleton';
END;
$$;

CREATE FUNCTION georef_guard_province() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'DELETE' THEN
    RAISE EXCEPTION 'province deletion is prohibited'
      USING ERRCODE = '55006', CONSTRAINT = 'geographic_provinces_immutable';
  END IF;
  IF OLD.id <> NEW.id THEN
    RAISE EXCEPTION 'province identity is immutable'
      USING ERRCODE = '55006', CONSTRAINT = 'geographic_provinces_identity_immutable';
  END IF;
  RETURN NEW;
END;
$$;

CREATE FUNCTION georef_guard_locality() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  old_sequence BIGINT;
  new_sequence BIGINT;
BEGIN
  IF TG_OP = 'INSERT' THEN
    IF NEW.retired_in_snapshot_id IS NOT NULL THEN
      RAISE EXCEPTION 'new locality identities must start active'
        USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_initial_active';
    END IF;
    RETURN NEW;
  END IF;
  IF TG_OP = 'DELETE' THEN
    RAISE EXCEPTION 'locality deletion is prohibited'
      USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_immutable';
  END IF;
  IF OLD.id <> NEW.id OR OLD.province_id <> NEW.province_id THEN
    RAISE EXCEPTION 'locality identity and province association are immutable'
      USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_identity_immutable';
  END IF;
  IF OLD.retired_in_snapshot_id IS NOT NULL THEN
    IF NEW.retired_in_snapshot_id IS DISTINCT FROM OLD.retired_in_snapshot_id THEN
      RAISE EXCEPTION 'retirement snapshot is immutable'
        USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_retirement_immutable';
    END IF;
    IF NEW.available OR NEW.name <> OLD.name OR NEW.category <> OLD.category
       OR NEW.source <> OLD.source OR NEW.department_id IS DISTINCT FROM OLD.department_id
       OR NEW.department_name IS DISTINCT FROM OLD.department_name THEN
      RAISE EXCEPTION 'retired locality state and descriptive fields are immutable'
        USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_retired_immutable';
    END IF;
    IF NEW.last_seen_snapshot_id <> OLD.last_seen_snapshot_id THEN
      SELECT admission_sequence INTO old_sequence FROM georef_snapshots
        WHERE snapshot_id = OLD.retired_in_snapshot_id;
      SELECT admission_sequence INTO new_sequence FROM georef_snapshots
        WHERE snapshot_id = NEW.last_seen_snapshot_id;
      IF new_sequence <= old_sequence THEN
        RAISE EXCEPTION 'retired locality observation must follow retirement snapshot'
          USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_retired_observation_order';
      END IF;
    END IF;
  END IF;
  IF OLD.retired_in_snapshot_id IS NULL AND NEW.retired_in_snapshot_id IS NOT NULL THEN
    IF NEW.name <> OLD.name OR NEW.category <> OLD.category OR NEW.source <> OLD.source
       OR NEW.department_id IS DISTINCT FROM OLD.department_id
       OR NEW.department_name IS DISTINCT FROM OLD.department_name THEN
      RAISE EXCEPTION 'retirement cannot mutate locality description or source'
        USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_retirement_immutable';
    END IF;
    IF NEW.last_seen_snapshot_id <> OLD.last_seen_snapshot_id THEN
      RAISE EXCEPTION 'retirement must preserve last seen snapshot'
        USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_retirement_last_seen';
    END IF;
    SELECT admission_sequence INTO old_sequence FROM georef_snapshots
      WHERE snapshot_id = OLD.last_seen_snapshot_id;
    SELECT admission_sequence INTO new_sequence FROM georef_snapshots
      WHERE snapshot_id = NEW.retired_in_snapshot_id;
    IF new_sequence <= old_sequence THEN
      RAISE EXCEPTION 'retirement snapshot must follow last seen snapshot'
        USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_retirement_order';
    END IF;
  END IF;
  IF OLD.last_seen_snapshot_id <> NEW.last_seen_snapshot_id THEN
    SELECT admission_sequence INTO old_sequence FROM georef_snapshots
      WHERE snapshot_id = OLD.last_seen_snapshot_id;
    SELECT admission_sequence INTO new_sequence FROM georef_snapshots
      WHERE snapshot_id = NEW.last_seen_snapshot_id;
    IF new_sequence < old_sequence THEN
      RAISE EXCEPTION 'last seen snapshot cannot move backward'
        USING ERRCODE = '55006', CONSTRAINT = 'geographic_localities_last_seen_forward_only';
    END IF;
  END IF;
  RETURN NEW;
END;
$$;

CREATE TRIGGER georef_snapshots_immutable_update
BEFORE UPDATE ON georef_snapshots FOR EACH ROW EXECUTE FUNCTION georef_reject_snapshot_mutation();
CREATE TRIGGER georef_snapshots_immutable_delete
BEFORE DELETE ON georef_snapshots FOR EACH ROW EXECUTE FUNCTION georef_reject_snapshot_mutation();
CREATE TRIGGER georef_snapshots_truncate_protected
BEFORE TRUNCATE ON georef_snapshots FOR EACH STATEMENT EXECUTE FUNCTION georef_reject_truncate();

CREATE TRIGGER georef_catalog_state_guard
BEFORE UPDATE ON georef_catalog_state FOR EACH ROW EXECUTE FUNCTION georef_guard_catalog_state();
CREATE TRIGGER georef_catalog_state_delete_protected
BEFORE DELETE ON georef_catalog_state FOR EACH ROW EXECUTE FUNCTION georef_reject_catalog_delete();
CREATE TRIGGER georef_catalog_state_truncate_protected
BEFORE TRUNCATE ON georef_catalog_state FOR EACH STATEMENT EXECUTE FUNCTION georef_reject_truncate();

CREATE TRIGGER geographic_provinces_guard
BEFORE UPDATE OR DELETE ON geographic_provinces FOR EACH ROW EXECUTE FUNCTION georef_guard_province();
CREATE TRIGGER geographic_provinces_truncate_protected
BEFORE TRUNCATE ON geographic_provinces FOR EACH STATEMENT EXECUTE FUNCTION georef_reject_truncate();

CREATE TRIGGER geographic_localities_guard
BEFORE INSERT OR UPDATE OR DELETE ON geographic_localities FOR EACH ROW EXECUTE FUNCTION georef_guard_locality();
CREATE TRIGGER geographic_localities_truncate_protected
BEFORE TRUNCATE ON geographic_localities FOR EACH STATEMENT EXECUTE FUNCTION georef_reject_truncate();
