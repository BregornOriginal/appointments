# BookFlow M6 release-candidate regression log

This log records automated local evidence from the M6.6-E increment and the
isolated M6.7-A deployment. It does not claim manual business acceptance or
remote CI.

## M6.7-A isolated deployment

The isolated project `bookflow-m6-uat` is running with frontend
`http://localhost:8083`, Keycloak `http://localhost:8183`, realm
`bookflow-local`, and dedicated volume `bookflow_m6_uat_postgres_data`.
PostgreSQL migrations 0001 through 0013 applied successfully. The live
Keycloak client uses Authorization Code + PKCE S256, redirect URI
`http://localhost:8083/*`, web origin `http://localhost:8083`, the
`bookflow-api` audience mapper, and Direct Access Grants disabled. Health and
smoke checks passed: frontend 200, CSS 200, public catalog 200, unauthenticated
protected request 401, backend health OK, and Keycloak discovery 200.

See [m6-uat-environment-record.md](m6-uat-environment-record.md) for the
container inventory and isolation evidence. Manual UAT cases remain pending;
no acceptance identities, clinic, or global administrator were created.

## M6.7-B identity preparation

The isolated Keycloak realm now contains the six requested fictional accounts:
`m6-admin`, `m6-owner`, `m6-secretary`, `m6-professional`, `m6-patient`, and
`m6-owner-secondary`. Each account was created once, is enabled, has no
required actions, and has no Keycloak realm roles. The existing `patient`
fixture remains present. Direct Access Grants remain disabled.

## M6.7-B.1 identity verification and bootstrap

The operator confirmed normal browser authentication for all six identities.
Read-only correlation by exact issuer plus Keycloak subject verified six
distinct internal UserIds, exactly one authoritative `user_auth_identities`
mapping per identity, and no duplicate provisioning. No correlation used
email or username database fields. All six users have zero clinic memberships
and zero patient profiles; no patient profile was created for this increment.

The inspected `bookflow-admin` CLI was built with Rust 1.88.0 in WSL2 Debian
using the offline locked cache. Against the M6 database hostname, the command
`grant --user-id 23ace1d4-bac7-4ab3-a751-4ad1325b5d57 --operator-id
m6-uat-bootstrap` returned `grant applied`; `list` then showed exactly one
active administrator with that UserId. The effective audit inventory contains
exactly one grant row: actor type `operator`, operator `m6-uat-bootstrap`,
target `23ace1d4-bac7-4ab3-a751-4ad1325b5d57`, previous state `null`, resulting
state active, timestamp `2026-12-16 16:42:07.431615+00`. The other five UAT
identities have no authority. No SQL authority write, Keycloak role, clinic,
membership, professional, service, schedule, account link, or appointment was
created.

See [m6-uat-identity-record.md](m6-uat-identity-record.md) for the complete
username-to-UserId mapping. Visual authentication acceptance is operator
evidence; persisted identity and authority verification is database/CLI
evidence. Clinic creation and operational UAT remain pending.

## Frontend

Executed from `frontend/`:

```text
npm run quality:format:write
npm run build
npm run quality:lint
npm run quality:format
npm run quality:security
npm run quality:test -- --reporter=dot
```

Result: 96 passed, 0 failed, 0 ignored, and 0 filtered across 10 test files.
The production build, TypeScript verification, ESLint, Prettier, and npm audit
also passed; npm audit reported zero vulnerabilities. React act diagnostics
remain enabled. Remaining warnings originate from asynchronous legacy test
interactions in `auth.test.tsx`, `operationalContext.test.tsx`,
`platformComponent.test.tsx`, and schedule component interactions in
`scheduleManagement.test.tsx`; no warning suppression or diagnostic disablement
was added.

## Backend

The accepted local command uses WSL2 Debian, Rust 1.88.0, the offline locked
Cargo cache, and a disposable PostgreSQL 17 database:

```text
export CARGO_TARGET_DIR=$HOME/.cache/cargo-target/bookflow
export TEST_DATABASE_URL=postgres://bookflow:bookflow@127.0.0.1:<disposable-port>/bookflow
cargo +1.88.0 fmt --all -- --check
cargo +1.88.0 check --offline --locked --all-targets --all-features
cargo +1.88.0 clippy --offline --locked --all-targets --all-features -- -D warnings
cargo +1.88.0 test --offline --locked --all-targets --all-features -- --list
cargo +1.88.0 test --offline --locked --all-targets --all-features -- --test-threads=1
```

Current result: 386 Rust tests passed, consisting of 150 library, 3 CLI, and
233 integration tests, with zero failures, ignored tests, or filtered tests.
The five established concurrency targets were executed against disposable
PostgreSQL 17 with `--test-threads=1`: 15 scenarios and 75 successful internal
iterations. Observed backend PIDs, waiter relationships, and scenario outcomes
were emitted by `--nocapture`.

The complete backend command used was the serial command above with
`--test-threads=1`. The existing GitHub Actions workflow
`.github/workflows/quality.yml` runs `cargo test --all-targets --all-features`
without an explicit test-thread setting, so remote CI remains independent
evidence and may exercise different parallel resource pressure. The workflow
also runs frontend coverage, `cargo llvm-cov`, `cargo-audit`, and Cargo Deny;
those were subsequently verified in the M6.7-E.2 run below.

## M6.7-FIX corrective candidate review

The read-only M6 UAT evidence is recorded in
[m6-uat-findings.md](m6-uat-findings.md). BF-M6-072/M6-D35 was implemented as
professional-only persisted isolation: general catalog, association, staff,
linkage, all-schedule, and mutation permissions are denied, while a trusted
`/api/v1/me/memberships/{clinic_id}/professional/services` endpoint exposes
only services associated with the server-resolved professional link. The
self-professional response exposes the persisted professional name for the
workspace. Frontend navigation now distinguishes general management from
linked-professional self-service, resets on identity/clinic changes, and
refreshes appointments after authentication. The M6 containers were left
running and were not rebuilt in this review increment.

## M6.7-FIX.2 corrective acceptance

The appointment request waits for authenticated token readiness instead of a
fixed delay; malformed responses produce a retryable safe error and stale
generations cannot restore prior identity data. Schedule editing uses Spanish
`HH:mm`, normalizes only minute-only edits, and preserves unedited sub-second
precision. Context refresh preserves a valid clinic and rehydrates linkage;
professional self-service uses a clinic-locked transaction and does not load
general collections.

The demonstrated backend defect was an invalid `professionals.name` reference
during own-professional hydration. The schema field is `display_name`; the
minimum correction uses `display_name AS name` with strict clinic and identity
validation. The focused HTTP test was RED at 500 and GREEN after the fix.
Focused results were 2 HTTP, 1 migration, and 7 persistence tests, all
passing. The complete serial backend regression passed 386/386; frontend
verification passed 103/103.

Read-only M6 UAT verification still shows both clinics draft, the same active
memberships/linkage, ten schedules, and confirmed appointment
`d30ef316-0987-4e78-8c04-ee95c2bf73d2`. No UAT data was mutated.

## M6.7-REDEPLOY corrected release candidate

The corrected working tree was deployed only to `bookflow-m6-uat` with:

```text
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat config --services
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat up -d --build --no-deps --force-recreate backend
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat up -d --build --no-deps --force-recreate frontend
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat ps
```

The new backend container is `a02e01918fae2fc79358a6408e404cd8af83c563c4b9c12fae62e147bfc4003d`, using image `sha256:cf1398d7ba695c82d4cb709d20006ecfc929d319acfeb6b5a9bf27d6be6d1a69`. The frontend was rebuilt from the corrected tree and serves `/assets/index-B2Z19Q40.css`. Database and Keycloak were not recreated.

Post-deployment checks passed: frontend and CSS 200, backend `/health` `{"status":"ok"}`, public catalog 200, protected `/api/v1/me` without credentials 401, PostgreSQL readiness, and Keycloak discovery 200 with issuer `http://localhost:8183/realms/bookflow-local`. The live client retains Authorization Code + PKCE S256, redirect `http://localhost:8083/*`, web origin `http://localhost:8083`, and Direct Access Grants disabled.

Read-only post-deployment state remains: two draft clinics, six identities, four memberships, one professional, one service, one association, one account link, ten schedule intervals, one patient profile, one confirmed appointment, one active global administrator, seven global-authority audit records, and 27 operational audit records at redeployment time. The appointment remains `d30ef316-0987-4e78-8c04-ee95c2bf73d2` at `2026-12-17 13:00–13:30 UTC`. All 13 migration rows and checksums were unchanged. No business or audit mutation was performed by redeployment.

The environment is left running for independent browser acceptance. Complete Spanish localization and browser acceptance remain unclaimed; richer appointment presentation (BF-M6-079) is explicitly deferred.

## Gates and limitations

`git diff --check` passed from the repository root. Coverage, Cargo Audit/Deny,
remote CI, and independent browser acceptance remain mandatory follow-up
evidence. BF-M6-016 and BF-M6-027 remain deferred pagination debt. No M5
environment or historical volume belongs in this log.

## M6.7-E.1 final UAT consolidation

The operator reported satisfactory targeted browser outcomes for R01–R07:
Owner navigation and single logout; minute-aligned schedule editing and
restoration; membership refresh with restored Secretary permissions and
Professional linkage; Professional-only services and schedule; Secretary
read-only schedule access; automatic appointment loading for an unpublished
clinic; and secondary-Owner staff isolation with persisted clinic names. The
the operator explicitly confirmed clinic-selector exclusivity: only Clínica
BookFlow M6 Secundaria appeared for `m6-owner-secondary`. These are operator-reported
results; screenshots are not treated as independent backend authorization
evidence.

The final read-only UAT state is two Draft clinics, six identities, four active
memberships, one active professional (`Dra. Ana García`), one active service
(`Consulta clínica general`, 30 minutes, 2,500,000 cents), one association,
one linkage, one patient profile, ten exact minute-aligned schedule intervals,
and the preserved confirmed appointment
`d30ef316-0987-4e78-8c04-ee95c2bf73d2` at 13:00–13:30 UTC on
2026-12-17. Global audit remains 7 records; operational audit is 34 records.
The increase from the pre-regression 27 is reconciled to three additional
schedule-replace records and four additional membership-change records. No appointment mutation or
automatic account linkage occurred.

Local final gates passed: backend 386/386 (150 library, 3 CLI, 233
integration), frontend 103/103 across 10 files, Rust format/check/Clippy with
warnings denied, executable inventory, TypeScript/Vite build, ESLint,
Prettier, npm audit with zero vulnerabilities, and `git diff --check`. The
backend run used Rust 1.88.0, offline locked dependencies, WSL2 Debian, and a
disposable PostgreSQL 17 container, which was removed afterward.

The workflow configuration confirms remote backend coverage via
`cargo llvm-cov`, frontend coverage, `cargo-audit`, and Cargo Deny advisories,
bans, licenses, and sources. No remote run was executed or claimed here.

## M6.7-E.2 remote CI acceptance

The exact pushed commit `452849aaf5ddd91f5608c640a422afc718d0846d` completed
GitHub Actions Quality run [49934668128](https://github.com/BregornOriginal/appointments/actions/runs/49934668128)
with overall conclusion `success`. The workflow head SHA matched the pushed
commit and every configured job passed: `backend-quality`,
`frontend-quality`, `cargo-audit`, `cargo-deny-advisories`,
`cargo-deny-bans`, `cargo-deny-licenses`, and `cargo-deny-sources`.

Remote backend coverage was 87.11% regions, 77.60% functions, and 90.15%
lines. Remote frontend coverage was 78.53% statements, 70.88% branches,
77.21% functions, and 81.96% lines. The backend regression, frontend
regression, backend release build, Cargo Audit, and all Cargo Deny checks
passed. The local executable inventory remains 386 Rust tests and 103
frontend tests; the remote job completed the corresponding regression steps
successfully, while its logs did not expose a separate aggregate count.
