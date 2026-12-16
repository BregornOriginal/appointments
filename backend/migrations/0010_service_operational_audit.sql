ALTER TYPE clinic_operational_audit_operation ADD VALUE 'service_create';
ALTER TYPE clinic_operational_audit_operation ADD VALUE 'service_update';
ALTER TYPE clinic_operational_audit_operation ADD VALUE 'service_deactivate';
ALTER TYPE clinic_operational_audit_operation ADD VALUE 'service_reactivate';
ALTER TYPE clinic_operational_audit_target ADD VALUE 'service';

ALTER TABLE clinic_operational_audit
  ADD COLUMN professional_target_id UUID,
  ADD COLUMN service_target_id UUID;

UPDATE clinic_operational_audit
SET professional_target_id = target_id
WHERE target_type::text = 'professional';

ALTER TABLE clinic_operational_audit
  DROP CONSTRAINT clinic_operational_audit_target_id_clinic_id_fkey,
  DROP CONSTRAINT clinic_operational_audit_state_consistency,
  DROP CONSTRAINT clinic_operational_audit_target_consistency;

ALTER TABLE clinic_operational_audit
  ADD CONSTRAINT clinic_operational_audit_target_id_clinic_id_fkey
    FOREIGN KEY (professional_target_id, clinic_id)
    REFERENCES professionals(id, clinic_id) ON DELETE RESTRICT,
  ADD CONSTRAINT clinic_operational_audit_service_target_id_clinic_id_fkey
    FOREIGN KEY (service_target_id, clinic_id)
    REFERENCES services(id, clinic_id) ON DELETE RESTRICT,
  ADD CONSTRAINT clinic_operational_audit_state_consistency CHECK (
    (operation::text IN ('professional_create', 'service_create') AND previous_state IS NULL)
    OR (operation::text NOT IN ('professional_create', 'service_create') AND previous_state IS NOT NULL)
  ),
  ADD CONSTRAINT clinic_operational_audit_target_consistency CHECK (
    (target_type::text = 'professional' AND professional_target_id IS NOT NULL AND service_target_id IS NULL)
    OR (target_type::text = 'service' AND professional_target_id IS NULL AND service_target_id IS NOT NULL)
  );

CREATE FUNCTION set_clinic_operational_audit_typed_target()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
  IF NEW.target_type::text = 'professional' THEN
    NEW.professional_target_id := NEW.target_id;
    NEW.service_target_id := NULL;
  ELSIF NEW.target_type::text = 'service' THEN
    NEW.service_target_id := NEW.target_id;
    NEW.professional_target_id := NULL;
  END IF;
  RETURN NEW;
END;
$$;

CREATE TRIGGER clinic_operational_audit_typed_target_trigger
BEFORE INSERT ON clinic_operational_audit
FOR EACH ROW EXECUTE FUNCTION set_clinic_operational_audit_typed_target();
