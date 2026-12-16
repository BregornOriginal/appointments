# BookFlow M6 Final Acceptance Report

## Scope and decision

M6 clinic, professional, service, association, schedule, staff, account-linkage,
authorization, audit, HTTP, frontend, and isolated-UAT deployment work is
present in the uncommitted working tree. The corrected M6 UAT environment is
running at [http://localhost:8083](http://localhost:8083), with Keycloak at
[http://localhost:8183](http://localhost:8183), realm `bookflow-local`, and
database volume `bookflow_m6_uat_postgres_data`.

Decision: M6 is ready for independent final milestone acceptance. Remote CI
passed for the exact published commit; independent browser evidence remains
operator-reported and is not inferred from screenshots.

## Automated evidence

- Backend: 386/386 passing — 150 library, 3 CLI, 233 integration; no failures,
  ignored tests, or filtered tests.
- Frontend: 103/103 passing across 10 files.
- Previous concurrency evidence: 15 executable scenarios and 75 internal
  iterations.
- Rust fmt, offline locked check, and Clippy with `-D warnings`: PASS.
- TypeScript/Vite build, ESLint, and Prettier: PASS.
- npm audit: 0 vulnerabilities.
- `git diff --check`: PASS.

The backend run used Rust 1.88.0, WSL2 Debian, the offline Cargo cache, and a
disposable PostgreSQL 17 container. The disposable container was removed.

## Operator-reported UAT

R01–R07 were reported satisfactory after redeployment: Owner navigation and
single logout; minute-only schedule editing and restoration; membership and
role refresh; Professional-only services/schedule; Secretary read-only access;
automatic appointment loading for an unpublished clinic; and secondary-Owner
staff isolation with clinic names. The operator explicitly confirmed
clinic-selector exclusivity: only Clínica BookFlow M6 Secundaria appeared for
`m6-owner-secondary`. These are operator reports, not
independent browser automation or screenshot-based authorization evidence.

The accidental Friday interval removal/restoration and temporary
Secretary+Professional role union/restoration are recorded as operator
activity, not production defects.

## Persisted-state verification

Read-only inspection of `bookflow-m6-uat` verifies two Draft clinics,
six authoritative issuer/subject identity mappings, one active global
administrator, four active memberships, active professional `Dra. Ana García`,
active service `Consulta clínica general` (30 minutes, 2,500,000 cents), one
professional-service association, one professional account linkage, one
patient profile, and ten schedule intervals.

The confirmed appointment is
`d30ef316-0987-4e78-8c04-ee95c2bf73d2`, from `2026-12-17 13:00` through
`13:30 UTC` (`10:00–10:30` Argentina local time). Its clinic, patient,
professional, service, status, and UTC instants were verified. The final
schedule is Monday–Friday 09:00–12:00 and 14:00–18:00, with weekends empty;
persisted times have six zero microseconds.

## Audit and authorization evidence

Global authority audit remains 7 records, including the single effective
`m6-uat-bootstrap` grant. Operational audit is 34 records, compared with 27
before browser regression. The seven additional records are three schedule
replacements and four membership changes, reconciled from actual previous and
resulting states to the reported schedule and role-union activity. No
appointment mutation or automatic account linkage was found.

Existing executable evidence covers Owner cross-clinic isolation,
Professional-only trusted self-services and schedule, denial of general
Professional collections, Secretary and explicit role-union behavior, global
administrator without clinic membership, patient without membership,
last-active-owner protection, and membership-driven account unlinking.
BF-M6-035, BF-M6-036, BF-M6-040, BF-M6-046, and BF-M6-053 retain documented
partial-coverage limitations where applicable.

## Remaining limitations and remote gates

- Incomplete Spanish localization and some generic/missing operation feedback.
- Richer appointment metadata is deferred (BF-M6-079).
- Professional name is missing from the general workspace header.
- Read-only schedule views still show editing instructions.
- BF-M5-060 React act warnings remain.
- BF-M6-016 and BF-M6-027 pagination debt remains.
- Concurrency tests retain fixed future dates, incomplete individual audit-field
  assertions, and no explicit bounded final join timeout.
- Clinic-selector exclusivity is confirmed by the operator; screenshots remain
  separate from backend authorization evidence.
- Remote CI run 49934668128 passed for commit
  `452849aaf5ddd91f5608c640a422afc718d0846d`.

Remote coverage from the run was backend regions 87.11%, functions 77.60%,
and lines 90.15%; frontend statements 78.53%, branches 70.88%, functions
77.21%, and lines 81.96%. Backend regression, frontend regression, backend
release build, Cargo Audit, and Cargo Deny advisories/bans/licenses/sources
all passed. No new security exception or policy weakening was introduced.
README and LICENSE were preserved.
