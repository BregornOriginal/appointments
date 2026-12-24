---
name: bookflow-security
description: Use for BookFlow security-sensitive implementation or review, including single-layer or cross-layer authorization, identity, isolation, abuse-case, and security verification work. Do not use it to replace layer ownership.
metadata:
  short-description: Assess BookFlow security boundaries and evidence
---

# BookFlow security

## Scope and responsibilities

Use this Skill when a change or review is security-sensitive, whether it is
contained within one layer or crosses boundaries. Assess
identity, authorization, isolation, lifecycle, auditability, trust boundaries,
abuse cases, and security evidence. Do not implement changes outside the
authorized scope, and do not turn a finding into an automatic fix.

Backend owns server-side authentication integration, authorization enforcement,
application behavior, and HTTP semantics. Database owns persistence,
transactions, temporal and relational guarantees, and audit persistence.
Frontend owns presentation, capability-aware interaction, client state, and
typed API consumption. Frontend restrictions are not authorization; application
validation does not replace database guarantees.

## Required context

Read `AGENTS.md`, the relevant existing Skill(s), and the task-relevant
sections of `docs/architecture.md`, `docs/domain-rules.md`,
`docs/api-contracts.md`, `docs/openapi.yaml`, `docs/development-summary.md`,
`docs/milestone-traceability.md`, `docs/quality.md`, and, for persistence or
geographic work, `docs/database-migrations-0014-0019.md` and
`docs/geographic-directory-architecture.md`.

Inspect actual route registration, `backend/src/auth.rs`, identity provisioning,
`backend/src/clinic_authorization.rs`, capability and lifecycle code,
persistence/transaction boundaries, migrations, and relevant tests before
making a security claim. Treat requirements as normative and code/tests as
implementation evidence; report discrepancies.

## Security assessment workflow

1. Identify the authorized requirement and affected security boundary.
2. Identify actors, resources, operations, identity sources, and trust
   boundaries.
3. Compare authoritative requirements with current routes, services,
   persistence, migrations, and tests.
4. Evaluate authentication, local identity resolution/provisioning,
   deny-by-default authorization, role/capability evaluation, clinic and
   patient isolation, resource ownership, lifecycle/admission, and audit
   consistency.
5. Consider proportionate abuse cases and negative scenarios, including
   unauthenticated access, insufficient capability, cross-clinic or
   cross-patient access, client-controlled identity, invalid lifecycle
   transitions, and unauthorized privileged operations.
6. Select the smallest authorized change or report the finding when work is
   outside scope. Coordinate affected layers without duplicating their
   procedures.
7. Select task-relevant verification and report evidence, limitations, and
   residual risk.

## Security invariants

- Keycloak/OIDC authenticates the external identity; BookFlow resolves local
  identity and owns authorization, memberships, clinic isolation, and local
  capability decisions.
- Authorization is deny-by-default. Authentication alone, hidden UI controls,
  or client claims do not authorize an operation.
- Appointment creation derives the patient from authenticated request identity;
  it must not accept a client-controlled `patient_id`.
- Resource-level authorization preserves clinic and patient isolation and
  checks applicable role, capability, ownership, and lifecycle state.
- Privileged operations and identity/account linkage use the documented local
  authority and authoritative internal identifiers; external names or realm
  roles are not substitutes.
- Preserve audit, transaction, persistence, temporal, geographic provenance,
  admission, and lifecycle guarantees at the subsystem boundaries where the
  repository implements them. Do not imply universal atomicity across
  persistence, filesystems, provenance, or lifecycle operations, and do not
  claim application checks provide database guarantees.
- Validate inputs at the relevant boundary, handle sensitive data and
  credentials without exposing them, and preserve documented safe error
  semantics.

These are repository boundaries, not proof that every control is complete.
Distinguish implemented controls, recommended practice, and unverified gaps.

## Verification and evidence

Require relevant positive and negative scenarios. Inspect actual test names,
assertions, prerequisites, and execution records before claiming verification.
Use the established vocabulary: static inspection, `TEST_EXISTS`,
`TEST_COMPILED`, `TEST_EXECUTED`, `TEST_PASSED`, `CI_EXECUTION_VERIFIED`, and
`UAT_VERIFIED` (plus `MIGRATION_VERIFIED` where applicable). GitHub Actions is
the primary automated evidence source; preserve the documented T004, Compose,
and disposable-database limitations. A test file or migration definition is
not proof of execution or passing results. Classify environment failures
separately from demonstrated product defects, and never claim compliance or
comprehensive coverage without evidence.

## Stop conditions

Stop and report unclear or conflicting requirements, unapproved authorization
policy/API/schema/dependency/infrastructure changes, destructive operations,
unexpected repository changes, or findings requiring work outside scope. Do
not weaken isolation, bypass external identity boundaries, or implement
security fixes merely because an assessment discovered them. Do not require
Skills that do not exist.

## Completion report

Report the requirement and scope, security boundaries assessed, files changed,
cross-Skill coordination, controls evidenced, checks actually executed and
their evidence class, limitations, residual risks, identified gaps with
supporting sources, and scope compliance. Keep wording permanent and
milestone-independent; do not describe planned, historical, or unverified
behavior as implemented.
