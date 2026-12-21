# `appointments` — Kinesiology & Physical Rehabilitation Platform

> **Provisional Technical Name:** `appointments` (commercial product name pending).
> **Current Phase:** Phase 1.0 — Project Foundation (`READY WITH PENDING VALIDATIONS`).

Monorepo for a production-oriented web platform enabling adult patients in Argentina to discover verified kinesiology and physical rehabilitation clinics and request appointments, while clinics and platform administrators manage operations through dedicated portals.

## Architecture & Documentation

- **Architecture Overview:** [docs/architecture/overview.md](./docs/architecture/overview.md)
- **Canonical Domain Rules:** [docs/domain/domain-rules.md](./docs/domain/domain-rules.md)
- **Data Model (Phase 1 IAM):** [docs/architecture/data-model.md](./docs/architecture/data-model.md)
- **Permissions Matrix:** [docs/architecture/permissions-matrix.md](./docs/architecture/permissions-matrix.md)
- **Security Policy & Data Classification:** [docs/security/security-policy.md](./docs/security/security-policy.md), [docs/security/data-classification.md](./docs/security/data-classification.md)
- **ADRs:** [docs/adr/](./docs/adr/) (`ADR-0001` through `ADR-0013`)
- **OpenAPI Contract:** [docs/api/openapi.yaml](./docs/api/openapi.yaml)
- **Roadmap & Phase 1 Plan:** [docs/roadmap.md](./docs/roadmap.md), [docs/implementation/phase-01-iam.md](./docs/implementation/phase-01-iam.md)
- **Legacy BookFlow Archive:** [backend/legacy/bookflow/README.md](./backend/legacy/bookflow/README.md)

## Verified Technology Baseline

- **Backend (`backend/`):** Ruby `3.4.13`, Rails `8.1.4.1` API-only, PostgreSQL `16.16`, Devise `5.0.4`, Pundit `2.5.2`, pg `1.7.0`, Puma `7.2.4`, RSpec `8.1.0`, FactoryBot `6.5.1`, Action Mailer, Letter Opener `1.10.0`, Brakeman `7.1.2`, bundler-audit `0.9.3`.
- **Frontend (`frontend/`):** Node.js `22.23.5`, npm `10.9.9`, React `19.3.1`, TypeScript `5.9.3` (strict), Vite `6.4.6`, Tailwind CSS `4.3.5` (`@tailwindcss/vite`), React Router `7.18.8`, Vitest `^5.1.2`, React Testing Library `16.3.3`, Playwright `1.66.0`.

## Local Setup (WSL2 / Linux)

### 1. Runtimes
- Ruby `3.4.13` (pinned in `.ruby-version` and `backend/.ruby-version`)
- Node.js `22.23.5` (pinned in `.node-version` and `.nvmrc`)
- PostgreSQL `16.16` running on port `5432`

### 2. PostgreSQL Least-Privilege Role & Isolated Local Databases
Create the dedicated `appointments_app` role (without `SUPERUSER`, `CREATEROLE`, `CREATEDB`, `REPLICATION`, or `BYPASSRLS`) using an interactive password prompt, and create isolated `appointments_development` and `appointments_test` databases owned by `appointments_app`:

```bash
# Connect as an authorized PostgreSQL administrator (never use superuser for app connections)
psql -h localhost -p 5432 -U postgres
```

Inside `psql`:
```sql
CREATE ROLE appointments_app WITH LOGIN NOSUPERUSER NOCREATEROLE NOCREATEDB NOREPLICATION NOBYPASSRLS;
\password appointments_app
CREATE DATABASE appointments_development OWNER appointments_app;
CREATE DATABASE appointments_test OWNER appointments_app;
\q
```

Copy `backend/.env.example` to `backend/.env` and set the local `DATABASE_URL` and `TEST_DATABASE_URL`.

### 3. Backend Verification
```bash
cd backend
bundle exec rspec spec/requests/api/v1/health_spec.rb
bundle exec brakeman --no-pager
bundle exec bundle-audit check --update
bundle exec rails server -p 3000
```

### 4. Frontend Verification
```bash
cd frontend
npm run typecheck
npm run test
npm run build
npm audit
npx playwright install chromium
npm run dev
```

In development, Vite proxies `/api` requests to `http://localhost:3000` for same-origin communication.
