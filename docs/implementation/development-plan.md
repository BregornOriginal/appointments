# Master Development Plan — `appointments`

> **Provisional Technical Name:** `appointments` (commercial name pending, `PD-013`)
> **Current Status:** **Phase 1 (1.0–1.7), Phase 2 (Organizations & Clinics), Phase 3 (Professionals & Services), and Phase 4 (Scheduling & Availability) READY** → Next: **Phase 5 (`Appointments`)**
> **Canonical Sources of Truth:** [Roadmap](../roadmap.md), [Phase 1 Plan](./phase-01-iam.md), [Domain Rules](../domain/domain-rules.md), [Data Model](../architecture/data-model.md), [Permissions Matrix](../architecture/permissions-matrix.md), [Security Policy](../security/security-policy.md), [MVP Scope](../product/mvp-scope.md), [Product Decisions](../product/product-decisions.md), [OpenAPI Contract](../api/openapi.yaml).

---

## 1. Objective & Product Scope

Production-oriented web platform for **kinesiology and physical rehabilitation clinics in Argentina**, delivered as a **modular monolith in a monorepo** with a `/api/v1` REST JSON API and a single SPA serving three portals (`Patient`, `Institutional`, `Administrative`) in `es-AR` (i18n-ready).

- **In Scope (MVP):** Adult patient onboarding (`>= 18`), public clinic discovery, institutional registration & admin approval, contextual `owner`/`secretary` memberships via owner-issued invitations, professional/service/schedule management, centralized clinic calendar, configurable appointment booking (`automatic` or `manual` confirmation), Action Mailer notifications, and audited platform administration. See [mvp-scope.md](../product/mvp-scope.md).
- **Out of Scope (MVP):** Native mobile apps, payments/billing, *obras sociales*/*prepagas* integrations, electronic medical records/diagnoses, underage patients, multi-branch clinics per organization (architecture supports future expansion; MVP enforces max 1 clinic per organization), professional logins, recurring treatments, advanced geolocation, microservices.

---

## 2. Approved Stack & Architectural Guardrails

### Technology Baseline
- **Backend (`backend/`):** Ruby `3.4.13`, Rails `8.1.x` API-only, PostgreSQL `16.16`, Devise (`~> 5.0`), Pundit, RSpec, FactoryBot, Action Mailer, Letter Opener (dev), Brakeman, `bundler-audit`.
- **Frontend (`frontend/`):** Node.js `22.23.5`, npm `10.9.9`, React `19.x`, TypeScript (strict), Vite `6.x`, Tailwind CSS `4.x`, React Router `7.x`, Vitest, React Testing Library, Playwright.

### Non-Negotiable Architectural Rules
| Area | Standard | Reference |
| :--- | :--- | :--- |
| **System Architecture** | Modular monolith in a monorepo; three portals in one SPA | [ADR-0001](../adr/ADR-0001-modular-monolith-architecture.md), [ADR-0002](../adr/ADR-0002-monorepo-strategy.md) |
| **Identity & Tenancy** | Mutually exclusive account types (`patient`, `clinic_staff`, `platform_staff`); separate `Organization` and `Clinic`; contextual org memberships (`owner`, `secretary`) | [ADR-0003](../adr/ADR-0003-account-type-separation.md), [ADR-0004](../adr/ADR-0004-organization-and-clinic-separation.md), [ADR-0005](../adr/ADR-0005-contextual-organization-memberships.md) |
| **Primary & Public IDs** | `BIGINT` internal PKs/FKs; selective native PostgreSQL `UUID` v4 `public_id` on externally exposed entities | [ADR-0006](../adr/ADR-0006-bigint-pks-and-selective-public-uuids.md), `SEC-005` |
| **Dates & Timezones** | `TIMESTAMPTZ` (UTC) for instants, `DATE` for civil dates, local `TIME` + clinic IANA timezone (`America/Argentina/Buenos_Aires` default); `db/structure.sql` schema format | [ADR-0007](../adr/ADR-0007-date-time-and-timezone-strategy.md) |
| **Authentication** | Devise + revocable server-side `user_sessions` via `HttpOnly`/`Secure`/`SameSite` cookies + CSRF; **no JWT / no `localStorage` tokens** | [ADR-0008](../adr/ADR-0008-server-side-session-authentication.md), `SEC-001`, `SEC-002`, `SEC-003` |
| **Authorization** | Deny-by-default Pundit policies + mandatory 8-step institutional validation pipeline + strict tenant scoping | [ADR-0009](../adr/ADR-0009-pundit-authorization-and-tenant-isolation.md), `SEC-004` |
| **Environments & Privacy** | Isolated `development`, `test`, `staging`, `production` with least-privilege DB role (`appointments_app`); strict data minimization & parameter filtering | [ADR-0010](../adr/ADR-0010-environment-isolation.md), [ADR-0011](../adr/ADR-0011-data-minimization-and-privacy.md), `SEC-007`, `SEC-008` |
| **Email & Governance** | Action Mailer abstraction (`ADR-0013`); SDD + TDD agent governance (`ADR-0012`) | [ADR-0012](../adr/ADR-0012-agent-governance-and-methodology.md), [ADR-0013](../adr/ADR-0013-transactional-email-abstraction.md) |

---

## 3. Master Product Roadmap (Phases 0–10)

Cross-cutting across all phases: **TDD/QA, security reviews (`SEC-*`), auditability, and OpenAPI synchronization**.

| Phase | Name | Primary Deliverables | Status |
| :---: | :--- | :--- | :--- |
| **0** | Product Discovery & Business Rules | Vision, MVP scope, `PD-*` decisions, `BR-*` invariants, `ADR-0001`–`0013`, security policy | **Approved** |
| **1** | Identity & Access Management (IAM) | Foundation (1.0), Users/Profiles/DB constraints (1.1), Auth & verification (1.2), Sessions & recovery (1.3), Organizations/Memberships/Invitations (1.4), Pundit AuthZ & basic admin (1.5), Frontend portals (1.6), Integrated QA/Security (1.7) | **In Progress (1.0 → 1.1)** |
| **2** | Organizations & Clinics | Physical `Clinic` entity (max 1 per org in MVP), clinic profile configuration, independent publication toggle (`BR-010`, `BR-013`) | Planned |
| **3** | Professionals & Services | Clinic-owned professionals (`BR-032`), bookable services (duration/price), professional–service assignments | Planned |
| **4** | Scheduling & Availability | Recurring local working windows (`TIME` + clinic IANA timezone), slot calculation engine, centralized clinic calendar view | Planned |
| **5** | Appointments | Booking engine, PostgreSQL `btree_gist` non-overlap exclusion constraint (`[starts_at, ends_at)`), configurable automatic/manual confirmation (`BR-040`), cancellation & lifecycle | Planned |
| **6** | Clinic Discovery | Unauthenticated public directory and clinic detail views restricted to approved, operational, published clinics (`BR-013`, `PD-005`) | Planned |
| **7** | Notifications | Transactional email templates & delivery workflows via Action Mailer (`ADR-0013`) for verification, invitations, approvals, and appointment events | Planned |
| **8** | Administration | Full administrative portal: organization review queue, user/org suspension & reactivation, ownership transfers, closure workflows, audit log viewer (`BR-030`, `BR-031`) | Planned |
| **9** | Integrated QA & Security | Full E2E Playwright regression suite, cross-tenant penetration/IDOR checks, MFA enforcement for `platform_staff` (`SEC-006`), dependency & static analysis gates (`SEC-009`) | Planned |
| **10** | Pilot Deployment | Staging validation, production transactional email provider (`PD-014`), legal/retention sign-off (`PD-015`), pilot launch | Planned |

---

## 4. Detailed Phase 1 (IAM) Execution Plan

### Subphase 1.0 — Project Foundation (`READY WITH PENDING WSL2 VALIDATIONS`)
- **Completed:**
  - Canonical documentation, ADRs (`ADR-0001`–`0013`), OpenAPI baseline, and project-owned agent skills.
  - Backend upgraded to Ruby `3.4.13` / Rails `8.1.4.1` (Puma `7.2.4` remediated, Devise `5.0.4`, Pundit `2.5.2`, RSpec `8.1.0`, FactoryBot, Letter Opener, Brakeman, `bundler-audit`), 4 isolated DB environments, `TIMESTAMPTZ` initializer, `es-AR`/`en` locales, `GET /api/v1/health` + spec.
  - Frontend upgraded to React `19`, React Router `7`, Tailwind CSS `4`, Vitest `^5.1.2` (remediation target), Playwright, `es-AR` i18n scaffold.
  - Legacy archive directories removed; `backend/db/migrate/` reset clean for Phase 1.1.
- **Pending WSL2 Gate Before 1.1:**
  - Create least-privilege PostgreSQL role `appointments_app` and isolated `appointments_development` / `appointments_test` databases.
  - Run backend verification: `bundle exec rspec spec/requests/api/v1/health_spec.rb`, `bundle exec brakeman --no-pager`, `bundle exec bundle-audit check --update`.
  - Run frontend verification: `npm install`, `npm run typecheck`, `npm run test`, `npm run build`, `npm audit`, and `npm run test:e2e`.

### Subphase 1.1 — Users, Profiles & Database Constraints *(Next)*
- **Scope:** Core IAM database schema (`db/structure.sql`), PostgreSQL constraints/indexes, ActiveRecord models, validations, and FactoryBot factories + RSpec model specs.
- **Tables & Key Invariants:**
  - `users` (`BIGINT` PK, native `UUID` v4 `public_id` NOT NULL/UNIQUE/immutable, `account_type`, normalized `email`, `status`, `confirmed_at`, Devise columns): unique `(lower(email), account_type)` for `patient`/`clinic_staff`, globally exclusive email for `platform_staff` (`BR-001`, `BR-002`).
  - `profiles` (`user_id` unique FK, `first_name`, `last_name`, optional `phone`).
  - `patient_profiles` (`user_id` unique FK, required `birth_date` `DATE` enforcing age `>= 18` via DB check + model validation, optional ID fields for first booking — `BR-004`, `PD-004`).
  - `legal_documents` (versioned terms/privacy/consent documents by `document_type`, `version`, `locale`, `effective_at`, `content_digest`).
  - `user_legal_acceptances` (immutable acceptance log separating contractual terms from privacy/consent acknowledgments).
  - `audit_events` (append-only security/admin audit trail with sanitized `metadata_jsonb` and `occurred_at` `TIMESTAMPTZ`).
- **Verification Gate:** `rails db:migrate`, `db/structure.sql` inspection (UUID, `TIMESTAMPTZ`, `DATE`, check/unique constraints), RSpec model & constraint specs, Brakeman.

### Subphase 1.2 — Registration, Authentication & Email Verification
- **Scope:** Devise `5.0.4` configuration, explicit `account_type`-aware registration and login endpoints (`BR-003`), mandatory email verification (`BR-005`), adult age validation (`BR-004`), legal document acceptance recording, anti-enumeration generic responses, and rate limiting (`SEC-003`).
- **Verification Gate:** Request specs covering registration, confirmation, duplicate email scoping (`BR-002`), underage rejection (`BR-004`), anti-enumeration, and rate limiting; OpenAPI updated.

### Subphase 1.3 — Sessions & Password Recovery
- **Scope:** `user_sessions` table and revocable server-side session store (`SEC-001`, `SEC-002`), `HttpOnly`/`Secure`/`SameSite` cookie + CSRF handling, post-login session rotation, list/revoke active sessions, password change/recovery with immediate invalidation of existing sessions and invalidation on account suspension.
- **Verification Gate:** Request/unit specs for session lifecycle, CSRF rejection, concurrent session revocation, and password reset invalidation; OpenAPI updated.

### Subphase 1.4 — Organizations, Memberships & Invitations
- **Scope:** `organizations` (`public_id` UUID, lifecycle status `draft|pending_review|approved|rejected|suspended|closed`), `organization_memberships` (`owner`/`secretary`, partial unique index enforcing max 1 active `owner` per operational org in MVP — `BR-014`), and `organization_invitations` (single-use, expiring, revocable, verified matching email, restricted to active `owner` of an `approved` org — `BR-023`, `BR-024`, `BR-025`).
- **Verification Gate:** Model, DB constraint, and request specs verifying org lifecycle, single-owner uniqueness, invitation preconditions, and non-destructive revocation; OpenAPI updated.

### Subphase 1.5 — Authorization & Basic Administration
- **Scope:** `platform_memberships`, Pundit deny-by-default base and resource policies (`ADR-0009`), mandatory 8-step institutional validation pipeline ([permissions-matrix.md](../architecture/permissions-matrix.md)), and audited administrative endpoints (organization approve/reject/suspend, user suspend/reactivate — `BR-012`, `BR-015`, `BR-030`, `BR-031`).
- **Verification Gate:** Policy specs + cross-tenant IDOR/privilege-escalation request specs + audit event verification.

### Subphase 1.6 — Frontend Portals & User Flows
- **Scope:** React Router 7 routes and layouts for Patient, Institutional, and Administrative portals in `es-AR` (`Tailwind CSS 4`), cookie/CSRF-aware API client (no `localStorage` auth tokens), registration, email confirmation, login, session management, password recovery, organization onboarding, invitation acceptance, and basic admin review UI.
- **Verification Gate:** `npm run typecheck`, Vitest + React Testing Library specs, `npm run build`.

### Subphase 1.7 — Integrated Testing, Auditing & Security Verification
- **Scope:** End-to-end Playwright flows across all three portals, cross-tenant authorization & audit log verification, full security gate (`brakeman`, `bundler-audit`, `npm audit`).
- **Verification Gate:** All backend, frontend, E2E, and security checks green with evidence report.

---

## 5. Development Workflow & Definition of Done

For every subphase and feature (SDD + TDD):
1. Review canonical docs/ADRs and identify impacted `BR-*` and `SEC-*` rules.
2. Define acceptance criteria and approve a concise implementation plan before multi-file work.
3. Write failing tests first (RSpec / Vitest / Playwright), implement the smallest correct solution, and refactor cleanly.
4. Run all relevant test suites, typechecks, builds, and security audits (`rspec`, `brakeman`, `bundle-audit`, `typecheck`, `vitest`, `playwright`, `npm audit`).
5. Update canonical docs and [docs/api/openapi.yaml](../api/openapi.yaml), and report verified results honestly.

---

## 6. Pending Decisions Requiring Confirmation Before Later Phases

| ID | Topic | Target Phase |
| :--- | :--- | :--- |
| `PD-013` | Commercial product name & post-pilot monetization model | Pre-Pilot (Phase 10) |
| `PD-014` | Production transactional email provider | Phase 7 / Phase 10 |
| `PD-015` | Data retention, definitive deletion, and Argentina jurisdiction legal/institutional requirements | Legal sign-off before Phase 10 |
