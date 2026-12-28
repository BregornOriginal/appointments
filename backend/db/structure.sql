SET statement_timeout = 0;
SET lock_timeout = 0;
SET idle_in_transaction_session_timeout = 0;
SET transaction_timeout = 0;
SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;
SELECT pg_catalog.set_config('search_path', '', false);
SET check_function_bodies = false;
SET xmloption = content;
SET client_min_messages = warning;
SET row_security = off;

--
-- Name: btree_gist; Type: EXTENSION; Schema: -; Owner: -
--

CREATE EXTENSION IF NOT EXISTS btree_gist WITH SCHEMA public;


--
-- Name: EXTENSION btree_gist; Type: COMMENT; Schema: -; Owner: -
--

COMMENT ON EXTENSION btree_gist IS 'support for indexing common datatypes in GiST';


--
-- Name: enforce_audit_events_controlled_delete(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_audit_events_controlled_delete() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
DECLARE
  is_authorized_purger boolean := false;
BEGIN
  -- Deny-by-default authorization (SEC-004):
  -- Only a PostgreSQL superuser or a member of a dedicated non-application
  -- retention role (`appointments_audit_purger`) may delete audit_events,
  -- and only when explicitly opted in via transaction-local GUC.
  -- No runtime application role (regardless of environment/name) can enable purge.
  SELECT (
    r.rolsuper
    OR (
      EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'appointments_audit_purger')
      AND pg_has_role(current_user, 'appointments_audit_purger', 'MEMBER')
    )
  )
  INTO is_authorized_purger
  FROM pg_roles r
  WHERE r.rolname = current_user;

  IF NOT COALESCE(is_authorized_purger, false)
     OR current_setting('appointments.allow_audit_event_purge', true) IS DISTINCT FROM 'on' THEN
    RAISE EXCEPTION 'audit_events deletion requires an authorized database retention role'
      USING ERRCODE = 'insufficient_privilege';
  END IF;

  RETURN OLD;
END;
$$;


--
-- Name: enforce_audit_events_no_update(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_audit_events_no_update() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  RAISE EXCEPTION 'audit_events cannot be updated'
    USING ERRCODE = 'check_violation';
END;
$$;


--
-- Name: enforce_clinics_integrity(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_clinics_integrity() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF TG_OP = 'UPDATE' THEN
    IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
      RAISE EXCEPTION 'clinics.public_id is immutable'
        USING ERRCODE = 'check_violation';
    END IF;

    IF NEW.organization_id IS DISTINCT FROM OLD.organization_id THEN
      RAISE EXCEPTION 'clinics.organization_id is immutable'
        USING ERRCODE = 'check_violation';
    END IF;
  END IF;

  IF NEW.published = TRUE THEN
    IF NOT EXISTS (
      SELECT 1
      FROM organizations
      WHERE id = NEW.organization_id
        AND status = 'approved'
    ) THEN
      RAISE EXCEPTION 'clinic can only be published when its organization is approved'
        USING ERRCODE = 'check_violation';
    END IF;

    IF NEW.address_line IS NULL OR length(btrim(NEW.address_line)) = 0
       OR NEW.city IS NULL OR length(btrim(NEW.city)) = 0
       OR NEW.province IS NULL OR length(btrim(NEW.province)) = 0 THEN
      RAISE EXCEPTION 'clinic requires address_line, city, and province before publication'
        USING ERRCODE = 'check_violation';
    END IF;
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_legal_acceptance_document_validity(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_legal_acceptance_document_validity() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NEW.accepted_at > clock_timestamp() THEN
    RAISE EXCEPTION 'accepted_at cannot be in the future'
      USING ERRCODE = 'check_violation';
  END IF;

  IF NOT EXISTS (
    SELECT 1
    FROM legal_documents
    WHERE id = NEW.legal_document_id
      AND published_at IS NOT NULL
      AND effective_at <= NEW.accepted_at
  ) THEN
    RAISE EXCEPTION 'legal_document must be published and effective at accepted_at'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_legal_documents_published_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_legal_documents_published_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF OLD.published_at IS NOT NULL THEN
    RAISE EXCEPTION 'published legal_documents are immutable and cannot be modified or deleted'
      USING ERRCODE = 'check_violation';
  END IF;

  IF TG_OP = 'DELETE' THEN
    RETURN OLD;
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_org_invitation_preconditions(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_org_invitation_preconditions() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF TG_OP = 'INSERT' THEN
    IF NOT EXISTS (
      SELECT 1
      FROM organizations
      WHERE id = NEW.organization_id
        AND status = 'approved'
    ) THEN
      RAISE EXCEPTION 'invitations can only be issued for approved organizations'
        USING ERRCODE = 'check_violation';
    END IF;

    IF NOT EXISTS (
      SELECT 1
      FROM organization_memberships
      WHERE organization_id = NEW.organization_id
        AND user_id = NEW.invited_by_user_id
        AND role = 'owner'
        AND status = 'active'
    ) THEN
      RAISE EXCEPTION 'invitations can only be issued by an active owner'
        USING ERRCODE = 'check_violation';
    END IF;
  END IF;

  IF TG_OP = 'UPDATE' AND NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'organization_invitations.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_org_membership_integrity(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_org_membership_integrity() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF TG_OP = 'UPDATE' AND NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'organization_memberships.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  IF NOT EXISTS (
    SELECT 1
    FROM users
    WHERE id = NEW.user_id
      AND account_type = 'clinic_staff'
  ) THEN
    RAISE EXCEPTION 'organization_memberships require clinic_staff users'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_organizations_public_id_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_organizations_public_id_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'organizations.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NEW;
END;
$$;


--
-- Name: enforce_patient_profile_user_account_type(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_patient_profile_user_account_type() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1
    FROM users
    WHERE id = NEW.user_id
      AND account_type = 'patient'
  ) THEN
    RAISE EXCEPTION 'patient_profiles can only belong to patient users'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_platform_membership_user_type(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_platform_membership_user_type() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1
    FROM users
    WHERE id = NEW.user_id
      AND account_type = 'platform_staff'
  ) THEN
    RAISE EXCEPTION 'platform_memberships require platform_staff users'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_professional_schedules_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_professional_schedules_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'professional_schedules.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  IF NEW.professional_id IS DISTINCT FROM OLD.professional_id THEN
    RAISE EXCEPTION 'professional_schedules.professional_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_professional_service_same_clinic(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_professional_service_same_clinic() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
DECLARE
  prof_clinic_id bigint;
  svc_clinic_id bigint;
BEGIN
  SELECT clinic_id INTO prof_clinic_id FROM professionals WHERE id = NEW.professional_id;
  SELECT clinic_id INTO svc_clinic_id FROM services WHERE id = NEW.service_id;

  IF prof_clinic_id IS NULL OR svc_clinic_id IS NULL OR prof_clinic_id <> svc_clinic_id THEN
    RAISE EXCEPTION 'professional and service must belong to the same clinic'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_professional_time_offs_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_professional_time_offs_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'professional_time_offs.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  IF NEW.professional_id IS DISTINCT FROM OLD.professional_id THEN
    RAISE EXCEPTION 'professional_time_offs.professional_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_professionals_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_professionals_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'professionals.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  IF NEW.clinic_id IS DISTINCT FROM OLD.clinic_id THEN
    RAISE EXCEPTION 'professionals.clinic_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_services_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_services_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'services.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  IF NEW.clinic_id IS DISTINCT FROM OLD.clinic_id THEN
    RAISE EXCEPTION 'services.clinic_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_user_legal_acceptances_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_user_legal_acceptances_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  RAISE EXCEPTION 'user_legal_acceptances are immutable'
    USING ERRCODE = 'check_violation';
END;
$$;


--
-- Name: enforce_user_sessions_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_user_sessions_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'user_sessions.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  IF NEW.user_id IS DISTINCT FROM OLD.user_id THEN
    RAISE EXCEPTION 'user_sessions.user_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_users_email_exclusivity(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_users_email_exclusivity() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
DECLARE
  normalized_email text := lower(btrim(NEW.email));
BEGIN
  -- Serialize concurrent writes sharing the same normalized email across transactions.
  PERFORM pg_advisory_xact_lock(hashtextextended(normalized_email, 0));

  IF NEW.account_type = 'platform_staff' THEN
    IF EXISTS (
      SELECT 1
      FROM users
      WHERE lower(email) = normalized_email
        AND id IS DISTINCT FROM NEW.id
    ) THEN
      RAISE EXCEPTION 'platform_staff email must be globally exclusive'
        USING ERRCODE = 'unique_violation',
              CONSTRAINT = 'users_platform_staff_email_exclusivity';
    END IF;
  ELSE
    IF EXISTS (
      SELECT 1
      FROM users
      WHERE lower(email) = normalized_email
        AND account_type = 'platform_staff'
        AND id IS DISTINCT FROM NEW.id
    ) THEN
      RAISE EXCEPTION 'email is reserved by a platform_staff account'
        USING ERRCODE = 'unique_violation',
              CONSTRAINT = 'users_platform_staff_email_exclusivity';
    END IF;
  END IF;

  RETURN NEW;
END;
$$;


--
-- Name: enforce_users_immutability(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.enforce_users_immutability() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF NEW.public_id IS DISTINCT FROM OLD.public_id THEN
    RAISE EXCEPTION 'users.public_id is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  IF NEW.account_type IS DISTINCT FROM OLD.account_type THEN
    RAISE EXCEPTION 'users.account_type is immutable'
      USING ERRCODE = 'check_violation';
  END IF;

  RETURN NEW;
END;
$$;


SET default_tablespace = '';

SET default_table_access_method = heap;

--
-- Name: ar_internal_metadata; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ar_internal_metadata (
    key character varying NOT NULL,
    value character varying,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL
);


--
-- Name: audit_events; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.audit_events (
    id bigint NOT NULL,
    actor_user_id bigint,
    action character varying(100) NOT NULL,
    outcome character varying(32) NOT NULL,
    request_id character varying(128),
    target_type character varying(100),
    target_id bigint,
    metadata jsonb DEFAULT '{}'::jsonb NOT NULL,
    occurred_at timestamp with time zone DEFAULT CURRENT_TIMESTAMP NOT NULL,
    created_at timestamp with time zone NOT NULL,
    actor_session_id bigint,
    organization_id bigint,
    CONSTRAINT audit_events_action_not_blank CHECK ((length(btrim((action)::text)) > 0)),
    CONSTRAINT audit_events_metadata_object_check CHECK ((jsonb_typeof(metadata) = 'object'::text)),
    CONSTRAINT audit_events_outcome_check CHECK (((outcome)::text = ANY (ARRAY[('success'::character varying)::text, ('failure'::character varying)::text, ('denied'::character varying)::text]))),
    CONSTRAINT audit_events_request_id_not_blank CHECK (((request_id IS NULL) OR (length(btrim((request_id)::text)) > 0))),
    CONSTRAINT audit_events_target_parity_check CHECK ((((target_type IS NULL) AND (target_id IS NULL)) OR ((target_type IS NOT NULL) AND (target_id IS NOT NULL) AND (length(btrim((target_type)::text)) > 0))))
);


--
-- Name: audit_events_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.audit_events_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: audit_events_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.audit_events_id_seq OWNED BY public.audit_events.id;


--
-- Name: clinics; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.clinics (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    organization_id bigint NOT NULL,
    name character varying(200) NOT NULL,
    slug character varying(120) NOT NULL,
    description text,
    address_line character varying(255),
    city character varying(100),
    province character varying(100),
    postal_code character varying(20),
    phone character varying(30),
    timezone character varying(64) DEFAULT 'America/Argentina/Buenos_Aires'::character varying NOT NULL,
    confirmation_mode character varying(20) DEFAULT 'manual'::character varying NOT NULL,
    published boolean DEFAULT false NOT NULL,
    published_at timestamp with time zone,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    slot_interval_minutes integer DEFAULT 15 NOT NULL,
    availability_horizon_days integer DEFAULT 30 NOT NULL,
    CONSTRAINT clinics_availability_horizon_days_check CHECK (((availability_horizon_days >= 1) AND (availability_horizon_days <= 365))),
    CONSTRAINT clinics_confirmation_mode_check CHECK (((confirmation_mode)::text = ANY ((ARRAY['automatic'::character varying, 'manual'::character varying])::text[]))),
    CONSTRAINT clinics_name_not_blank_check CHECK ((length(btrim((name)::text)) > 0)),
    CONSTRAINT clinics_slot_interval_minutes_check CHECK (((slot_interval_minutes >= 5) AND (slot_interval_minutes <= 120) AND ((slot_interval_minutes % 5) = 0))),
    CONSTRAINT clinics_slug_format_check CHECK (((slug)::text ~ '^[a-z0-9]+(?:-[a-z0-9]+)*$'::text)),
    CONSTRAINT clinics_timezone_not_blank_check CHECK ((length(btrim((timezone)::text)) > 0))
);


--
-- Name: clinics_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.clinics_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: clinics_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.clinics_id_seq OWNED BY public.clinics.id;


--
-- Name: legal_documents; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.legal_documents (
    id bigint NOT NULL,
    document_type character varying(40) NOT NULL,
    version character varying(32) NOT NULL,
    locale character varying(16) DEFAULT 'es-AR'::character varying NOT NULL,
    title character varying(255) NOT NULL,
    content text NOT NULL,
    content_digest character varying(64) NOT NULL,
    published_at timestamp with time zone,
    effective_at timestamp with time zone NOT NULL,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT legal_documents_content_digest_format_check CHECK (((content_digest)::text ~ '^[0-9a-f]{64}$'::text)),
    CONSTRAINT legal_documents_content_digest_integrity_check CHECK (((content_digest)::text = encode(sha256(convert_to(content, 'UTF8'::name)), 'hex'::text))),
    CONSTRAINT legal_documents_effective_at_check CHECK (((published_at IS NULL) OR (effective_at >= published_at))),
    CONSTRAINT legal_documents_non_blank_fields_check CHECK (((length(btrim((version)::text)) > 0) AND (length(btrim((locale)::text)) > 0) AND (length(btrim((title)::text)) > 0) AND (length(btrim(content)) > 0))),
    CONSTRAINT legal_documents_type_check CHECK (((document_type)::text = ANY (ARRAY[('terms_of_service'::character varying)::text, ('privacy_notice'::character varying)::text, ('data_consent'::character varying)::text])))
);


--
-- Name: legal_documents_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.legal_documents_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: legal_documents_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.legal_documents_id_seq OWNED BY public.legal_documents.id;


--
-- Name: organization_invitations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.organization_invitations (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    organization_id bigint NOT NULL,
    invited_by_user_id bigint NOT NULL,
    email character varying(255) NOT NULL,
    role character varying(32) DEFAULT 'secretary'::character varying NOT NULL,
    token_digest character varying(64) NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    accepted_at timestamp with time zone,
    accepted_by_user_id bigint,
    revoked_at timestamp with time zone,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT organization_invitations_email_normalized_check CHECK ((((email)::text = lower(btrim((email)::text))) AND (length((email)::text) > 0))),
    CONSTRAINT organization_invitations_exclusive_resolution_check CHECK (((accepted_at IS NULL) OR (revoked_at IS NULL))),
    CONSTRAINT organization_invitations_role_check CHECK (((role)::text = 'secretary'::text)),
    CONSTRAINT organization_invitations_token_digest_format_check CHECK (((token_digest)::text ~ '^[0-9a-f]{64}$'::text))
);


--
-- Name: organization_invitations_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.organization_invitations_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: organization_invitations_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.organization_invitations_id_seq OWNED BY public.organization_invitations.id;


--
-- Name: organization_memberships; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.organization_memberships (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    user_id bigint NOT NULL,
    organization_id bigint NOT NULL,
    role character varying(32) NOT NULL,
    status character varying(32) DEFAULT 'active'::character varying NOT NULL,
    revoked_at timestamp with time zone,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT organization_memberships_role_check CHECK (((role)::text = ANY ((ARRAY['owner'::character varying, 'secretary'::character varying])::text[]))),
    CONSTRAINT organization_memberships_status_check CHECK (((status)::text = ANY ((ARRAY['active'::character varying, 'suspended'::character varying, 'revoked'::character varying])::text[])))
);


--
-- Name: organization_memberships_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.organization_memberships_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: organization_memberships_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.organization_memberships_id_seq OWNED BY public.organization_memberships.id;


--
-- Name: organizations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.organizations (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    legal_name character varying(200) NOT NULL,
    display_name character varying(200) NOT NULL,
    tax_id character varying(32),
    contact_email character varying(255),
    contact_phone character varying(30),
    status character varying(32) DEFAULT 'draft'::character varying NOT NULL,
    submitted_at timestamp with time zone,
    approved_at timestamp with time zone,
    rejected_at timestamp with time zone,
    suspended_at timestamp with time zone,
    closed_at timestamp with time zone,
    rejection_reason text,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT organizations_contact_email_normalized_check CHECK (((contact_email IS NULL) OR (((contact_email)::text = lower(btrim((contact_email)::text))) AND (length((contact_email)::text) > 0)))),
    CONSTRAINT organizations_names_not_blank_check CHECK (((length(btrim((legal_name)::text)) > 0) AND (length(btrim((display_name)::text)) > 0))),
    CONSTRAINT organizations_status_check CHECK (((status)::text = ANY ((ARRAY['draft'::character varying, 'pending_review'::character varying, 'approved'::character varying, 'rejected'::character varying, 'suspended'::character varying, 'closed'::character varying])::text[])))
);


--
-- Name: organizations_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.organizations_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: organizations_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.organizations_id_seq OWNED BY public.organizations.id;


--
-- Name: patient_profiles; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.patient_profiles (
    id bigint NOT NULL,
    user_id bigint NOT NULL,
    birth_date date NOT NULL,
    document_type character varying(20),
    document_number character varying(32),
    document_country character varying(2),
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT patient_profiles_adult_birth_date_check CHECK (((birth_date >= '1900-01-01'::date) AND (birth_date <= ((((CURRENT_TIMESTAMP AT TIME ZONE 'America/Argentina/Buenos_Aires'::text))::date - '18 years'::interval))::date))),
    CONSTRAINT patient_profiles_document_parity_check CHECK ((((document_type IS NULL) AND (document_number IS NULL) AND (document_country IS NULL)) OR ((document_type IS NOT NULL) AND (document_number IS NOT NULL) AND (document_country IS NOT NULL) AND ((document_type)::text = ANY (ARRAY[('dni'::character varying)::text, ('passport'::character varying)::text, ('other'::character varying)::text])) AND (length(btrim((document_number)::text)) > 0) AND ((document_country)::text ~ '^[A-Z]{2}$'::text))))
);


--
-- Name: patient_profiles_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.patient_profiles_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: patient_profiles_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.patient_profiles_id_seq OWNED BY public.patient_profiles.id;


--
-- Name: platform_memberships; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.platform_memberships (
    id bigint NOT NULL,
    user_id bigint NOT NULL,
    role character varying(32) NOT NULL,
    status character varying(32) DEFAULT 'active'::character varying NOT NULL,
    granted_by_user_id bigint,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT platform_memberships_role_check CHECK (((role)::text = ANY ((ARRAY['super_admin'::character varying, 'operations_admin'::character varying, 'support_admin'::character varying])::text[]))),
    CONSTRAINT platform_memberships_status_check CHECK (((status)::text = ANY ((ARRAY['active'::character varying, 'suspended'::character varying, 'revoked'::character varying])::text[])))
);


--
-- Name: platform_memberships_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.platform_memberships_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: platform_memberships_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.platform_memberships_id_seq OWNED BY public.platform_memberships.id;


--
-- Name: professional_schedules; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.professional_schedules (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    professional_id bigint NOT NULL,
    day_of_week smallint NOT NULL,
    start_time time without time zone NOT NULL,
    end_time time without time zone NOT NULL,
    active boolean DEFAULT true NOT NULL,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT professional_schedules_day_of_week_check CHECK (((day_of_week >= 0) AND (day_of_week <= 6))),
    CONSTRAINT professional_schedules_end_after_start_check CHECK ((end_time > start_time))
);


--
-- Name: professional_schedules_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.professional_schedules_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: professional_schedules_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.professional_schedules_id_seq OWNED BY public.professional_schedules.id;


--
-- Name: professional_services; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.professional_services (
    id bigint NOT NULL,
    professional_id bigint NOT NULL,
    service_id bigint NOT NULL,
    created_at timestamp with time zone NOT NULL
);


--
-- Name: professional_services_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.professional_services_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: professional_services_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.professional_services_id_seq OWNED BY public.professional_services.id;


--
-- Name: professional_time_offs; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.professional_time_offs (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    professional_id bigint NOT NULL,
    starts_at timestamp with time zone NOT NULL,
    ends_at timestamp with time zone NOT NULL,
    reason character varying(160),
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT professional_time_offs_ends_after_starts_check CHECK ((ends_at > starts_at)),
    CONSTRAINT professional_time_offs_reason_not_blank_check CHECK (((reason IS NULL) OR (length(btrim((reason)::text)) > 0)))
);


--
-- Name: professional_time_offs_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.professional_time_offs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: professional_time_offs_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.professional_time_offs_id_seq OWNED BY public.professional_time_offs.id;


--
-- Name: professionals; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.professionals (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    clinic_id bigint NOT NULL,
    first_name character varying(100) NOT NULL,
    last_name character varying(100) NOT NULL,
    specialty character varying(120) NOT NULL,
    license_number character varying(64),
    bio text,
    active boolean DEFAULT true NOT NULL,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT professionals_required_fields_not_blank_check CHECK (((length(btrim((first_name)::text)) > 0) AND (length(btrim((last_name)::text)) > 0) AND (length(btrim((specialty)::text)) > 0)))
);


--
-- Name: professionals_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.professionals_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: professionals_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.professionals_id_seq OWNED BY public.professionals.id;


--
-- Name: profiles; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.profiles (
    id bigint NOT NULL,
    user_id bigint NOT NULL,
    first_name character varying(100) NOT NULL,
    last_name character varying(100) NOT NULL,
    phone character varying(30),
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT profiles_first_name_not_blank CHECK ((length(btrim((first_name)::text)) > 0)),
    CONSTRAINT profiles_last_name_not_blank CHECK ((length(btrim((last_name)::text)) > 0)),
    CONSTRAINT profiles_phone_not_blank CHECK (((phone IS NULL) OR (length(btrim((phone)::text)) > 0)))
);


--
-- Name: profiles_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.profiles_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: profiles_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.profiles_id_seq OWNED BY public.profiles.id;


--
-- Name: schema_migrations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.schema_migrations (
    version character varying NOT NULL
);


--
-- Name: services; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.services (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    clinic_id bigint NOT NULL,
    name character varying(160) NOT NULL,
    description text,
    duration_minutes integer NOT NULL,
    price_cents integer DEFAULT 0 NOT NULL,
    currency character varying(3) DEFAULT 'ARS'::character varying NOT NULL,
    active boolean DEFAULT true NOT NULL,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT services_currency_format_check CHECK (((currency)::text ~ '^[A-Z]{3}$'::text)),
    CONSTRAINT services_duration_range_check CHECK (((duration_minutes > 0) AND (duration_minutes <= 480))),
    CONSTRAINT services_name_not_blank_check CHECK ((length(btrim((name)::text)) > 0)),
    CONSTRAINT services_price_non_negative_check CHECK ((price_cents >= 0))
);


--
-- Name: services_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.services_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: services_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.services_id_seq OWNED BY public.services.id;


--
-- Name: user_legal_acceptances; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_legal_acceptances (
    id bigint NOT NULL,
    user_id bigint NOT NULL,
    legal_document_id bigint NOT NULL,
    accepted_at timestamp with time zone NOT NULL,
    created_at timestamp with time zone NOT NULL
);


--
-- Name: user_legal_acceptances_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.user_legal_acceptances_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: user_legal_acceptances_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.user_legal_acceptances_id_seq OWNED BY public.user_legal_acceptances.id;


--
-- Name: user_sessions; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.user_sessions (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    user_id bigint NOT NULL,
    session_token_digest character varying(64) NOT NULL,
    user_agent character varying(255),
    ip_address character varying(45),
    last_seen_at timestamp with time zone NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    revoked_at timestamp with time zone,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT user_sessions_expires_after_created_check CHECK ((expires_at > created_at)),
    CONSTRAINT user_sessions_token_digest_format_check CHECK (((session_token_digest)::text ~ '^[0-9a-f]{64}$'::text))
);


--
-- Name: user_sessions_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.user_sessions_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: user_sessions_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.user_sessions_id_seq OWNED BY public.user_sessions.id;


--
-- Name: users; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.users (
    id bigint NOT NULL,
    public_id uuid DEFAULT gen_random_uuid() NOT NULL,
    account_type character varying(32) NOT NULL,
    email character varying(255) NOT NULL,
    status character varying(32) DEFAULT 'active'::character varying NOT NULL,
    encrypted_password character varying(255) DEFAULT ''::character varying NOT NULL,
    confirmation_token character varying(255),
    confirmed_at timestamp with time zone,
    confirmation_sent_at timestamp with time zone,
    unconfirmed_email character varying(255),
    reset_password_token character varying(255),
    reset_password_sent_at timestamp with time zone,
    suspended_at timestamp with time zone,
    deactivated_at timestamp with time zone,
    created_at timestamp(6) with time zone NOT NULL,
    updated_at timestamp(6) with time zone NOT NULL,
    CONSTRAINT users_account_type_check CHECK (((account_type)::text = ANY (ARRAY[('patient'::character varying)::text, ('clinic_staff'::character varying)::text, ('platform_staff'::character varying)::text]))),
    CONSTRAINT users_email_normalized_check CHECK ((((email)::text = lower(btrim((email)::text))) AND (length((email)::text) > 0))),
    CONSTRAINT users_status_check CHECK (((status)::text = ANY (ARRAY[('active'::character varying)::text, ('suspended'::character varying)::text, ('deactivated'::character varying)::text])))
);


--
-- Name: users_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.users_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: users_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.users_id_seq OWNED BY public.users.id;


--
-- Name: audit_events id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_events ALTER COLUMN id SET DEFAULT nextval('public.audit_events_id_seq'::regclass);


--
-- Name: clinics id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clinics ALTER COLUMN id SET DEFAULT nextval('public.clinics_id_seq'::regclass);


--
-- Name: legal_documents id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.legal_documents ALTER COLUMN id SET DEFAULT nextval('public.legal_documents_id_seq'::regclass);


--
-- Name: organization_invitations id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_invitations ALTER COLUMN id SET DEFAULT nextval('public.organization_invitations_id_seq'::regclass);


--
-- Name: organization_memberships id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_memberships ALTER COLUMN id SET DEFAULT nextval('public.organization_memberships_id_seq'::regclass);


--
-- Name: organizations id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organizations ALTER COLUMN id SET DEFAULT nextval('public.organizations_id_seq'::regclass);


--
-- Name: patient_profiles id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.patient_profiles ALTER COLUMN id SET DEFAULT nextval('public.patient_profiles_id_seq'::regclass);


--
-- Name: platform_memberships id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.platform_memberships ALTER COLUMN id SET DEFAULT nextval('public.platform_memberships_id_seq'::regclass);


--
-- Name: professional_schedules id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_schedules ALTER COLUMN id SET DEFAULT nextval('public.professional_schedules_id_seq'::regclass);


--
-- Name: professional_services id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_services ALTER COLUMN id SET DEFAULT nextval('public.professional_services_id_seq'::regclass);


--
-- Name: professional_time_offs id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_time_offs ALTER COLUMN id SET DEFAULT nextval('public.professional_time_offs_id_seq'::regclass);


--
-- Name: professionals id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professionals ALTER COLUMN id SET DEFAULT nextval('public.professionals_id_seq'::regclass);


--
-- Name: profiles id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.profiles ALTER COLUMN id SET DEFAULT nextval('public.profiles_id_seq'::regclass);


--
-- Name: services id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.services ALTER COLUMN id SET DEFAULT nextval('public.services_id_seq'::regclass);


--
-- Name: user_legal_acceptances id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_legal_acceptances ALTER COLUMN id SET DEFAULT nextval('public.user_legal_acceptances_id_seq'::regclass);


--
-- Name: user_sessions id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_sessions ALTER COLUMN id SET DEFAULT nextval('public.user_sessions_id_seq'::regclass);


--
-- Name: users id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users ALTER COLUMN id SET DEFAULT nextval('public.users_id_seq'::regclass);


--
-- Name: ar_internal_metadata ar_internal_metadata_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ar_internal_metadata
    ADD CONSTRAINT ar_internal_metadata_pkey PRIMARY KEY (key);


--
-- Name: audit_events audit_events_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_events
    ADD CONSTRAINT audit_events_pkey PRIMARY KEY (id);


--
-- Name: clinics clinics_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clinics
    ADD CONSTRAINT clinics_pkey PRIMARY KEY (id);


--
-- Name: legal_documents legal_documents_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.legal_documents
    ADD CONSTRAINT legal_documents_pkey PRIMARY KEY (id);


--
-- Name: organization_invitations organization_invitations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_invitations
    ADD CONSTRAINT organization_invitations_pkey PRIMARY KEY (id);


--
-- Name: organization_memberships organization_memberships_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_memberships
    ADD CONSTRAINT organization_memberships_pkey PRIMARY KEY (id);


--
-- Name: organizations organizations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organizations
    ADD CONSTRAINT organizations_pkey PRIMARY KEY (id);


--
-- Name: patient_profiles patient_profiles_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.patient_profiles
    ADD CONSTRAINT patient_profiles_pkey PRIMARY KEY (id);


--
-- Name: platform_memberships platform_memberships_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.platform_memberships
    ADD CONSTRAINT platform_memberships_pkey PRIMARY KEY (id);


--
-- Name: professional_schedules professional_schedules_no_overlap; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_schedules
    ADD CONSTRAINT professional_schedules_no_overlap EXCLUDE USING gist (professional_id WITH =, day_of_week WITH =, int4range((EXTRACT(epoch FROM start_time))::integer, (EXTRACT(epoch FROM end_time))::integer, '[)'::text) WITH &&) WHERE ((active = true));


--
-- Name: professional_schedules professional_schedules_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_schedules
    ADD CONSTRAINT professional_schedules_pkey PRIMARY KEY (id);


--
-- Name: professional_services professional_services_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_services
    ADD CONSTRAINT professional_services_pkey PRIMARY KEY (id);


--
-- Name: professional_time_offs professional_time_offs_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_time_offs
    ADD CONSTRAINT professional_time_offs_pkey PRIMARY KEY (id);


--
-- Name: professionals professionals_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professionals
    ADD CONSTRAINT professionals_pkey PRIMARY KEY (id);


--
-- Name: profiles profiles_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.profiles
    ADD CONSTRAINT profiles_pkey PRIMARY KEY (id);


--
-- Name: schema_migrations schema_migrations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.schema_migrations
    ADD CONSTRAINT schema_migrations_pkey PRIMARY KEY (version);


--
-- Name: services services_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.services
    ADD CONSTRAINT services_pkey PRIMARY KEY (id);


--
-- Name: user_legal_acceptances user_legal_acceptances_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_legal_acceptances
    ADD CONSTRAINT user_legal_acceptances_pkey PRIMARY KEY (id);


--
-- Name: user_sessions user_sessions_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_sessions
    ADD CONSTRAINT user_sessions_pkey PRIMARY KEY (id);


--
-- Name: users users_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_pkey PRIMARY KEY (id);


--
-- Name: index_audit_events_on_action_outcome_occurred_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_audit_events_on_action_outcome_occurred_at ON public.audit_events USING btree (action, outcome, occurred_at);


--
-- Name: index_audit_events_on_actor_session_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_audit_events_on_actor_session_id ON public.audit_events USING btree (actor_session_id);


--
-- Name: index_audit_events_on_actor_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_audit_events_on_actor_user_id ON public.audit_events USING btree (actor_user_id);


--
-- Name: index_audit_events_on_occurred_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_audit_events_on_occurred_at ON public.audit_events USING btree (occurred_at);


--
-- Name: index_audit_events_on_organization_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_audit_events_on_organization_id ON public.audit_events USING btree (organization_id);


--
-- Name: index_audit_events_on_request_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_audit_events_on_request_id ON public.audit_events USING btree (request_id) WHERE (request_id IS NOT NULL);


--
-- Name: index_audit_events_on_target_type_and_target_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_audit_events_on_target_type_and_target_id ON public.audit_events USING btree (target_type, target_id) WHERE (target_type IS NOT NULL);


--
-- Name: index_clinics_on_organization_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_clinics_on_organization_id ON public.clinics USING btree (organization_id);


--
-- Name: index_clinics_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_clinics_on_public_id ON public.clinics USING btree (public_id);


--
-- Name: index_clinics_on_published; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_clinics_on_published ON public.clinics USING btree (published);


--
-- Name: index_clinics_on_slug; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_clinics_on_slug ON public.clinics USING btree (slug);


--
-- Name: index_legal_documents_on_type_locale_effective_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_legal_documents_on_type_locale_effective_at ON public.legal_documents USING btree (document_type, locale, effective_at);


--
-- Name: index_legal_documents_on_type_version_locale; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_legal_documents_on_type_version_locale ON public.legal_documents USING btree (document_type, version, locale);


--
-- Name: index_org_invitations_unique_pending_org_email; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_org_invitations_unique_pending_org_email ON public.organization_invitations USING btree (organization_id, lower((email)::text)) WHERE ((accepted_at IS NULL) AND (revoked_at IS NULL));


--
-- Name: index_org_memberships_single_active_owner; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_org_memberships_single_active_owner ON public.organization_memberships USING btree (organization_id) WHERE (((role)::text = 'owner'::text) AND ((status)::text = 'active'::text));


--
-- Name: index_org_memberships_unique_non_revoked_user_org; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_org_memberships_unique_non_revoked_user_org ON public.organization_memberships USING btree (user_id, organization_id) WHERE ((status)::text = ANY ((ARRAY['active'::character varying, 'suspended'::character varying])::text[]));


--
-- Name: index_organization_invitations_on_accepted_by_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_organization_invitations_on_accepted_by_user_id ON public.organization_invitations USING btree (accepted_by_user_id);


--
-- Name: index_organization_invitations_on_invited_by_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_organization_invitations_on_invited_by_user_id ON public.organization_invitations USING btree (invited_by_user_id);


--
-- Name: index_organization_invitations_on_organization_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_organization_invitations_on_organization_id ON public.organization_invitations USING btree (organization_id);


--
-- Name: index_organization_invitations_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_organization_invitations_on_public_id ON public.organization_invitations USING btree (public_id);


--
-- Name: index_organization_invitations_on_token_digest; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_organization_invitations_on_token_digest ON public.organization_invitations USING btree (token_digest);


--
-- Name: index_organization_memberships_on_organization_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_organization_memberships_on_organization_id ON public.organization_memberships USING btree (organization_id);


--
-- Name: index_organization_memberships_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_organization_memberships_on_public_id ON public.organization_memberships USING btree (public_id);


--
-- Name: index_organization_memberships_on_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_organization_memberships_on_user_id ON public.organization_memberships USING btree (user_id);


--
-- Name: index_organizations_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_organizations_on_public_id ON public.organizations USING btree (public_id);


--
-- Name: index_organizations_on_status; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_organizations_on_status ON public.organizations USING btree (status);


--
-- Name: index_patient_profiles_on_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_patient_profiles_on_user_id ON public.patient_profiles USING btree (user_id);


--
-- Name: index_platform_memberships_on_granted_by_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_platform_memberships_on_granted_by_user_id ON public.platform_memberships USING btree (granted_by_user_id);


--
-- Name: index_platform_memberships_on_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_platform_memberships_on_user_id ON public.platform_memberships USING btree (user_id);


--
-- Name: index_prof_schedules_lookup; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_prof_schedules_lookup ON public.professional_schedules USING btree (professional_id, day_of_week, active);


--
-- Name: index_prof_time_offs_window; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_prof_time_offs_window ON public.professional_time_offs USING btree (professional_id, starts_at, ends_at);


--
-- Name: index_professional_schedules_on_professional_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professional_schedules_on_professional_id ON public.professional_schedules USING btree (professional_id);


--
-- Name: index_professional_schedules_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_professional_schedules_on_public_id ON public.professional_schedules USING btree (public_id);


--
-- Name: index_professional_services_on_service_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professional_services_on_service_id ON public.professional_services USING btree (service_id);


--
-- Name: index_professional_services_unique_pair; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_professional_services_unique_pair ON public.professional_services USING btree (professional_id, service_id);


--
-- Name: index_professional_time_offs_on_professional_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professional_time_offs_on_professional_id ON public.professional_time_offs USING btree (professional_id);


--
-- Name: index_professional_time_offs_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_professional_time_offs_on_public_id ON public.professional_time_offs USING btree (public_id);


--
-- Name: index_professionals_on_clinic_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professionals_on_clinic_id ON public.professionals USING btree (clinic_id);


--
-- Name: index_professionals_on_clinic_id_and_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professionals_on_clinic_id_and_active ON public.professionals USING btree (clinic_id, active);


--
-- Name: index_professionals_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_professionals_on_public_id ON public.professionals USING btree (public_id);


--
-- Name: index_profiles_on_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_profiles_on_user_id ON public.profiles USING btree (user_id);


--
-- Name: index_services_on_clinic_and_lower_name; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_services_on_clinic_and_lower_name ON public.services USING btree (clinic_id, lower((name)::text));


--
-- Name: index_services_on_clinic_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_services_on_clinic_id ON public.services USING btree (clinic_id);


--
-- Name: index_services_on_clinic_id_and_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_services_on_clinic_id_and_active ON public.services USING btree (clinic_id, active);


--
-- Name: index_services_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_services_on_public_id ON public.services USING btree (public_id);


--
-- Name: index_user_legal_acceptances_on_legal_document_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_user_legal_acceptances_on_legal_document_id ON public.user_legal_acceptances USING btree (legal_document_id);


--
-- Name: index_user_legal_acceptances_on_user_and_document; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_user_legal_acceptances_on_user_and_document ON public.user_legal_acceptances USING btree (user_id, legal_document_id);


--
-- Name: index_user_sessions_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_user_sessions_on_public_id ON public.user_sessions USING btree (public_id);


--
-- Name: index_user_sessions_on_session_token_digest; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_user_sessions_on_session_token_digest ON public.user_sessions USING btree (session_token_digest);


--
-- Name: index_user_sessions_on_user_active_window; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_user_sessions_on_user_active_window ON public.user_sessions USING btree (user_id, revoked_at, expires_at);


--
-- Name: index_user_sessions_on_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_user_sessions_on_user_id ON public.user_sessions USING btree (user_id);


--
-- Name: index_users_on_account_type_and_status; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_users_on_account_type_and_status ON public.users USING btree (account_type, status);


--
-- Name: index_users_on_confirmation_token; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_users_on_confirmation_token ON public.users USING btree (confirmation_token) WHERE (confirmation_token IS NOT NULL);


--
-- Name: index_users_on_lower_email_and_account_type; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_users_on_lower_email_and_account_type ON public.users USING btree (lower((email)::text), account_type);


--
-- Name: index_users_on_public_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_users_on_public_id ON public.users USING btree (public_id);


--
-- Name: index_users_on_reset_password_token; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_users_on_reset_password_token ON public.users USING btree (reset_password_token) WHERE (reset_password_token IS NOT NULL);


--
-- Name: audit_events trg_audit_events_controlled_delete; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_audit_events_controlled_delete BEFORE DELETE ON public.audit_events FOR EACH ROW EXECUTE FUNCTION public.enforce_audit_events_controlled_delete();


--
-- Name: audit_events trg_audit_events_no_update; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_audit_events_no_update BEFORE UPDATE ON public.audit_events FOR EACH ROW EXECUTE FUNCTION public.enforce_audit_events_no_update();


--
-- Name: clinics trg_clinics_integrity; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_clinics_integrity BEFORE INSERT OR UPDATE ON public.clinics FOR EACH ROW EXECUTE FUNCTION public.enforce_clinics_integrity();


--
-- Name: legal_documents trg_legal_documents_published_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_legal_documents_published_immutability BEFORE DELETE OR UPDATE ON public.legal_documents FOR EACH ROW EXECUTE FUNCTION public.enforce_legal_documents_published_immutability();


--
-- Name: organization_invitations trg_organization_invitations_preconditions; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_organization_invitations_preconditions BEFORE INSERT OR UPDATE ON public.organization_invitations FOR EACH ROW EXECUTE FUNCTION public.enforce_org_invitation_preconditions();


--
-- Name: organization_memberships trg_organization_memberships_integrity; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_organization_memberships_integrity BEFORE INSERT OR UPDATE ON public.organization_memberships FOR EACH ROW EXECUTE FUNCTION public.enforce_org_membership_integrity();


--
-- Name: organizations trg_organizations_public_id_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_organizations_public_id_immutability BEFORE UPDATE ON public.organizations FOR EACH ROW EXECUTE FUNCTION public.enforce_organizations_public_id_immutability();


--
-- Name: patient_profiles trg_patient_profiles_user_account_type; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_patient_profiles_user_account_type BEFORE INSERT OR UPDATE OF user_id ON public.patient_profiles FOR EACH ROW EXECUTE FUNCTION public.enforce_patient_profile_user_account_type();


--
-- Name: platform_memberships trg_platform_memberships_user_type; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_platform_memberships_user_type BEFORE INSERT OR UPDATE OF user_id ON public.platform_memberships FOR EACH ROW EXECUTE FUNCTION public.enforce_platform_membership_user_type();


--
-- Name: professional_schedules trg_professional_schedules_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_professional_schedules_immutability BEFORE UPDATE ON public.professional_schedules FOR EACH ROW EXECUTE FUNCTION public.enforce_professional_schedules_immutability();


--
-- Name: professional_services trg_professional_services_same_clinic; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_professional_services_same_clinic BEFORE INSERT OR UPDATE ON public.professional_services FOR EACH ROW EXECUTE FUNCTION public.enforce_professional_service_same_clinic();


--
-- Name: professional_time_offs trg_professional_time_offs_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_professional_time_offs_immutability BEFORE UPDATE ON public.professional_time_offs FOR EACH ROW EXECUTE FUNCTION public.enforce_professional_time_offs_immutability();


--
-- Name: professionals trg_professionals_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_professionals_immutability BEFORE UPDATE ON public.professionals FOR EACH ROW EXECUTE FUNCTION public.enforce_professionals_immutability();


--
-- Name: services trg_services_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_services_immutability BEFORE UPDATE ON public.services FOR EACH ROW EXECUTE FUNCTION public.enforce_services_immutability();


--
-- Name: user_legal_acceptances trg_user_legal_acceptances_document_validity; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_user_legal_acceptances_document_validity BEFORE INSERT ON public.user_legal_acceptances FOR EACH ROW EXECUTE FUNCTION public.enforce_legal_acceptance_document_validity();


--
-- Name: user_legal_acceptances trg_user_legal_acceptances_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_user_legal_acceptances_immutability BEFORE DELETE OR UPDATE ON public.user_legal_acceptances FOR EACH ROW EXECUTE FUNCTION public.enforce_user_legal_acceptances_immutability();


--
-- Name: user_sessions trg_user_sessions_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_user_sessions_immutability BEFORE UPDATE ON public.user_sessions FOR EACH ROW EXECUTE FUNCTION public.enforce_user_sessions_immutability();


--
-- Name: users trg_users_email_exclusivity; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_users_email_exclusivity BEFORE INSERT OR UPDATE OF email, account_type ON public.users FOR EACH ROW EXECUTE FUNCTION public.enforce_users_email_exclusivity();


--
-- Name: users trg_users_immutability; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER trg_users_immutability BEFORE UPDATE ON public.users FOR EACH ROW EXECUTE FUNCTION public.enforce_users_immutability();


--
-- Name: audit_events fk_rails_0aed491dfe; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_events
    ADD CONSTRAINT fk_rails_0aed491dfe FOREIGN KEY (actor_session_id) REFERENCES public.user_sessions(id) ON DELETE RESTRICT;


--
-- Name: professional_services fk_rails_0df2633a97; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_services
    ADD CONSTRAINT fk_rails_0df2633a97 FOREIGN KEY (service_id) REFERENCES public.services(id) ON DELETE CASCADE;


--
-- Name: platform_memberships fk_rails_1d9e0c7c71; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.platform_memberships
    ADD CONSTRAINT fk_rails_1d9e0c7c71 FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: audit_events fk_rails_2e3720791c; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_events
    ADD CONSTRAINT fk_rails_2e3720791c FOREIGN KEY (actor_user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: organization_invitations fk_rails_3046f3efef; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_invitations
    ADD CONSTRAINT fk_rails_3046f3efef FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;


--
-- Name: professional_schedules fk_rails_40d882bcc1; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_schedules
    ADD CONSTRAINT fk_rails_40d882bcc1 FOREIGN KEY (professional_id) REFERENCES public.professionals(id) ON DELETE CASCADE;


--
-- Name: organization_memberships fk_rails_57cf70d280; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_memberships
    ADD CONSTRAINT fk_rails_57cf70d280 FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: organization_invitations fk_rails_5b119464e1; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_invitations
    ADD CONSTRAINT fk_rails_5b119464e1 FOREIGN KEY (accepted_by_user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: platform_memberships fk_rails_6ae8cb813e; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.platform_memberships
    ADD CONSTRAINT fk_rails_6ae8cb813e FOREIGN KEY (granted_by_user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: organization_memberships fk_rails_715ab7f4fe; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_memberships
    ADD CONSTRAINT fk_rails_715ab7f4fe FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;


--
-- Name: user_legal_acceptances fk_rails_7b331d8fa3; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_legal_acceptances
    ADD CONSTRAINT fk_rails_7b331d8fa3 FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: clinics fk_rails_8b027d69c4; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clinics
    ADD CONSTRAINT fk_rails_8b027d69c4 FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;


--
-- Name: patient_profiles fk_rails_8e9e3b0e69; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.patient_profiles
    ADD CONSTRAINT fk_rails_8e9e3b0e69 FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: organization_invitations fk_rails_9f56ad5e87; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.organization_invitations
    ADD CONSTRAINT fk_rails_9f56ad5e87 FOREIGN KEY (invited_by_user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: user_sessions fk_rails_9fa262d742; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_sessions
    ADD CONSTRAINT fk_rails_9fa262d742 FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: professional_services fk_rails_bbf2eb5b6c; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_services
    ADD CONSTRAINT fk_rails_bbf2eb5b6c FOREIGN KEY (professional_id) REFERENCES public.professionals(id) ON DELETE CASCADE;


--
-- Name: audit_events fk_rails_be0ed9e37f; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.audit_events
    ADD CONSTRAINT fk_rails_be0ed9e37f FOREIGN KEY (organization_id) REFERENCES public.organizations(id) ON DELETE RESTRICT;


--
-- Name: professional_time_offs fk_rails_dadf34224d; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_time_offs
    ADD CONSTRAINT fk_rails_dadf34224d FOREIGN KEY (professional_id) REFERENCES public.professionals(id) ON DELETE CASCADE;


--
-- Name: professionals fk_rails_def8f27329; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professionals
    ADD CONSTRAINT fk_rails_def8f27329 FOREIGN KEY (clinic_id) REFERENCES public.clinics(id) ON DELETE RESTRICT;


--
-- Name: profiles fk_rails_e424190865; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.profiles
    ADD CONSTRAINT fk_rails_e424190865 FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE RESTRICT;


--
-- Name: user_legal_acceptances fk_rails_f2d60963a3; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.user_legal_acceptances
    ADD CONSTRAINT fk_rails_f2d60963a3 FOREIGN KEY (legal_document_id) REFERENCES public.legal_documents(id) ON DELETE RESTRICT;


--
-- Name: services fk_rails_f6cfebf4a1; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.services
    ADD CONSTRAINT fk_rails_f6cfebf4a1 FOREIGN KEY (clinic_id) REFERENCES public.clinics(id) ON DELETE RESTRICT;


--
-- PostgreSQL database dump complete
--

SET search_path TO "$user", public;

INSERT INTO "schema_migrations" (version) VALUES
('20261223000007'),
('20261223000006'),
('20261223000005'),
('20261223000004'),
('20261223000003'),
('20261223000002'),
('20261223000001'),
('20261221000007'),
('20261221000006'),
('20261221000005'),
('20261221000004'),
('20261221000003'),
('20261221000002'),
('20261221000001');

