# Phase 1 Implementation Plan — Identity & Access Management (IAM)

- **Canonical References:** [domain-rules.md](../domain/domain-rules.md), [data-model.md](../architecture/data-model.md), [permissions-matrix.md](../architecture/permissions-matrix.md), [security-policy.md](../security/security-policy.md)

## Subphase 1.0 — Project Foundation Closure Summary

- **Status:** `READY WITH PENDING VALIDATIONS`
- **Verified Dependency Baseline:**
  - Backend (`backend/Gemfile.lock`): Ruby `3.4.13p195`, Rails `8.1.4.1`, Devise `5.0.4`, Pundit `2.5.2`, pg `1.7.0`, Puma `7.2.4` (remediated from `6.6.1`), RSpec `8.1.0`, FactoryBot `6.5.1`, Letter Opener `1.10.0`, Brakeman `7.1.2`, bundler-audit `0.9.3`.
  - Frontend (`frontend/package.json` / `package-lock.json`): Node.js `22.23.5`, npm `10.9.9`, React `19.3.1`, TypeScript `5.9.3` (strict), Vite `6.4.6`, Tailwind CSS `4.3.5` (`@tailwindcss/vite`), React Router `7.18.8`, Vitest `^5.1.2` (remediation target from `3.2.7`, pending WSL2 `npm install` + `npm audit` confirmation), React Testing Library `16.3.3`, Playwright `1.66.0`.
- **Security Audit & Remediation (Phase 1.0):**
  - **Backend (Remediated & Verified in WSL2):**
    - Brakeman: `PASS` — 0 warnings.
    - Bundler Audit: 10 advisories in Puma `6.6.1` (`CVE-2026-47736`, `CVE-2026-47737`, `GHSA-4v6q-hvv7-49h9`, `GHSA-86xc-wrr9-xmmq`, `GHSA-jm4r-w4xx-qxw7`, `GHSA-m5xw-3hrw-qcmf`, `GHSA-r885-m39c-939g`, `GHSA-rf6g-xhmp-gm7v`, `GHSA-x646-wp7c-h9mg`, `GHSA-xw3h-pgr9-3vg7`) remediated by upgrading strictly to Puma `7.2.4` (`gem 'puma', '~> 7.2', '>= 7.2.3'`).
  - **Frontend (Remediation Prepared, Pending WSL2 Lockfile Update & Audit):**
    - `npm audit` (after non-force `npm audit fix`) reported 3 remaining vulnerabilities (1 moderate, 2 critical) in dev-only testing dependencies `@vitest/mocker 3.2.7` and `tinypool 1.1.1` (`GHSA-82fw-gwwq-j7x9`, `GHSA-qxg6-89mg-rqv8`, `GHSA-5gmw-xhrv-c9v3`, `GHSA-85c8-ppgw-ccpr`).
    - Remediation: updated `frontend/package.json` to `"vitest": "^5.1.2"` and `"vite": "^6.4.0"` (compatible with Node `22.23.5` and existing `vite 6.4.6`, no Vite major upgrade required, zero overrides, all testing deps strictly in `devDependencies` and excluded from production bundle).
    - Pending WSL2 execution: `npm install`, `npm run typecheck`, `npm run test`, `npm run build`, `npm audit`, `npm audit --omit=dev`, and Playwright E2E smoke test.
- **Legacy Cleanup:**
  - Removed the `backend/legacy/bookflow/` and `docs/legacy/bookflow-architecture.md` archive copies (previous migrations, `structure.sql`, specs, and initial architecture doc remain preserved in Git history).
  - Removed obsolete legacy agent/frontend config files (`.agents/rules/domain-rules.md`, `.agents/skills/bookflow-*`, `frontend/jest.config.cjs`, `frontend/postcss.config.js`, `frontend/tailwind.config.js`).
  - Only `GET /api/v1/health` is routed in Phase 1.0; existing domain models, controllers, serializers, and services in `backend/app/` remain in place to be adapted in their corresponding phases.
- **Database Isolation:** Configured 4 isolated environments (`development`, `test`, `staging`, `production`) in `backend/config/database.yml` using least-privilege role `appointments_app` (no `SUPERUSER`, `CREATEROLE`, `CREATEDB`, `REPLICATION`, `BYPASSRLS`) and dedicated `appointments_development` / `appointments_test` databases without touching legacy `bookflow_*` databases.
- **Verified in Sandbox:** Frontend `npm run typecheck`, `npm run test` (Vitest: 3 files / 6 tests), and `npm run build` (Vite 6 + Tailwind CSS 4) all passed; agent governance audit confirmed zero legacy conflicts.
- **Pending WSL2 Validations (Blocked by Sandbox Isolation):**
  - PostgreSQL role/database creation and privilege/UTC check (`psql`).
  - Backend boot, `TIMESTAMPTZ` check, `bundle exec rspec spec/requests/api/v1/health_spec.rb`, and `GET /api/v1/health` via Vite `/api` proxy.
  - Playwright Chromium installation and E2E smoke test (`npm run test:e2e`).
  - Security audits: `bundle exec brakeman --no-pager`, `bundle exec bundle-audit check --update`, and `npm audit`.
- **Known Limitations:** Agent sandbox does not mount `~/.rbenv/versions/3.4.13`, local PostgreSQL sockets, or external package registries; those checks must be executed from the host WSL2 terminal.

## Subphase 1.1 — Users, Profiles & Database Constraints (`IMPLEMENTED — PENDING WSL2 VERIFICATION`)

- **Database & Configuration Hardening:**
  - Removed hardcoded `postgres`/`postgres` fallback from `backend/config/database.yml`; application now fails fast with `KeyError` if required environment variables (`DATABASE_URL`, `TEST_DATABASE_URL`, `STAGING_DATABASE_URL`) are missing (`ADR-0010`, `SEC-008`).
  - Isolated inactive legacy BookFlow files from Zeitwerk autoloading and `staging`/`production` `eager_load!` in `backend/config/application.rb`, and cleaned `Api::V1::BaseController`.
  - Added minimal `backend/config/initializers/devise.rb` scoped by `authentication_keys: %i[email account_type]` (`BR-003`), without exposing routes or endpoints.
  - Added `webServer` configuration to `frontend/playwright.config.ts` so `npm run test:e2e` starts Vite automatically.
- **Implemented Persistence Foundation (Migrations, Constraints, Triggers, Models, Factories, RSpec):**
  - `users`: `BIGINT` PK, native `UUID` v4 `public_id` (immutable trigger), immutable `account_type` (`patient|clinic_staff|platform_staff`), normalized `email`, `UNIQUE (lower(email), account_type)`, concurrency-safe `platform_staff` email exclusivity trigger using `pg_advisory_xact_lock`, Devise `:database_authenticatable`/`:confirmable`/`:recoverable` (excluding `:validatable`, `:rememberable`, `:trackable`).
  - `profiles`: 1:1 `user_id` (`ON DELETE RESTRICT`), trimmed non-blank `first_name`/`last_name`, optional `phone`.
  - `patient_profiles`: 1:1 `user_id` restricted to `account_type = 'patient'` via DB trigger, `birth_date` (`DATE`) adult-only (`>= 18`) check in `America/Argentina/Buenos_Aires` civil date (handling birthdays and leap years), and optional `document_type`/`document_number`/`document_country` with strict all-or-nothing parity `CHECK`.
  - `legal_documents`: `terms_of_service`, `privacy_notice`, `data_consent`, exact `content` + DB-verified SHA-256 `content_digest`, `effective_at >= published_at` when published, immutable immediately upon publication (`BEFORE UPDATE OR DELETE` trigger).
  - `user_legal_acceptances`: unique `(user_id, legal_document_id)`, DB trigger enforcing non-future `accepted_at` (`<= clock_timestamp()`) and published/effective document at `accepted_at`, immutable (`BEFORE UPDATE OR DELETE` trigger).
  - `audit_events`: nullable `actor_user_id`, `action`, `outcome` (`success|failure|denied`), optional `request_id`, paired `target_type`/`target_id`, sanitized `metadata` JSONB object, `occurred_at` `TIMESTAMPTZ`. `UPDATE` always blocked; `DELETE` uses deny-by-default DB role authorization (`PG::InsufficientPrivilege` for all non-superuser application roles even if `SET LOCAL` is attempted), reserving future controlled retention purge (`PD-015`) strictly for a PostgreSQL superuser or dedicated `appointments_audit_purger` role with `SET LOCAL appointments.allow_audit_event_purge = 'on'`. Deferred relationships: `actor_session_id` (Phase 1.3), `organization_id` (Phase 1.4).
- **Pending Host WSL2 Verification (Step C):**
  - Run `rails db:migrate` on isolated `appointments_development` and `appointments_test` databases and regenerate `backend/db/structure.sql` from real PostgreSQL.
  - Run full RSpec suite (including real multi-connection concurrent transaction specs and `eager_load!` check), `bundle exec brakeman --no-pager`, `bundle exec bundle-audit check --update`, and Playwright `npm run test:e2e`.

---

## Subphase 1.2–1.7 & Phases 2–3 Closure Summary (`READY`)

- **Phase 1.2 & 1.3 (Auth, Email Verification, Revocable Sessions, Password Recovery & Profile):**
  - Implemented `user_sessions` (SHA-256 token digest, `HttpOnly`/`SameSite=Lax` cookie `_appointments_sid`, `X-CSRF-Token` double-submit protection), `AuthMailer` (`es-AR`, Letter Opener in dev, `:test` in test), `Iam::RegisterUser` (anti-enumeration `SEC-003`, adult DOB check, mandatory legal acceptances), email confirmation, login scoped by `account_type`, multi-session listing/revocation, password reset/change invalidating sessions (`SEC-002`), Rails 8 `rate_limit` (`SEC-003`), profile/DNI management, and patient controlled self-deactivation.
- **Phase 1.4 & 1.5 (Organizations, Memberships, Invitations, Pundit AuthZ & Admin):**
  - Implemented `organizations`, `organization_memberships` (DB partial unique index enforcing single active `owner` per org `BR-014` and `clinic_staff` trigger), `organization_invitations` (DB precondition requiring `approved` org and active `owner` `BR-023`, single-use expiring email via `OrganizationMailer`), `platform_memberships` (`platform_staff` trigger), deny-by-default Pundit policies (`ADR-0009`), audited admin governance (approve/reject/suspend non-cascading `BR-015`/reinstate/close, user suspend revoking sessions, minimized admin user list `BR-031`, audit log viewer).
- **Phase 1.6 & 1.7 (Frontend SPA & Integrated Verification):**
  - Implemented React 19 + React Router 7 + Tailwind CSS 4 SPA (`es-AR`) covering public landing/clinics directory, `/clinicas/:slug`, `/ingresar`, `/registro`, `/verificar-email`, `/recuperar-contrasena`, `/restablecer-contrasena`, `/invitaciones/aceptar`, `/paciente`, `/institucional`, `/admin`, and `/cuenta` using real `/api/v1` cookies + CSRF (zero `localStorage` auth tokens, zero mocks).
- **Phase 2 (Organizations & Clinics):**
  - Implemented `clinics` (MVP max 1 clinic per organization, IANA timezone, configurable `confirmation_mode`, independent `published` flag with DB trigger requiring `approved` organization and address) + institutional management UI + unauthenticated public directory/detail endpoints (`GET /api/v1/public/clinics`, `GET /api/v1/public/clinics/:slug`).
- **Phase 3 (Professionals & Services):**
  - Implemented `professionals`, `services`, and `professional_services` (with PostgreSQL same-clinic trigger), Pundit-authorized `owner`/`secretary` CRUD & service-association endpoints, and full catalog management UI in the Institutional Portal.
- **Safe Development Seeds:** Added idempotent synthetic `backend/db/seeds.rb` (blocked in production) with demo accounts for all roles, approved/pending organizations, published clinic, professionals, and services.
