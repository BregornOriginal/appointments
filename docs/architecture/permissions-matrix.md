# Permissions Matrix

- **Enforcement Principle:** Deny-by-default authorization enforced exclusively on the backend via Pundit ([ADR-0009](../adr/ADR-0009-pundit-authorization-and-tenant-isolation.md)). Frontend route guards are usability controls only.
- **Canonical Rules:** [domain-rules.md](../domain/domain-rules.md)

## Mandatory Institutional Request Validation Pipeline

Every institutional endpoint must verify all 8 checks in order:
1. Authenticated session validity (`user_sessions` active, non-expired, non-revoked).
2. Account status (`active` and email verified).
3. Account type (`clinic_staff`).
4. Organization membership existence for the target organization.
5. Membership status (`active`).
6. Required contextual role (`owner` or `secretary`).
7. Organization status (e.g., `approved` required for operational actions and invitations).
8. Resource ownership and tenant scope (`organization_id` / `clinic_id` scoping).

## Role & Capability Matrix

| Capability | Unauthenticated | `patient` | `clinic_staff` (`secretary`) | `clinic_staff` (`owner`) | `platform_staff` (Authorized) |
| :--- | :---: | :---: | :---: | :---: | :---: |
| Browse approved & published clinics (Phase 6) | Allow | Allow | Allow | Allow | Allow |
| Manage own profile & active sessions (Phase 1.3+) | Deny | Allow (self) | Allow (self) | Allow (self) | Allow (self) |
| Request own account deactivation | Deny | Allow (self) | Policy TBD | Policy TBD | Deny (admin-managed) |
| Book / manage own appointments (Phase 5) | Deny | Allow (self) | Deny (use patient account) | Deny (use patient account) | Deny |
| Manage professionals, services, schedules, clinic appointments (Phase 3–5) | Deny | Deny | Allow (own org) | Allow (own org) | Deny (unless scoped support policy) |
| Manage protected institutional data | Deny | Deny | Deny | Allow (own org) | Audit / Support |
| Invite & revoke secretaries (approved org only) | Deny | Deny | Deny | Allow (own org) | Deny |
| Request organization closure | Deny | Deny | Deny | Allow (own org) | Execute closure (audited) |
| Approve / reject / suspend organizations | Deny | Deny | Deny | Deny | Allow (audited) |
| Suspend / reactivate user accounts | Deny | Deny | Deny | Deny | Allow (audited) |
| Provision `platform_staff` accounts | Deny | Deny | Deny | Deny | Explicitly authorized admins only (audited) |
| Unrestricted access to sensitive patient data | Deny | Deny | Deny | Deny | **Deny** (`BR-031`) |
