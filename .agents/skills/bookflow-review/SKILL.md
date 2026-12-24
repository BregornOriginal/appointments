---
name: bookflow-review
description: Use for BookFlow implementation, regression, documentation, architecture, security-sensitive, acceptance-readiness, or checkpoint reviews. It defines review methodology and evidence assessment without replacing specialized Skills or human approval.
metadata:
  short-description: Review BookFlow changes and acceptance readiness
---

# BookFlow review

## Scope and responsibilities

Use this Skill to assess implementation quality, scope compliance, architecture,
domain and security invariants, API contracts, verification evidence, residual
risk, and acceptance readiness. It owns review methodology, finding
classification, evidence sufficiency, and acceptance recommendations.

It does not replace Backend, Database, Frontend, Security, Testing, Geography,
or API Contracts ownership, and a Skill activation does not make a review
independent. State explicitly whether the review is self-review or independent
review. Human acceptance and authorization remain separate decisions.

## Required context

Read `AGENTS.md`, the task-relevant existing Skill(s), and applicable sections
of `docs/architecture.md`, `docs/domain-rules.md`, `docs/api-contracts.md`,
`docs/openapi.yaml`, `docs/milestone-traceability.md`,
`docs/development-summary.md`, and `docs/quality.md`. Read geographic and
migration documentation only when the affected change requires it.

Inspect the actual change set, baseline, affected source and configuration,
requirements, contracts, tests and assertions, execution records, and the
implementation agent’s report. Do not rely exclusively on that report. Treat
repository procedures as established evidence and methodological improvements
as proposals.

## Review workflow

1. Establish the requirement, acceptance criteria, authorized scope, baseline,
   and review independence.
2. Inspect the actual changes and affected implementation.
3. Compare behavior and documentation with authoritative requirements,
   architecture, domain rules, contracts, and security boundaries.
4. Assess applicable persistence, lifecycle, isolation, compatibility,
   regression, and cross-layer risks.
5. Inspect relevant tests, exact assertions, execution records, CI metadata,
   and reported evidence.
6. Identify discrepancies and classify findings by severity and blocking
   status.
7. Assess acceptance readiness proportionate to the change.
8. Report findings, evidence limitations, residual risks, and recommended next
   actions.

Do not require a complete repository audit for a narrow change, and do not
automatically implement findings.

## Findings and acceptance

Use this severity model unless an explicit project convention conflicts:

- `P1`: material correctness, security, integrity, architectural, or
  acceptance failure.
- `P2`: meaningful regression risk, verification gap, or coordination issue.
- `P3`: minor clarity, consistency, maintainability, or documentation issue.

Severity is distinct from blocking status. Each finding must provide an exact
location or supporting source, observed condition, expected requirement or
invariant, impact and severity, blocking/non-blocking status, and recommended
corrective action. Distinguish confirmed defects, potential risks, and
unverified concerns. Do not invent findings or require corrective iteration for
immaterial observations.

Recommend one of `Approved`, `Approved with non-blocking observations`,
`Changes required`, or `Review blocked by insufficient material evidence`.
This recommendation is not human approval.

## Evidence and acceptance assessment

Use the exact vocabulary from `docs/milestone-traceability.md` and the Testing
Skill: `SOURCE_VERIFIED`, `MIGRATION_VERIFIED`, `TEST_EXISTS`, `TEST_COMPILED`,
`TEST_EXECUTED`, `TEST_PASSED`, `CI_EXECUTION_VERIFIED`, `UAT_VERIFIED`,
`HISTORICAL`, `PARTIALLY_VERIFIED`, `UNVERIFIED`, and `PLANNED`.

Distinguish directly inspected artifacts, implementation-agent reports, static
verification, test compilation/execution/results, verified CI, UAT, and
unverified claims. For verified CI require exact commit SHA, workflow, run URL
or ID, relevant job, status, and result. Do not treat unavailable evidence as
failure, missing evidence as correctness, or passing automation as UAT.
Record blocked, failed, skipped, ignored, and unexecuted checks explicitly.

## Cross-Skill coordination

Select only relevant Skills. Coordinate with Backend for application behavior,
Database for persistence and transaction guarantees, Frontend for consumers,
Security for trust boundaries and abuse cases, Testing for verification
methodology, Geography for geographic behavior, and API Contracts for contract
compatibility. Preserve `AGENTS.md` as governance authority and do not duplicate
specialized procedures.

## Stop conditions

Stop or report material requirement conflicts, unauthorized changes, unsafe
repository state, unresolved security assumptions, or insufficient material
evidence for a defensible recommendation. Distinguish blocked verification from
blocked acceptance. Review is read-only unless corrective changes are
explicitly authorized. Do not commit or push.

## Completion report

Report the reviewed requirement, scope, baseline, and independence status;
artifacts and changes inspected; applicable criteria; findings ordered by
severity; evidence classifications; verification results and limitations;
blocked/failed/skipped/ignored/unexecuted checks; residual risks and deferred
observations; scope compliance; acceptance recommendation; and recommended
next action. Avoid unsupported acceptance or compliance claims.
