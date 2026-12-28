# ADR-0005: Contextual Organization Memberships

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

Clinic staff in Argentina frequently work across multiple clinics—for example, as an owner in one clinic and a secretary in another. Revoking a staff member's access to one organization must not delete their account or impact other clinics.

## Decision

Model institutional roles (`owner`, `secretary`) as contextual records in `organization_memberships` with lifecycle states (`active`, `suspended`, `revoked`).
- Enforce exactly one active `owner` per operational organization in MVP.
- Restrict secretary onboarding to owner-issued, expiring, single-use, revocable invitations for `approved` organizations requiring a verified matching email.

## Alternatives Considered

- **Global `role` column on `users` (e.g., `clinic_admin` in legacy BookFlow):** Rejected because it cannot represent multi-organization participation or contextual `owner` vs. `secretary` permissions.

## Consequences

- **Positive:** Supports real-world multi-clinic staffing, clean membership revocation, and strong tenant isolation.
- **Trade-offs:** Institutional API requests must explicitly scope to an organization and validate membership status and role on every call.

## Related Requirements

- `BR-014`, `BR-020` through `BR-025` in [domain-rules.md](../domain/domain-rules.md)
- [permissions-matrix.md](../architecture/permissions-matrix.md)
