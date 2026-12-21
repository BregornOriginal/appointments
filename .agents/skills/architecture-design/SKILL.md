---
name: architecture-design
description: >-
  Use this skill when designing module boundaries, API contracts, data models,
  authorization flows, or writing Architecture Decision Records (ADRs) for the
  appointments platform.
---

# Architecture Design

## Description
Guides modular monolith design, API contract evolution (`/api/v1`), and ADR authoring aligned with approved platform decisions.

## Activation Conditions
Activate before implementing a new module, changing cross-layer contracts, adding entities, or recording an architectural decision.

## Scope
- Modular boundaries, OpenAPI contracts, logical data modeling, ADR creation/updates.
- Excludes speculative distributed systems or premature optimizations.

## Required Inputs
- Approved requirement specification and acceptance criteria.
- Relevant existing docs and ADRs.

## Relevant Documentation References
- [docs/architecture/overview.md](../../../docs/architecture/overview.md)
- [docs/architecture/data-model.md](../../../docs/architecture/data-model.md)
- [docs/architecture/permissions-matrix.md](../../../docs/architecture/permissions-matrix.md)
- [docs/api/openapi.yaml](../../../docs/api/openapi.yaml)
- `docs/adr/`

## Workflow
1. Review existing ADRs and canonical architecture docs to preserve consistency.
2. Design the smallest modular solution honoring YAGNI, KISS, DRY, and SOLID.
3. Define or update `/api/v1` JSON contracts (using `public_id` where defined and ISO 8601 UTC timestamps).
4. Map authorization boundaries (Pundit policies/scopes) and database invariants.
5. Draft or update ADRs (`Proposed` for unconfirmed choices, `Accepted` only when explicitly approved).

## Constraints
- Do not introduce microservices, JWT web auth, `localStorage` tokens, or unapproved stack technologies.
- Never mark unconfirmed decisions as `Accepted`.

## Validation Checklist
- [ ] Consistent with `ADR-0001` through `ADR-0013`.
- [ ] API contracts align with `docs/api/openapi.yaml`.
- [ ] Tenant isolation and deny-by-default authorization addressed.
- [ ] Trade-offs documented clearly.

## Expected Output
Updated architecture documentation/OpenAPI/ADR drafts and an implementation plan ready for review.
