# ADR-0008: Revocable Server-Side Session Authentication

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

The web application operates in a healthcare-adjacent domain requiring immediate session invalidation upon account suspension, password change, or password recovery, as well as multi-session management and protection against XSS token theft. Legacy BookFlow used stateless signed bearer tokens (`Auth::TokenService`), which cannot be individually revoked server-side.

## Decision

Use **Devise** with **revocable server-side sessions** (`user_sessions`) delivered via `HttpOnly`, `Secure` (HTTPS), `SameSite` cookies and protected with CSRF tokens.
- Prefer same-origin delivery of frontend and `/api/v1` (via reverse proxy in production/staging and Vite proxy in development).
- Support multiple concurrent sessions, individual and bulk revocation, session rotation on login, rate limiting, and anti-enumeration protections.
- Do **not** use JWT or browser `localStorage` for authentication in the initial web application.

## Alternatives Considered

- **Stateless JWT / Bearer tokens in `localStorage` (legacy BookFlow pattern):** Rejected due to XSS exposure and inability to guarantee instant server-side revocation without building a parallel revocation store.

## Consequences

- **Positive:** Immediate server-side revocation, reduced XSS credential theft surface, native browser cookie security controls.
- **Trade-offs:** Requires same-origin routing (or strict credentialed CORS) and explicit CSRF token handling in the React client. Legacy `Auth::TokenService` is marked `REPLACE` for Phase 1.2–1.3.

## Related Requirements

- `SEC-001`, `SEC-002`, `SEC-003` in [security-policy.md](../security/security-policy.md)
- [identity.md](../domain/identity.md)
