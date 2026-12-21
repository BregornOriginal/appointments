ALTER TABLE clinic_operational_audit
  ADD COLUMN directory_profile_target_clinic_id UUID;

ALTER TABLE clinic_operational_audit
  ADD CONSTRAINT clinic_operational_audit_directory_profile_target_fkey
    FOREIGN KEY (directory_profile_target_clinic_id)
    REFERENCES clinics(id) ON DELETE RESTRICT;

ALTER TABLE clinic_operational_audit
  DROP CONSTRAINT clinic_operational_audit_state_consistency,
  DROP CONSTRAINT clinic_operational_audit_target_consistency;

ALTER TABLE clinic_operational_audit
  ADD CONSTRAINT clinic_operational_audit_state_consistency CHECK ((
    operation::text = 'clinic_membership_change'
    OR (operation::text = 'clinic_directory_profile_replace'
      AND (
        (previous_state IS NULL AND jsonb_typeof(resulting_state) = 'object')
        OR (jsonb_typeof(previous_state) = 'object'
          AND jsonb_typeof(resulting_state) = 'object')
        OR (jsonb_typeof(previous_state) = 'object'
          AND jsonb_typeof(resulting_state) = 'null')
      ))
    OR (operation::text IN (
      'professional_create', 'service_create',
      'professional_service_assign', 'professional_account_link'
    ) AND previous_state IS NULL)
    OR (operation::text NOT IN (
      'professional_create', 'service_create',
      'professional_service_assign', 'professional_account_link',
      'clinic_membership_change', 'clinic_directory_profile_replace'
    ) AND previous_state IS NOT NULL)
  ) IS TRUE),
  ADD CONSTRAINT clinic_operational_audit_target_consistency CHECK ((
    (target_type::text = 'professional'
      AND operation::text IN ('professional_create','professional_rename','professional_deactivate','professional_reactivate')
      AND professional_target_id IS NOT NULL
      AND service_target_id IS NULL AND association_professional_id IS NULL
      AND association_service_id IS NULL AND schedule_professional_id IS NULL
      AND account_link_professional_id IS NULL AND membership_target_user_id IS NULL
      AND directory_profile_target_clinic_id IS NULL)
    OR (target_type::text = 'service'
      AND operation::text IN ('service_create','service_update','service_deactivate','service_reactivate')
      AND professional_target_id IS NULL AND service_target_id IS NOT NULL
      AND association_professional_id IS NULL AND association_service_id IS NULL
      AND schedule_professional_id IS NULL AND account_link_professional_id IS NULL
      AND membership_target_user_id IS NULL AND directory_profile_target_clinic_id IS NULL)
    OR (target_type::text = 'professional_service'
      AND operation::text IN ('professional_service_assign','professional_service_remove')
      AND professional_target_id IS NULL AND service_target_id IS NULL
      AND association_professional_id IS NOT NULL AND association_service_id IS NOT NULL
      AND schedule_professional_id IS NULL AND account_link_professional_id IS NULL
      AND membership_target_user_id IS NULL AND directory_profile_target_clinic_id IS NULL)
    OR (target_type::text = 'professional_schedule'
      AND operation::text = 'professional_schedule_replace'
      AND professional_target_id IS NULL AND service_target_id IS NULL
      AND association_professional_id IS NULL AND association_service_id IS NULL
      AND schedule_professional_id IS NOT NULL AND account_link_professional_id IS NULL
      AND membership_target_user_id IS NULL AND directory_profile_target_clinic_id IS NULL)
    OR (target_type::text = 'professional_account'
      AND operation::text IN ('professional_account_link','professional_account_unlink','professional_account_membership_unlink')
      AND professional_target_id IS NULL AND service_target_id IS NULL
      AND association_professional_id IS NULL AND association_service_id IS NULL
      AND schedule_professional_id IS NULL AND account_link_professional_id IS NOT NULL
      AND membership_target_user_id IS NULL AND directory_profile_target_clinic_id IS NULL)
    OR (target_type::text = 'clinic_membership'
      AND operation::text = 'clinic_membership_change'
      AND professional_target_id IS NULL AND service_target_id IS NULL
      AND association_professional_id IS NULL AND association_service_id IS NULL
      AND schedule_professional_id IS NULL AND account_link_professional_id IS NULL
      AND membership_target_user_id IS NOT NULL
      AND directory_profile_target_clinic_id IS NULL)
    OR (target_type::text = 'clinic_directory_profile'
      AND operation::text = 'clinic_directory_profile_replace'
      AND directory_profile_target_clinic_id IS NOT NULL
      AND directory_profile_target_clinic_id = clinic_id
      AND target_id = clinic_id
      AND professional_target_id IS NULL AND service_target_id IS NULL
      AND association_professional_id IS NULL AND association_service_id IS NULL
      AND schedule_professional_id IS NULL AND account_link_professional_id IS NULL
      AND membership_target_user_id IS NULL)
  ) IS TRUE);

CREATE OR REPLACE FUNCTION set_clinic_operational_audit_typed_target()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
  NEW.professional_target_id := NULL;
  NEW.service_target_id := NULL;
  NEW.association_professional_id := NULL;
  NEW.schedule_professional_id := NULL;
  NEW.account_link_professional_id := NULL;
  NEW.membership_target_user_id := NULL;
  NEW.directory_profile_target_clinic_id := NULL;
  IF NEW.target_type::text = 'professional' THEN
    NEW.association_service_id := NULL;
    NEW.professional_target_id := NEW.target_id;
  ELSIF NEW.target_type::text = 'service' THEN
    NEW.association_service_id := NULL;
    NEW.service_target_id := NEW.target_id;
  ELSIF NEW.target_type::text = 'professional_service' THEN
    NEW.association_professional_id := NEW.target_id;
  ELSIF NEW.target_type::text = 'professional_schedule' THEN
    NEW.association_service_id := NULL;
    NEW.schedule_professional_id := NEW.target_id;
  ELSIF NEW.target_type::text = 'professional_account' THEN
    NEW.association_service_id := NULL;
    NEW.account_link_professional_id := NEW.target_id;
  ELSIF NEW.target_type::text = 'clinic_membership' THEN
    NEW.association_service_id := NULL;
    NEW.membership_target_user_id := NEW.target_id;
  ELSIF NEW.target_type::text = 'clinic_directory_profile' THEN
    NEW.association_service_id := NULL;
    NEW.directory_profile_target_clinic_id := NEW.target_id;
  END IF;
  RETURN NEW;
END;
$$;
