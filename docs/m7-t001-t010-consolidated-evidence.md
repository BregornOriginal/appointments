# M7 T-001–T-010 consolidated evidence

**Status:** T-009.13 final execution evidence accepted for the executed scope. Option A and D-SRC-001 Option C are formally approved. BF-M7-005.3A is `BLOCKED_EXTERNAL` and BF-M7-005.3A-R4 is `DEFERRED`. T-011 is authorized exclusively for the documentation-only [acceptance record](m7-t011-acceptance-record.md). M7.3 is **ACCEPTED — ACADEMIC SCOPE ONLY** for the verified evidence. BF-M7-005 and BF-M7-008 remain open production-readiness limitations. M7.4 remains unauthorized.

This is a documentation consolidation. It records existing evidence only. It does not authorize production code, dependency, migration, database, network-acquisition, commit, or push activity.

## Evidence boundary

The T-001–T-008 design, domain, lifecycle, transaction, acquisition, and authorization records remain the governing specifications. T-009 execution evidence is reconciled here through T-009.13-R2 final execution. Deterministic acceptance tests, actual PostgreSQL execution, controlled fault injection, and deferred operational behavior are separate evidence classes.

The approved local snapshot evidence is a checked-in normalized artifact with 24 provinces and 4,028 localities. This does not claim a new official acquisition, publisher authenticity, or production importer readiness. The accepted architecture remains offline, versioned, checksummed, and operator-controlled.

## Consolidated T-001–T-009 disposition

| Scope | Consolidated disposition | Evidence boundary |
|---|---|---|
| T-001–T-004 | Prior foundation, domain, migration, and acceptance evidence retained | Existing accepted records; not re-counted as T-009 tests |
| T-005 | Deterministic admission and validation traceability accepted | Case-level assertions and compile-fail doctests; not PostgreSQL behavior |
| T-006 | Deterministic lifecycle planning and PostgreSQL migration evidence accepted | Lifecycle cases plus accepted migration target execution |
| T-007 | Transaction contract and adapter evidence accepted for the documented boundary | Real PostgreSQL admission/NoOp evidence exists; broader behavior is in the T-009 matrix |
| T-008 | Secure acquisition and operator-authorization design retained | Deterministic binding/permit evidence; operational authentication, durable registry, publisher authenticity, and official acquisition remain deferred |
| T-009.1–T-009.10 | Historical RED, corrected-fixture, inconclusive, and quality evidence preserved | See regression inventory below; no earlier failure is silently replaced |
| T-009.11–T-009.13 | Final executed scope accepted | Six PostgreSQL reconciliation classifications, quality gates, isolation, cleanup, final all-target regression, and doctests passed as recorded below |

## Final executable inventory

The counts are not interchangeable:

| Inventory | Result | Interpretation |
|---|---:|---|
| Final library target | **356 passed** | Directly captured library result; this is the library count |
| Final `cargo test --all-targets --all-features --offline --locked` | **PASS; aggregate count NOT_VERIFIED** | The command succeeded, but the complete captured output does not expose one total across library, integration, and binary targets |
| Final `cargo test --doc --all-features --offline --locked` | **20 passed** | Separate doctest command; not included in the library count |

### All-target regression inventory

Each result below is retained separately; focused or filtered reruns are not added to the total.

| Evidence record | All-target result | Classification |
|---|---|---|
| T-009.4 | 8 started; 7 passed, 1 failed | Historical RED: `migration_0006_records_sqlx_metadata`; execution stopped |
| T-009.6 | `--no-run` compiled all targets/features | Compile gate only; no test-count claim |
| T-009.7 | Unfiltered all-target run stopped on a genuine failure | Historical RED; overall run incomplete |
| T-009.8 | Unfiltered all-target regression **PASS**; subsequent `cargo fmt --check` **FAIL** | The regression and later formatting gate are separate results; check, Clippy, and diff checks were not run in that stopped quality sequence |
| T-009.13 / R1 | 355 tests; 354 passed, 1 failed | Historical parallel RED in uncertain-commit/reconciliation case |
| T-009.13 / R2 diagnosis | Focused synchronization RED followed by corrected focused PASS | Historical revision; diagnosis preserved, not an all-target aggregate |
| T-009.13 / R2 final | All-target command **PASS**; aggregate count **NOT_VERIFIED** | The directly captured final library count is 356; do not promote it to an all-target aggregate |

The directly captured final library count is 356. It is not an all-target aggregate. The final all-target command passed, but its complete captured output does not provide a verifiable aggregate across every target, so that aggregate is `NOT_VERIFIED`. The prior 355 run remains a separate historical result.

Directly captured individual target results include T-009.8: `professional_account_concurrency` 4 passed, `global_authority_migrations` 3 passed, `clinic_membership_migrations` 8 passed, and `geographic_directory_migrations` 4 passed. Other focused target results are not summed into a claimed global total. Binary-target aggregate/count evidence is unavailable and remains `NOT_VERIFIED`.

## PostgreSQL reconciliation and execution classification

The final T-009.13 evidence reports all six approved classifications through actual SQLx/PostgreSQL execution:

1. `ExactCandidateActive`
2. `ExactCandidateHistorical`
3. `IdentityConflict`
4. `CandidateAbsentExpectedStateUnchanged`
5. `CandidateAbsentExpectedStateChanged`
6. `Unavailable`

The `Unavailable` observation surfaced through the bounded `ApplicationDeadline` branch with `TransactionOutcome::Uncertain` and reconciliation phase. The deferred COMMIT trigger was a controlled confirmation-loss fault injection. It was not a reproduced network failure and does not establish operational acquisition failure behavior.

The reconciliation comparison used attempt-bound evidence and `ExactPersistedState` before and after read-only reconciliation. No reconciliation write, retry, or permit restoration is claimed.

## Quality, migration, dependency, and isolation evidence

- `cargo fmt --check`: PASS.
- Offline locked all-target/all-feature `cargo check`: PASS.
- Clippy with `-D warnings`: PASS.
- Final library tests: 356/356 PASS.
- Final all-target/all-feature command: PASS; aggregate test count NOT_VERIFIED.
- Doctests: 20/20 PASS.
- `git diff --check`: PASS.
- PostgreSQL 17.11 (`server_version_num=170011`) passed two consecutive authenticated Debian WSL2 queries with both isolation markers before migrations.
- The exact disposable PostgreSQL container was removed; no broad Docker pruning is claimed.
- Historical migrations `0001`–`0013` remain the preserved foundation. Migration `0014_geographic_directory.sql` is additive; migration integrity and upgrade/preservation cases are supported by the accepted migration evidence. No historical migration was rewritten in this consolidation.
- The accumulated dependency diff is limited to the accepted direct M7.3 additions `sha2 = 0.10.9` and `unicode-normalization = 0.1.26` and their lockfile resolution. This documentation phase adds no dependency.

## Historical and unresolved evidence

The following remain preserved and are not relabeled as passes:

- The original T-009.1 RED and its diagnosis remain historical; the corrected fixture produced deterministic timeout evidence, but the original full-suite event remains inconclusive.
- T-009.2, T-009.3, T-009.4, and T-009.7 failures remain in their source records, including fixture/setup failures and the migration metadata RED.
- The T-009.7 concurrency observation remains inconclusive where its mechanism was not proven.
- Controlled fault injection remains distinct from an actual network failure.
- Deterministic test coverage remains distinct from operational acquisition, authenticated operator execution, protected evidence storage, durable authorization, and publisher authenticity.

## Findings and required human decisions

| Finding/decision | Current state |
|---|---|
| BF-M7-005 | **OPEN.** Secure redirect/provenance chain and certificate-verified official acquisition are not independently demonstrated. BF-M7-005.3A is `BLOCKED_EXTERNAL`; R4 is `DEFERRED` by D-SRC-001 Option C. |
| BF-M7-006 | **RESOLVED for accepted deterministic/domain and executed PostgreSQL scope.** URL policy, Unicode normalization, and the relevant domain/transaction evidence are directly supported; this does not close provenance. |
| BF-M7-007 | **RESOLVED for accepted migration-integrity scope.** Migration 0014 is additive and the accepted PostgreSQL migration metadata, clean-install, upgrade/preservation, and rollback evidence passed. |
| BF-M7-008 | **OPEN.** The final T-009 execution records direct library, target, doctest, PostgreSQL, quality, and isolation evidence, but it does not independently prove operational acquisition, durable authorization, filesystem race resistance, or importer readiness. |
| M7.3-FIX.2 task specification | **HUMAN CONFIRMATION REQUIRED.** No approved specification with this exact identifier was found in the repository evidence inventory. Confirm the governing specification before T-010 begins. |
| T-010 | **CONDITIONALLY AUTHORIZED, DOCUMENTATION-ONLY.** May reconcile approved evidence after the M7.3-FIX.2 confirmation; it may not execute code, dependencies, migrations, databases, network acquisition, commits, or pushes. |
| T-011 | **AUTHORIZED ONLY FOR DOCUMENTATION.** See [T-011 acceptance record](m7-t011-acceptance-record.md). |
| M7.4 | **UNAUTHORIZED.** No implementation or operational follow-on is implied by this record. |
| D-SRC-001 | **APPROVED — Option C.** Defer operational closure; preserve the baseline and evidence; require a separate human decision before resuming official acquisition. |

No operational acquisition, publisher authenticity, durable authorization, or importer readiness is claimed. BF-M7-005 and BF-M7-008 remain open operational blockers; the production importer remains disabled.

## Finding and architectural traceability

The approved source records currently identify these finding IDs and decisions; no unlisted finding or approval history is inferred:

| ID set | Approved source | Consolidated status |
|---|---|---|
| BF-M7-001–BF-M7-008 | `docs/m7-findings.md` | Reconciled above; BF-M7-005 and BF-M7-008 remain open |
| BF-M7-026–BF-M7-028 | `docs/m7-t006-traceability.md` | Lifecycle-planner requirements and executable cases retained; no new disposition invented |
| BF-M7-033–BF-M7-035 | `docs/m7-t007-transaction-contract.md` | Transaction-contract findings retained against T-007 source evidence |
| M7-D01–M7-D22 | `docs/m7-technical-design.md` and `docs/m7-public-clinic-directory-specification.md` | Architectural decisions retained; later API/UI scope remains outside T-009 |
| M7-ADR-01–M7-ADR-07 | `docs/m7-technical-design.md` | Reconciled architectural decisions: offline snapshot, string IDs, separate profile, normalization/pagination, additive compatibility, and Owner/audit transaction boundaries |
| D-008.3A-01–D-008.3A-07 | `docs/m7-t008.3a-operator-authorization-specification.md` | Authorization design retained as proposal; operational authentication, durable registry, and publisher authenticity remain deferred |

No approved M7.3-FIX.2 specification or task package exists in the repository inventory. The only `FIX.2` references found are unrelated M6.7-FIX.2 records. Human confirmation of the exact governing package is required before any T-010 documentation work proceeds.

**STOP: human review required.**
