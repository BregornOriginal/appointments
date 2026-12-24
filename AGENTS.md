# BookFlow engineering governance

## Repository invariants

- Keep new repository content in English and changes narrowly scoped.
- Preserve `README.md` and `LICENSE`.
- Read task-relevant authoritative documents before changing behavior.
- Never accept `patient_id` in appointment creation; derive it from authenticated request identity.
- Keycloak/OIDC is the external identity boundary. BookFlow owns local identity mappings, authorization, memberships, clinic isolation, auditability, and deny-by-default decisions.
- Preserve PostgreSQL temporal integrity, geographic provenance/lifecycle rules, and approved architectural, domain, security, and governance decisions.
- Never invent contracts or evidence. Report discrepancies and limitations.
- Request authorization before changing Skills, infrastructure, runtime configuration, dependencies, migrations, or files outside approved scope.

## Authority and evidence

Project governance is defined by this file and approved human scope. Architecture is normative for system boundaries. `docs/domain-rules.md` is normative for domain invariants. `docs/api-contracts.md` and `docs/openapi.yaml` govern API shape and semantics; omissions do not authorize invented behavior. Milestone specifications and `docs/milestone-traceability.md` define accepted requirements and evidence links. Implementation source and SQL migrations are descriptive evidence, not authority to override approved requirements. `docs/quality.md` governs verification procedures; Skills provide task procedures and coordination guidance. The development summary is a navigation and recovery entry point, not a second authority.

Material conflicts between normative documents and implementation evidence must stop affected work and be reported for human decision. Requirements, implementation, and tests must remain traceable.

## Context selection and Skills

Skills are repository procedures, not a technically guaranteed activation mechanism. Selectively load the primary Skill and supporting Skills according to affected responsibilities; do not load all Skills by default or duplicate detailed procedures here.

| Responsibility | Primary Skill | Supporting Skills |
|---|---|---|
| Rust handlers, services, domain coordination | `bookflow-backend` | database, security, api-contracts, testing, review |
| PostgreSQL, SQLx, migrations, temporal integrity | `bookflow-database` | backend, security, testing, review |
| React, TypeScript, client capabilities and UI | `bookflow-frontend` | backend, api-contracts, geography, testing, review |
| Identity, authorization, isolation, abuse cases | `bookflow-security` | backend, frontend, database, testing, review |
| Quality commands and evidence | `bookflow-testing` | affected implementation Skill, review |
| Geographic preparation, provenance, lifecycle | `bookflow-geography` | backend, database, frontend, security, testing, review |
| API requests, responses, OpenAPI and compatibility | `bookflow-api-contracts` | backend, frontend, testing, review |
| Independent scope and evidence review | `bookflow-review` | affected Skills as needed |

Update Skills when procedures, architecture responsibilities, verification mechanisms, security requirements, or recurring agent failures justify it—not for every feature or milestone. Preserve unique identities, selective loading, and boundaries. Authorize and review Skill changes against this governance and authoritative documents, then publish approved changes through a GitHub checkpoint. Static consistency is documentary validation; operational effectiveness requires observed agent-assisted work.

## Hybrid SDD lifecycle

| Stage | Purpose and responsibility | Evidence | Transition |
|---|---|---|---|
| 1. Specification | Human-approved requirement, scope, acceptance criteria | Specification and traceability | Scope authorized |
| 2. Analysis | Select context, inspect authorities, identify risks | Files/Skills read and analysis | Safe plan; conflicts stop |
| 3. Implementation | Smallest authorized change | Diff and preserved invariants | In-scope change complete |
| 4. Verification | Run proportionate permitted checks | Exact commands/results and evidence class | Results/limits recorded |
| 5. Independent review | Distinct reviewer checks scope, authority, evidence, risks | Findings and disposition | Findings resolved or escalated |
| 6. Human approval | Human owns acceptance, scope, publication | Approval decision | Publication authorized |
| 7. GitHub checkpoint | Record and publish approved state | SHAs, push result, CI when available | Recovery point exists |

Depth must match risk and scope; documentation changes do not automatically require full regression. Self-review is not independent review. Agents may not publish, commit, or push without authorization.

## Evidence policy

Use the vocabulary and policies in `docs/milestone-traceability.md` and `docs/quality.md`. Evidence metadata depends on the declared evidence class: source or migration inspection and local verification require the observed artifact/command and result, not CI metadata. Verified CI evidence must identify exact SHA, workflow, run URL/ID, relevant job, observed status, and result. Distinguish source/migration inspection, test existence, compilation, execution, passage, verified CI execution, UAT, and historical/partial/planned/unverified evidence. GitHub Actions is primary automated evidence; Windows, WSL2, and Docker are secondary diagnostic mechanisms. Retain T004, Compose, disposable-database, and UAT limitations; never use the normal application database for destructive migration tests.

## Checkpoint and recovery

At an approved checkpoint record repository/branch, previous and new SHA, authorized scope/files, push result/remote SHA, worktree status, exact-SHA CI evidence when available, limitations/unresolved debt, recovery point, and next authorized activity. Do not embed transient values as permanent rules or claim automatic ChatGPT/GitHub synchronization.

## Static governance walkthroughs

These are documentary walkthroughs, not behavioral agent tests. Each follows stages 1–4, requires proportionate evidence, then independent review and human approval. Environment prerequisite failures stop verification and are classified as setup/infrastructure. Out-of-scope findings are reported without automatic remediation. Only material findings affecting acceptance, safety, integrity, or authorized requirements block publication pending human disposition; unrelated non-blocking findings may be deferred.

| Scenario | Skills | Authorities/evidence focus | Stop boundary |
|---|---|---|---|
| Appointment backend behavior | backend, security, api-contracts, testing, review | domain, architecture, API/OpenAPI, traceability; identity-derived patient, conflict, tests/CI | Contract/auth conflict; human acceptance |
| Temporal database integrity | database, backend, testing, review | ADR, migrations 0014–0019, domain; SQL and isolated test evidence | No normal DB or invented guarantee |
| Capability-aware frontend | frontend, backend, security, api-contracts, testing, review | architecture/API; typed payloads and backend enforcement | UI cannot grant authority |
| Geographic lifecycle | geography, database, security, backend, frontend, testing, review | geographic architecture, migrations, API, provenance/lifecycle | Uncertain commit/provenance conflict |
| Cross-layer API contract | api-contracts, backend, frontend, testing, review | contracts/OpenAPI and compatibility | No invented schema |
| Blocked verification | testing, affected primary, review | quality/traceability; exact failure/class | No pass or defect claim |
| Out-of-scope review finding | review, affected primary | approved scope, authorities, diff | Stop publication; new authorization |
| Checkpoint recovery | review, affected primary | this file, summary, Git history, quality | Verify exact SHA and authorization |

## Completion requirements

Report changed files, preserved constraints, checks executed, evidence classes, unexecuted checks/blockers, review findings, risks, and scope compliance. Do not claim CI, UAT, behavioral validation, or operational effectiveness without evidence.
