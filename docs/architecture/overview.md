# Architecture Overview

- **Status:** Approved Foundation (Phase 1.0)
- **Related ADRs:** [ADR-0001](../adr/ADR-0001-modular-monolith-architecture.md), [ADR-0002](../adr/ADR-0002-monorepo-strategy.md), [ADR-0008](../adr/ADR-0008-server-side-session-authentication.md), [ADR-0009](../adr/ADR-0009-pundit-authorization-and-tenant-isolation.md)

## System Topology

The `appointments` platform is a **modular monolith** organized in a **monorepo**:

```mermaid
flowchart LR
    Browser["Web Browser (React SPA - es-AR)"]
    subgraph Portals["Single Frontend App (frontend/)"]
        P1["Patient Portal"]
        P2["Institutional Portal"]
        P3["Admin Portal"]
    end
    API["Rails API-only Monolith (/api/v1)"]
    PG["PostgreSQL 16 (structure.sql)"]
    Mail["Action Mailer (Letter Opener / Provider TBD)"]

    Browser --> Portals
    Portals -->|"Same-origin /api/v1 (Secure Cookies + CSRF)"| API
    API --> PG
    API --> Mail
```

## Target Technology Baseline

| Layer | Approved Baseline | Status |
| :--- | :--- | :--- |
| **Backend** | Ruby `3.4.13`, Rails `8.1.x` API-only, PostgreSQL `16.16`, Devise (`~> 5.0`), Pundit, RSpec, FactoryBot, Action Mailer, Letter Opener (dev) | Target baseline (Phase 1.0 config prepared; lockfile upgrade requires `bundle install`) |
| **Frontend** | Node.js `22.23.5`, npm `10.9.9`, React `19.x`, TypeScript (strict), Vite, Tailwind CSS `4.x`, React Router `7.x`, Vitest, React Testing Library, Playwright | Target baseline (Phase 1.0 config prepared; lockfile upgrade requires `npm install`) |
| **Security Tooling** | `bundler-audit`, `brakeman`, `npm audit` | Baseline defined |

## Modular Boundaries (Domain-Driven without Premature Complexity)

- **Identity & Access (`iam`):** Users, profiles, sessions, legal acceptances, invitations, platform memberships, audit events.
- **Organizations & Clinics:** Legal organizations, institutional memberships, physical clinics, publication state.
- **Catalog & Scheduling (Phase 3–4):** Professionals, services, recurring local availability, timezone conversion.
- **Appointments (Phase 5):** Booking engine, configurable confirmation, concurrency control.
- **Notifications (Phase 7):** Action Mailer templates and delivery abstractions.

## Same-Origin & Development Proxy

- In production/staging, frontend and `/api/v1` should be served behind the same public origin to simplify `HttpOnly`/`SameSite` cookie authentication and CSRF protection.
- In local development, Vite proxies `/api` requests to the local Rails server (`http://localhost:3000`).

## Legacy Prototype Transition Note

This repository originated from the initial **BookFlow** prototype (Rails 7.1, token auth, Jest, initial clinic/appointment models). Duplicate archive directories (`backend/legacy/` and `docs/legacy/`) were removed (preserved in Git history), while existing domain components in `backend/app/` remain in place to be adapted or replaced in their respective roadmap phases.
