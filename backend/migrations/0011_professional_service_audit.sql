ALTER TYPE clinic_operational_audit_operation ADD VALUE 'professional_service_assign';
ALTER TYPE clinic_operational_audit_operation ADD VALUE 'professional_service_remove';
ALTER TYPE clinic_operational_audit_target ADD VALUE 'professional_service';

ALTER TABLE clinic_operational_audit
  ADD COLUMN association_professional_id UUID,
  ADD COLUMN association_service_id UUID;

ALTER TABLE clinic_operational_audit
  DROP CONSTRAINT clinic_operational_audit_state_consistency,
  DROP CONSTRAINT clinic_operational_audit_target_consistency;

ALTER TABLE clinic_operational_audit
  ADD CONSTRAINT clinic_operational_audit_association_professional_fkey
    FOREIGN KEY (association_professional_id, clinic_id)
    REFERENCES professionals(id, clinic_id) ON DELETE RESTRICT,
  ADD CONSTRAINT clinic_operational_audit_association_service_fkey
    FOREIGN KEY (association_service_id, clinic_id)
    REFERENCES services(id, clinic_id) ON DELETE RESTRICT,
  ADD CONSTRAINT clinic_operational_audit_state_consistency CHECK (
    (operation::text IN ('professional_create', 'service_create', 'professional_service_assign') AND previous_state IS NULL)
    OR (operation::text NOT IN ('professional_create', 'service_create', 'professional_service_assign') AND previous_state IS NOT NULL)
  ),
  ADD CONSTRAINT clinic_operational_audit_target_consistency CHECK (
    (target_type::text = 'professional' AND professional_target_id IS NOT NULL AND service_target_id IS NULL AND association_professional_id IS NULL AND association_service_id IS NULL)
    OR (target_type::text = 'service' AND professional_target_id IS NULL AND service_target_id IS NOT NULL AND association_professional_id IS NULL AND association_service_id IS NULL)
    OR (target_type::text = 'professional_service' AND professional_target_id IS NULL AND service_target_id IS NULL AND association_professional_id IS NOT NULL AND association_service_id IS NOT NULL)
  );

CREATE OR REPLACE FUNCTION set_clinic_operational_audit_typed_target()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
  IF NEW.target_type::text = 'professional' THEN
    NEW.professional_target_id := NEW.target_id;
    NEW.service_target_id := NULL;
    NEW.association_professional_id := NULL;
    NEW.association_service_id := NULL;
  ELSIF NEW.target_type::text = 'service' THEN
    NEW.service_target_id := NEW.target_id;
    NEW.professional_target_id := NULL;
    NEW.association_professional_id := NULL;
    NEW.association_service_id := NULL;
  ELSIF NEW.target_type::text = 'professional_service' THEN
    NEW.association_professional_id := NEW.target_id;
    NEW.professional_target_id := NULL;
    NEW.service_target_id := NULL;
  END IF;
  RETURN NEW;
END;
$$;
