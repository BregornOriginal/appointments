# ADR-0006: BIGINT Primary Keys and Selective Public UUIDs

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

Exposing sequential internal integer IDs in public/external APIs leaks record counts and facilitates enumeration attacks. Conversely, using UUIDs as primary keys on every internal table increases index bloat and join overhead without security benefit for internal join tables.

## Decision

- Use PostgreSQL `BIGINT` for all internal primary keys (`id`) and foreign keys (`*_id`).
- Add a native PostgreSQL `UUID` v4 `public_id` column (NOT NULL, UNIQUE, indexed, immutable) selectively to externally exposed entities (`users`, `organizations`, `clinics`, `professionals`, `appointments`, plus additional entities evaluated per API contract).
- Never store UUIDs as strings, never expose internal `BIGINT` IDs for protected resources that define a `public_id`, and never treat `public_id` as an authorization mechanism.

## Alternatives Considered

- **UUID PKs everywhere:** Rejected due to index/join overhead on internal tables and lack of necessity on non-exposed entities.
- **Exposing sequential `BIGINT` IDs in APIs (as in legacy BookFlow):** Rejected due to enumeration and information-disclosure risks.

## Consequences

- **Positive:** Compact, fast internal joins with opaque external identifiers.
- **Trade-offs:** Serializers and controllers must consistently look up and serialize `public_id` for exposed resources.

## Related Requirements

- `SEC-005` in [security-policy.md](../security/security-policy.md)
- [data-model.md](../architecture/data-model.md)
