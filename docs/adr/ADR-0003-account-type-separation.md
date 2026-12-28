# ADR-0003: Account Type Separation

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

The platform serves three distinct user populations with incompatible lifecycles, registration rules, and security postures: adult patients, institutional clinic staff, and platform administrators. A person working at a clinic may also book appointments as a patient using the same email address, while administrative identities must remain strictly isolated.

## Decision

Support three mutually exclusive, user-immutable account types: `patient`, `clinic_staff`, and `platform_staff`.
- `patient` and `clinic_staff` accounts are independent even when sharing an email address.
- `platform_staff` email addresses must be globally exclusive across all account types.
- Authentication and recovery flows must explicitly identify `account_type`.

## Alternatives Considered

- **Single unified account with multi-role flags:** Rejected because it blurs patient and institutional security boundaries, complicates session/MFA policies, and increases privilege escalation risk.
- **Separate user tables per actor:** Rejected for MVP to avoid duplicating core authentication, session, and legal acceptance infrastructure while still enforcing strict type separation in the database.

## Consequences

- **Positive:** Clear authorization boundaries, safe separation of personal vs. institutional activity, strict isolation for `platform_staff`.
- **Trade-offs:** Devise authentication and database unique constraints must be explicitly scoped by `account_type` plus a global exclusivity rule for `platform_staff`.

## Related Requirements

- `BR-001`, `BR-002`, `BR-003` in [domain-rules.md](../domain/domain-rules.md)
- [identity.md](../domain/identity.md)
