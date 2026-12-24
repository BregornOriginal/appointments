# BookFlow architecture

BookFlow is an academic monorepo with a React/TypeScript frontend, a Rust/Axum
backend, PostgreSQL persistence through SQLx, and Keycloak/OIDC authentication
for the local and demonstrated runtime. This document describes the current
implemented boundaries. It does not establish production readiness.

## Components

```mermaid
flowchart LR
  Browser[React + TypeScript frontend] -->|JSON /api/v1| API[Axum backend]
  API -->|OIDC discovery and JWKS| KC[Keycloak]
  API --> App[Application services]
  App --> Domain[Domain rules]
  App --> Persistence[SQLx persistence]
  Persistence --> DB[(PostgreSQL)]
```

The HTTP layer translates requests, responses, authentication context, and error
mapping. Application services coordinate identity, authorization, memberships,
domain operations, audit records, and persistence. The domain owns booking and
operational invariants that do not require I/O. Persistence owns SQLx queries,
transactions, constraints, and the ordered migrations. The frontend consumes the
HTTP API and provides patient, platform-administration, and clinic-operational
workspaces.

## Identity and authorization

Keycloak authenticates users through OIDC. BookFlow provisions and resolves a
local identity from the authenticated issuer/subject; Keycloak realm roles are
not a substitute for BookFlow authorization. Local global authority and clinic
memberships determine access, with deny-by-default checks and clinic isolation.
Patient operations derive the patient from the authenticated request identity.

The implemented authorization model includes global administration, clinic
ownership and membership roles, professional/service/schedule operations, and
explicit professional account linkage. The account-provisioning and bootstrap
workflows are documented as application workflows, not as evidence of a
production identity-management deployment.

## Implemented capabilities

- Patient identity provisioning, profiles, appointment creation, and patient-scoped appointment reads.
- Public published-clinic, directory, and availability reads.
- Global clinic lifecycle and owner administration with auditability.
- Clinic memberships and role-aware operational management for professionals, services, associations, schedules, and account linkage.
- PostgreSQL-enforced temporal booking integrity using timezone-aware instants and `[start, end)` semantics.
- Geographic directory storage and the M7 acquisition, raw-storage, normalization, validation, admission, snapshot, provenance, hash, persistence, lifecycle, and preparation boundaries present in the backend modules.
- Local/demo Keycloak/OIDC integration and Docker-based development/UAT documentation.

The existence of an endpoint, module, CLI, fixture, or manual guide is evidence
of repository capability only; it is not evidence of production availability or
operational acceptance.

## Planned, pending, and unverified

The repository remains an academic delivery. Production deployment, hardened
secrets and OIDC operations, richer appointment and management workflows,
payment and price snapshots, and production geographic acquisition are not
established by this architecture. Some M7 operational authorization, official
data acquisition, importer enablement, and deployment concerns remain pending
or explicitly unresolved. Manual acceptance cases and any capability without
direct source, test, or recorded execution evidence must be treated as pending
or unverified.

## Data model

```mermaid
erDiagram
  USERS ||--o{ CLINIC_MEMBERSHIPS : administers
  CLINICS ||--o{ CLINIC_MEMBERSHIPS : has
  CLINICS ||--o{ PROFESSIONALS : employs
  CLINICS ||--o{ SERVICES : owns
  PROFESSIONALS ||--o{ PROFESSIONAL_SERVICES : offers
  SERVICES ||--o{ PROFESSIONAL_SERVICES : is_offered
  CLINICS ||--o{ APPOINTMENTS : receives
  USERS ||--o{ APPOINTMENTS : books
  PROFESSIONALS ||--o{ APPOINTMENTS : attends
  SERVICES ||--o{ APPOINTMENTS : describes
```

## Key decisions

- Axum and Tokio provide a small, idiomatic async HTTP foundation.
- SQLx retains reviewable SQL migrations and PostgreSQL-native temporal guarantees.
- PostgreSQL `tstzrange` plus an exclusion constraint rejects overlapping availability under concurrent writes.
- Keycloak/OIDC authenticates the local demonstration environment; BookFlow retains local identity, authorization, membership, and audit responsibilities.

See `docs/domain-rules.md` for the authoritative business rules and `docs/adr/0001-postgresql-temporal-integrity.md` for the persistence decision.
