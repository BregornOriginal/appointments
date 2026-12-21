# Security Policy

- **Status:** Approved Foundation (Phase 1.0)
- **Related ADRs:** [ADR-0008](../adr/ADR-0008-server-side-session-authentication.md), [ADR-0009](../adr/ADR-0009-pundit-authorization-and-tenant-isolation.md), [ADR-0010](../adr/ADR-0010-environment-isolation.md), [ADR-0011](../adr/ADR-0011-data-minimization-and-privacy.md)

## Security Controls (SEC-*)

- **`SEC-001` (Session Cookies, No JWT / No localStorage):** Web authentication uses revocable server-side sessions stored in `user_sessions` and referenced via `HttpOnly`, `Secure` (HTTPS), `SameSite` cookies with CSRF protection. Credentials and session tokens must never be stored in `localStorage` or `sessionStorage`.
- **`SEC-002` (Session Lifecycle Hardening):** Rotate session identifiers after login; support concurrent sessions with individual and bulk revocation; immediately invalidate sessions on account suspension, password change, or password recovery.
- **`SEC-003` (Authentication Abuse Controls):** Enforce rate limiting on login, registration, confirmation, password recovery, and invitation acceptance endpoints. Prevent account enumeration through generic error/confirmation responses.
- **`SEC-004` (Deny-by-Default Authorization):** Enforce all access controls server-side with Pundit policies and strict tenant scoping to prevent IDOR, privilege escalation, and cross-organization data leaks.
- **`SEC-005` (Public Identifier Hygiene):** Expose `public_id` (UUID v4) for protected external resources instead of sequential `BIGINT` primary keys. Treat `public_id` as an opaque identifier, never as an authorization check.
- **`SEC-006` (Administrative MFA & Auditing):** MFA is mandatory for `platform_staff` before production deployment. All sensitive administrative actions are logged to `audit_events`.
- **`SEC-007` (Secrets & Logging Hygiene):** Never commit or log secrets, `.env` values, passwords, tokens, cookies, or sensitive personal identifiers. Maintain strict `filter_parameter_logging`.
- **`SEC-008` (Database Role Least Privilege):** Application database connections use a dedicated PostgreSQL role without superuser privileges, isolated across `development`, `test`, `staging`, and `production`.
- **`SEC-009` (Dependency & Static Analysis Baseline):** Regularly run `bundler-audit`, `brakeman`, and `npm audit`. Do not suppress findings without documented rationale and remediation plan.
- **`SEC-010` (Agent Governance Boundaries):** Coding agents operate strictly inside the repository without production access, secret inspection, destructive operations, or autonomous Git mutations.
