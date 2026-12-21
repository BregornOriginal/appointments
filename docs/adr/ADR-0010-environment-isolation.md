# ADR-0010: Four-Environment Isolation Strategy

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

Healthcare-adjacent data requires strict operational boundaries so development and testing never touch production data, secrets, or external email recipients.

## Decision

Maintain four isolated environments: `development`, `test`, `staging`, and `production`.
- Separate PostgreSQL databases per environment using a dedicated non-superuser application database role (`appointments_app`).
- Separate credentials per environment; no shared production secrets; safe `.env.example` templates only.
- No production data in development or tests (synthetic fixtures only).
- No external email delivery in `development` (Letter Opener) or `test` (`:test` adapter).

## Alternatives Considered

- **Three environments without `staging` (legacy BookFlow config) or shared `postgres` superuser role:** Rejected due to higher deployment risk and excessive database privileges.

## Consequences

- **Positive:** Strong blast-radius containment, safe local email inspection, realistic pre-production validation in `staging`.
- **Trade-offs:** Requires maintaining `config/environments/staging.rb` and documenting local non-superuser PostgreSQL role creation.

## Related Requirements

- `SEC-007`, `SEC-008` in [security-policy.md](../security/security-policy.md)
- [overview.md](../architecture/overview.md)
