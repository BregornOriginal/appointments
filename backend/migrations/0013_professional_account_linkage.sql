ALTER TYPE clinic_operational_audit_operation
  ADD VALUE 'professional_account_link';
ALTER TYPE clinic_operational_audit_operation
  ADD VALUE 'professional_account_unlink';
ALTER TYPE clinic_operational_audit_operation
  ADD VALUE 'professional_account_membership_unlink';
ALTER TYPE clinic_operational_audit_operation
  ADD VALUE 'clinic_membership_change';

ALTER TYPE clinic_operational_audit_target
  ADD VALUE 'professional_account';
ALTER TYPE clinic_operational_audit_target
  ADD VALUE 'clinic_membership';

CREATE TABLE professional_account_links (
  clinic_id UUID NOT NULL,
  professional_id UUID NOT NULL,
  user_id UUID NOT NULL,
  PRIMARY KEY (clinic_id, professional_id),
  CONSTRAINT professional_account_links_professional_uidx UNIQUE (professional_id),
  CONSTRAINT professional_account_links_clinic_user_uidx UNIQUE (clinic_id, user_id),
  CONSTRAINT professional_account_links_professional_fkey
    FOREIGN KEY (professional_id, clinic_id)
    REFERENCES professionals(id, clinic_id) ON DELETE RESTRICT,
  CONSTRAINT professional_account_links_user_fkey
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE RESTRICT,
  CONSTRAINT professional_account_links_membership_fkey
    FOREIGN KEY (clinic_id, user_id)
    REFERENCES clinic_memberships(clinic_id, user_id) ON DELETE RESTRICT
);

CREATE INDEX professional_account_links_user_idx
  ON professional_account_links (clinic_id, user_id);

ALTER TABLE clinic_operational_audit
  ADD COLUMN account_link_professional_id UUID,
  ADD COLUMN membership_target_user_id UUID;

ALTER TABLE clinic_operational_audit
  DROP CONSTRAINT clinic_operational_audit_state_consistency,
  DROP CONSTRAINT clinic_operational_audit_target_consistency;

ALTER TABLE clinic_operational_audit
  ADD CONSTRAINT clinic_operational_audit_account_link_professional_fkey
    FOREIGN KEY (account_link_professional_id, clinic_id)
    REFERENCES professionals(id, clinic_id) ON DELETE RESTRICT,
  ADD CONSTRAINT clinic_operational_audit_membership_target_fkey
    FOREIGN KEY (clinic_id, membership_target_user_id)
    REFERENCES clinic_memberships(clinic_id, user_id) ON DELETE RESTRICT,
  ADD CONSTRAINT clinic_operational_audit_state_consistency CHECK (
    operation::text = 'clinic_membership_change'
    OR (operation::text IN ('professional_create', 'service_create', 'professional_service_assign', 'professional_account_link') AND previous_state IS NULL)
    OR (operation::text NOT IN ('professional_create', 'service_create', 'professional_service_assign', 'professional_account_link', 'clinic_membership_change') AND previous_state IS NOT NULL)
  ),
  ADD CONSTRAINT clinic_operational_audit_target_consistency CHECK (
    (target_type::text = 'professional' AND operation::text IN ('professional_create','professional_rename','professional_deactivate','professional_reactivate') AND professional_target_id IS NOT NULL AND service_target_id IS NULL AND association_professional_id IS NULL AND association_service_id IS NULL AND schedule_professional_id IS NULL AND account_link_professional_id IS NULL AND membership_target_user_id IS NULL)
    OR (target_type::text = 'service' AND operation::text IN ('service_create','service_update','service_deactivate','service_reactivate') AND professional_target_id IS NULL AND service_target_id IS NOT NULL AND association_professional_id IS NULL AND association_service_id IS NULL AND schedule_professional_id IS NULL AND account_link_professional_id IS NULL AND membership_target_user_id IS NULL)
    OR (target_type::text = 'professional_service' AND operation::text IN ('professional_service_assign','professional_service_remove') AND professional_target_id IS NULL AND service_target_id IS NULL AND association_professional_id IS NOT NULL AND association_service_id IS NOT NULL AND schedule_professional_id IS NULL AND account_link_professional_id IS NULL AND membership_target_user_id IS NULL)
    OR (target_type::text = 'professional_schedule' AND operation::text = 'professional_schedule_replace' AND professional_target_id IS NULL AND service_target_id IS NULL AND association_professional_id IS NULL AND association_service_id IS NULL AND schedule_professional_id IS NOT NULL AND account_link_professional_id IS NULL AND membership_target_user_id IS NULL)
    OR (target_type::text = 'professional_account' AND operation::text IN ('professional_account_link','professional_account_unlink','professional_account_membership_unlink') AND professional_target_id IS NULL AND service_target_id IS NULL AND association_professional_id IS NULL AND association_service_id IS NULL AND schedule_professional_id IS NULL AND account_link_professional_id IS NOT NULL AND membership_target_user_id IS NULL)
    OR (target_type::text = 'clinic_membership' AND operation::text = 'clinic_membership_change' AND professional_target_id IS NULL AND service_target_id IS NULL AND association_professional_id IS NULL AND association_service_id IS NULL AND schedule_professional_id IS NULL AND account_link_professional_id IS NULL AND membership_target_user_id IS NOT NULL)
  );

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
  END IF;
  RETURN NEW;
END;
$$;
