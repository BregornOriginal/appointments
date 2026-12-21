# ADR-0004: Organization and Clinic Separation

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

In Argentina's healthcare sector, a legal/institutional entity undergoes administrative verification and holds staff memberships, whereas a physical clinic has operational configuration (address, timezone, professionals, services) and public visibility. Although MVP limits each organization to a single clinic, future phases may allow multiple branches.

## Decision

Model `Organization` (legal/institutional entity) and `Clinic` (physical establishment) as separate entities.
- Enforce a maximum of **one clinic per organization** during the MVP.
- Treat organization approval (`draft`, `pending_review`, `approved`, `rejected`, `suspended`, `closed`) separately from clinic publication (`published`).

## Alternatives Considered

- **Single `clinics` table combining legal and physical concerns (as in legacy BookFlow):** Rejected because it prevents clean institutional approval workflows, contextual memberships, and future multi-branch expansion.

## Consequences

- **Positive:** Clean separation of legal governance from operational publication; future-proof multi-clinic extensibility without premature UI complexity.
- **Trade-offs:** Legacy BookFlow `clinics` schema must be adapted/replaced in Phase 2 once `organizations` are introduced in Phase 1.4.

## Related Requirements

- `BR-010`, `BR-012`, `BR-013` in [domain-rules.md](../domain/domain-rules.md)
- [organizations.md](../domain/organizations.md)
