---
name: bookflow-database
description: Use when implementing or reviewing BookFlow PostgreSQL migrations, SQLx queries, persistence, constraints, triggers, indexes, temporal integrity, transactions, concurrency, audit persistence, geographic lifecycle, or database tests.
---

# BookFlow database

## Scope and coordination

Use this Skill for PostgreSQL schema and migrations, SQLx queries and
persistence, constraints, triggers and indexes, temporal integrity,
transactions and concurrency, audit persistence, geographic persistence and
lifecycle, migration/integration tests, and database-related reviews.

This Skill owns database guarantees and persistence mechanics. Coordinate
API-visible persistence changes with `bookflow-backend`, and request/response
changes with `bookflow-frontend` when relevant. Do not move application
authorization or domain decisions into the database without an authorized
architectural requirement.

## Required context

Read `AGENTS.md`, the existing `bookflow-backend` Skill, and task-relevant
sections of:

- `docs/architecture.md`
- `docs/domain-rules.md`
- `docs/adr/0001-postgresql-temporal-integrity.md`
- `docs/database-migrations-0014-0019.md`
- `docs/geographic-directory-architecture.md`
- `docs/api-contracts.md`
- `docs/development-summary.md`
- `docs/milestone-traceability.md`
- `docs/quality.md`

Inspect actual migrations, SQLx persistence modules, transaction boundaries,
constraints, triggers, indexes, and relevant tests before changing behavior.
Treat SQL definitions as evidence of declared database guarantees, not proof
that migrations were applied or tests passed. Report discrepancies between
normative requirements and implementation.

## Implementation workflow

1. Identify the authorized requirement and acceptance criteria.
2. Inspect affected migrations, persistence code, transaction boundaries,
   invariants, concurrency risks, audit requirements, and tests.
3. Plan the smallest coherent change, including compatibility with existing
   data and historical migrations.
4. Implement only within authorized scope; avoid schema redesign, speculative
   optimization, and unrelated persistence refactoring.
5. Run permitted, task-relevant verification using isolated infrastructure.
6. Report observed results, limitations, and unresolved risks.

## Migration and relational discipline

Preserve the ordered migration history. Inspect existing migrations first; do
not rewrite, renumber, squash, or remove historical migrations without explicit
authorization. Authorized schema changes must follow existing naming and
ordering conventions, consider upgrade behavior and historical data, and
preserve audit and lifecycle guarantees. Do not invent rollback procedures or
claim every migration is reversible or transactional.

Preserve relevant foreign keys, uniqueness and check constraints, triggers,
indexes, and clinic-isolation guarantees. Do not weaken database protections to
make application tests pass.

## Temporal, SQLx, and transaction invariants

- Use `timestamptz` for appointment timestamps and preserve half-open `[)`
  intervals.
- Preserve the PostgreSQL exclusion constraint for `confirmed` and
  `completed` appointments; application validation is not a substitute.
- Preserve parameterized SQLx queries and trusted identity/clinic scope.
- Inspect transaction ownership, lock ordering, concurrency behavior, and
  error mapping before modifying persistence.
- Preserve atomicity and audit consistency where implemented.
- For geographic transactions, preserve uncertain-commit and reconciliation
  behavior; an uncertain commit is not a confirmed rollback.

Coordinate appointment conflict semantics with `bookflow-backend`. Do not
invent transaction guarantees unsupported by implementation or replace
database-enforced concurrency with application-only checks.

## Audit and geographic guarantees

For affected capabilities, inspect the relevant migrations and authoritative
documentation. Preserve audit vocabulary and consistency constraints, mutation
atomicity where implemented, geographic snapshot identity and immutability,
catalog activation and lifecycle constraints, province/locality identity,
retirement and historical data, provenance/evidence bindings, and admission and
authorization boundaries.

Distinguish database-enforced guarantees from application and storage
guarantees. PostgreSQL does not independently enforce application-level
authorization or provenance checks.

## Verification and evidence

Use actual commands and prerequisites from `docs/quality.md`, repository
configuration, and the geographic documentation. Select task-relevant checks,
which may include formatting/static analysis, SQLx compilation, persistence and
migration tests, constraint/trigger tests, transaction/concurrency tests, audit
tests, and regressions. Do not require unrelated full-suite execution for every
narrow change.

Migration and destructive integration tests must use an isolated disposable
database, never the normal BookFlow application database. Preserve the
documented T004 limitations: `scripts/t004-verify.ps1` is not reproducible
as-is because it omits `T004_EXPECTED_SERVER_VERSION`, and Compose does not
fully configure the required T004 variables. Do not invent corrected commands
or modify infrastructure to bypass those limitations.

GitHub Actions is the primary automated execution evidence source. Windows/WSL2
and Docker Compose are secondary diagnostic/reproduction environments. Use the
evidence vocabulary in `docs/milestone-traceability.md` and distinguish static
inspection, `MIGRATION_VERIFIED`, `TEST_EXISTS`, `TEST_COMPILED`,
`TEST_EXECUTED`, `TEST_PASSED`, `CI_EXECUTION_VERIFIED`, and `UAT_VERIFIED`.
`MIGRATION_VERIFIED` does not establish successful migration application or
passing migration tests. Verified CI evidence must include commit SHA, workflow,
run URL/ID, and relevant job result.

Classify failures as environment/setup, infrastructure, compilation or static
analysis, test assertion, contract/behavioral discrepancy, or unclassified
pending investigation. Do not classify infrastructure failures as database
defects without evidence or expand scope to fix unrelated failures.

## Stop conditions

Stop and request approval when changes exceed scope, a migration, contract,
dependency, infrastructure, or security-policy change is required but not
authorized, a destructive operation is required, database identity/isolation
cannot be verified, guarantees are unclear, requirements conflict with
implementation, or prerequisites prevent safe continuation. Do not commit or
push without authorization.

## Completion report

Report the requirement and scope, files changed, affected migrations,
constraints and persistence boundaries, preserved relational/temporal/
transaction/audit/lifecycle guarantees, checks actually executed, results and
evidence class, CI run/SHA when independently verified, unexecuted checks and
blockers, remaining risks, and scope compliance. Do not describe planned,
historical, or unverified behavior as implemented.
