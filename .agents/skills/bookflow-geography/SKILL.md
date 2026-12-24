---
name: bookflow-geography
description: Use for BookFlow geographic data preparation, provenance, normalization, admission, lifecycle, persistence, API integration, frontend catalog consumption, or geographic verification and review. It does not replace layer-specific, Security, or Testing procedures.
metadata:
  short-description: Work safely with BookFlow geographic data
---

# BookFlow geography

## Scope and responsibilities

Use this Skill for changes or reviews involving geographic acquisition and
preparation, evidence and provenance, normalized snapshots, admission,
authorization, province/locality identity, catalog activation or retirement,
persistence, reconciliation, public APIs, or frontend catalog preparation and
consumption.

Backend owns domain/application behavior, admission, authorization, and HTTP
semantics. Database owns schema, constraints, persistence, transactions, and
database-enforced lifecycle guarantees. Frontend owns presentation, prepared
catalog consumption, and typed API integration. Security owns trust-boundary,
authorization, isolation, and abuse-case assessment. Testing owns verification
methodology and evidence discipline. Coordinate with these Skills without
duplicating their procedures.

## Required context

Read `AGENTS.md`, this Skill's task-relevant owning Skill(s), and task-relevant
sections of `docs/geographic-directory-architecture.md`,
`docs/architecture.md`, `docs/domain-rules.md`, `docs/api-contracts.md`,
`docs/openapi.yaml`, `docs/database-migrations-0014-0019.md`,
`docs/milestone-traceability.md`, `docs/development-summary.md`, and
`docs/quality.md`.

Inspect the actual dataset and manifest under `backend/data/georef/`, the
georef acquisition, normalization, validation, admission, authorization,
lifecycle, transaction, SQLx, geographic, persistence, and public-directory
modules, `backend/src/bin/bookflow-georef*.rs`, migrations 0014–0016, relevant
tests, `frontend/scripts/prepare-georef.mjs`, and `frontend/src/georef/`.
Treat normative documentation, implementation, migration definitions, and test
results as distinct evidence; do not infer capabilities from names alone.

## Geographic assessment workflow

1. Identify the authorized requirement and affected geographic capability.
2. Compare authoritative documentation with current source, data artifacts,
   migrations, API contracts, and tests.
3. Identify sources, evidence artifacts, snapshot identities, lifecycle states,
   actors, consumers, and trust boundaries.
4. Assess provenance, normalization, integrity, authorization, admission,
   persistence, audit, transaction, reconciliation, and compatibility effects.
5. Select the smallest authorized change and coordinate the owning Skills.
6. Select proportionate verification and report observed evidence, limitations,
   and residual risks.

Do not assume every geographic change affects every layer.

## Geographic invariants

- Preserve the documented acquisition-to-consumption progression: source,
  raw evidence, published or quarantined evidence, normalized and validated
  candidate, authorized capability, admitted snapshot, and active catalog.
- Preserve manifest, checksum, schema, count, identity, attribution, and
  normalization behavior actually implemented. A checksum verifies that the
  artifact matches an expected digest under the applicable algorithm; it does
  not prove freshness, source authenticity, or admission authorization.
- Preserve snapshot identity and immutability, provenance/evidence bindings,
  province/locality relationships, historical records, and lifecycle state.
- Keep acquisition, preparation, integrity verification, admission, persistence,
  activation, retirement, and consumer visibility as distinct operations.
  Importing a snapshot does not by itself establish activation.
- Preserve actor identity, capabilities, authorization, audit consistency,
  relational constraints, transaction boundaries, concurrency behavior, and
  documented uncertain-commit reconciliation. An uncertain commit is not a
  confirmed rollback; do not retry or mutate state on that assumption.
- Do not claim universal atomicity across databases, filesystems, and external
  sources. Follow the actual reconciliation procedure.
- Treat prepared/local frontend catalog data as distinct from authoritative
  backend geographic state. Frontend validation does not establish admission,
  authorization, or synchronization.
- Do not invent endpoints, schemas, schedulers, importers, automatic refresh,
  source freshness, hardcoded historical counts, or production availability.

Do not acquire, replace, regenerate, import, activate, or destructively migrate
geographic data without explicit authorization.

## Verification and evidence

Coordinate with Testing and Security. Select applicable checks for preparation,
normalization, manifest/checksum handling, snapshot identity, relational
integrity, admission/authorization, lifecycle, audit, transactions and
reconciliation, API contracts, frontend consumption, and regressions. Inspect
exact assertions before claiming coverage. Use actual commands and prerequisites
from the repository, preserve T004 and Compose limitations, and use verified
disposable database infrastructure for destructive migration/integration tests.

Use the exact evidence vocabulary from `docs/milestone-traceability.md`:
`SOURCE_VERIFIED`, `MIGRATION_VERIFIED`, `TEST_EXISTS`, `TEST_COMPILED`,
`TEST_EXECUTED`, `TEST_PASSED`, `CI_EXECUTION_VERIFIED`, `UAT_VERIFIED`,
`HISTORICAL`, `PARTIALLY_VERIFIED`, `UNVERIFIED`, and `PLANNED`. SQL
inspection, test existence, execution, passing results, CI, and UAT are
separate claims. GitHub Actions is primary automated evidence; verified CI
requires the exact SHA, workflow, run URL/ID, relevant job, status, and result.
Classify failures using the Testing Skill and never treat historical import
evidence as current execution evidence.

## Stop conditions

Stop or report conflicting requirements, unestablished provenance/identity/
integrity/authorization, unavailable reconciliation for uncertain outcomes,
unauthorized acquisition/import/activation/destructive work, database identity
or isolation that cannot be verified, required unapproved API/schema/
dependency/infrastructure/security changes, or repository/prerequisite issues.
Distinguish a blocked verification check from a blocked implementation task.
Do not commit or push.

## Completion report

Report the requirement and scope, affected capabilities, relevant sources,
snapshots, identities, lifecycle states, provenance and integrity evidence,
authorization and admission boundaries, persistence/audit/transaction effects,
cross-Skill coordination, commands and observed results, evidence classes,
blocked/skipped/unexecuted checks, residual risks, limitations, and scope
compliance. Do not describe planned, historical, or unverified behavior as
implemented or accepted.
