# BookFlow architecture

BookFlow is a deliberately small monorepo with a React client, a Rust REST API, and PostgreSQL.

## Components

```mermaid
flowchart LR
  Browser[React + TypeScript frontend] -->|JSON /api/v1| API[Axum backend]
  API --> App[Application services]
  App --> Domain[Domain rules]
  App --> Persistence[SQLx persistence]
  Persistence --> DB[(PostgreSQL)]
```

The HTTP layer translates requests and responses. Application services coordinate authorization and persistence. The domain owns booking invariants that do not require I/O. Persistence owns SQL and migrations. Configuration and error mapping remain at the backend edge.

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
- Authentication is represented by a request identity boundary only. Selecting an identity provider is intentionally deferred.

See `docs/domain-rules.md` for the authoritative business rules and `docs/adr/0001-postgresql-temporal-integrity.md` for the persistence decision.
