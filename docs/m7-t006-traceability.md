# T-006.1 lifecycle traceability

This document records the executable acceptance cases for BF-M7-026 through BF-M7-028. The planner is pure and requires a successful T-005 admission decision supplied as `AdmissionDecision::Eligible`; `AdmissionDecision::NoOp` produces the bound zero-operation plan.

| Requirement | Acceptance case | Assertions |
|---|---|---|
| BF-M7-026 structured active conflict | `acceptance_active_and_retired_reassignment_returns_all_structured_conflicts` | ID, persisted province, candidate province, availability, stable error text, all conflicts, ID ordering |
| BF-M7-026 structured retired conflict | same | retired locality included with `persisted_available=false` |
| BF-M7-026 complete rejection | `acceptance_reassignment_rejects_without_partial_plan_and_preserves_inputs` | error only; candidate and persisted state unchanged |
| BF-M7-027 valid initial state | `acceptance_valid_empty_initial_catalog` | empty catalog accepted |
| BF-M7-027 locality lifecycle invariants | `acceptance_persisted_locality_and_catalog_invariants_are_rejected` | invalid availability/retirement combinations rejected |
| BF-M7-027 snapshot and identity invariants | same | blank identity, missing active snapshot, inactive active snapshot, duplicate IDs rejected |
| BF-M7-028 exact operation payloads | `acceptance_mixed_operations_have_exact_payloads_and_counters` | snapshot binding, operation IDs/order, mixed counters, retirement payloads |
| BF-M7-028 independent descriptions | `acceptance_independent_description_changes_and_last_seen_change_are_classified` | changed description is UPDATED; last-seen-only change is UNCHANGED |
| BF-M7-028 retired preservation | `acceptance_retired_source_and_descriptions_are_preserved` | retired descriptive fields, source, retirement identity preserved |
| BF-M7-028 observed retired | same and mixed case | unavailable state and retirement identity preserved; candidate description ignored |
| BF-M7-028 absent retired identity | `acceptance_absent_retired_identity_is_untouched_with_nonempty_candidate` | no operation for absent retired record |
| BF-M7-028 deterministic/read-only planning | `acceptance_reversed_input_order_produces_identical_read_only_plan` | equal plans under reversed inputs |
| Counter invariant and reactivation | `acceptance_mixed_operations_have_exact_payloads_and_counters` | candidate count equation and `reactivated == 0` |
| Exact active NO_OP | `acceptance_exact_active_noop_is_bound_and_has_zero_counters` | snapshot binding, zero operations, zero counters |
| Approved baseline | `acceptance_real_approved_baseline_produces_4028_insertions` | actual validator, all 24 jurisdictions, canonical hashes/counts, exactly 4,028 INSERTED |

All candidate fixtures in this package use the actual validator, canonical hashes, all 24 approved jurisdictions, correct counts, and valid references. There are no unchecked synthetic candidates.

## T-006.2 additions

| Requirement | Acceptance case | Exact assertion |
|---|---|---|
| Actual T-005 NO_OP decision | `acceptance_exact_active_noop_is_bound_and_has_zero_counters` | `decide(candidate, authorization, catalog_state) == AdmissionDecision::NoOp`; both candidate hashes are copied into authorization and accepted snapshot; lifecycle result has matching snapshot ID, empty operations, default counters, and unchanged inputs |
| Independent descriptive changes | `acceptance_name_department_id_department_name_and_category_changes_are_independent` | Four separately validated candidates each produce `UPDATED`; department changes retain a valid ID/name pair |
| Complete operation payloads | `acceptance_mixed_operations_have_exact_payloads_and_counters` | INSERTED, UPDATED, UNCHANGED, RETIRED, and OBSERVED_RETIRED each assert availability, name, last-seen, retirement identity, source where persisted, ordering, and counters |
| Blank retirement/active identities | `acceptance_persisted_locality_and_catalog_invariants_are_rejected` | blank retirement identity and blank active snapshot identity return `BlankSnapshotIdentity` |
| Successful planning immutability | `acceptance_mixed_operations_have_exact_payloads_and_counters` | candidate and persisted catalog equal pre-call clones after a successful mixed plan |
| Rejection immutability | `acceptance_reassignment_rejects_without_partial_plan_and_preserves_inputs` | candidate and persisted catalog equal pre-call clones after complete conflict rejection |
| Exactly 4,028 individual inserts | `acceptance_real_approved_baseline_produces_4028_insertions` | `candidate_count == 4028`, `inserted == 4028`; operation vector length and every operation classification are asserted |

## Integration precondition

T-007 must derive the `AdmissionDecision` from the same validated candidate and consistent persisted state under the approved transaction locks. The caller-supplied `AdmissionDecision` is not independently authenticated by this pure planner; it is an explicit precondition supplied by the authorized admission boundary.

Candidate operation payloads may expose `source: None`. T-007 must resolve the effective source according to the approved write contract and must not interpret that value as authorization to erase persisted source metadata. Persisted database rows must be loaded through the fallible `PersistedLocality` and `PersistedCatalog` constructors. No database write is implemented here.

## T-006.2 execution record

| Command | Result |
|---|---|
| `cargo test --locked georef_lifecycle::acceptance -- --nocapture` | PASS: 12 passed, 0 failed, exit 0 |
| `cargo fmt --check` | PASS, exit 0 |
| `cargo clippy --all-targets --all-features --locked -- -D warnings` | PASS, exit 0 |
| `cargo test --locked --doc` | PASS: 9 passed, exit 0 |
| `cargo test --locked --bin bookflow-georef` | PASS: 3 passed, exit 0 |
| `cargo check --locked --offline --all-targets --all-features` | PASS, exit 0 |
| `git diff --check` | PASS, exit 0 |

Unfiltered regression results:

- `cargo test --locked --lib`: 211 passed, 1 failed, exit 1. The sole failure was the existing `tv01_postgres_sqlstate_classification`, which reported `TEST_DATABASE_URL must be configured: NotPresent`.
- `cargo test --locked --test geographic_directory_migrations -- --nocapture`: 4 failed, exit 1. All four failed before test setup at the PostgreSQL pool connection with `PoolTimedOut`.

PostgreSQL recovery diagnostics:

- Docker context: `desktop-linux`.
- Container: `/bookflow-m65bc-pg`, image `postgres:17`, image ID `sha256:a63c1ea3f6a3a5a1621f97d2aba3b30faecfab4224c1b0000cc85ced57bb1939`.
- Server identity: `server_version_num=170011`.
- Published port: `0.0.0.0:55447->5432/tcp`.
- Windows endpoint: `Test-NetConnection 127.0.0.1 -Port 55447` returned `TcpTestSucceeded=False`.
- Debian WSL2: `/dev/tcp/127.0.0.1/55447` returned `tcp=FAIL`; `psql` authentication could not proceed because the TCP endpoint was unreachable.
- Server-side marker verification was not claimed for this run because the WSL2 endpoint check failed first.
- Cleanup: the PostgreSQL container was stopped; no marker table or temporary container remains.

The previously observed E0631 was compilation RED/GREEN evidence only: it was a type error in the corrected test-support implementation and was fixed before the T-006.2 acceptance run. It is not behavioral defect-reproduction evidence.

The unfiltered library and relational PostgreSQL suites remain pending until the accepted disposable PostgreSQL 17 loopback path is reachable from Debian WSL2 without downloading dependencies. Filtered tests are not substituted for those suites.

## T-006.3 final PostgreSQL regression record

The required disposable procedure used the existing local `postgres:17` image with `--pull=never`, `--network bridge`, and `--publish "127.0.0.1::5432"`. No Docker settings were changed and no dependencies were downloaded.

| Gate or command | Result |
|---|---|
| Docker context | `desktop-linux` |
| Docker Engine | `29.10.2` |
| Container/image identity | `bookflow-t0063-pg`, `postgres:17`, `sha256:a63c1ea3f6a3a5a1621f97d2aba3b30faecfab4224c1b0000cc85ced57bb1939` |
| Internal PostgreSQL readiness | PASS |
| Actual published port | `127.0.0.1:44679 -> 5432/tcp` |
| Windows TCP connectivity | PASS |
| Debian WSL2 TCP connectivity | PASS |
| Authenticated PostgreSQL connection | PASS |
| PostgreSQL version | `17.11`, `server_version_num=170011` |
| Unique server-side marker | PASS: `t0063-unique-server-marker` |
| `cargo test --offline --locked --lib` | PASS: 212 passed, 0 failed, exit 0 |
| `cargo test --offline --locked --test geographic_directory_migrations` | PASS: 4 passed, 0 failed, exit 0 |
| Cleanup | PASS: marker tables dropped, container stopped and removed, port 44679 closed |

The caller-supplied lifecycle admission decision remains an explicit T-007 precondition; no production or database-admission logic was changed by T-006.3.
