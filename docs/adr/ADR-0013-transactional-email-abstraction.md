# ADR-0013: Transactional Email Abstraction

- **Status:** Accepted *(Production provider selection: Pending)*
- **Date:** 2026-12-16

## Context

The platform requires transactional emails for email verification, password recovery, secretary invitations, and appointment notifications. Local development must never send real external emails, and the production email provider has not yet been selected.

## Decision

Use **Action Mailer** as the application-level transactional email abstraction so domain logic never couples directly to a third-party email provider SDK.
- Configure **Letter Opener** (`letter_opener`) in `development` for local visual inspection without external delivery.
- Configure `:test` delivery method in `test`.
- Keep `staging` and `production` delivery provider configuration externalized via environment variables until a provider is selected (`PD-014`).

## Alternatives Considered

- **Direct vendor HTTP/SDK calls from domain services:** Rejected due to vendor lock-in and harder testing.

## Consequences

- **Positive:** Clean separation between domain logic and email transport; zero accidental external emails in local development.
- **Trade-offs:** Production provider adapter/SMTP configuration remains an explicit pre-pilot task.

## Related Requirements

- `PD-014` in [product-decisions.md](../product/product-decisions.md)
- [ADR-0010](./ADR-0010-environment-isolation.md)
