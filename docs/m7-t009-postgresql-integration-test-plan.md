# T-009.0 — Isolated PostgreSQL verification preflight

**Status:** Preflight only. Stop for human approval before T-009 execution.

This plan consolidates T-004 through T-008 PostgreSQL regression and integration evidence. It reuses the accepted T-006.3 disposable PostgreSQL 17 procedure. It does not execute imports or change application behavior.

## Boundaries

- Use the already available postgres:17 image with --pull=never; no image/dependency download.
- Use dynamic localhost-only publication 127.0.0.1::5432; never 0.0.0.0 or a fixed port.
- Use Rust/Cargo 1.88.0, offline, locked. No dependencies, migrations, operational acquisition, production authorization, or importer enablement.
- Apply migrations 0001 through 0014 unchanged and preserve the M6 schema/data.
- The trusted-driver restriction remains an operational authorization gate: only the approved T-007 transaction boundary and trusted SQLx driver may consume a permit.
- BF-M7-005 and BF-M7-008 remain open, including official acquisition, normalization reproducibility, combined deadlines, durable authorization, and filesystem protection.

## Exact environment procedure

Record commands, exit statuses, image ID/digest, dynamic port, marker, results, and cleanup.

From PowerShell at the repository root:

~~~powershell
$ErrorActionPreference = 'Stop'
$container = 'bookflow-t009-pg'
$image = 'postgres:17'
docker context show
docker image inspect $image --format '{{.RepoTags}} {{.Id}}'
docker image inspect $image --format '{{index .RepoDigests 0}}'
docker info --format '{{.ServerVersion}}'
docker run --detach --name $container --pull=never --network bridge --publish '127.0.0.1::5432' --env POSTGRES_USER=bookflow --env POSTGRES_PASSWORD=bookflow --env POSTGRES_DB=bookflow_test $image
docker inspect $container --format '{{.Config.Image}} {{.Image}}'
docker port $container 5432/tcp
~~~

The image must already exist. If inspect fails, stop; pull is prohibited. Verify the named container is not an existing user container. The port output must be 127.0.0.1:<dynamic-port>; capture it as T009_PORT. Wait only for this container with pg_isready.

Verify host access:

~~~powershell
Test-NetConnection 127.0.0.1 -Port $T009_PORT
$env:PGPASSWORD = 'bookflow'
psql "host=127.0.0.1 port=$T009_PORT user=bookflow dbname=bookflow_test sslmode=disable" -v ON_ERROR_STOP=1 -c "SELECT current_user, current_database(), current_setting('server_version_num');"
~~~

From Debian WSL2, with the same dynamic port:

~~~bash
export PGPASSWORD=bookflow
export T009_PORT=<recorded-dynamic-port>
timeout 10 bash -c "</dev/tcp/127.0.0.1/$T009_PORT"
psql "host=127.0.0.1 port=$T009_PORT user=bookflow dbname=bookflow_test sslmode=disable" -v ON_ERROR_STOP=1 -c "SELECT current_user, current_database(), current_setting('server_version_num');"
~~~

Both TCP and authenticated queries must pass. server_version_num must begin with 170; the accepted run recorded 170011. A Windows-only pass is insufficient. If WSL2 fails, stop; do not broaden the bind or alter Docker networking.

Set TEST_DATABASE_URL to:

    postgres://bookflow:bookflow@127.0.0.1:<dynamic-port>/bookflow_test?sslmode=disable

Run the locked SQLx migrator through the approved harness, then insert/read a unique marker through WSL2, such as t009-<run-id>-<random-suffix>. Confirm it exists only in this disposable database and confirm the M6 preservation fixture before any import scenario. A failed marker read is a hard stop.

## Schema and preservation

Verify sqlx_migrations through 0014 and unchanged checksums; exactly one georef_catalog_state singleton; no active snapshot unless seeded; and all migration-0014 tables/triggers: georef_snapshots, georef_catalog_state, geographic_provinces, geographic_localities, clinic_directory_profiles.

Preserve counts, keys, representative values, and foreign keys for M6 users, identity links, clinics, memberships, professionals, services, schedules, appointments, and patient profiles after migration and every failure. Profiles are read-only; retirement never deletes or remaps profile locality. Use small deterministic lifecycle fixtures and the accepted 24-province/4,028-locality snapshot. Do not add raw official data or claim official acquisition.

## Test-only authorization adapter

The only adapter path is:

    georef_authorization::test_support
      -> synthetic DispatchPermit in test code
      -> T-007 trusted transaction boundary / test SQLx driver

Test support may issue a synthetic permit only inside test code. It must bind exact candidate identity, both hashes, schema, counts, source, environment, operator/producer/evidence IDs, expected active snapshot, capability ID, and attempt ID. Consumption is single-use and context-bound.

No public constructor, HTTP/CLI issuer, production registry, authentication bypass, boolean, JWT claim, role string, or caller-supplied snapshot is proof of authorization. Do not consume a test permit through bookflow-georef.

## T-004 through T-008 inventory

### T-004 migration/M6

Fresh and pre-0014 upgrade installs; migration checksums; tables, constraints, indexes, triggers, singleton; profile FK restriction; invalid DDL/copy atomic rollback; protected catalog delete/truncate; immutable snapshot/province/locality; retirement and forward-only activation; all existing M6 appointment, professional, service, schedule, identity, membership, and patient-profile regressions.

### T-005 validation/admission

Accepted manifest with exact 24/4,028 counts and hashes; malformed schema/IDs/fields/hashes/references/duplicates/departments/categories; baseline identity; C-001 authorization precedence; exact active NoOp; same-ID changed content; historical replay; active/historical content aliases; stale CAS; global/provincial completeness; input/state immutability and zero writes on rejection.

### T-006 lifecycle

4,028 deterministic inserts; exact mixed INSERTED/UPDATED/UNCHANGED/RETIRED/OBSERVED_RETIRED payloads/counters; active and retired reassignment conflicts; retirement preservation; retired observation without reactivation; absent retired identity untouched; NoOp zero operations/counters and preservation.

### T-007 transaction/trusted driver

Permit binding before acquisition/writes; exact acquire, BEGIN, READ COMMITTED, settings, advisory lock, singleton FOR UPDATE, state-load order; MAX(admission_sequence)+1 under locks; overflow before writes; immutable snapshot; source preservation; activation last/once; only successful COMMIT confirms; callers cannot supply decision, authorization, or trusted-driver status.

### T-008 authorization/acquisition

Permit field binding and independent mismatches; forged values; inactive/wrong-role operator; unregistered/revoked/expired evidence; changed artifact; stale state; duplicate/concurrent consumption; cancellation before dispatch; uncertain-after-dispatch handling. Official acquisition, redirect-chain authenticity, normalization, filesystem race, durable registry, and combined artifact deadline remain deferred.

## PostgreSQL cases and assertions

| Case | Assertions |
|---|---|
| Initial import | One immutable snapshot, 24 provinces, 4,028 active localities, active singleton, sequence 1, exact counters, one activation timestamp; M6 unchanged. |
| Exact reimport | Confirmed NoOp; zero writes/counters; snapshot count, sequence, activation, sources, observations, profiles, and M6 unchanged. |
| Modified snapshot | New identity, permitted lifecycle only, sequence once, old snapshot immutable. |
| Conflicts | Same-ID/content, replay, alias, stale CAS, authorization, completeness: typed cause, zero writes, unchanged state. |
| Historical replay | Reject before lifecycle; no reactivation/observation change. |
| Retirement | unavailable plus retired_in_snapshot_id; identity/province/descriptions/category/source/profile FK preserved. |
| Reassignment | All active/retired cross-province conflicts sorted; no rows, sequence, or activation change. |
| Actual rollback | Inject constraint/trigger failure after snapshot and at least one geography write; all partial rows disappear, M6/catalog unchanged, locks released. |
| Concurrent imports | Synchronized real transactions serialize on advisory/singleton locks; exactly one eligible commit; other re-reads/rejects or NoOps; no duplicate sequence/partial catalog. |
| Lock timeout and deadlines | Hold the advisory or singleton lock; the contender yields SQLSTATE 55P03 within the 5-second lock_timeout. A controlled block proves the 90-second application deadline, SQL settings, cancellation, and independent 10-second cleanup. |
| Confirmed outcome | Only real COMMIT success confirms and returns counters; cleanup failure does not rewrite confirmation. |
| Read-only reconciliation | Same lock order; reads snapshots, active sequence, geography, profiles; classifies active/historical, identity conflict, absent unchanged/changed, unavailable; zero domain writes/counters. |
| Disposal | Rollback/uncertain connection closed/discarded, never reusable; fresh pool connection sees no open transaction/advisory lock. |
| Profiles/M6 | Null, active, retired profile reads persist; compare M6 counts/keys/values/relationships after success, NoOp, rejection, rollback. |

## Uncertain commit and fault injection

These require controlled fault injection, not a claim of real network-failure reproduction: connection/driver error after COMMIT dispatch; cancellation/deadline while confirmation is pending; unknown server/transport outcome; disposal failure after possible commit; rollback failure.

A test-only SQLx wrapper, proxy, or server-side fault trigger may record COMMIT dispatch and withhold/fail confirmation. It must preserve confirmed, rolled back, and uncertain distinctions. It must not claim a real network partition, packet loss, or PostgreSQL crash without separate evidence. Real PostgreSQL tests may reproduce deterministic lock waits, statement cancellation, transaction timeout, constraint failure, disposal, and read-only reconciliation. A client connection error cannot prove commit or rollback.

## Timeout budgets

- Application monotonic deadline: 90 seconds from entry, covering preparation, acquisition, all SQL, mapping, writes, commit, and result construction.
- Connection acquisition: min(5 seconds, remaining application budget).
- PostgreSQL lock_timeout: 5 seconds.
- PostgreSQL statement_timeout: 60 seconds.
- PostgreSQL transaction_timeout: 95 seconds as server backstop.
- Cleanup: independent 10-second window for resolving/draining, rollback if unconfirmed, disposal, and non-reuse verification.
- Reconciliation: bounded explicit budget for acquire, begin, locks, reads, rollback, disposal.

Check the monotonic deadline before every phase. Cancellation before COMMIT dispatch stops writes and rolls back. Cancellation/deadline after dispatch is uncertain until confirmation/reconciliation. No automatic retry.

## Cleanup

1. Resolve in-flight SQL before releasing ownership.
2. If commit is not confirmed and a transaction exists, bounded ROLLBACK.
3. Close/dispose; uncertain connections are discarded.
4. Verify no test transaction in pg_stat_activity, no test advisory lock, and fresh pool acquisition.
5. Remove only marker data if needed; never truncate protected georef tables.
6. Stop/remove only the named disposable container; verify its dynamic port is closed. Do not remove volumes/unrelated containers.

For the approved run, final cleanup is explicitly scoped to the named disposable container:

~~~powershell
docker rm --force --volumes $container
Test-NetConnection 127.0.0.1 -Port $T009_PORT
~~~

The final connectivity check must fail because the dynamic port is closed. Do not use this command against any other container or volume.

7. Unset PGPASSWORD and TEST_DATABASE_URL; preserve logs, digest, marker, results, cleanup evidence.

## Commands after approval

Do not run these during T-009.0:

~~~bash
cargo fmt --check
cargo check --offline --locked --all-targets --all-features
cargo test --offline --locked --lib
cargo test --offline --locked --test geographic_directory_migrations -- --nocapture
cargo test --offline --locked --test georef_postgres_integration -- --nocapture
cargo clippy --offline --locked --all-targets --all-features -- -D warnings
git diff --check
~~~

No import command is part of this preflight. Import execution requires separate approval and remains in the disposable database.

## Acceptance gates and stop condition

Execution requires recorded human approval. Acceptance requires: actual local image/digest; dynamic localhost port reachable and authenticated from Windows and Debian WSL2; PostgreSQL 17 and unique marker; unchanged migrations/checksums; T-004–T-008 inventory passing or reviewed exception; all success, NoOp, rejection, rollback, concurrency, timeout, cancellation, reconciliation, disposal, profile, and M6 assertions; uncertain cases labeled controlled fault injection; no issuer/registry/acquisition/importer/dependency/migration/application change; BF-M7-005 and BF-M7-008 still open unless separately closed; and cleanup proving marker/container/connection/locks/port gone or closed.

**STOP:** Do not start the container, configure execution TEST_DATABASE_URL, run import tests, or claim T-009 evidence until human approval is recorded.
