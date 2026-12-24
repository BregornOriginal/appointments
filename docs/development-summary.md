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
5. Continue only from a recorded recovery point. M9.1 and M9.1-D1 are closed and published. The published M9.1-D1 checkpoint is `bdfc94ff75465a6e0e2265fdd795c5974874f58f`; the cumulative M9.2 candidate is based on this checkpoint. M9.2 implementation, independent implementation review, human functional acceptance, and M9.2-D1 documentation review are complete. Publication is authorized and pending push verification; M9.3 implementation remains unauthorized.

There is no automatic synchronization between ChatGPT and GitHub. Remote SHA, CI result, and publication state must be independently observed.

## Approved checkpoint record template

Record repository/branch; previous and new SHA; authorized scope/files; push result/remote SHA; worktree status; exact-SHA CI workflow, URL/ID, relevant jobs, observed status and conclusions when available; evidence limitations/unresolved debt; recovery point; approval status; and next authorized activity. Transient values are records, not permanent governance rules. The template does not authorize commit or push.

## Historical operation and review

Canonical local identities, manual sequence, M6 UAT configurations, and geographic operational limitations remain in the retained UAT/geographic documents and repository history. They are not production evidence or current acceptance without a new recorded execution. Reviewers must compare these governance files with actual Skill paths and active authority documents, distinguish verified observations from recommendations and unverified claims, record out-of-scope findings, and stop publication pending human disposition of material conflicts.

## M9.1 documentation closure and recovery record

M9.1 simplified the unauthenticated landing page and preserved authenticated workspaces. The implementation checkpoint is [`4f289e5ca1bb580934ed93725c4b9bb5a173e4ca`](https://github.com/BregornOriginal/appointments/commit/4f289e5ca1bb580934ed93725c4b9bb5a173e4ca), following [`68b54e2863641c216d58f3da490d6b5cd8a80a95`](https://github.com/BregornOriginal/appointments/commit/68b54e2863641c216d58f3da490d6b5cd8a80a95). The approved UI reference is [`f099035175a71fef0e07db4b78c994cec473980f`](https://github.com/BregornOriginal/appointments/commit/f099035175a71fef0e07db4b78c994cec473980f), and M8 governance closure is [`b1f74a997f26ac588dbdb65575c953e83484faa7`](https://github.com/BregornOriginal/appointments/commit/b1f74a997f26ac588dbdb65575c953e83484faa7).

Local evidence is format, lint, build, 150 frontend tests across 15 files, and `git diff --check`. Independent GitHub evidence is `CI_EXECUTION_VERIFIED` for Quality run 36 / ID `51649314627` on the implementation commit ([run](https://github.com/BregornOriginal/appointments/actions/runs/51649314627)); seven reported jobs completed successfully. Local test counts and CI job conclusions remain distinct claims.

Human acceptance on 2026-12-24 approved all 14 controls in the detailed M9.1 acceptance record in `docs/milestone-traceability.md`; `UAT_VERIFIED` applies only to those controls, not comprehensive UAT. Non-blocking static observations remain O01, potential stale reservation error after awaited availability refresh during a session or identity transition, and O02, potential geographic initialization inconsistency during a direct authenticated identity change without an `authStatus` transition. Neither was reproduced or resolved.

M9.1 implementation, human acceptance, and M9.1-D1 documentation closure are complete and published at [`bdfc94ff75465a6e0e2265fdd795c5974874f58f`](https://github.com/BregornOriginal/appointments/commit/bdfc94ff75465a6e0e2265fdd795c5974874f58f). This is the baseline for the cumulative M9.2 candidate. M9.2 implementation, independent implementation review, human functional acceptance, and M9.2-D1 documentation review are complete. Publication is authorized and pending push verification. Each future milestone closure must document implementation scope, verification evidence, human acceptance, residual observations, checkpoint, and next authorized activity. M9.3 implementation remains unauthorized.

## M9.2 implementation, acceptance, and recovery record

M9.2 is the accepted cumulative candidate on branch `feat/bookflow-rust-foundation`, based on the published M9.1 baseline before M9.2. The implementation scope is limited to `frontend/src/app/App.tsx`, `frontend/src/operational/OperationalWorkspace.tsx`, `frontend/src/styles.css`, and `frontend/src/test/appointments.test.ts`. It adds the shared authenticated header, profile/logout controls, in-memory patient navigation, booking/appointment presentation separation, capability-aware operational visibility, preserved platform administration, session-boundary navigation reset, responsive wrapping and focus styling, M9.1 anonymous landing preservation, and unsaved profile draft preservation during navigation. No backend, API, dependency, infrastructure, CI, governance, or migration changes were made.

The correction history is initial implementation, M9.2-C1, M9.2-C2, M9.2-C3, and M9.2-UAT-C1. Human functional acceptance was recorded on 2026-12-24; UAT-C1 corrected profile closure during patient navigation. Independent review concluded `Approved with non-blocking observations`. The local evidence record is format, lint, test (152 tests across 15 files), build, and diff checks, all exit 0. Expected georef negative-test diagnostics did not fail the suite. This is local evidence and human acceptance; there is no `CI_EXECUTION_VERIFIED` claim for the unpublished candidate.

Important residuals are M9.2-O05 partial booking-state preservation evidence, M9.2-O06 partial request-count coverage, M9.2-O07 generic traceability for some profile/capability behaviors, M9.2-UAT-O01 profile 404 handling, M9.2-UAT-O02 expected platform 403 discovery, and M9.2-UAT-O03 deferred profile active-navigation styling/presentation refinement for M9.6. Complete profile presentation separation is not claimed here. The untracked `audit/` directory is preserved unchanged.

This documentation closure is authorized. The current recovery point is the cumulative accepted M9.2 candidate plus the reviewed documentation changes; publication is authorized and pending push verification, and no future checkpoint SHA is invented. The next planned functional increment is M9.3 clinic search redesign; M9.3 implementation is not authorized.
