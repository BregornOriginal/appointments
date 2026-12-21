---
name: rails-backend
description: >-
  Use this skill when implementing or reviewing Ruby on Rails API-only backend
  code: controllers, Devise authentication, Pundit policies, service objects,
  Action Mailer, serializers, and RSpec backend tests.
---

# Rails Backend

## Description
Standards and workflow for the Ruby `3.4.13` / Rails `8.1.x` API-only backend under `backend/`.

## Activation Conditions
Activate when modifying `backend/` controllers, models, services, policies, mailers, initializers, routes, or RSpec specs.

## Scope
- `backend/` Ruby on Rails API-only application code and RSpec/FactoryBot test suite.
- Excludes raw PostgreSQL DDL design (combine with `postgresql` skill when changing schema).

## Required Inputs
- Approved feature plan and API contract (`docs/api/openapi.yaml`).
- Applicable `BR-*` and `SEC-*` rules.

## Relevant Documentation References
- [docs/architecture/overview.md](../../../docs/architecture/overview.md)
- [docs/architecture/permissions-matrix.md](../../../docs/architecture/permissions-matrix.md)
- [docs/adr/ADR-0008-server-side-session-authentication.md](../../../docs/adr/ADR-0008-server-side-session-authentication.md)
- [docs/adr/ADR-0009-pundit-authorization-and-tenant-isolation.md](../../../docs/adr/ADR-0009-pundit-authorization-and-tenant-isolation.md)
- [docs/adr/ADR-0013-transactional-email-abstraction.md](../../../docs/adr/ADR-0013-transactional-email-abstraction.md)

## Workflow
1. Keep controllers thin under `Api::V1`; delegate domain workflows to service objects and authorization to Pundit policies.
2. Enforce deny-by-default authorization and full 8-step institutional validation on organization-scoped endpoints.
3. Serialize explicit JSON contracts using `public_id` for externally exposed resources and ISO 8601 UTC timestamps.
4. Use Action Mailer for transactional emails (Letter Opener in `development`, `:test` in `test`).
5. Write RSpec model, policy, service, and request specs with synthetic FactoryBot fixtures before or alongside implementation.

## Constraints
- Never expose internal `BIGINT` IDs for protected resources that define `public_id`.
- Never trust client-supplied `patient_id`, `account_type` mutations, or unscoped tenant IDs.
- Never log passwords, tokens, cookies, or sensitive PII.

## Validation Checklist
- [ ] `bundle exec rspec` passes (or pending limitation reported).
- [ ] Pundit policies deny unauthorized and cross-organization access.
- [ ] Filter parameter logging covers new sensitive fields.
- [ ] No external emails triggered in development or test.

## Expected Output
Clean, tested Rails API code aligned with `/api/v1` contracts and Pundit/Devise security standards.
