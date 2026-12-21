# T-007.4 — Transactional orchestration contract, adapter, and acceptance evidence

**Status:** T-007.4 implementation evidence; PostgreSQL execution remains deferred to T-009.

**Scope:** Authorized T-007.3B adapter completion for P-01–P-03. Importer wiring, migrations, dependency changes, database writes, M6 access, commits, and pushes remain out of scope.

## 1. Baseline and design constraints

T-005 and T-006 are accepted. The pure validator, admission decision, and lifecycle planner remain the source of truth:

- `georef_validation::validate_candidate` produces an immutable `ValidatedCandidate`.
- `georef_admission::decide` owns C-001 precedence, exact active `NoOp`, authorization binding, identity/alias/history checks, stale CAS, baseline, and completeness rejection.
- `georef_lifecycle::plan_lifecycle` owns province-identity conflict detection, permanent retirement, descriptive-field comparison, source preservation for persisted rows, deterministic ordering, and counters.
- `PersistedLocality::try_new` and `PersistedCatalog::try_new` are mandatory boundaries for database-derived state.
- Migration 0014 is authoritative for immutable snapshot metadata, forward-only catalog activation, immutable locality identity/province, retirement ordering, and clinic-profile foreign-key preservation.

The existing `bookflow-georef` binary is deliberately fail-closed. Its current `import_snapshot` function is not the T-007 contract: it lacks the approved admission/lifecycle sequence, uses the wrong persistence shape for migration 0014 in places, and must not be enabled by this document.

## 2. Proposed transaction contract

### 2.1 Inputs and trust boundary

The future orchestration entry point accepts:

1. A candidate already produced by the approved validation path from the manifest and normalized artifact bytes.
2. An encapsulated approval capability containing snapshot ID, schema version, both normalized hashes, and expected active snapshot ID.
3. An operator-authentication result from the authorized caller boundary, represented only by the capability’s private construction path.
4. A database pool and an application monotonic deadline.

`Authorization` remains a public data value used by the pure T-005 function, but it is not an approval capability and is never accepted as proof of authenticity. The future capability must encapsulate the exact candidate identity and expected active snapshot, expose only read-only accessors to the orchestrator, and have no public constructor from arbitrary fields. A caller-supplied authentication boolean is equally insufficient. Approval capability issuance is test-only until the operational trust boundary is authorized. The capability’s expected active snapshot is checked against the locked persisted catalog state, never against a value copied from the candidate manifest. T-008 owns secure acquisition and provenance; T-007 must not download, discover, or admit the existing artifacts implicitly.

### 2.2 Required sequence

The implementation must perform these stages in order:

1. **Candidate-independent checks and approval binding.** Check request shape, authenticated operator capability, deadline budget, and that every approval field exactly equals the validated candidate manifest. No database access or effective-admission write occurs here.
2. **Connection acquisition.** Acquire a dedicated connection with the remaining application budget; acquisition is included in the 90-second monotonic deadline.
3. **Begin.** Retain exclusive `PoolConnection<Postgres>` ownership from `PgPool::acquire()` and issue explicit bounded SQL `BEGIN`, followed by `SET TRANSACTION ISOLATION LEVEL READ COMMITTED`. The manual transaction ownership model is authoritative for T-007.3B: the connection remains attempt-scoped through commit/rollback and cleanup, and `close_on_drop()` is configured immediately after acquisition. `Acquire::begin()` remains compatibility-probed only and is not the adapter ownership model.
4. **Transaction settings.** Execute `SET LOCAL lock_timeout = '5s'`, `SET LOCAL statement_timeout = '60s'`, and `SET LOCAL transaction_timeout = '95s'`. These settings are transaction-local and must be applied before lock acquisition.
5. **Transaction advisory lock.** Acquire `pg_advisory_xact_lock` using one stable, documented key for the Georef catalog. The lock is transaction-scoped; no session advisory lock is permitted.
6. **Singleton catalog lock.** `SELECT singleton, active_snapshot_id, activated_at FROM georef_catalog_state WHERE singleton = TRUE FOR UPDATE`. Exactly one row is required; zero or multiple rows is an inconsistent-state failure.
7. **Consistent persisted-state load.** Under the same transaction and lock order, load all accepted snapshot metadata, the active snapshot, and all locality rows needed by admission/lifecycle. Construct every row through the validated domain constructors. A malformed row is an execution rejection, never a reason to bypass validation.
8. **T-005 admission.** Construct the read-only `CatalogState` from the locked rows and call `decide(candidate, trusted_binding, state)`. The decision must be derived from this candidate and this locked state, not supplied by the caller.
9. **T-006 lifecycle.** For `Eligible`, call `plan_lifecycle(candidate, persisted_catalog, &decision)`. Province reassignment or invalid persisted state stops the transaction before effective admission writes. For exact active `NoOp`, use the bound zero-operation plan.
10. **Transactional sequence allocation.** Only for `Eligible`, allocate `MAX(admission_sequence) + 1` while the advisory and singleton locks are held. Perform checked `BIGINT` arithmetic: an empty history starts at 1; a maximum `BIGINT` value is an explicit `AdmissionSequenceOverflow` failure before any effective write. PostgreSQL sequence objects, `nextval()`, and sequence gaps are not implementation alternatives.
11. **Immutable snapshot metadata.** Insert one `georef_snapshots` row with the candidate identity, allocated sequence, and transaction-time `imported_at`. Never update an existing snapshot row. A candidate that conflicts with the unique ID or content identity is classified as an admission rejection or database identity conflict, not converted into an update.
12. **Province persistence.** Reject a missing or blank explicitly authorized source before effective writes. Insert missing provinces with the exact migration-0014 columns `id`, `name`, `source`, and `snapshot_id`. Existing province identity rows retain their source metadata and may advance `name` and observation `snapshot_id` on an effective admission; IDs are never changed or deleted. The write must be compatible with migration-0014 columns and triggers.
13. **Locality persistence.** Reject a missing or blank explicitly authorized source before effective writes. Apply the lifecycle plan in deterministic locality-ID order using the exact migration-0014 columns `id`, `province_id`, `name`, `department_id`, `department_name`, `category`, `source`, `last_seen_snapshot_id`, `retired_in_snapshot_id`, and `available`. Insert new active identities; update active identities as permitted; retire absent active identities while preserving identity, province, description, category, and source; preserve retired rows and retirement metadata; and record observed retired rows without reactivation. Existing source metadata is always preserved. No source value implies verified acquisition provenance. `source = None` in a candidate operation resolves to the authorized effective source for new rows and the persisted source for existing rows; it never erases source.
14. **Atomic activation.** Update the single locked catalog row to the new snapshot and one activation timestamp only after every prior write succeeds. The activation timestamp must be captured once for this activation and must not be changed by a `NoOp`.
15. **Commit.** Commit within the remaining monotonic budget. A successful `commit()` is the only basis for reporting a confirmed admission and committed counters.
16. **Confirmed result.** Return the snapshot ID, sequence, decision, counters, and activation metadata only after commit has returned success. Drop the transaction/connection and perform bounded cleanup independently.

For `NoOp`, steps 10–14 are skipped. `NoOp` preserves timestamps, admission sequence, catalog state, accepted snapshot rows, provinces, localities, profiles, and all counters. It returns the exact bound active snapshot identity and zero counters. This includes source, province observation, and locality observation fields.

No effective admission write is allowed after an admission or identity rejection. No automatic retry is allowed for any error, including deadlock, serialization failure, stale CAS, uncertain commit, or application cancellation.

### 2.3 Timing and cancellation contract

The application maintains one monotonic deadline of 90 seconds from entry. The deadline covers candidate-independent preparation, connection acquisition, transaction setup, lock waits, every SQL call, synchronous mapping, commit dispatch/result, rollback initiation, connection disposal, and result construction. Every checkpoint compares `tokio::time::Instant::now()` with the deadline before acquiring a connection, before each SQL phase, before each write batch, before commit dispatch, and before returning a result. The database transaction has `transaction_timeout = '95s'`; this is a server backstop, not the application deadline.

The 5-second connection-acquisition budget is the lesser of five seconds and the remaining application budget. `lock_timeout` is 5 seconds and `statement_timeout` is 60 seconds. The 10-second cleanup budget is independent: rollback, cancellation/drain, and connection disposal may use it after the application deadline, but cleanup must never be reported as a confirmed commit.

Cancellation is cooperative and uses only primitives available in the locked Tokio dependency; no `CancellationToken` or extra Tokio feature is assumed. The accepted cancellation input is a future/flag owned by the caller, polled at the checkpoints above. Cancellation before commit dispatch stops new writes and begins rollback. Cancellation after commit dispatch is an uncertain-commit case; it must not interrupt the commit future in a way that permits the connection to be returned to the pool. A confirmed successful commit remains confirmed even if later cleanup fails.

The cleanup budget is an independent 10-second monotonic window that starts when the primary operation exits or the 90-second deadline fires. Cleanup must: (a) await or explicitly resolve the in-flight SQL future, (b) rollback when commit was not confirmed and a transaction exists, (c) close/dispose the connection, and (d) verify that no uncertain connection is returned to the pool. If the connection outcome cannot be established, the connection is discarded/closed rather than released for reuse. Cleanup errors are attached to the primary result and never rewrite confirmed commit to rollback. A cleanup timeout produces `CleanupFailure` or `UncertainCommit`, as applicable.

Supported compatibility surface, without dependency upgrades: SQLx 0.8 `PgPool::acquire`, `Pool::begin`/`Transaction`, `sqlx::query(...).execute/fetch_one/fetch_all/fetch_optional`, `sqlx::Row`, `sqlx::Error::Database` and `Database::code`, and Tokio 1 `tokio::time::timeout`, `Instant`, `sleep_until`, `select!`, and cancellation tokens only if already available through existing dependencies. The implementation must not require a new Tokio feature or SQLx release.

## 3. Sequence diagram

```mermaid
sequenceDiagram
    participant O as Authenticated operator boundary
    participant A as T-007 orchestrator
    participant P as PostgreSQL
    participant R as Reconciler

    O->>A: validated candidate + explicit approval binding
    A->>A: bind approval fields to candidate; start 90s monotonic deadline
    A->>P: acquire connection (<=5s)
    A->>P: BEGIN READ COMMITTED
    A->>P: SET LOCAL timeouts
    A->>P: pg_advisory_xact_lock(georef catalog key)
    A->>P: singleton catalog SELECT FOR UPDATE
    A->>P: load snapshots/localities and validate constructors
    A->>A: decide(candidate, trusted binding, locked state)
    alt rejected
        A->>P: ROLLBACK (no effective writes)
        A-->>O: rejection + phase + outcome
    else exact active NoOp
        A->>P: COMMIT with no writes
        A-->>O: confirmed NoOp, zero counters
    else Eligible
        A->>A: plan lifecycle and validate identity
        A->>P: allocate sequence; insert snapshot
        A->>P: persist provinces and locality operations
        A->>P: activate catalog singleton
        A->>P: COMMIT
        alt confirmed commit
            A-->>O: committed counters and activation
        else commit uncertain
            A->>R: read-only reconciliation with same locks
            R->>P: advisory lock then singleton row lock
            R-->>A: evidence classification
            A-->>O: uncertain commit + evidence, never rollback claim
        end
    end
```

## 4. State and lock acquisition contract

### 4.1 Lock order

Every effective admission and every reconciliation must use this exact order:

1. Transaction-scoped advisory lock for the Georef catalog.
2. Singleton `georef_catalog_state` row lock with `FOR UPDATE`.
3. Ordinary consistent reads of snapshots, provinces, localities, and dependent profile references.

No path may lock a locality, snapshot, province, or profile first. There are no automatic retries to “fix” a lock-order violation. Independent lock-release verification must prove that a connection rollback/disposal releases both locks.

### 4.2 State projections

The loader maps database rows as follows:

| Persisted rows | Domain projection | Required validation |
|---|---|---|
| `georef_catalog_state` plus active `georef_snapshots` | `CatalogState.active_snapshot_id` and active `AcceptedSnapshot` | singleton, activation pair, active flag, nonblank identity |
| all accepted `georef_snapshots` | accepted history | unique snapshot identity/content, schema/hash shape, monotonic sequence |
| `geographic_localities` | `PersistedLocality` | availability/retirement pair, nonblank snapshot IDs, immutable identity/province |
| locality inventory grouped by province | `LocalityInventory` | no duplicate active IDs, no active/retired overlap, required active snapshot |
| all loaded projections | `PersistedCatalog` | `try_new`, no duplicate IDs, valid active snapshot |

Clinic directory profiles are not rewritten by Georef admission. Their locality foreign keys must remain valid, and profiles pointing to retired localities remain readable. A locality retirement therefore preserves the row and descriptive attributes; it does not remap or delete a clinic profile.

Province persistence is relationally authoritative: province IDs are immutable `TEXT` values, leading zeroes are retained, province rows are not deleted, and localities cannot be reassigned between provinces. A candidate province description/source change is an observation update only if compatible with the approved migration contract; otherwise the transaction fails closed.

## 5. Error and outcome classification

Every returned result contains four independent dimensions: `cause`, `phase`, optional PostgreSQL `sqlstate`, and `transaction_outcome`.

| Cause | Phase | SQLSTATE | Transaction outcome | Required reporting |
|---|---|---:|---|---|
| authorization mismatch | binding/admission | — | not started or rolled back | exact rejection; zero writes |
| snapshot identity conflict | admission | — or `23505` if defensive constraint | rolled back | preserve C-001 precedence; no retry |
| historical replay/content alias/stale CAS | admission | — | rolled back | exact admission rejection; zero writes |
| initial baseline/completeness rejection | admission | — | rolled back | structured metrics; zero writes |
| locality province reassignment | lifecycle | — | rolled back | all sorted conflicts; zero writes |
| malformed persisted state | load/validation | — | rolled back | invalid persisted-state cause; zero writes |
| lock timeout | lock acquisition | `55P03` | rolled back | distinguish lock timeout from statement timeout |
| statement cancellation or timeout | any SQL statement | `57014` | rolled back unless commit status is uncertain | do not infer exact cancellation cause from SQLSTATE alone |
| deadlock detected | SQL execution | `40P01` | rolled back | no automatic retry |
| serialization failure | SQL execution | `40001` | rolled back | READ COMMITTED should not normally produce this, but preserve it if returned; no retry |
| connection failure | acquire/execute/commit/cleanup | class `08` when available | not started, rolled back, or uncertain | retain SQLSTATE and stage |
| application deadline | application orchestration | —, possible `57014` | rolled back or uncertain | normal 90-second application budget; deadline cause wins over guessed SQL cancellation cause |
| server transaction timeout | PostgreSQL transaction backstop | `25P04` | rolled back or uncertain | distinct from the normal application deadline; verify only in the bounded T-009 timeout scenario |
| rollback failure | rollback/cleanup | preserve if available | unknown unless commit was already confirmed | report original and rollback errors separately |
| uncertain commit | commit/connection disposal | optional | unknown | never report confirmed rollback; require reconciliation |
| confirmed commit | post-commit | — | committed | only now return counters and activation |

`57014` is a PostgreSQL cancellation/statement-timeout signal, not a proof of whether the application deadline, client cancellation, or statement timeout caused it. `25P04` identifies PostgreSQL `transaction_timeout` and is distinct from the normal application deadline. The error payload must retain the observed SQLSTATE and a separately determined application phase/cause. Reconciliation never supplies committed counters.

## 6. Uncertain-commit reconciliation

Reconciliation is an explicit, bounded, read-only operation permitted only after a commit/connection outcome is uncertain. It uses a new connection, a new `READ COMMITTED` transaction, the same 5-second lock budget, and the same advisory-lock-then-singleton-row-lock order. It must not configure PostgreSQL `READ ONLY`, because `SELECT ... FOR UPDATE` is required for the singleton lock. It performs no insert, update, delete, retry, force, rebase, restore, or counter reporting.

The exact candidate identity is `(snapshot_id, schema_version, provinces_sha256, localities_sha256)`. Expected active state is the pre-attempt active snapshot ID and the expected pre-attempt maximum admission sequence.

| Evidence under reconciliation locks | Classification | Meaning |
|---|---|---|
| exact candidate row exists and is active; catalog points to it; expected locality activation state is present | confirmed admission existence | the snapshot is active, but this does not prove which client attempt committed it |
| exact candidate row exists and is historical; catalog points elsewhere | historical candidate exists | admission metadata exists but the candidate is not active; do not retry automatically |
| candidate absent; active snapshot and expected sequence/state unchanged | absent, expected state unchanged | no evidence of this admission; attempt remains unproven, not “confirmed rollback” |
| candidate absent; active snapshot or sequence/state changed | absent, expected state changed | concurrent/other admission or partial visibility must be investigated; outcome remains uncertain |
| same snapshot ID exists with different schema/hash, or same content identity maps to another ID | identity conflict | candidate cannot be admitted; report conflict without mutation |
| lock timeout, connection failure, deadline, or malformed state during reconciliation | reconciliation unavailable | preserve primary uncertain outcome and reconciliation failure; no retry |

Reconciliation can establish that an admission exists, or that the expected state is unchanged/changed. It cannot prove that a particular network/client attempt committed. The result therefore distinguishes `confirmed_admission_existence` from `attempt_commit_proven`.

Controlled rerun eligibility is narrow: when the exact candidate is absent, the expected active snapshot and expected sequence/state are unchanged, reconciliation succeeded, and the operator obtains a new approval capability bound to the same candidate and freshly observed expected active state, a separate caller may request a new admission attempt. This is not an automatic retry and the prior attempt is never labeled confirmed rollback. Any changed state requires new approval and a new candidate/authorization review; reconciliation never grants permission to admit.

## 7. Case-level acceptance matrix

The following are design requirements for future executable acceptance work. Names are proposed, not implemented. `T-007` means orchestration/unit-contract coverage; `T-009` means disposable PostgreSQL integration and fault/lock evidence.

| ID | Proposed test name | Initial state; candidate/authorization | Synchronization or fault mechanism | Expected decision/error/outcome | Exact persisted assertions; counters | Stage |
|---|---|---|---|---|---|---|
| T007-ACC-001 | `initial_effective_admission_commits_immutable_baseline` | empty catalog; approved initial candidate; exact binding with expected active `NULL` | none | `Eligible`; confirmed commit | one snapshot, sequence 1, active catalog, 24 provinces/4,028 localities, exact hashes; inserted 4,028, others 0 | T-009 |
| T007-ACC-002 | `subsequent_effective_admission_uses_exact_next_sequence` | active s1 plus accepted history; novel eligible s2 | none | `Eligible`; confirmed commit | s2 admission sequence equals checked `MAX(admission_sequence)+1` exactly; s2 active, s1 historical; lifecycle counters exactly match plan | T-009 |
| T007-ACC-003 | `current_cas_is_accepted` | active s1; novel candidate; expected active s1 | none | `Eligible`; commit | state changes only according to plan; sequence increments once | T-007 |
| T007-ACC-004 | `stale_cas_is_rejected_before_writes` | active s2; candidate expects s1 | none | `StaleCas`; rollback/no effective writes | snapshots, catalog, provinces, localities, profiles, timestamps, and counters unchanged | T-007 |
| T007-ACC-005 | `exact_active_noop_preserves_everything` | active exact candidate; deliberately stale expected-active value to exercise C-001 precedence | none | `NoOp`; confirmed no-op | no row/timestamp/sequence/catalog/locality/profile changes; all counters zero | T-009 |
| T007-ACC-006 | `authorization_mismatch_precedes_database_admission` | any valid state; one binding field changed at a time | none | `AuthorizationMismatch`; no transaction write | candidate, binding, and persisted state unchanged | T-007 |
| T007-ACC-007 | `historical_replay_precedes_stale_cas` | candidate ID already historical; stale expected active | none | `HistoricalReplay`; rollback/no writes | exact historical row unchanged; no new sequence | T-007 |
| T007-ACC-008 | `active_and_historical_aliases_are_rejected` | active or historical row has candidate content under another ID | none | `ContentAlias`; no writes | no duplicate content or new snapshot | T-007 |
| T007-ACC-009 | `same_id_changed_content_is_identity_conflict` | accepted row shares candidate ID but hash/schema differs | none | `SnapshotIdentityConflict`; no writes | accepted immutable row unchanged | T-007 |
| T007-ACC-010 | `global_completeness_rejection_is_preserved` | active inventory; candidate removes >20% available identities globally | none | structured `CompletenessReduction`; rollback | all catalog rows, profiles, timestamps, sequence, and counters unchanged | T-007 |
| T007-ACC-011 | `provincial_completeness_rejection_is_preserved` | one province violates disappearance/net threshold while global projection is otherwise acceptable | none | provincial structured rejection; rollback | no province/locality write; exact metrics and state preservation | T-007 |
| T007-ACC-012 | `active_locality_province_reassignment_is_rejected` | active locality id in province A, candidate maps same ID to B | none | `LOCALITY_PROVINCE_REASSIGNMENT`; rollback | sorted conflict payload; locality province/name/source unchanged | T-007 |
| T007-ACC-013 | `retired_locality_province_reassignment_is_rejected` | retired locality id in A, candidate maps it to B | none | same structured rejection; rollback | retirement identity, description, source, and province unchanged | T-007 |
| T007-ACC-014 | `retired_locality_is_not_reactivated` | retired row absent/present in candidate | none | `Eligible` if admission permits; commit | row remains unavailable, retirement ID and descriptive fields preserved; observed-retired counter exact | T-009 |
| T007-ACC-015 | `province_persistence_preserves_text_identity` | leading-zero province IDs and descriptive update | none | eligible or defined persistence failure | IDs remain text/exact; no delete/reassignment; source resolution explicit | T-009 |
| T007-ACC-016 | `source_none_does_not_erase_persisted_source` | persisted source non-null; lifecycle candidate source absent | none | commit | persisted effective source retained for update/retirement/observed-retired row | T-009 |
| T007-ACC-017 | `rollback_after_snapshot_insert_restores_sequence` | eligible candidate; snapshot insert succeeds | failpoint immediately after snapshot insert | execution failure; confirmed rollback | no snapshot, no sequence consumption, catalog/localities/profiles unchanged | T-009 |
| T007-ACC-018 | `rollback_after_province_write_restores_all` | eligible candidate; province phase reached | failpoint after province persistence | execution failure; rollback | no partial province or snapshot row; all timestamps/state unchanged | T-009 |
| T007-ACC-019 | `rollback_after_locality_write_restores_all` | eligible candidate with insert/update/retire mix | failpoint after locality phase | execution failure; rollback | no partial locality changes; retired descriptions/source and profile references preserved | T-009 |
| T007-ACC-020 | `rollback_after_activation_restores_catalog` | all effective writes succeed; activation update reached | failpoint after activation before commit | execution failure; rollback | candidate snapshot absent, catalog old active/timestamp, sequence preserved | T-009 |
| T007-ACC-021 | `sequence_is_preserved_after_each_rollback_phase` | s1 active; repeated isolated failpoint runs | deterministic failpoints 017–020 | every run rollback | next successful admission receives the same next sequence; no gaps from rolled-back attempts | T-009 |
| T007-ACC-022 | `concurrent_identical_candidates_serialize_to_one_commit_and_one_noop` | two clients, same candidate, same encapsulated approval capability, and expected active s1 | barrier after both validation; both enter orchestrator | exactly one effective commit and exactly one `NoOp` after lock serialization | exactly one snapshot at exact next sequence; one lifecycle counter set; one zero-counter NoOp; no historical replay/identity-conflict alternative; locks released | T-009 |
| T007-ACC-023 | `concurrent_distinct_candidates_use_cas` | two novel candidates, both expect s1 | barrier before lock acquisition | one commits; other stale-CAS rejection | exactly one active snapshot and one sequence increment; loser zero writes | T-009 |
| T007-ACC-024 | `lock_timeout_is_classified` | session holds advisory or singleton lock | deterministic blocker connection; no sleeps | `55P03`, lock phase, rollback | blocker remains intact; victim writes zero; lock releases after cleanup | T-009 |
| T007-ACC-025 | `statement_timeout_is_distinguished` | eligible transaction at a deliberately slow statement | `pg_sleep`/controlled trigger failpoint under statement timeout | `57014`, statement phase; rollback | no partial durable state; cause not guessed beyond SQLSTATE | T-009 |
| T007-ACC-026 | `application_deadline_cancels_and_cleans_up` | eligible candidate | deterministic barrier/failpoint plus injected monotonic deadline | application deadline; rollback if known, otherwise uncertain | no confirmed counters before commit; independent cleanup completes within 10s | T-007/T-009 |
| T007-ACC-027 | `caller_cancellation_is_not_reported_as_server_cause` | eligible candidate | deterministic cancellation future/flag at barrier; no assumed `CancellationToken` or task-abort cleanup | cancellation cause; possible `57014`; rollback/uncertain as appropriate | SQLSTATE retained separately; asynchronous cleanup is asserted independently, never assumed from cancellation | T-007/T-009 |
| T007-ACC-028 | `connection_failure_before_begin_is_not_admission` | pool available then connection refused/closed | acquire fault | class 08 at acquisition; not started | no writes/counters; no reconciliation needed | T-009 |
| T007-ACC-029 | `connection_failure_before_commit_rolls_back_or_uncertain` | effective writes in transaction | terminate backend before commit result | class 08; rollback known or uncertain | never report confirmed rollback if commit status unknown | T-009 |
| T007-ACC-030 | `commit_outcome_uncertainty_exposes_explicit_reconciliation` | eligible candidate; commit request sent | close connection at commit boundary | uncertain commit; caller receives explicit reconciliation-required evidence | no counters returned as committed; reconciliation is a separate bounded operation, not automatic admission retry or implicit invocation | T-009 |
| T007-ACC-031 | `reconcile_exact_active_candidate` | candidate row active and catalog points to it | read-only reconciliation | confirmed admission existence; attempt proof remains false | exact row/catalog/locality state observed; no writes | T-009 |
| T007-ACC-032 | `reconcile_exact_historical_candidate` | candidate row exists but another snapshot active | read-only reconciliation | historical candidate evidence | no mutation/retry; active state unchanged | T-009 |
| T007-ACC-033 | `reconcile_absent_unchanged_state` | candidate absent; active/sequence exactly pre-attempt | read-only reconciliation | absent, expected state unchanged; no proof of attempt rollback | no writes; no retry | T-009 |
| T007-ACC-034 | `reconcile_absent_changed_state` | candidate absent; active or sequence changed | read-only reconciliation | absent, expected state changed; uncertain | report evidence only; no force/rebase/restore | T-009 |
| T007-ACC-035 | `reconcile_identity_conflict` | conflicting ID/content row appears | read-only reconciliation | identity conflict | no writes; conflict SQL/domain evidence preserved | T-009 |
| T007-ACC-036 | `reconcile_unavailable_preserves_uncertainty` | reconciliation database unavailable or lock times out | class 08/55P03/deadline | reconciliation unavailable | primary uncertain outcome retained; no rollback claim/retry | T-009 |
| T007-ACC-037 | `lock_release_is_verified_independently` | transaction holds both approved locks | barrier, cancel/rollback, second connection probes | second transaction acquires both after cleanup | no lingering advisory/session lock or singleton row lock | T-009 |
| T007-ACC-038 | `committed_counters_are_exact` | mixed insert/update/unchanged/retired/observed-retired candidate | none | confirmed commit | persisted row counts equal returned counters; `candidate_count` equation holds; reactivated 0 | T-009 |
| T007-ACC-039 | `activation_timestamp_is_preserved_for_noop` | exact active candidate | none | confirmed `NoOp` | `activated_at`, snapshot `imported_at`, and all existing timestamps byte-for-byte unchanged | T-009 |
| T007-ACC-040 | `clinic_directory_profiles_survive_retirement` | profile references locality later retired | effective admission | confirmed commit | profile row, fields, `updated_at`, and locality FK unchanged; retired locality remains readable | T-009 |
| T007-ACC-041 | `rejection_preserves_complete_state` | each admission/lifecycle rejection fixture | none | exact rejection; rollback/no write | full snapshot/catalog/province/locality/profile/timestamp/sequence digest equal before/after | T-007/T-009 |
| T007-ACC-042 | `confirmed_rollback_preserves_complete_state` | each effective-write fault fixture | deterministic failpoints | confirmed rollback | complete state digest equal before/after; no committed counters | T-009 |
| T007-ACC-043 | `untrusted_public_authorization_is_rejected` | valid candidate; public `Authorization` fields or caller boolean supplied without capability issuance | test-only capability factory withheld/invalid provenance | trust-boundary rejection before transaction | no connection writes; complete state unchanged | T-007 |
| T007-ACC-044 | `connection_acquisition_timeout_is_classified` | valid approved candidate | pool exhausted; bounded acquire timeout | connection acquisition timeout; not started | no transaction, no counters, no reconciliation | T-009 |
| T007-ACC-045 | `admission_sequence_overflow_is_checked` | locked catalog has `MAX(admission_sequence) = BIGINT_MAX` | deterministic fixture | `AdmissionSequenceOverflow`; rollback before snapshot insert | no snapshot/catalog/locality/profile changes; no sequence object/`nextval` | T-007/T-009 |
| T007-ACC-046 | `deadlock_sqlstate_40p01_is_preserved` | two transactions acquire conflicting non-Georef control locks only through injected test setup | deterministic PostgreSQL deadlock | `40P01`, SQL phase, rollback; no retry | no committed counters; SQLSTATE and phase preserved | T-009 |
| T007-ACC-047 | `serialization_sqlstate_40001_is_preserved` | controlled serialization-failure fixture | PostgreSQL fault setup | `40001`, SQL phase, rollback; no retry | no committed counters; no state mutation | T-009 |
| T007-ACC-048 | `server_transaction_timeout_is_classified` | eligible transaction held beyond `transaction_timeout=95s` in controlled verification | server timeout, bounded by test harness and separate from the normal 90-second application deadline | transaction-timeout failure with SQLSTATE `25P04`; rollback/uncertain according to phase | `25P04` retained; no confirmed counters before commit; normal application deadline is not inferred | T-009 |
| T007-ACC-049 | `rollback_failure_is_reported_separately` | primary statement failure with rollback fault | deterministic test-only rollback fault | primary failure plus rollback failure; outcome not guessed | no confirmed commit; cleanup evidence retained | T-007/T-009 |
| T007-ACC-050 | `confirmed_commit_survives_cleanup_failure` | commit returns success; disposal/cleanup then fails | deterministic post-commit cleanup fault | confirmed commit plus cleanup failure | committed snapshot/catalog/localities and exact counters retained; never rewritten to rollback | T-007/T-009 |
| T007-ACC-051 | `cancellation_after_commit_dispatch_is_uncertain` | effective writes complete; commit future dispatched | cancellation at commit boundary | uncertain commit; explicit reconciliation may classify evidence | committed counters are never inferred from reconciliation; no connection reuse while uncertain | T-007/T-009 |
| T007-ACC-052 | `missing_authorized_source_is_rejected_before_writes` | candidate has new province/locality requiring source; approval source missing/blank | none | source validation rejection; no effective admission | no snapshot/sequence/catalog/locality changes | T-007 |
| T007-ACC-053 | `active_province_reassignment_passes_completeness_then_rejects` | candidate passes all T-005 global/provincial completeness checks but maps an active locality to another province | deterministic fixture | lifecycle reassignment rejection; rollback | exact conflict; no state change | T-007/T-009 |
| T007-ACC-054 | `retired_province_reassignment_passes_completeness_then_rejects` | candidate passes completeness checks but maps a retired locality to another province | deterministic fixture | lifecycle reassignment rejection; rollback | retirement identity/descriptions/source unchanged | T-007/T-009 |
| T007-ACC-055 | `referenced_and_unreferenced_reassignment_conflicts_are_both_rejected` | one conflicting locality referenced by a clinic profile and one unreferenced locality; candidate passes completeness | deterministic T-009 fixture | same structured lifecycle rejection for both | profile row and unreferenced locality unchanged; no deletion/remap | T-009 |

Concurrency cases must use barriers, backend-observed blocker state, or database lock inspection. Arbitrary sleeps are not evidence. Fault injection must be explicit and deterministic; it must not be added to production behavior. T-007 results are simulated deterministic contract evidence only; T-009 results are the actual PostgreSQL evidence. Intentional incorrect expectations and compiler errors are not behavioral RED evidence.

## 8. Prepared acceptance sources and evidence status

The authorized sources are:

- `backend/tests/georef_transaction_api_compatibility.rs` — isolated SQLx 0.8.6 ownership/API probe; no runtime database work.
- `backend/tests/georef_transaction_preparation.rs` — complete 55-case inventory and traceability integrity test; it does not implement admission or lifecycle policy.
- `backend/src/georef_transaction.rs` — executable public contract and fail-closed scaffold; no SQL or effective admission behavior.
- `backend/src/georef_transaction_acceptance.rs` — internal `cfg(test)` acceptance fixtures and behavioral contracts; approval issuance is unavailable to normal library consumers.

The behavioral tests use the production-facing `TransactionBoundary` and a deterministic technical driver. They are not a parallel admission or lifecycle policy. The deterministic core delegates to the accepted T-005/T-006 policy functions and contains no SQL or effective database admission path.

| Status | Meaning in this preparation |
|---|---|
| `BLOCKED_INTERFACE` | A deterministic case cannot execute because its authorized interface is absent. None of the 21 authorized deterministic cases remains in this status. |
| `DEFERRED_T009` | Requires actual PostgreSQL locks, SQLSTATEs, connection failure, transaction timeout, or durable-state evidence. |
| `GREEN` | Satisfied executable deterministic contract assertion in T-007.3B. |
| `BEHAVIORAL_RED` | Not used; no incorrect expectation, compiler error, or missing interface is presented as behavior. |
| `NOT_RUN` | Applies to any prepared probe not executed; the execution record below distinguishes this from blocked/deferred behavioral cases. |

The preparation source records each case as `GREEN`, `BLOCKED_INTERFACE`, `DEFERRED_T009`, or both. Cases marked `DEFERRED_T009` require independent PostgreSQL evidence; no deterministic pass is presented as PostgreSQL evidence.

### Proposed production interfaces

The following is an interface contract only; it is not production code:

```rust
pub struct DispatchPermit {
    // private fields: consumed capability ID, complete candidate identity,
    // source/environment/operator/producer/evidence bindings, and expected
    // catalog state. The permit is owned and non-cloneable.
}

pub struct TransactionBudget {
    pub application_deadline: std::time::Instant,
    pub cleanup_deadline: std::time::Instant,
}

pub trait GeorefAdmissionTransaction {
    async fn admit(
        &self,
        candidate: &ValidatedCandidate,
        permit: DispatchPermit,
        budget: TransactionBudget,
    ) -> Result<AdmissionResult, AdmissionOutcome>;
}
```

The approved concrete implementation retains `PoolConnection<Postgres>` ownership for the complete attempt, uses bounded SQL `BEGIN`/`COMMIT`/`ROLLBACK` because the borrowing `Acquire::begin()` transaction cannot be stored in the current driver shape, and exposes explicit outcome fields for cause, phase, SQLSTATE, transaction outcome, cleanup outcome, and whether counters are confirmed. Its technical driver boundary is asynchronous, accepts bounded acquisition/cleanup deadlines, accepts actual validated province payloads, and returns validated persisted-state observations for reconciliation. Admission consumes an owned non-cloneable `DispatchPermit`; the former borrowed approval path is test-only and cannot dispatch.

## T-008.3D integration traceability

| Requirement | Deterministic evidence | Status |
|---|---|---|
| Capability-owned monotonic clock and five-minute boundary | Authorization expiration, pre-issuance, and clock-regression tests | PASS |
| Actual candidate counts and complete permit binding | Independent province/locality mismatch tests plus existing candidate-binding cases | PASS |
| Expected catalog state is required | Missing expected-state issuance test; actual PostgreSQL state loading remains outside this suite | PASS / DEFERRED_T009 |
| Uncertain outcome correlation | Uncertain result retains capability, evidence, candidate, and attempt identities; mismatched correlation is rejected | PASS |
| Reconciliation eligibility | Typed attempt/evidence-bound reconciliation and fresh authorization tests | PASS |
| Exact active NO_OP and C-001 precedence | Existing deterministic T-007 NO_OP and stale-CAS cases | PASS |
| Durable locks, disposal, SQLSTATE, and server timeout behavior | No PostgreSQL execution in this phase | DEFERRED_T009 |

An uncertain admission returns an opaque read-only `ReconciliationContext` derived from the actual uncertain result. Context-bound reconciliation returns an opaque `TrustedReconciliationResult`; a public diagnostic `ReconciliationResult` cannot establish eligibility. Reconciliation consumes that context and does not recover or borrow the already-consumed permit. The context carries capability, evidence, candidate, attempt, and typed pre-attempt persisted-state identity; it grants no admission authority. Diagnostic reconciliation may still consume an independently supplied technical evidence object, but that path cannot authorize reapproval.

### Deterministic support design

T-007 support may provide an injected monotonic clock, barrier hooks at each named phase, an in-memory connection/transaction lifecycle spy, and test-only fault injection after each effective write phase. The support must record attempted SQL phases and cleanup transitions without reproducing T-005 admission or T-006 lifecycle policy. The test harness must prove ordering and outcome classification; T-009 must prove PostgreSQL behavior.

## 9. Proposed implementation file scope (not authorized by this document)

The smallest future production scope, after T-007.2–T-007.4 and human approval, is:

- **New:** `backend/src/georef_transaction.rs` — orchestration state machine, timeout budget, lock order, error/outcome types, transaction writes, and reconciliation.
- **Modify:** `backend/src/lib.rs` — export the future module only when implementation is authorized.
- **Modify:** `backend/src/geographic_persistence.rs` — add transaction-scoped loaders/writers or move them to a dedicated persistence module; preserve the existing read-only repository API.
- **Do not modify in T-007:** `backend/src/bin/bookflow-georef.rs`. Its fail-closed operational guard remains throughout T-007; operational importer wiring is outside T-007.2 and requires separate authorization.
- **Possible future test-only support:** a deterministic contract-test module for T-007 and, only in T-009, `backend/tests/georef_transaction_postgres.rs` or equivalent, plus deterministic fault/barrier support. No test file is changed in T-007.1.1.

Not in scope: migration 0014 changes, dependency upgrades, artifact changes, download clients, HTTP/CRUD screens, authentication-provider changes, clinic-profile management, or operational imports.

## 10. Dependency compatibility assessment

The locked dependency set is sufficient for the proposed API surface, with the following repository evidence:

- The lockfile resolves SQLx 0.8.6 and Tokio 1.54.1. Existing source already compiles against `PgPool::begin`, `sqlx::Transaction<'_, Postgres>`, `Transaction::commit`, `Transaction::rollback`, `sqlx::query`, `query_scalar`, `Row`, and database-error code access.
- The isolated compatibility probe must compile `PgPool::acquire`, `sqlx::Acquire::begin` on `&mut PoolConnection<Postgres>`, `PoolConnection::close`, `PoolConnection::close_on_drop`, and `PoolConnection::detach` against these exact locked versions. Explicit ownership is retained until commit/rollback and cleanup resolution; an uncertain connection is closed/detached/discarded and never returned to the pool.
- Existing source/tests already use Tokio `time::timeout`, `time::sleep`, `task::yield_now`, and spawned tasks. The contract will use `Instant`/Tokio time facilities and test-only `tokio::sync::Barrier` only if available through the locked Tokio feature set; it assumes no `CancellationToken`, `tokio-util`, or new feature.
- Dropping a SQL future is not treated as proof that PostgreSQL stopped executing the statement, and aborting a Tokio task is not treated as proof that asynchronous cleanup ran. The probe and deterministic contract tests must model these as separate states.
- No SQLx or Tokio upgrade is proposed. The implementation must compile against the existing lockfile and use Docker quality verification when a local Rust toolchain is unavailable.

The isolated compatibility probe compiled the exact locked SQLx ownership/disposal calls, including `Acquire::begin` on a mutable `PoolConnection`, `close`, `close_on_drop`, and `detach`. This is compatibility evidence only; it does not authorize the SQLx adapter or dependency changes.

## 11. T-008 and T-009 boundaries

T-008 remains responsible for secure artifact acquisition, source/provenance trust, operator-authenticated approval issuance, and any real import authorization. T-007 must accept only an already validated candidate and explicit approval binding; it must not fetch or bless the existing checked-in artifacts.

T-009 remains responsible for disposable PostgreSQL 17 verification, migration application, real lock/timeout behavior, connection-failure/uncertain-commit evidence, complete-state digests, and independent lock-release checks. T-007 design acceptance may use pure deterministic fakes and contracts but cannot substitute them for the required database evidence.

## 12. Decision-resolution table

| Clarification | Resolution in T-007.1.1 | Status |
|---|---|---|
| Admission sequence | Checked `MAX(admission_sequence) + 1` under advisory + singleton locks; empty history is 1; overflow rejects; no sequence objects or `nextval()` | Closed |
| Approval trust | Encapsulated approval capability binds exact candidate identity and expected active snapshot; public `Authorization` and booleans are not trust; issuance is test-only | Closed for T-007; operational issuance remains T-008 |
| CAS source of truth | Capability expected-active value is compared with locked persisted catalog state, preserving C-001 | Closed |
| Source policy | New rows require authorized nonblank source; existing source is preserved; no source implies no verified provenance; NoOp changes nothing | Closed, subject to human approval of revised contract |
| Province policy | Exact migration-0014 columns; immutable IDs; existing name/observation snapshot may advance; no deletion/reassignment | Closed, subject to human approval of revised contract |
| Deadline/cleanup | 90-second monotonic budget includes acquisition and disposal; independent 10-second cleanup; uncertain connections are closed/discarded; confirmed commit survives cleanup failure | Closed |
| Cancellation API | Use only verified locked Tokio primitives; no assumed `CancellationToken` or feature; checkpoint after start, locks, writes, and before commit | Closed as compatibility constraint |
| Reconciliation | Bounded read-only transaction with `FOR UPDATE` (not PostgreSQL READ ONLY), same locks, no domain writes; controlled rerun requires new approval; changed state requires new approval | Closed |
| Identical concurrency | Exactly one effective commit and one exact NoOp at the exact next sequence | Closed |
| T-007.2 scope | Acceptance-test preparation and deterministic inventory; fail-closed importer remains untouched | Closed |
| PostgreSQL evidence | Actual lock/timeout/failure/reconciliation evidence belongs to T-009, not T-007 simulated tests | Closed |

## 13. Risks and genuinely unresolved issues

1. **Operational capability issuance:** the private construction mechanism and test-only issuance helper are implemented; operational approval issuance remains unauthorized and outside this gate.
2. **SQLx adapter implementation:** the locked SQLx disposal path is compile-verified in T-007.3B; PostgreSQL disposal evidence remains deferred to T-009.
3. **PostgreSQL timing evidence:** T-009 must verify `transaction_timeout`, timeout SQLSTATE behavior, commit-dispatch cancellation, and cleanup timing against the accepted PostgreSQL 17 procedure.
4. **Fault-injection seam:** the smallest deterministic seam for rollback failure and post-commit cleanup failure remains an implementation detail; it must remain test-only and must not alter production semantics.
5. **SQLx transaction ownership:** Option A is approved. `Acquire::begin()` remains covered by the compatibility probe, while the adapter uses bounded SQL `BEGIN`/`COMMIT`/`ROLLBACK` with an exclusively owned connection because the borrowing transaction cannot be stored in the current driver shape. `close_on_drop()` is set immediately on acquisition and every reconciliation connection.

These are the only remaining implementation-level questions identified here. None authorizes production code or executable tests in T-007.1.1.

## 14. T-007.2 through T-007.3B execution record

Environment preflight and execution were performed in the existing Debian WSL2 environment:

| Check or command | Result |
|---|---|
| WSL distro | Debian, running |
| Rust | `rustc 1.88.0` |
| Cargo | `cargo 1.88.0` |
| Target directory | `/home/marcelo/.cache/cargo-target/bookflow` (existing recovery directory) |
| Dependency mode | `--offline --locked`; no install/download |
| `cargo check --locked --offline --all-targets --all-features` | PASS, exit 0 |
| `cargo test --locked --offline --test georef_transaction_preparation -- --nocapture` | PASS, exit 0; 1 passed, 0 failed |
| `cargo test --locked --offline --test georef_transaction_api_compatibility -- --nocapture` | PASS, exit 0; 0 runtime tests, compile probe passed |
| `git diff --check` | PASS |

The first probe attempt failed with exit 1 because the test-only source imported `PoolConnection` from `sqlx::postgres`; SQLx 0.8.6 reports the correct path as `sqlx::pool::PoolConnection`. This was corrected in the test-only probe. It is recorded as a probe-authoring correction, not behavioral RED or production defect evidence.

No database was contacted. No operational importer was invoked. No migration, dependency, or accepted T-001–T-006 policy algorithm was changed. The SQLx adapter was compile-checked only.

## 15. T-007.2 status inventories

### `BLOCKED_INTERFACE`

No authorized deterministic case remains blocked by a missing interface. The executable core, test-only capability issuance, and compile-checked SQLx adapter are present; operational trust wiring and PostgreSQL execution remain outside T-007.3B.

### `GREEN` deterministic / `DEFERRED_T009` PostgreSQL

These cases require both deterministic orchestration evidence and PostgreSQL evidence: T007-ACC-026, T007-ACC-027, T007-ACC-041, T007-ACC-045, T007-ACC-049 through T007-ACC-051, and T007-ACC-053 through T007-ACC-054.

### `DEFERRED_T009`

These cases require actual PostgreSQL locks, SQLSTATEs, connection behavior, transaction timeout, or durable-state evidence: T007-ACC-001, T007-ACC-002, T007-ACC-005, T007-ACC-014 through T007-ACC-025, T007-ACC-028 through T007-ACC-040, T007-ACC-042, T007-ACC-044, T007-ACC-046 through T007-ACC-048, and T007-ACC-055.

No deterministic case is labeled `BEHAVIORAL_RED`. The 21 authorized deterministic cases are `GREEN`; the remaining database-dependent cases are `DEFERRED_T009`. The SQLx adapter is compile-checked but not executed against a database. `NOT_RUN` applies only to the compatibility probe’s absent runtime test body; its compile result is recorded above as PASS. No committed counters, admission decision, or reconciliation result is inferred from reconciliation preparation.

## 16. T-007.3B implementation boundary

The authorized implementation is limited to the smallest production boundary needed to make the blocked deterministic cases executable:

1. Add the private capability-to-`DispatchPermit` construction/consumption boundary and a test-only issuance helper. Keep public `Authorization` as a pure decision binding value, never as proof of trust.
2. Add the transaction outcome/error types, monotonic `TransactionBudget`, injected clock/fault/barrier seams, and the orchestration interface described above.
3. `georef_transaction_sqlx::SqlxTechnicalDriver` owns `Option<PoolConnection<Postgres>>`, uses bounded SQLx futures, applies transaction-local settings, preserves advisory-before-singleton locking, and uses `close_on_drop` before bounded disposal. An uncertain connection is never reported reusable.
4. Add deterministic orchestration only for candidate binding, C-001, validated state loading, source preflight, checked sequence arithmetic, lifecycle/admission delegation, outcome classification, and counter gating. Reuse T-005/T-006 functions; do not duplicate their business policy.
5. Keep `backend/src/bin/bookflow-georef.rs` fail-closed. Do not add importer wiring, artifact acquisition, database admission, migrations, or operational commands.

T-009 remains the only scope for executable PostgreSQL admission, lock/timeout, connection-failure, uncertain-commit, reconciliation, rollback, profile-preservation, and complete-state evidence.

## 17. T-007.3B actual evidence

The following commands ran in Debian WSL2 with Rust/Cargo 1.88.0, `CARGO_TARGET_DIR=/home/marcelo/.cache/cargo-target/bookflow`, `--offline`, and `--locked`:

| Command | Exit | Result |
|---|---:|---|
| `cargo fmt --check` | 0 | PASS |
| `cargo check --locked --offline --all-targets --all-features` | 0 | PASS; SQLx adapter, interfaces, and acceptance sources compile |
| `cargo test --locked --offline --lib georef_transaction -- --test-threads=1` | 0 | 60 deterministic/core/adapter assertions passed, 0 failed, 0 ignored, 212 filtered |
| `cargo test --locked --offline --doc georef_transaction -- --nocapture` | 0 | 2 compile-fail approval-boundary doctests passed |
| `cargo test --locked --offline --test georef_transaction_preparation -- --nocapture` | 0 | 55-case inventory integrity passed |
| `cargo test --locked --offline --test georef_transaction_api_compatibility -- --nocapture` | 0 | SQLx 0.8.6 API probe compiled and ran with 0 runtime tests |
| `cargo clippy --all-targets --all-features --locked --offline -- -D warnings` | 0 | PASS |
| `cargo test --locked --offline --lib georef_validation::acceptance -- --nocapture` | 0 | 5 T-005 validation tests passed |
| `cargo test --locked --offline --lib georef_admission::acceptance -- --nocapture` | 0 | 5 T-005 admission tests passed |
| `cargo test --locked --offline --lib georef_lifecycle::acceptance -- --nocapture` | 0 | 12 T-006 lifecycle tests passed |
| `cargo test --locked --offline --all-targets --all-features -- --nocapture` | 101 | 271 passed, 1 pre-existing PostgreSQL retry test failed because `TEST_DATABASE_URL` was not configured; no T-007 test failed |
| `git diff --check` | 0 | PASS |

All 21 deterministic case IDs remain executable and pass against the final asynchronous orchestration core. The bounded-correction tests additionally cover unchanged observation advancement, invalid reconciliation state, sequence/activation metadata, caller-owned cancellation, SQLSTATE distinctions, and reconciliation cleanup evidence. The driver records attempted and successful technical operations separately, and no acceptance test is ignored. PostgreSQL lock, SQLSTATE, timeout, connection, durable-state, and reconciliation evidence remains `DEFERRED_T009`.

BF-M7-033, BF-M7-034, and BF-M7-035 are recorded as `GREEN` deterministic evidence. No pre-correction failing run is claimed; no behavioral RED was fabricated from the prior implementation or from compiler diagnostics.

| Correction | Executable evidence | Result |
|---|---|---|
| BF-M7-033 | `bf_m7_033_connection_failure_does_not_attempt_rollback`, `bf_m7_033_begin_failure_is_not_reported_as_rollback`, `bf_m7_033_begin_uncertainty_is_preserved_and_disposed`, `t007_acc_049_rollback_failure_is_preserved` | GREEN: lifecycle gating and independent primary/rollback evidence |
| BF-M7-034 | `bf_m7_034_cancellation_is_checked_after_start_lock_and_write`, `bf_m7_034_deadline_is_checked_after_lock_write_and_activation`, `bf_m7_034_cleanup_budget_is_independent_and_bounded` | GREEN: bounded technical deadlines and no new operation after cancellation/deadline |
| BF-M7-035 | `t007_acc_051_post_dispatch_cancellation_is_uncertain_without_counters`, `bf_m7_035_reconciliation_classifies_all_six_outcomes`, `locked_state_rejects_inconsistent_catalog_and_persisted_projections` | GREEN: exact pre-attempt identity, closed disposal, projection validation, six classifications |
| T-007.3B.2 | `unchanged_locality_advances_observation_without_changing_descriptive_state`, `locked_state_rejects_missing_or_inconsistent_sequence_metadata`, `reconciliation_rejects_invalid_persisted_observations`, `georef_transaction_sqlx::tests::sqlstate_classes_preserve_constraint_identity_and_connection_distinctions`, `georef_transaction_sqlx::tests::cancellation_is_caller_owned_and_observed_by_the_driver` | GREEN: strict state construction, geographic reconciliation evidence, SQLSTATE distinction, caller-owned cancellation, protected ownership |

No PostgreSQL connection, database write, migration, importer, or operational artifact was used. The adapter was compile-checked only; durable-state, lock, SQLSTATE, timeout, and reconciliation behavior remain T-009 evidence.

## 18. T-007.3B case-level traceability

| Case | Executable test | Evidence classification |
|---|---|---|
| T007-ACC-003 | `t007_acc_003_novel_candidate_matching_cas_commits` | GREEN |
| T007-ACC-004 | `t007_acc_004_stale_cas_rejects_before_writes` | GREEN |
| T007-ACC-006 | `t007_acc_006_each_identity_mismatch_rejects_before_connection` | GREEN — preflight contract |
| T007-ACC-007 | `t007_acc_007_historical_replay_precedes_writes` | GREEN |
| T007-ACC-008 | `t007_acc_008_content_alias_precedes_writes` | GREEN |
| T007-ACC-009 | `t007_acc_009_identity_conflict_precedes_writes` | GREEN |
| T007-ACC-010 | `t007_acc_010_global_completeness_rejects` | GREEN |
| T007-ACC-011 | `t007_acc_011_provincial_completeness_rejects` | GREEN |
| T007-ACC-012 | `t007_acc_012_active_reassignment_rejects` | GREEN |
| T007-ACC-013 | `t007_acc_013_retired_reassignment_rejects` | GREEN |
| T007-ACC-026 | `t007_acc_026_application_deadline_is_classified` | GREEN; DEFERRED_T009 |
| T007-ACC-027 | `t007_acc_027_pre_commit_cancellation_is_classified` | GREEN; DEFERRED_T009 |
| T007-ACC-041 | `t007_acc_041_rejection_reports_rollback_and_zero_writes` | GREEN; DEFERRED_T009 |
| T007-ACC-043 | `t007_acc_043_mutated_external_approval_is_rejected` | GREEN — preflight contract |
| T007-ACC-045 | `t007_acc_045_max_sequence_overflow_rejects` | GREEN; DEFERRED_T009 |
| T007-ACC-049 | `t007_acc_049_rollback_failure_is_preserved` | GREEN; DEFERRED_T009 |
| T007-ACC-050 | `t007_acc_050_confirmed_commit_survives_cleanup_failure` | GREEN; DEFERRED_T009 |
| T007-ACC-051 | `t007_acc_051_post_dispatch_cancellation_is_uncertain_without_counters` | GREEN; DEFERRED_T009 |
| T007-ACC-052 | `t007_acc_052_missing_source_rejects_before_snapshot_write` | GREEN — preflight contract |
| T007-ACC-053 | `t007_acc_053_active_reassignment_rejects` | GREEN; DEFERRED_T009 |
| T007-ACC-054 | `t007_acc_054_retired_reassignment_rejects` | GREEN; DEFERRED_T009 |

Fixture and assertion detail for the 21 cases:

| Case | Scenario fixture | Injected condition | Concrete assertion |
|---|---|---|---|
| 003 | `NovelMatchingCas`: subsequent canonical candidate with active `other-active`, matching CAS, and locked max sequence 7 | none | confirmed result, exact next sequence 8, effective phase ordering, exact lifecycle counters |
| 004 | `StaleCas`: canonical candidate, approval expects `stale-active`, locked state differs | none | `StaleCas`, rollback/no attempted writes |
| 006 | canonical candidate with each of four independent identity mutations | snapshot ID, schema, province hash, locality hash | `AuthorizationMismatch` before connection phase for every mutation |
| 007 | `HistoricalReplay`: candidate accepted inactive beside a distinct active snapshot | stale expected-active binding (`stale-active` versus locked `other-active`) | `HistoricalReplay` precedes stale CAS and writes |
| 008 | `ContentAliases`: active accepted snapshot and candidate content alias | none | `ContentAlias` before writes |
| 009 | `IdentityConflict`: accepted candidate ID with different content identity plus distinct active history | none | `SnapshotIdentityConflict` with full rejection payload |
| 010 | global inventory has 100 available identities with exactly 21 absent from canonical candidate | none | global completeness rejection and unchanged state |
| 011 | province 02 has exactly 100 identities with 21 absent from the candidate; province 06 has exactly 900 identities; global threshold passes | none | exact global/provincial completeness metrics and unchanged state |
| 012 | active persisted locality uses same ID with province `01`; candidate remains canonical | completeness-satisfied reassignment fixture | structured active province conflict, no writes |
| 013 | retired persisted locality uses same ID with province `01` | completeness-satisfied reassignment fixture | structured retired province conflict, retirement/source preserved |
| 026 | canonical eligible fixture | deterministic clock/deadline condition supplied by driver | application deadline includes acquisition/execution and cleanup is independent |
| 027 | canonical eligible fixture | explicit pre-commit cancellation flag; no `CancellationToken` assumption | cancellation cause/phase separate from SQLSTATE; no post-cancel writes |
| 041 | complete rejected-state fixture | rejection before effective write | rollback outcome, zero attempted effective writes, complete state preserved |
| 043 | canonical candidate plus compile-fail external-construction evidence and mutated test approval | external issuance prohibited | capability cannot be constructed/issued by normal consumer; mismatch rejected |
| 045 | canonical candidate with locked `max_admission_sequence = i64::MAX` | checked sequence overflow | `SequenceOverflow` before snapshot insert |
| 049 | canonical eligible fixture | primary phase failure followed by rollback failure | primary failure and rollback failure remain independently typed |
| 050 | canonical eligible fixture | commit confirmation followed by cleanup failure | confirmed commit/counters survive cleanup failure |
| 051 | canonical eligible fixture | cancellation after simulated commit dispatch, before confirmation | uncertain outcome with evidence; no counters inferred |
| 052 | canonical candidate with blank authorized source | source mutation | missing source before snapshot write |
| 053 | active reassignment fixture, same as 012 | completeness-satisfied condition | active conflict, no automatic retry |
| 054 | retired reassignment fixture, same as 013 | completeness-satisfied condition | retired conflict, source/retirement preservation |

The driver records attempted operations separately from successful operations. It supplies condition/state inputs; it does not calculate or return admission or lifecycle decisions. All candidate fixtures are validated from the canonical manifest, province artifact, and locality artifact through the accepted T-005 validator; T-005 admission and T-006 lifecycle preconditions are asserted in fixture construction.

## 19. T-007.3B residual production scope

The smallest future production execution scope after this adapter is: bind the authorized operational trust boundary, call the consuming `SqlxExecutionBoundary::admit_once` entry point, and expose an operator-approved admission entry point. It must reuse T-005/T-006 policy functions and the approved test seams.

T-007.3B must not add operational importer wiring, real artifact acquisition, migrations, dependency changes, automatic retries, database admission outside the approved test boundary, or T-009 PostgreSQL integration evidence.

## 20. T-007.4 final transaction-boundary evidence

The accepted RED cases remain GREEN. T-007.4 adds complete geographic reconciliation evidence, a single-use SQLx execution boundary, and caller-cancellation observation during pending commit confirmation. No PostgreSQL connection was used.

| Test | Expected contract result | Actual unchanged implementation | Evidence |
|---|---|---|---|
| `red_reconciliation_rejects_missing_inventory_for_exact_active_candidate` | `Unavailable` with `InvalidPersistedState` | `ExactCandidateActive` | **BEHAVIORAL_RED**; incomplete active observation is accepted |
| `red_reconciliation_rejects_missing_inventory_for_unchanged_absent_candidate` | `Unavailable` with `InvalidPersistedState` | `CandidateAbsentExpectedStateUnchanged` | **BEHAVIORAL_RED**; incomplete unchanged observation is accepted |
| `red_locked_state_rejects_inventory_projection_mismatch` | `Err(CatalogProjectionMismatch)` | `Ok(LockedPersistedState { ... available_by_province: {"14": {"1402131004"}}, persisted.localities: [] ... })` | **BEHAVIORAL_RED**; projections are constructible despite inventory mismatch |
| `red_locked_state_rejects_active_snapshot_hash_mismatch` | `Err(CatalogProjectionMismatch)` | `Ok(LockedPersistedState { ... catalog hash = c774…199, persisted hash = 999…999 ... })` | **BEHAVIORAL_RED**; active identity hashes are not compared |

The historical RED command was:

```text
cargo test --offline --locked --lib georef_transaction -- --test-threads=1
```

Historical result: 60 passed, 4 failed, 0 ignored, 212 filtered; Cargo exit code 101. The four failures are retained as historical evidence.

The GREEN rerun used the same command and produced: 72 passed, 0 failed, 0 ignored, 212 filtered; Cargo exit code 0. The four corrected cases remain GREEN, and the prior 67 passing transaction tests remain passing.

New T-007.4 executable evidence:

| Requirement | Test | Result |
|---|---|---|
| P-01 complete geographic state | `reconciliation_rejects_inventory_aliases_with_geographic_state_drift` | PASS: description, source, and lifecycle-reference drift are rejected despite equal inventories |
| P-01 historical compatibility | `reconciliation_historical_identity_does_not_require_current_geography_match` | PASS: exact historical identity remains classifiable without current geographic equality |
| P-02 single-use ownership | `single_use_execution_boundary_owns_the_future_and_driver` | PASS: consuming boundary future owns driver/connection lifetime; no reusable execution path is used |
| P-03 cancellation | `t007_acc_051_post_dispatch_cancellation_is_uncertain_without_counters` | PASS: cancellation after dispatch preserves uncertainty and prevents counters |

T-007.4.1 evidence:

| Correction | Tests | Result |
|---|---|---|
| C-01 actual persisted state | `geographic_state_is_empty_for_an_uninitialized_catalog`; `expected_geographic_state_preserves_existing_province_source`; `exact_noop_preserves_actual_complete_geographic_state`; `initial_uncertain_admission_can_reconcile_as_absent_unchanged` | PASS: state is loaded from validated persisted provinces/localities; existing source and descriptions are preserved; empty and NO_OP states remain exact |
| C-02 cancellation binding | `caller_cancellation_is_bound_to_the_single_use_boundary`; `single_use_execution_boundary_owns_the_future_and_driver` | PASS: caller signal is exposed by the consuming boundary and the dropped future owns the execution object |

Corrections include strict missing-evidence rejection, full active identity and inventory equality validation, coherent reassignment fixtures, lifecycle-plan-derived post-admission inventory projection, and constraint-aware SQLSTATE `23505` classification. The adapter retains explicit manual `BEGIN`/`COMMIT`/`ROLLBACK`, immediate `close_on_drop()`, and independent failure payloads.

Additional offline evidence: formatting, all-target/all-feature check, and Clippy with warnings denied passed with exit code 0; T-005 validation passed 5/5, admission 5/5, and T-006 lifecycle 12/12; the two approval compile-fail doctests passed; the 55-case inventory test passed 1/1; and the SQLx compatibility probe compiled and ran 0 runtime tests with exit code 0. The all-target/all-feature library regression now executes 284 tests: 283 passed, 1 failed, 0 ignored, 0 filtered, exit code 101. The sole failure remains the database-dependent `persistence::retry_tests::tv01_postgres_sqlstate_classification`, which requires unavailable `TEST_DATABASE_URL`; no PostgreSQL execution was attempted.

`git diff --check` passed with exit code 0. No dependency, migration, importer, operational import, commit, or push was performed.

### Remaining evidence boundaries

- PostgreSQL-specific validation of full persisted geographic descriptions/source/lifecycle rows, server-side cancellation behavior, exact affected-row counts, and connection discard semantics remains `DEFERRED_T009`.
- A concrete PostgreSQL commit-dispatch race cannot be proven without PostgreSQL execution; the production SQLx boundary now observes the caller signal while confirmation is pending, while deterministic uncertainty and counter-gating remain covered.
- The compatibility probe still covers `Acquire::begin()` as an API fact only; the approved adapter contract is the explicit manual transaction model in Section 2.2 and Section 13.

These are explicit PostgreSQL evidence boundaries, not unimplemented T-007 production requirements.
