---
name: bookflow-backend
description: Use when implementing or reviewing BookFlow Rust HTTP handlers, application services, domain rules, error mapping, API contracts, authentication, authorization, persistence integration, or backend tests.
---

# BookFlow backend

## Scope and coordination

Use this Skill for Rust/Axum handlers, application services, domain behavior,
authentication and authorization, DTOs and API contracts, error mapping,
persistence integration, backend tests, and reviews. Keep changes narrow and
follow the existing module organization; do not introduce architectural layers
or claim hexagonal/clean architecture without repository evidence.

The Backend Skill owns HTTP-to-application coordination and backend behavior.
Coordinate schema, migration, SQLx, transaction, and concurrency changes with
`bookflow-database` when that Skill is available. Coordinate request/response
changes with `bookflow-frontend` when that Skill is available. Do not assume
future specialized Skills exist.

## Required context

Read `AGENTS.md` and then the task-relevant sections of:

- `docs/architecture.md`
- `docs/domain-rules.md`
- `docs/api-contracts.md` and `docs/openapi.yaml`
- `docs/development-summary.md`
- `docs/milestone-traceability.md`
- `docs/database-migrations-0014-0019.md`
- `docs/geographic-directory-architecture.md` for geographic changes
- `docs/quality.md`

Inspect actual route registration, DTOs, handlers, application/domain modules,
persistence code, migrations, and relevant tests before changing behavior.
Treat documented requirements as normative and implementation evidence as
descriptive; report discrepancies instead of silently changing contracts.

## Implementation workflow

1. Identify the authorized requirement and acceptance criteria.
2. Locate the affected routes, symbols, contracts, authorization boundaries,
   database guarantees, and tests.
3. Plan the smallest coherent change, preserving HTTP, application, domain,
   and persistence responsibilities.
4. Implement only within the authorized scope; avoid unrelated refactoring or
   speculative behavior.
5. Run permitted, task-relevant checks and report observed output, limitations,
   and unresolved risks.

Keep transport DTOs, domain decisions, and persistence concerns separated. Read
existing error mappings and route registration before modifying an API. Preserve
existing contract semantics unless an authorized requirement explicitly changes
them; OpenAPI omissions do not authorize invented schemas.

## Security and domain invariants

- Keycloak/OIDC authenticates the external identity; BookFlow resolves local
  identity and owns authorization decisions.
- Preserve deny-by-default authorization, clinic isolation, role/capability
  boundaries, relevant lifecycle checks, and auditability.
- Derive the patient from authenticated request identity. Booking requests must
  not accept a client-controlled `patient_id`; frontend restrictions are not
  backend authorization.
- Preserve the documented HTTP `409` response with code
  `appointment_conflict` and PostgreSQL temporal integrity. Application
  validation is not a substitute for database guarantees.
- For geographic changes, preserve admission, authorization, provenance,
  lifecycle, transaction, and uncertain-commit rules in
  `docs/geographic-directory-architecture.md`.

Preserve transaction atomicity and audit consistency where applicable. Do not
bypass PostgreSQL constraints through application-only validation.

## Verification and evidence

Run only task-relevant checks when permitted and feasible; use the commands and
prerequisites in `docs/quality.md` and repository configuration. Applicable
checks may include formatting, linting, compilation, unit tests, integration
tests, and regression tests. Do not require unrelated full-suite execution for
every narrow change.

GitHub Actions is the primary automated execution evidence source. Docker
Compose and Windows/WSL2 are secondary diagnostic/reproduction environments.
Preserve the documented T004 and Compose limitations, and never use the normal
application database for destructive integration or migration tests.

Use the evidence vocabulary in `docs/milestone-traceability.md`. Distinguish
static inspection, `TEST_EXISTS`, `TEST_COMPILED`, `TEST_EXECUTED`,
`TEST_PASSED`, `CI_EXECUTION_VERIFIED`, and `UAT_VERIFIED`; do not claim
unavailable evidence. Verified CI evidence must include commit SHA, workflow,
run URL/ID, and relevant job result.

Classify failures as environment/setup, infrastructure, compilation or static
analysis, test assertion, contract/behavioral discrepancy, or unclassified
pending investigation. Do not expand scope to fix unrelated failures.

## Stop conditions

Stop and request approval when the task requires changes outside its scope, a
contract, migration, dependency, infrastructure, or security-policy change not
already authorized, a destructive operation, or resolution of conflicting
authoritative requirements. Stop when repository state or prerequisites prevent
safe continuation. Do not commit or push without authorization.

## Completion report

Report the requirement and scope, files changed, preserved architectural and
domain constraints, checks actually executed, results and evidence class, CI
run/SHA when independently verified, unexecuted checks and blockers, remaining
risks, and scope compliance. Do not describe planned, historical, or
unverified behavior as implemented.
