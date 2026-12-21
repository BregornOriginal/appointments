# ADR-0009: Pundit Authorization and Tenant Isolation

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

The platform enforces strict multi-tenant isolation across organizations, contextual roles (`owner` vs. `secretary`), patient self-service boundaries, and audited platform administration. Frontend route guards cannot be trusted as security controls.

## Decision

Adopt **Pundit** for backend **deny-by-default** authorization and policy scoping.
- Every institutional request must validate account status, account type, session validity, organization membership, membership status, required role, organization status, and resource/tenant ownership.
- Every controller action must enforce authorization (`verify_authorized` / `verify_policy_scoped` in Phase 1.5+).

## Alternatives Considered

- **Ad-hoc controller `before_action` checks (legacy BookFlow pattern):** Rejected as error-prone and hard to audit across contextual organization roles.
- **Heavy RBAC/ABAC engine:** Rejected per YAGNI/KISS.

## Consequences

- **Positive:** Centralized, testable, explicit Ruby policy classes and scopes; strong defense against IDOR and cross-tenant leaks.
- **Trade-offs:** Requires discipline to pass organization context into Pundit policies consistently.

## Related Requirements

- `SEC-004` in [security-policy.md](../security/security-policy.md)
- [permissions-matrix.md](../architecture/permissions-matrix.md)
