# M6.7-A isolated UAT environment record

Recorded 2026-12-15 from the local release-candidate worktree.

## Scope and provenance

- Compose project: `bookflow-m6-uat`.
- Branch: `feat/bookflow-rust-foundation`.
- Baseline HEAD at deployment: `a8987c61ec6fe247f1824031aec4c5051cfac8f4`.
- Worktree contained the accepted, uncommitted M6 implementation changes; no
  commit or push was performed.
- Docker Engine: 29.10.1.
- Docker Compose: v5.8.1; `!override` validation passed.
- Startup command:

  ```powershell
  docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat up --build -d
  ```

The M6-specific realm import is
`infra/keycloak/realm-bookflow-m6-uat.json`. It keeps the local development
realm conventions and the existing fictional `patient` fixture; no M6 UAT
identities were created and no administrator authority was granted.

## Running services

| Service | Container | State | Published boundary |
| --- | --- | --- | --- |
| database | `bookflow-m6-uat-database-1` | healthy | internal PostgreSQL 5432 |
| keycloak | `bookflow-m6-uat-keycloak-1` | healthy | `127.0.0.1:8183 -> 8080` |
| backend | `bookflow-m6-uat-backend-1` | healthy | internal HTTP 8080 |
| frontend | `bookflow-m6-uat-frontend-1` | running | `127.0.0.1:8083 -> 8080` |

Operator URLs are [frontend](http://localhost:8083) and
[Keycloak](http://localhost:8183), realm `bookflow-local`.

The database is mounted at `bookflow_m6_uat_postgres_data`, labelled by Docker
Compose project `bookflow-m6-uat`. It is distinct from
`bookflow_m5_uat_postgres_data` and `bookflow_m24_postgres_data`.

## Database and migrations

PostgreSQL reported ready and the backend `/health` route returned
`{"status":"ok"}`. The SQLx metadata contains successful entries for all 13
migrations, 0001 through 0013, with no failed entries. The deployed schema
includes professional account links, professional schedules, and the
professional-service/audit tables. The schedule checks include start-before-end,
day-of-week, no-24-hour values, and the no-overlap constraint.

No business fixtures were inserted through SQL.

## Keycloak

The live discovery document returned issuer
`http://localhost:8183/realms/bookflow-local`. The live `bookflow-web` client
was verified with:

- Authorization Code flow enabled.
- PKCE challenge method `S256`.
- Redirect URI `http://localhost:8083/*`.
- Web origin `http://localhost:8083`.
- Direct Access Grants disabled.
- Public client enabled.
- `bookflow-api` audience mapper present.

The authorization endpoint accepted a valid PKCE-shaped request and returned
the Keycloak login page. No tokens, passwords, or authorization headers are
recorded here.

## Smoke checks

- Frontend `/`: HTTP 200, `text/html`.
- Frontend CSS asset: HTTP 200, `text/css`.
- Public catalog `/api/v1/clinics`: HTTP 200, `application/json`.
- Protected `/api/v1/me` without credentials: HTTP 401, `application/json`.
- Keycloak discovery: HTTP 200, `application/json`.
- PostgreSQL readiness: accepting connections.
- Backend startup logs: no migration or persistent startup errors observed.

Checks used IPv4 loopback where the host PowerShell HTTP client attempted the
IPv6 localhost route first; the documented browser URLs remain `localhost`.
No manual business acceptance was performed.

## Environment protection

The pre- and post-deployment Docker inventories showed the M5 containers
unchanged and stopped, with `bookflow_m5_uat_postgres_data` retaining its
`bookflow-m5-uat` Compose label. The historical `appointments-*` containers and
`bookflow_m24_postgres_data` were not started, stopped, recreated, or removed.
No Docker prune or volume deletion was executed.

## M6.7-REDEPLOY corrected release candidate

On 2026-12-16 the effective Compose configuration was validated and only the
backend and frontend were rebuilt and recreated:

```text
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat config --services
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat up -d --build --no-deps --force-recreate backend
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat up -d --build --no-deps --force-recreate frontend
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat ps
```

The new backend container is
`a02e01918fae2fc79358a6408e404cd8af83c563c4b9c12fae62e147bfc4003d`, using
image `sha256:cf1398d7ba695c82d4cb709d20006ecfc929d319acfeb6b5a9bf27d6be6d1a69`.
The frontend was rebuilt from the corrected tree and serves
`/assets/index-B2Z19Q40.css` with HTTP 200 and `text/css`. Database and
Keycloak were preserved in their original containers and remain healthy.

Post-deployment verification passed: frontend 200; CSS 200; backend internal
`/health` returned `{"status":"ok"}`; PostgreSQL readiness accepted; public
catalog 200; protected `/api/v1/me` without credentials 401; Keycloak discovery
200 with issuer `http://localhost:8183/realms/bookflow-local`; and the existing
Authorization Code + PKCE S256 client configuration remains in force with
redirect `http://localhost:8083/*`, web origin `http://localhost:8083`, and
Direct Access Grants disabled.

The read-only pre/post comparison found no fixture or audit mutation. Both
clinics remain Draft; six identity mappings, four active memberships, one
professional, one active service, one association, one account link, ten
schedule intervals, one patient profile, one active global administrator,
seven global-authority audit rows, 27 operational audit rows, and the existing
confirmed appointment `d30ef316-0987-4e78-8c04-ee95c2bf73d2` remain present.
Migration history remains exactly 0001–0013 with unchanged checksums.

The corrected environment is left running for independent browser acceptance.
No manual business mutation was performed. Complete Spanish localization,
browser acceptance, remote CI, coverage, and dependency-security reports
remain outside this deployment evidence.

## M6.7-E.1 final read-only verification

After the operator-reported browser regression, the running database was
inspected without writes. The final state remains two Draft clinics, six
identities, one active global administrator, four active memberships, one
active professional (`Dra. Ana García`), one active service (`Consulta clínica
general`, 30 minutes, 2,500,000 cents), one association, one linkage, one
patient profile, ten schedule intervals, and the confirmed appointment
`d30ef316-0987-4e78-8c04-ee95c2bf73d2` at 13:00–13:30 UTC.

The pre-regression global audit count of 7 is unchanged. Operational audit is
now 34, up from 27, and was reconciled to three additional schedule replacements
and four additional membership changes representing the reported Saturday/Friday schedule
activity and temporary Secretary+Professional role union. Previous and
resulting JSON states were inspected; no appointment mutation or automatic
account linkage occurred. The restored schedule has exactly ten intervals,
Monday through Friday 09:00–12:00 and 14:00–18:00, with six-digit zero
microseconds.

This record distinguishes persisted evidence from operator-reported visual
acceptance. The operator explicitly confirmed clinic-selector exclusivity for
`m6-owner-secondary`; only Clínica BookFlow M6 Secundaria appeared.
Remote CI, coverage, Cargo Audit/Deny execution, and remaining browser
acceptance evidence are not claimed here. The M6 stack remains running; no M5
or historical environment was modified.
