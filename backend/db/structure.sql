\restrict B1JP70Rs1wcTHu9eTuu3H1AD87bP0mm6LUvkhFr2z1ptRpmsHBiJj1HQZNP0rHH

-- Dumped from database version 16.16 (Ubuntu 16.16-1.pgdg22.04+1)
-- Dumped by pg_dump version 16.16 (Ubuntu 16.16-1.pgdg22.04+1)

SET statement_timeout = 0;
SET lock_timeout = 0;
SET idle_in_transaction_session_timeout = 0;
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


SET default_tablespace = '';

SET default_table_access_method = heap;

--
-- Name: appointments; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.appointments (
    id bigint NOT NULL,
    clinic_id bigint NOT NULL,
    patient_id bigint NOT NULL,
    professional_id bigint NOT NULL,
    service_id bigint NOT NULL,
    starts_at timestamp with time zone NOT NULL,
    ends_at timestamp with time zone NOT NULL,
    status character varying DEFAULT 'confirmed'::character varying NOT NULL,
    duration_minutes_snapshot integer NOT NULL,
    price_cents_snapshot integer NOT NULL,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL,
    CONSTRAINT appointments_duration_snapshot_positive CHECK ((duration_minutes_snapshot > 0)),
    CONSTRAINT appointments_ends_after_starts CHECK ((ends_at > starts_at)),
    CONSTRAINT appointments_price_snapshot_non_negative CHECK ((price_cents_snapshot >= 0)),
    CONSTRAINT appointments_status_check CHECK (((status)::text = ANY ((ARRAY['confirmed'::character varying, 'completed'::character varying, 'cancelled'::character varying])::text[])))
);


--
-- Name: appointments_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.appointments_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: appointments_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.appointments_id_seq OWNED BY public.appointments.id;


--
-- Name: ar_internal_metadata; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ar_internal_metadata (
    key character varying NOT NULL,
    value character varying,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
);


--
-- Name: clinics; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.clinics (
    id bigint NOT NULL,
    admin_user_id bigint NOT NULL,
    name character varying NOT NULL,
    slug character varying NOT NULL,
    description text,
    timezone character varying DEFAULT 'UTC'::character varying NOT NULL,
    status character varying DEFAULT 'draft'::character varying NOT NULL,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL,
    CONSTRAINT clinics_status_check CHECK (((status)::text = ANY ((ARRAY['draft'::character varying, 'published'::character varying])::text[])))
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
-- Name: professional_schedules; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.professional_schedules (
    id bigint NOT NULL,
    professional_id bigint NOT NULL,
    day_of_week integer NOT NULL,
    start_time time without time zone NOT NULL,
    end_time time without time zone NOT NULL,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL,
    CONSTRAINT professional_schedules_day_of_week_range CHECK (((day_of_week >= 0) AND (day_of_week <= 6))),
    CONSTRAINT professional_schedules_end_after_start CHECK ((end_time > start_time))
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
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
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
-- Name: professionals; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.professionals (
    id bigint NOT NULL,
    clinic_id bigint NOT NULL,
    full_name character varying NOT NULL,
    specialty character varying,
    active boolean DEFAULT true NOT NULL,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL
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
    clinic_id bigint NOT NULL,
    name character varying NOT NULL,
    duration_minutes integer NOT NULL,
    price_cents integer NOT NULL,
    active boolean DEFAULT true NOT NULL,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL,
    CONSTRAINT services_duration_minutes_positive CHECK ((duration_minutes > 0)),
    CONSTRAINT services_price_cents_non_negative CHECK ((price_cents >= 0))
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
-- Name: users; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.users (
    id bigint NOT NULL,
    email character varying NOT NULL,
    password_digest character varying NOT NULL,
    full_name character varying NOT NULL,
    role character varying DEFAULT 'patient'::character varying NOT NULL,
    created_at timestamp(6) without time zone NOT NULL,
    updated_at timestamp(6) without time zone NOT NULL,
    CONSTRAINT users_role_check CHECK (((role)::text = ANY ((ARRAY['patient'::character varying, 'clinic_admin'::character varying])::text[])))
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
-- Name: appointments id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.appointments ALTER COLUMN id SET DEFAULT nextval('public.appointments_id_seq'::regclass);


--
-- Name: clinics id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clinics ALTER COLUMN id SET DEFAULT nextval('public.clinics_id_seq'::regclass);


--
-- Name: professional_schedules id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_schedules ALTER COLUMN id SET DEFAULT nextval('public.professional_schedules_id_seq'::regclass);


--
-- Name: professional_services id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_services ALTER COLUMN id SET DEFAULT nextval('public.professional_services_id_seq'::regclass);


--
-- Name: professionals id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professionals ALTER COLUMN id SET DEFAULT nextval('public.professionals_id_seq'::regclass);


--
-- Name: services id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.services ALTER COLUMN id SET DEFAULT nextval('public.services_id_seq'::regclass);


--
-- Name: users id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users ALTER COLUMN id SET DEFAULT nextval('public.users_id_seq'::regclass);


--
-- Name: appointments appointments_no_overlapping_active_slots; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.appointments
    ADD CONSTRAINT appointments_no_overlapping_active_slots EXCLUDE USING gist (professional_id WITH =, tstzrange(starts_at, ends_at, '[)'::text) WITH &&) WHERE (((status)::text = ANY ((ARRAY['confirmed'::character varying, 'completed'::character varying])::text[])));


--
-- Name: appointments appointments_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.appointments
    ADD CONSTRAINT appointments_pkey PRIMARY KEY (id);


--
-- Name: ar_internal_metadata ar_internal_metadata_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.ar_internal_metadata
    ADD CONSTRAINT ar_internal_metadata_pkey PRIMARY KEY (key);


--
-- Name: clinics clinics_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clinics
    ADD CONSTRAINT clinics_pkey PRIMARY KEY (id);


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
-- Name: professionals professionals_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professionals
    ADD CONSTRAINT professionals_pkey PRIMARY KEY (id);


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
-- Name: users users_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_pkey PRIMARY KEY (id);


--
-- Name: index_appointments_on_clinic_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_appointments_on_clinic_id ON public.appointments USING btree (clinic_id);


--
-- Name: index_appointments_on_clinic_id_and_starts_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_appointments_on_clinic_id_and_starts_at ON public.appointments USING btree (clinic_id, starts_at);


--
-- Name: index_appointments_on_patient_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_appointments_on_patient_id ON public.appointments USING btree (patient_id);


--
-- Name: index_appointments_on_patient_id_and_starts_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_appointments_on_patient_id_and_starts_at ON public.appointments USING btree (patient_id, starts_at);


--
-- Name: index_appointments_on_professional_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_appointments_on_professional_id ON public.appointments USING btree (professional_id);


--
-- Name: index_appointments_on_professional_id_and_starts_at; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_appointments_on_professional_id_and_starts_at ON public.appointments USING btree (professional_id, starts_at);


--
-- Name: index_appointments_on_service_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_appointments_on_service_id ON public.appointments USING btree (service_id);


--
-- Name: index_clinics_on_admin_user_id; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_clinics_on_admin_user_id ON public.clinics USING btree (admin_user_id);


--
-- Name: index_clinics_on_slug; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_clinics_on_slug ON public.clinics USING btree (slug);


--
-- Name: index_clinics_on_status; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_clinics_on_status ON public.clinics USING btree (status);


--
-- Name: index_professional_schedules_on_professional_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professional_schedules_on_professional_id ON public.professional_schedules USING btree (professional_id);


--
-- Name: index_professional_schedules_on_professional_id_and_day_of_week; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professional_schedules_on_professional_id_and_day_of_week ON public.professional_schedules USING btree (professional_id, day_of_week);


--
-- Name: index_professional_services_on_professional_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professional_services_on_professional_id ON public.professional_services USING btree (professional_id);


--
-- Name: index_professional_services_on_service_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professional_services_on_service_id ON public.professional_services USING btree (service_id);


--
-- Name: index_professional_services_uniqueness; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_professional_services_uniqueness ON public.professional_services USING btree (professional_id, service_id);


--
-- Name: index_professionals_on_clinic_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professionals_on_clinic_id ON public.professionals USING btree (clinic_id);


--
-- Name: index_professionals_on_clinic_id_and_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_professionals_on_clinic_id_and_active ON public.professionals USING btree (clinic_id, active);


--
-- Name: index_services_on_clinic_id; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_services_on_clinic_id ON public.services USING btree (clinic_id);


--
-- Name: index_services_on_clinic_id_and_active; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX index_services_on_clinic_id_and_active ON public.services USING btree (clinic_id, active);


--
-- Name: index_users_on_lower_email; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX index_users_on_lower_email ON public.users USING btree (lower((email)::text));


--
-- Name: clinics fk_rails_0a49ad37d2; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.clinics
    ADD CONSTRAINT fk_rails_0a49ad37d2 FOREIGN KEY (admin_user_id) REFERENCES public.users(id);


--
-- Name: professional_services fk_rails_0df2633a97; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_services
    ADD CONSTRAINT fk_rails_0df2633a97 FOREIGN KEY (service_id) REFERENCES public.services(id);


--
-- Name: professional_schedules fk_rails_40d882bcc1; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_schedules
    ADD CONSTRAINT fk_rails_40d882bcc1 FOREIGN KEY (professional_id) REFERENCES public.professionals(id);


--
-- Name: appointments fk_rails_486091c262; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.appointments
    ADD CONSTRAINT fk_rails_486091c262 FOREIGN KEY (service_id) REFERENCES public.services(id);


--
-- Name: professional_services fk_rails_bbf2eb5b6c; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professional_services
    ADD CONSTRAINT fk_rails_bbf2eb5b6c FOREIGN KEY (professional_id) REFERENCES public.professionals(id);


--
-- Name: appointments fk_rails_c63da04ab4; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.appointments
    ADD CONSTRAINT fk_rails_c63da04ab4 FOREIGN KEY (patient_id) REFERENCES public.users(id);


--
-- Name: professionals fk_rails_def8f27329; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.professionals
    ADD CONSTRAINT fk_rails_def8f27329 FOREIGN KEY (clinic_id) REFERENCES public.clinics(id);


--
-- Name: appointments fk_rails_e048c6d191; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.appointments
    ADD CONSTRAINT fk_rails_e048c6d191 FOREIGN KEY (clinic_id) REFERENCES public.clinics(id);


--
-- Name: appointments fk_rails_e6009ecf68; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.appointments
    ADD CONSTRAINT fk_rails_e6009ecf68 FOREIGN KEY (professional_id) REFERENCES public.professionals(id);


--
-- Name: services fk_rails_f6cfebf4a1; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.services
    ADD CONSTRAINT fk_rails_f6cfebf4a1 FOREIGN KEY (clinic_id) REFERENCES public.clinics(id);


--
-- PostgreSQL database dump complete
--

\unrestrict B1JP70Rs1wcTHu9eTuu3H1AD87bP0mm6LUvkhFr2z1ptRpmsHBiJj1HQZNP0rHH

SET search_path TO "$user", public;

INSERT INTO "schema_migrations" (version) VALUES
('20261202000008'),
('20261202000007'),
('20261202000006'),
('20261202000005'),
('20261202000004'),
('20261202000003'),
('20261202000002'),
('20261202000001');

