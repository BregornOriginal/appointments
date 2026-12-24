---
name: bookflow-testing
description: Use for BookFlow verification planning, test design, regression analysis, execution diagnosis, coverage assessment, CI evidence interpretation, or acceptance-evidence review. It does not replace layer-specific implementation ownership or the Security Skill.
metadata:
  short-description: Plan and assess BookFlow verification
---

# BookFlow testing

## Scope and responsibilities

Use this Skill to plan proportionate verification, select and assess tests,
interpret execution evidence, diagnose failures, and report acceptance limits.
Layer Skills retain ownership of implementation and test code: Backend owns HTTP,
domain, application, and authorization behavior; Database owns migrations,
constraints, persistence, transactions, concurrency, and isolated database
verification; Frontend owns components, typed API use, UI states, and frontend
tests. The Security Skill owns security-focused assessment and abuse cases.

Do not treat selecting a test as permission to modify application code,
infrastructure, CI, dependencies, or test expectations.

## Required context

Read `AGENTS.md`, the relevant existing Skill(s), and task-relevant sections of
`docs/quality.md`, `docs/milestone-traceability.md`, `docs/architecture.md`,
`docs/domain-rules.md`, `docs/api-contracts.md`, `docs/openapi.yaml`,
`docs/development-summary.md`, `docs/database-migrations-0014-0019.md`, and
`docs/geographic-directory-architecture.md`.

Inspect actual workflows, package scripts, test configuration, representative
tests and assertions, quality scripts, Docker Compose services, migrations,
and prerequisites before selecting or claiming a check. The repository has
frontend Vitest checks and build/type-check scripts, Rust checks executed by
the Docker `backend-quality` service, PostgreSQL integration/migration tests,
and a GitHub Actions quality workflow. Verify current paths rather than
assuming these capabilities cover every requirement.

## Verification workflow

1. Identify the authorized requirement and acceptance criteria.
2. Identify affected layers, contracts, invariants, and regression risks.
3. Inspect existing tests, exact assertions, fixtures, and prerequisites.
4. Select proportionate positive, negative, boundary, and regression checks.
5. Confirm documented commands, environment requirements, database identity,
   isolation, and authorization to execute them.
6. Execute only permitted, task-relevant checks and inspect actual results.
7. Classify evidence and failures from observed facts.
8. Report residual risks, unexecuted or blocked checks, and acceptance limits.

Do not mandate full-suite execution for every narrow change. Coverage
percentages do not establish behavioral completeness, and compilation or build
success does not establish functional correctness.

## Test selection and safety

Consider applicable static inspection, formatting/linting, compilation/type
checking, unit/component/integration tests, API contract tests, migration and
constraint tests, transaction/concurrency tests, authorization/isolation
tests, regression tests, coverage, production builds, dependency/security
checks, and functional acceptance/UAT. Require actual assertions before
claiming a requirement is verified; test-file presence alone is insufficient.

GitHub Actions is the primary automated execution evidence. Windows/WSL2 and
Docker Compose are secondary diagnostic/reproduction environments. Use the
documented commands and prerequisites. Destructive integration or migration
tests require a verified disposable database and must never target the normal
BookFlow application database. Preserve the documented T004 and Compose
limitations; do not invent corrected commands or change infrastructure to
bypass them.

## Evidence and failure classification

Use the exact vocabulary from `docs/milestone-traceability.md`:
`SOURCE_VERIFIED`, `MIGRATION_VERIFIED`, `TEST_EXISTS`, `TEST_COMPILED`,
`TEST_EXECUTED`, `TEST_PASSED`, `CI_EXECUTION_VERIFIED`, `UAT_VERIFIED`,
`HISTORICAL`, `PARTIALLY_VERIFIED`, `UNVERIFIED`, and `PLANNED`. Do not
redefine labels. `MIGRATION_VERIFIED` is inspection of SQL, not successful
application or passing migration tests. Test existence, compilation, execution,
and passage are separate claims. Passing automation is not UAT.

For CI, require exact commit SHA, workflow, run URL or ID, relevant job, and
observed status. Do not infer current success from historical, queued, or
in-progress runs.

Classify failures as environment/setup, infrastructure, compilation or static
analysis, test assertion, contract/behavioral discrepancy, or unclassified
pending investigation. Record blocked, skipped, ignored, and unexecuted checks;
do not silently skip failures, weaken gates, or attribute environment failures
to the product without evidence.

## Cross-Skill coordination

Coordinate verification with the owning layer and use the Security Skill for
identity, isolation, authorization abuse cases, and security-focused negative
scenarios. Avoid duplicating layer procedures or requiring Skills that do not
exist. Preserve documented traceability among requirements, implementation,
tests, and execution evidence.

## Stop conditions

Stop or report when prerequisites are unavailable, database identity/isolation
cannot be verified, destructive work is unauthorized, requirements conflict
materially with implementation, security assumptions remain unresolved, or
verification would require unauthorized dependency, infrastructure, CI, or
application changes. Distinguish a blocked check from a blocked implementation
task. Do not commit or push.

## Completion report

Report the requirement, acceptance criteria, verification scope, affected
layers and invariants, selected checks and rationale, exact commands and
environment, observed results, evidence classifications, CI details when
verified, failed/skipped/blocked/unexecuted checks, failure classifications,
residual risks, acceptance limitations, and scope compliance. Do not describe
planned, historical, or unverified behavior as implemented or accepted.
