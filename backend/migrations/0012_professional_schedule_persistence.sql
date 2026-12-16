ALTER TYPE clinic_operational_audit_operation
  ADD VALUE 'professional_schedule_replace';
ALTER TYPE clinic_operational_audit_target
  ADD VALUE 'professional_schedule';

ALTER TABLE professional_schedules
  ADD CONSTRAINT professional_schedules_start_before_end
    CHECK (end_time > start_time),
  ADD CONSTRAINT professional_schedules_no_24_hour_values
    CHECK (start_time::text NOT LIKE '24:%' AND end_time::text NOT LIKE '24:%');

ALTER TABLE professional_schedules
  ADD CONSTRAINT professional_schedules_no_overlaps
  EXCLUDE USING gist (
    professional_id WITH =,
    tsrange(
      date '2000-01-02' + day_of_week::integer + start_time,
      date '2000-01-02' + day_of_week::integer + end_time,
      '[)'
    ) WITH &&
  );

ALTER TABLE clinic_operational_audit
  ADD COLUMN schedule_professional_id UUID;

ALTER TABLE clinic_operational_audit
  DROP CONSTRAINT clinic_operational_audit_state_consistency,
  DROP CONSTRAINT clinic_operational_audit_target_consistency;

ALTER TABLE clinic_operational_audit
  ADD CONSTRAINT clinic_operational_audit_schedule_professional_fkey
    FOREIGN KEY (schedule_professional_id, clinic_id)
    REFERENCES professionals(id, clinic_id) ON DELETE RESTRICT,
  ADD CONSTRAINT clinic_operational_audit_state_consistency CHECK (
    (operation::text IN ('professional_create', 'service_create', 'professional_service_assign') AND previous_state IS NULL)
    OR (operation::text NOT IN ('professional_create', 'service_create', 'professional_service_assign') AND previous_state IS NOT NULL)
  ),
  ADD CONSTRAINT clinic_operational_audit_target_consistency CHECK (
    (target_type::text = 'professional' AND operation::text IN ('professional_create','professional_rename','professional_deactivate','professional_reactivate') AND professional_target_id IS NOT NULL AND service_target_id IS NULL AND association_professional_id IS NULL AND association_service_id IS NULL AND schedule_professional_id IS NULL)
    OR (target_type::text = 'service' AND operation::text IN ('service_create','service_update','service_deactivate','service_reactivate') AND professional_target_id IS NULL AND service_target_id IS NOT NULL AND association_professional_id IS NULL AND association_service_id IS NULL AND schedule_professional_id IS NULL)
    OR (target_type::text = 'professional_service' AND operation::text IN ('professional_service_assign','professional_service_remove') AND professional_target_id IS NULL AND service_target_id IS NULL AND association_professional_id IS NOT NULL AND association_service_id IS NOT NULL AND schedule_professional_id IS NULL)
    OR (target_type::text = 'professional_schedule' AND operation::text = 'professional_schedule_replace' AND professional_target_id IS NULL AND service_target_id IS NULL AND association_professional_id IS NULL AND association_service_id IS NULL AND schedule_professional_id IS NOT NULL)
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
    NEW.schedule_professional_id := NULL;
  ELSIF NEW.target_type::text = 'service' THEN
    NEW.service_target_id := NEW.target_id;
    NEW.professional_target_id := NULL;
    NEW.association_professional_id := NULL;
    NEW.association_service_id := NULL;
    NEW.schedule_professional_id := NULL;
  ELSIF NEW.target_type::text = 'professional_service' THEN
    NEW.association_professional_id := NEW.target_id;
    NEW.professional_target_id := NULL;
    NEW.service_target_id := NULL;
    NEW.schedule_professional_id := NULL;
  ELSIF NEW.target_type::text = 'professional_schedule' THEN
    NEW.schedule_professional_id := NEW.target_id;
    NEW.professional_target_id := NULL;
    NEW.service_target_id := NULL;
    NEW.association_professional_id := NULL;
    NEW.association_service_id := NULL;
  END IF;
  RETURN NEW;
END;
$$;
