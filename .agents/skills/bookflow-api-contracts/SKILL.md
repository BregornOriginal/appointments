---
name: bookflow-api-contracts
description: Use for BookFlow HTTP/API contract assessment, compatibility analysis, DTO and serialization review, status and error semantics, OpenAPI review, typed frontend consumption, or cross-layer API verification.
metadata:
  short-description: Assess and preserve BookFlow API contracts
---

# BookFlow API contracts

## Scope and responsibilities

Use this Skill when endpoints, methods, parameters, request/response DTOs,
serialization, status codes, error semantics, authentication requirements,
compatibility, OpenAPI, typed consumers, or cross-layer contract behavior are
changed or reviewed.

Backend owns HTTP behavior, DTO implementation, application/domain semantics,
authorization enforcement, and error mapping. Frontend owns typed API
consumption, client state, and presentation. Database owns relevant persistence
guarantees and schema changes. Security owns security boundaries and abuse
cases. Testing owns verification methodology and evidence. Geography owns
geographic-specific contracts and invariants when relevant. This Skill owns
contract assessment, compatibility analysis, traceability, and coordination;
it does not replace those procedures.

## Required context

Read `AGENTS.md`, the task-relevant existing Skill(s), and relevant sections of
`docs/api-contracts.md`, `docs/openapi.yaml`, `docs/domain-rules.md`,
`docs/architecture.md`, `docs/development-summary.md`,
`docs/milestone-traceability.md`, `docs/database-migrations-0014-0019.md`,
`docs/geographic-directory-architecture.md`, and `docs/quality.md`.

Inspect actual route registration and handlers in `backend/src/http.rs`, DTOs,
serialization/deserialization, `backend/src/error.rs`, authentication and
authorization boundaries, application/domain errors, frontend API clients and
TypeScript types, frontend error handling, and relevant API tests. Treat
requirements, human-readable documentation, OpenAPI, implementation,
consumers, and execution results as distinct evidence.

## Contract assessment workflow

1. Identify the authorized requirement and affected contract.
2. Locate normative requirements and documented API definitions.
3. Inspect routes, handlers, DTOs, serialization, error mapping,
   authentication/authorization, consumers, and tests.
4. Identify discrepancies, affected callers and layers, invariants, and
   compatibility risks.
5. Confirm that a contract change is authorized and choose the smallest
   coherent change.
6. Coordinate implementation, consumers, documentation, and tests only where
   actually affected.
7. Select proportionate verification and report evidence, discrepancies,
   limitations, and residual risks.

Do not silently choose documentation over implementation or implementation over
requirements when they conflict. Report material discrepancies. Preserve known
OpenAPI limitations, including incomplete or generic schemas and unresolved
response-code discrepancies; omissions do not authorize invented fields,
endpoints, status codes, or guarantees.

## Contract invariants and compatibility

Preserve actual documented and implemented semantics for HTTP methods and
routes, path/query parameters, field requiredness and nullability,
serialization, status codes, error structures and domain error mapping,
authentication, authorization, ownership, clinic/patient isolation, identity
derivation, lifecycle, and capability restrictions.

Appointment creation derives the patient from authenticated request identity and
must not accept a client-controlled `patient_id`. Preserve HTTP `409` with
`appointment_conflict` where documented and implemented. Do not weaken
authorization, resource isolation, PostgreSQL temporal integrity, or lifecycle
rules to simplify an API.

Assess whether endpoint/method, request field, response field, requiredness,
nullability, serialization, status/error code, authentication, authorization,
or domain behavior changes are additive, potentially breaking, or breaking for
actual consumers. Do not assume additive means compatible. Do not introduce
versioning, deprecation policy, or compatibility guarantees absent from the
repository. Distinguish proposed behavior from established contract.

## Verification and evidence

Coordinate with Testing and, where relevant, Security, Geography, Database,
Backend, and Frontend. Select checks for route/method consistency, validation,
serialization, requiredness/nullability, status and error semantics,
authentication/authorization, ownership/isolation, typed consumer compatibility,
domain/lifecycle behavior, regressions, and OpenAPI syntax or semantics.

Distinguish YAML parsing from OpenAPI semantic validation and both from
implementation conformance. Do not claim contract-testing automation unless it
exists and was verified. Inspect exact assertions before claiming coverage.
Use Testing’s procedures and the exact evidence vocabulary from
`docs/milestone-traceability.md`: `SOURCE_VERIFIED`, `MIGRATION_VERIFIED`,
`TEST_EXISTS`, `TEST_COMPILED`, `TEST_EXECUTED`, `TEST_PASSED`,
`CI_EXECUTION_VERIFIED`, `UAT_VERIFIED`, `HISTORICAL`, `PARTIALLY_VERIFIED`,
`UNVERIFIED`, and `PLANNED`.

GitHub Actions is the primary automated evidence source. Verified CI evidence
requires the exact commit SHA, workflow, run URL or ID, relevant job, observed
status, and result. Preserve documented environment and disposable-database
limitations and do not infer current execution from historical or queued runs.

## Stop conditions

Stop or report when normative requirements and implementation materially
conflict, contract semantics cannot be established, a potentially breaking
change exceeds authorization, security semantics remain unclear, prerequisites
are unavailable, or API/schema/dependency/infrastructure/security-policy
changes are required but unauthorized. Distinguish a blocked check from a
blocked implementation task. Do not commit or push.

## Completion report

Report the requirement and scope, affected endpoints/contracts, normative and
implementation sources, compatibility assessment, affected consumers/layers,
preserved security and domain invariants, discrepancies, coordination,
commands and observed results, evidence classes, blocked/skipped/unexecuted
checks, residual risks, limitations, and scope compliance. Do not describe
planned, historical, or unverified behavior as implemented or accepted.
