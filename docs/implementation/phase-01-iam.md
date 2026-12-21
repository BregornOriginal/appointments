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

---

## Upcoming Subphases (Not Implemented in 1.0)

### 1.1 Users, Profiles & Database Constraints
- Implement `users`, `profiles`, `patient_profiles`, `legal_documents`, `user_legal_acceptances`, and `audit_events` with `BIGINT` PKs, `UUID` v4 `public_id`, `TIMESTAMPTZ`, `DATE`, and PostgreSQL check/unique constraints.

### 1.2 Registration, Authentication & Email Verification
- Configure Devise (`5.0.4`) with account-type-aware authentication, email confirmation, anti-enumeration responses, adult age validation (>= 18), legal acceptance recording, and rate limiting.

### 1.3 Sessions & Password Recovery
- Implement `user_sessions` revocable server-side session store with `HttpOnly` secure cookies, CSRF protection, session rotation, multi-session listing/revocation, and invalidation on suspension or password change/recovery.

### 1.4 Organizations, Memberships & Invitations
- Implement `organizations`, `organization_memberships` (enforcing single active owner per operational org), and `organization_invitations` (single-use, expiring, revocable, matching verified email). Operational invitations remain restricted until organization approval is available (`BR-023`).

### 1.5 Authorization & Basic Administration
- Implement `platform_memberships`, Pundit deny-by-default policies, institutional 8-step validation pipeline, and audited admin endpoints (organization review, user suspension).

### 1.6 Frontend Portals & User Flows
- Implement Patient, Institutional, and Administrative portal routes, auth forms, session management, and invitation acceptance flows in `es-AR` with React Router 7 and Tailwind CSS 4.

### 1.7 Integrated Testing, Auditing & Security Verification
- End-to-end Playwright flows, cross-tenant authorization tests, audit log verification, and `bundler-audit` / `brakeman` / `npm audit` gates.
