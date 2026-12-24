# M7 geographic directory architecture

This document describes the geographic subsystem present in the repository. It distinguishes source and schema guarantees from test intent, recorded execution, and operational availability.

## Reading order and entry points

Read `docs/architecture.md`, this document, `docs/api-contracts.md`, `docs/database-migrations-0014-0019.md`, then `backend/src/georef_acquisition.rs`, `georef_normalization.rs`, `georef_validation.rs`, `georef_admission.rs`, `georef_lifecycle.rs`, `georef_authorization.rs`, `georef_transaction.rs`, `georef_acquisition_storage.rs`, `georef_acquisition_raw_storage.rs`, `geographic.rs`, `geographic_persistence.rs`, and `public_directory.rs`. Compare these with migrations `0014`–`0016` and the geographic tests below.

## End-to-end flow

```mermaid
flowchart LR
  Source[Georef source or fixture] --> Transport[HTTPS acquisition policy]
  Transport --> Raw[Private raw evidence storage]
  Raw --> Normalize[Deterministic normalization]
  Normalize --> Validate[Manifest, hash, schema, provenance validation]
  Validate --> Candidate[Validated candidate]
  Candidate --> Auth[Operator capability and authorization]
  Auth --> Decide[Admission and lifecycle decision]
  Decide --> Tx[Locked SQL transaction]
  Tx --> Snapshot[Snapshot, provinces, localities, catalog state]
  Snapshot --> Profile[Clinic directory profile association]
  Profile --> Public[Published clinic consumers]
```

`backend/src/bin/bookflow-georef-acquire.rs` and `bookflow-georef.rs` are CLI entry points. `frontend/scripts/prepare-georef.mjs` validates the checked-in normalized fixture and copies it to generated frontend assets. Their existence does not prove a production scheduler, importer, or deployment.

## Acquisition, provenance, and normalization

`georef_acquisition_transport.rs` enforces source policy, redirects, media rules, response-size limits, total/inactivity deadlines, and SHA-256 collection. `georef_acquisition_raw_storage.rs` retains raw artifacts, metadata, hashes, private paths, staging, collision handling, and post-rename uncertainty. `georef_acquisition_storage.rs` publishes validated evidence or quarantines changed/invalid packages without overwriting accepted evidence.

`georef_acquisition.rs` defines artifact roles, resource limits, provenance, snapshot/evidence identities, canonical evidence digest, trusted binding, and `validate_evidence_package`. `georef_normalization.rs` projects raw JSON to deterministic normalized provinces/localities. `georef_validation.rs` checks manifest schema, counts, IDs, relationships, raw/normalized hashes, and declared identity.

The checked-in manifest records Servicio Georef, two Argentina government URLs, snapshot `georef-v2.0-2026-12-16`, 24 provinces, 4028 localities, SHA-256 values, CC BY 4.0, attribution, and `modified: true`. This establishes recorded provenance and content identity, not freshness or production refresh.

## Admission and transaction lifecycle

`georef_admission.rs` decides eligibility against catalog state and completeness/loss thresholds. `georef_authorization.rs` binds operator identity, source/environment/evidence references, expiration, revocation/cancellation, single consumption, and controlled reapproval. `georef_lifecycle.rs` plans insertion, observation updates, retirement, and structured conflicts while preserving deterministic order and retired records.

`georef_transaction.rs` models transaction phases, locked state, admission results, cleanup, uncertain commit, reconciliation, and reapproval. `georef_transaction_sqlx.rs` is the SQLx boundary. Acceptance tests distinguish begin/lock/write/activation/cancellation/deadline and cleanup failures; uncertain commit is not silently treated as rollback. Reconciliation compares persisted snapshot, inventory, hashes, and counters before trusting a result. The state progression is:

`source → acquired raw evidence → published/quarantined evidence → normalized → validated candidate → authorized/consumed capability → admitted snapshot → active catalog`, with rejected, cancelled, stale, conflicted, and uncertain branches.

## Database model and guarantees

Migration `0014_geographic_directory.sql` creates `georef_snapshots`, singleton `georef_catalog_state`, `geographic_provinces`, `geographic_localities`, and `clinic_directory_profiles`. It defines keys, foreign keys, non-empty/length checks, snapshot-content uniqueness, activation-pair consistency, locality department pairing, lifecycle consistency, and lookup indexes. Its trigger functions protect snapshot immutability, catalog singleton/truncation, forward-only activation, province/locality identity, retirement ordering, and retired descriptions. The migration seeds the catalog singleton with no active snapshot.

Migrations `0015` and `0016` add typed directory-profile audit vocabulary, a restricted clinic target foreign key, and audit consistency constraints. These are database guarantees independent of Rust validation. Rust validation and persistence are in `geographic.rs`, `geographic_persistence.rs`, and the directory/application handlers.

## API boundary

Public consumption uses `GET /api/v1/clinics`, `GET /api/v1/clinics/{slug}`, and `GET /api/v1/clinics/{slug}/availability`. Clinic-authorized profile management uses `GET/PUT /api/v1/management/clinics/{clinic_id}/directory-profile`. Complete registration, status, and schema references remain in `docs/api-contracts.md` and `docs/openapi.yaml`.

## Verification matrix

| Capability | Implementation | Database guarantee | Tests | Execution evidence | Status |
|---|---|---|---|---|---|
| Transport policy/deadlines | `backend/src/georef_acquisition_transport.rs` | N/A | `backend/src/georef_acquisition_transport_acceptance.rs` | No current run recorded | TEST_EXISTS / PARTIALLY_VERIFIED; CI_EXECUTION_VERIFIED: UNVERIFIED |
| Raw retention/collision safety | `backend/src/georef_acquisition_raw_storage.rs`, `georef_acquisition_storage.rs` | Application/storage controls | `backend/src/georef_acquisition_raw_storage_acceptance.rs`, `georef_acquisition_storage_acceptance.rs` | No current run recorded | TEST_EXISTS / PARTIALLY_VERIFIED; CI_EXECUTION_VERIFIED: UNVERIFIED |
| Provenance/hashes/validation | acquisition and validation modules | Snapshot hash/check constraints in 0014 | `backend/src/georef_acquisition_acceptance.rs`, `georef_validation_acceptance.rs` | No current run recorded | TEST_EXISTS / PARTIALLY_VERIFIED; CI_EXECUTION_VERIFIED: UNVERIFIED |
| Admission/authorization | admission and authorization modules | Catalog FK/constraints | `backend/src/georef_admission_acceptance.rs`, `georef_authorization_acceptance.rs` | No current run recorded | TEST_EXISTS / PARTIALLY_VERIFIED; CI_EXECUTION_VERIFIED: UNVERIFIED |
| Lifecycle/retirement | `backend/src/georef_lifecycle.rs` | Locality lifecycle triggers in 0014 | `backend/src/georef_lifecycle_acceptance.rs` | No current run recorded | TEST_EXISTS / PARTIALLY_VERIFIED; CI_EXECUTION_VERIFIED: UNVERIFIED |
| SQL transaction/reconciliation | transaction and SQLx modules | Snapshot/catalog relational integrity | `backend/src/georef_transaction_acceptance.rs`, `georef_transaction_api_compatibility.rs` | No current run recorded | TEST_EXISTS / PARTIALLY_VERIFIED; CI_EXECUTION_VERIFIED: UNVERIFIED |
| Geographic schema/audit | migrations 0014–0016 | Direct migration guarantees | `geographic_directory_migrations.rs`, `clinic_directory_profile_audit_migrations.rs` | No current run recorded | MIGRATION_VERIFIED / TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| Public directory | `public_directory.rs`, `geographic_persistence.rs` | Profile/locality FKs and indexes | `public_directory_persistence.rs`, `http_public_directory.rs` | No current run recorded | SOURCE_VERIFIED / TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |

Test names identify intended coverage; they do not prove execution. No production deployment, scheduled refresh, monitoring, or current UAT acceptance is documented.

## Operational limitations and recovery

Acquisition is operator-controlled and the checked-in dataset is a prepared fixture. The repository does not establish periodic refresh, production import operations, deployment availability, monitoring, or complete public-directory acceptance. A checksum proves byte identity for the declared artifact, not freshness or authority.

To resume the audit, inspect the source and tests in the reading order above, compare claims with migrations 0014–0016 and API contracts, then obtain current quality/test execution and independent UAT evidence. Preserve snapshot immutability, forward-only activation, authorization boundaries, provenance bindings, and uncertain-transaction reconciliation behavior.

## Reproducible verification procedures

The procedures below are copied from repository scripts, package manifests, the
Compose file, and CI. They describe prerequisites and commands; this document
does not claim that they were executed during I4-C.

| Procedure | Working directory and command | Prerequisites / services | Expected result and evidence |
|---|---|---|---|
| Frontend geographic preparation | Repository root: `npm --prefix frontend run prepare:georef` | Node/npm; checked-in `backend/data/georef/{provinces.json,localities.json,manifest.json}` | Generates `frontend/public/generated/georef`; script reports snapshot/counts and fails on checksum/schema mismatch. `TEST_EXISTS`/source procedure only. |
| Frontend geographic tests | Repository root: `npm --prefix frontend run quality:test` | Node/npm and frontend dependencies; preparation runs first | Runs `prepare:georef` then `vitest run`, including georef catalog/preparation tests. No pass claim without observed output. |
| Frontend quality | Repository root: `npm --prefix frontend run quality:format`, `npm --prefix frontend run quality:lint`, `npm --prefix frontend run build` | Node/npm; build invokes georef preparation | Format/lint/build success is execution evidence only when observed. |
| Backend isolated migration/lib verification | Repository root, PowerShell: `.\\scripts\\t004-verify.ps1` | PowerShell, Docker, WSL2 Debian, Rust 1.88.0 via rustup, PostgreSQL container access, offline Cargo cache | `KNOWN FAILURE — NOT REPRODUCIBLE AS-IS`: the script omits required `T004_EXPECTED_SERVER_VERSION`; it cannot provide valid migration-test setup until a future authorized script correction. This is configuration failure, not a PostgreSQL defect. Do not aim it at the normal application database. |
| Backend quality service | Repository root: `docker compose --profile tools run --rm backend-quality test` | Docker Compose; `quality-database` service; `TEST_DATABASE_URL` is configured by `compose.yaml` | Runs `cargo test --all-targets --all-features`, but is not fully reproducible for the complete suite because Compose does not configure the T004 variables required by `geographic_directory_migrations.rs`. No pass claim is made. |
| Full documented quality gate | Repository root: `npm run quality:all` | Node/npm, Docker Compose, frontend dependencies, Rust quality image, quality database, network/cache for security tools | Runs frontend/backend format, lint, security, test, and coverage commands. This is not a geographic-only procedure. |
| CI backend harness | GitHub Actions workflow `.github/workflows/quality.yml` | Ubuntu runner, PostgreSQL `postgres:17.12-alpine`, Rust 1.88.0, Docker for `psql` helper | Sets `TEST_DATABASE_URL=postgres://bookflow:bookflow@127.0.0.1:5432/bookflow_test`, `T004_EXPECTED_PORT=5432`, marker, and `T004_EXPECTED_SERVER_VERSION=170012`; runs all backend targets and cleanup checks. Historical workflow definition, not current execution evidence. |

### PostgreSQL boundaries

Migration and public-directory integration tests read `TEST_DATABASE_URL`.
`geographic_directory_migrations.rs` additionally requires
`T004_EXPECTED_SERVER_VERSION`, `T004_EXPECTED_PORT`, and
`T004_EXPECTED_MARKER`; it verifies PostgreSQL `server_version_num` and marker
identity. CI uses a disposable `bookflow_test` service database on PostgreSQL
17.12. Compose’s quality profile uses a separate `quality-database` service;
the runtime application database is the `database` service and must not be used
for destructive migration tests. `scripts/t004-verify.ps1` creates and cleans a
dedicated harness through WSL2 and removes its environment variables in the
finally block. Docker/WSL connectivity and offline Cargo availability are
environment prerequisites, not product behavior.

### Failure interpretation

| Failure | Classification | Interpretation / next check |
|---|---|---|
| `TEST_DATABASE_URL` missing | Environment/setup failure | Configure a disposable PostgreSQL URL; not evidence of a product defect. |
| `T004_EXPECTED_SERVER_VERSION`, port, or marker missing | Environment/setup failure | The current local T004 script is known not reproducible as-is; do not treat rerunning it as a valid fix. Use the primary CI record when independently available, or await the authorized script correction. |
| PostgreSQL unreachable or port publishing failure | Infrastructure failure | Check Docker/WSL networking and service health; do not classify as assertion failure. |
| PostgreSQL version mismatch | Environment/setup failure | The migration harness expects PostgreSQL 17 server version `170012`; use the supported harness. |
| SQLx connection or migration failure after connection | Test/infrastructure boundary | Inspect logs and database state; distinguish setup failure from a reported assertion. |
| Offline Cargo dependency unavailable | Environment/setup failure | The script explicitly uses `cargo test --offline`; populate the approved cache or use CI. |
| Test timeout | Unclassified until logs inspected | Check database locks, concurrency setup, and process output before assigning defect status. |
| Cleanup failure or residual T004 database | Infrastructure/safety failure | Stop and inspect the disposable harness; do not reuse the runtime database. |
| Assertion failure after prerequisites pass | Actual test failure | Record the exact test and output; this is the only class that supports a behavioral failure claim. |

These procedures separate `TEST_EXISTS` from `TEST_COMPILED`, `TEST_EXECUTED`,
`TEST_PASSED`, and `CI_EXECUTION_VERIFIED`. The repository currently provides
historical CI documentation but no new execution record for this audit.

## Primary verification — GitHub Actions

The primary automated evidence source is `.github/workflows/quality.yml`, named
`Quality`. It triggers on pushes to `feat/**` and pull requests targeting
`main`/`development`. The frontend job uses Node 22, runs format, lint, build,
Vitest, coverage, and npm security checks. The backend job uses Rust 1.88.0,
PostgreSQL `postgres:17.12-alpine`, and runs `cargo fmt --check`, Clippy,
`cargo test --all-targets --all-features`, `cargo llvm-cov`, release build, and
separate audit/deny jobs. Its harness exports `TEST_DATABASE_URL`,
`T004_EXPECTED_PORT`, `T004_EXPECTED_MARKER`,
`T004_EXPECTED_SERVER_VERSION=170012`, and initialization state.

These are workflow configuration facts, not observed execution. No GitHub
Actions run URL, run ID, date, job log, or commit association was independently
available during this audit. Therefore current CI status is
`CI_EXECUTION_VERIFIED: UNVERIFIED`. A reviewer must open the repository Actions
history, select the `Quality` run, record the run URL/ID, branch, commit SHA,
date, job conclusions, and relevant log commands before assigning
`TEST_EXECUTED`, `TEST_PASSED`, or `CI_EXECUTION_VERIFIED`.

## Secondary verification — local Windows/WSL2 environment

The local path is diagnostic/reproduction evidence and is not equivalent to CI.
`scripts/t004-verify.ps1` requires PowerShell, Docker, WSL2 Debian, Rust 1.88.0
via rustup, PostgreSQL container access, and an offline Cargo cache. It sets
`TEST_DATABASE_URL`, `T004_EXPECTED_PORT`, and `T004_EXPECTED_MARKER`, then runs
the migration integration target serially and library tests with
`rustup run 1.88.0 cargo test --offline --locked`.

There is a documented discrepancy: `backend/tests/geographic_directory_migrations.rs`
also requires `T004_EXPECTED_SERVER_VERSION`, while
`scripts/t004-verify.ps1` does not set it. The GitHub workflow supplies
`T004_EXPECTED_SERVER_VERSION=170012`. Consequently the local script currently
fails at test setup before it can provide geographic migration evidence unless
that variable is supplied through an authorized future correction. This is an
environment-configuration failure, not a PostgreSQL assertion failure. The
script and tests were not modified here. The future implementation increment
must reconcile the script with the test’s required variable and independently
validate the procedure; do not invent a corrected command in documentation.

Use only the dedicated disposable database harness. Never run migration or
destructive integration tests against the normal BookFlow application database.

## Evidence vocabulary

`SOURCE_VERIFIED`, `MIGRATION_VERIFIED` (meaning that the SQL migration
definition was inspected and its constraints, invariants, and database
guarantees were identified; not that it was applied or that migration tests
passed), `TEST_EXISTS`, `TEST_COMPILED`,
`TEST_EXECUTED`, `TEST_PASSED`, `CI_EXECUTION_VERIFIED`, `UAT_VERIFIED`,
`HISTORICAL`, `PARTIALLY_VERIFIED`, `UNVERIFIED`, and `PLANNED` are distinct.
The current geographic records support source/migration inspection and test
existence. They do not establish current compilation, execution, passing
results, CI verification, or UAT acceptance.
