# BookFlow development summary

## Purpose and recovery entry point

This document is the repository navigation and context-recovery entry point. Governance and authority live in [`AGENTS.md`](../AGENTS.md); this summary is not a second authority. Begin with `AGENTS.md`, then read the task-relevant architecture, domain, API/OpenAPI, migration, milestone, geographic, quality, ADR, and security documents. Read relevant Skill files under `.agents/skills/` using the selection matrix in `AGENTS.md`.

The eight Skills are `bookflow-backend`, `bookflow-database`, `bookflow-frontend`, `bookflow-security`, `bookflow-testing`, `bookflow-geography`, `bookflow-api-contracts`, and `bookflow-review`. They are selectively loaded procedures, not guaranteed automatic activation.

## Accepted context and boundaries

The application is a React/TypeScript frontend, Rust/Axum backend, PostgreSQL/SQLx persistence, Docker Compose runtime, and Keycloak local/demo OIDC integration. Preserve approved identity, authorization, clinic isolation, appointment temporal-integrity, audit, geographic provenance/lifecycle, and migration-chain decisions. Appointment creation derives the patient from authenticated identity and does not accept client-controlled `patient_id`. Functional history through M7 and accepted limitations remain represented by the active documents listed above.

## Evidence and limitations

GitHub Actions is the primary automated evidence source. Windows, WSL2, and Docker are secondary diagnostic/reproduction paths. Historical CI evidence in `docs/quality.md` and `docs/milestone-traceability.md` is not current CI evidence. Source inspection and test names do not prove compilation, execution, passage, CI verification, or UAT. Retain the documented T004 missing-variable limitation, Compose limitations, disposable database requirement, and separate manual UAT status. Current evidence must identify repository SHA, workflow/run details, exact command/result, and evidence class.

## Recovery procedure

1. Inspect `git status --short --branch`, current branch, local HEAD, and the configured remote; compare with the latest approved checkpoint.
2. Read `AGENTS.md`, this summary, task-relevant authorities, and selected Skills.
3. Use `docs/milestone-traceability.md` as the durable recovery entry point for the accepted milestone matrix and its `Independent recovery` reading order; use `docs/quality.md` for the accepted baseline tag/CI reference and verification limitations; use Git history and tags for exact repository state and changed files. These records recover technical context and evidence, but Git history alone does not prove human approval or next authorization.
4. For an interrupted increment, inspect the worktree diff and preserve user changes. Do not reset, merge, rebase, overwrite, or resume beyond authorized scope; reconcile the diff and escalate missing authorization.
5. Continue only from a recorded recovery point. If approval status, next authorization, or a latest checkpoint cannot be recovered from repository records or explicit human direction, report the limitation and obtain clarification before continuing beyond the authorized scope.

There is no automatic synchronization between ChatGPT and GitHub. Remote SHA, CI result, and publication state must be independently observed.

## Approved checkpoint record template

Record repository/branch; previous and new SHA; authorized scope/files; push result/remote SHA; worktree status; exact-SHA CI workflow, URL/ID, relevant jobs, observed status and conclusions when available; evidence limitations/unresolved debt; recovery point; approval status; and next authorized activity. Transient values are records, not permanent governance rules. The template does not authorize commit or push. No durable repository record currently establishes the latest human approval or next authorized activity for this increment; that gap remains explicit and requires human clarification before further work beyond the current scope.

## Historical operation and review

Canonical local identities, manual sequence, M6 UAT configurations, and geographic operational limitations remain in the retained UAT/geographic documents and repository history. They are not production evidence or current acceptance without a new recorded execution. Reviewers must compare these governance files with actual Skill paths and active authority documents, distinguish verified observations from recommendations and unverified claims, record out-of-scope findings, and stop publication pending human disposition of material conflicts.
