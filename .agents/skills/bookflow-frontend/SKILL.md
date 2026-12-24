---
name: bookflow-frontend
description: Use when implementing or reviewing BookFlow React, TypeScript, Tailwind, API client, feature, authentication-state, workspace, geographic UI, or frontend test changes.
---

# BookFlow frontend

## Scope and coordination

Use this Skill for React/TypeScript implementation, existing styling and
component conventions, API clients and typed contracts, authentication state,
role/capability-aware UI, patient/platform/clinic-operational workspaces,
geographic integration, frontend tests, and reviews.

The Frontend Skill owns presentation, interaction, client-side state, and API
consumption. Coordinate API contract changes with `bookflow-backend` and
persistence-dependent requirements through that Skill and, when relevant,
`bookflow-database`. Do not move backend authorization or database integrity
responsibilities into frontend logic.

## Required context

Read `AGENTS.md` and task-relevant sections of:

- `docs/architecture.md`
- `docs/domain-rules.md`
- `docs/api-contracts.md` and `docs/openapi.yaml`
- `docs/development-summary.md`
- `docs/milestone-traceability.md`
- `docs/geographic-directory-architecture.md` for geographic changes
- `docs/quality.md`

Inspect `frontend/package.json`, frontend configuration, authentication and API
client modules, request/response types, workspace organization, geographic
preparation scripts/catalog modules, and relevant tests before changing
behavior. Treat documented requirements as normative and implementation
evidence as descriptive; report discrepancies instead of inventing capabilities.

## Implementation workflow

1. Identify the authorized requirement and acceptance criteria.
2. Inspect affected components, routes, API clients, types, authentication
   state, workflows, UI states, and tests.
3. Identify affected contracts and capability boundaries, then plan the
   smallest coherent change.
4. Implement only within authorized scope, following existing organization and
   conventions; avoid speculative features, redesign, layers, or dependencies.
5. Run permitted, task-relevant checks and report observed results, limitations,
   and unresolved risks.

## Contracts and domain invariants

Keep request and response boundaries typed. Inspect actual backend contracts and
frontend API consumption before changing types or payloads; do not invent
fields, routes, status codes, or error semantics. OpenAPI omissions are
limitations, not permission to infer schemas.

Preserve the rule prohibiting a client-controlled `patient_id` in booking
requests. Distinguish booking request payloads from response types and other
legitimate patient identifiers; do not prohibit every occurrence of the field.
Preserve the documented `409 appointment_conflict` behavior where relevant.
Client-side validation does not replace backend validation or database
guarantees.

## Authentication, capabilities, and workflows

Preserve the existing Keycloak/OIDC integration and authentication-state
handling. Inspect the actual `AuthProvider`, API client, and capability-aware
components before changing authentication behavior. Distinguish external
authentication, BookFlow local identity, backend authorization, and frontend
representation of authorized capabilities.

Do not infer authorization from authentication, or treat hidden buttons,
disabled controls, or client-side route guards as security enforcement. Preserve
clinic isolation, role/capability boundaries, existing unauthorized/forbidden
handling, and no unauthorized role assumptions or fallback access.

Preserve documented patient, platform, and clinic-operational workflows.
Existing documented workspaces may be modified when the authorized requirement
targets them; do not introduce new management capabilities or expand
operational scope without authorization. Handle applicable loading, empty,
validation-error, API-failure, unauthorized/forbidden, unavailable-data, and
submission/mutation states. Do not show misleading success when backend outcome
is unknown.

Follow existing styling and interaction conventions. Preserve accessible labels,
semantic controls, keyboard interaction, and understandable feedback; do not
claim accessibility compliance without appropriate evidence.

## Geographic integration

For geographic changes, inspect `docs/geographic-directory-architecture.md`,
the preparation scripts, catalog modules, consuming components, API contracts,
and tests. Preserve the documented preparation and consumption workflow and
distinguish local catalog data from authoritative backend geographic state.
Preserve documented identity, lifecycle, and provenance limitations. Do not
invent synchronization, scheduled acquisition, admission, authorization, or
other geographic capabilities; frontend validation is not authoritative.

## Verification and evidence

Use actual commands and prerequisites from `frontend/package.json`, frontend
test configuration, `docs/quality.md`, and CI configuration. Select
task-relevant checks such as formatting, linting, type checking, Vitest tests,
integration/regression tests, coverage, build, or accessibility checks. Do not
invent commands or require unrelated full-suite execution for every narrow
change.

GitHub Actions is the primary automated execution evidence source. Windows/WSL2
and Docker Compose are secondary diagnostic/reproduction environments. Use the
evidence vocabulary in `docs/milestone-traceability.md` and distinguish static
inspection, test existence, compilation, execution, passing results,
`CI_EXECUTION_VERIFIED`, and UAT. A successful build does not establish
functional acceptance; passing automation does not establish UAT. Verified CI
evidence must include commit SHA, workflow, run URL/ID, and relevant job result.

Classify failures as environment/setup, infrastructure, compilation or static
analysis, test assertion, contract/behavioral discrepancy, or unclassified
pending investigation. Do not expand scope to fix unrelated failures.

## Stop conditions

Stop and request approval when changes exceed scope, an API contract,
dependency, infrastructure, security-policy, or architectural change is needed
but not authorized, new operational capabilities/workspaces are required,
authentication or authorization assumptions cannot be resolved safely,
normative requirements conflict with implementation, or prerequisites prevent
safe continuation. Do not commit or push without authorization.

## Completion report

Report the requirement and scope, files changed, affected components/routes/
contracts/workflows, preserved authentication/capability/domain boundaries,
checks actually executed, results and evidence class, CI run/SHA when
independently verified, unexecuted checks and blockers, remaining risks, and
scope compliance. Do not describe planned, historical, or unverified behavior
as implemented.
