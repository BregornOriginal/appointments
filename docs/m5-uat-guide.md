# BookFlow M5 UAT guide

This guide is for the isolated local acceptance environment. The user completed
and accepted all twelve manual UAT scenarios and all six corrective checks.

## Environment

- Compose project: `bookflow-m5-uat`
- Frontend: <http://localhost:8082>
- Keycloak: <http://localhost:8181>
- Realm: `bookflow-local`
- Isolated database volume: `bookflow_m5_uat_postgres_data`
- Migrations applied: `1` through `8`
- Existing `appointments-*` services and `bookflow_m24_postgres_data` were left running and untouched.

The standard `8081/8180` ports were already occupied. The override in
`compose.m5-uat.yaml` therefore uses `8082/8181` while preserving the issuer,
back-channel discovery, and PKCE-only authentication policy.

## Local identities

All passwords are the fictional local-only value `local-only-password`.

| Purpose | Username | Keycloak user id | BookFlow UserId |
| --- | --- | --- | --- |
| Global administrator | `uat-admin` | `46878f4a-d73f-41db-9668-34d8a5e09a5f` | `0a4dcea9-64a3-466b-a81c-a14527b91606` |
| Patient | `uat-patient` | `59c088dc-ea60-435d-9143-bd6537a4f881` | `5a8c7e63-c799-472b-8f53-e78fe25b34f2` |
| First Owner candidate | `uat-owner-one` | `2523036a-beb5-4fbd-821b-e7347557614b` | `700c4fa8-2f2b-4f68-abad-d7f67531590f` |
| Second Owner candidate | `uat-owner-two` | `00ac26be-020c-44c4-b1fc-49d8b979931b` | `53891b29-38cc-4f38-b720-8e69592b9b8a` |

The authoritative mappings use issuer
`http://localhost:8181/realms/bookflow-local` and the exact Keycloak subjects
shown above. Do not use email addresses or Keycloak ids as BookFlow UserIds.
Eligible-user discovery exposes internal BookFlow UserIds only.

## Bootstrap and UAT sequence

The successful bootstrap was run from WSL2 Debian with Rust 1.88.0 and the
offline Cargo cache. It used the isolated database hostname and the existing
CLI; no SQL or Keycloak role was used:

```sh
wsl.exe -d Debian -- bash -lc "export CARGO_TARGET_DIR=/tmp/bookflow-target; cd /mnt/d/curso_Ingenieria_de_Software_con_IA_y_Coding_Agents/projects/appointments/backend && cargo build --offline --release --bin bookflow-admin"
docker exec bookflow-m5-uat-backend-1 sh -c 'DATABASE_URL=postgres://bookflow:bookflow@bookflow-m5-uat-database-1:5432/bookflow /tmp/bookflow-admin grant --user-id 0a4dcea9-64a3-466b-a81c-a14527b91606 --operator-id m5-uat-bootstrap'
# Output: grant applied
docker exec bookflow-m5-uat-backend-1 sh -c 'DATABASE_URL=postgres://bookflow:bookflow@bookflow-m5-uat-database-1:5432/bookflow /tmp/bookflow-admin list'
# Output: 0a4dcea9-64a3-466b-a81c-a14527b91606 Active
```

The runtime backend image does not contain `bookflow-admin`; the binary was
copied from the WSL2 build into the isolated backend container only. The other
three UserIds have no row in `global_administrators`.

Then perform these browser steps in order:

1. Anonymous access: confirm the administrative control is absent/rejected.
2. Log in as `uat-patient`: confirm ordinary patient access is rejected.
3. Log in as `uat-admin`: confirm administration is available.
4. Create a new draft clinic; do not pre-create it.
5. Attempt publication without an Owner; expect the frontend message `La clínica necesita un Owner activo para publicarse.` and the backend `409` contract.
6. Search eligible users. Confirm results contain internal UserIds only; assign `uat-owner-one`.
7. Publish the clinic and open `/api/v1/clinics/<slug>` anonymously or as the patient; confirm public catalog visibility.
8. Attempt to revoke the last Owner; expect the backend conflict and the frontend conflict message.
9. Assign `uat-owner-two`, then revoke `uat-owner-one`.
10. Unpublish the clinic and confirm it is excluded from the public catalog.
11. Log out, log in as each other identity, and confirm administration and ownership are isolated by identity.

Use the actual displayed clinic id, slug, UserIds, and backend response body in
the acceptance record. Do not treat this guide as evidence that UAT passed.

## Read-only persistence checks

Run these against the isolated database container. They do not modify data:

```sh
docker exec bookflow-m5-uat-database-1 psql -U bookflow -d bookflow -c \
  "select version from _sqlx_migrations order by version;"
docker exec bookflow-m5-uat-database-1 psql -U bookflow -d bookflow -c \
  "select user_id, status from global_administrators order by user_id;"
docker exec bookflow-m5-uat-database-1 psql -U bookflow -d bookflow -c \
  "select user_id, issuer, subject from user_auth_identities order by user_id;"
docker exec bookflow-m5-uat-database-1 psql -U bookflow -d bookflow -c \
  "select id, slug, publication_status from clinics order by created_at, id;"
docker exec bookflow-m5-uat-database-1 psql -U bookflow -d bookflow -c \
  "select clinic_id, user_id, status from clinic_memberships where status='active' order by clinic_id, user_id;"
docker exec bookflow-m5-uat-database-1 psql -U bookflow -d bookflow -c \
  "select clinic_id, user_id, role from clinic_membership_roles order by clinic_id, user_id, role;"
docker exec bookflow-m5-uat-database-1 psql -U bookflow -d bookflow -c \
  "select actor_type, operator_id, actor_user_id, operation_type, target_user_id, target_clinic_id, previous_state, resulting_state, created_at from global_authority_audit order by created_at;"
```

For global authority, the expected row is `operation_type='grant'`,
`actor_type='operator'`, `operator_id='m5-uat-bootstrap'`, the administrator's
target UserId, `previous_state = null`, and a resulting active state. Rejected
or idempotent operations do not create mutation audit rows; verify their
outcome through the CLI response and persisted authority state instead.

## Styling verification

The production build imports `src/styles.css` from `src/main.tsx`. The generated
`index.html` links the generated CSS asset, and Nginx serves it with `200 OK`
and `Content-Type: text/css` at the M5 frontend URL. No stylesheet import,
build, or static asset defect was reproduced; the apparent unstyled screenshot
was caused by administrative components having almost no visual selectors,
despite the CSS asset being delivered correctly. The corrective increment adds
semantic component classes and restores the existing lightweight CSS convention
without a framework or dependency. Refreshing the M5 frontend after the current
image is running loads the generated stylesheet. Visual acceptance was confirmed
by the user's browser screenshot and reported reacceptance. This document does
not claim independent browser automation by the agent, and validation-message
acceptance for BF-M5-056 is based on the user's report plus automated component
coverage, not an independent browser observation.

## Corrective increment behavior

- Navigation remains labeled `Administración`; the administrative heading is
  `Gestión de clínicas`.
- Clinic creation keeps entered values after rejection. A `400 invalid_request`
  explains that name, slug, and an IANA timezone should be reviewed and gives
  `America/Argentina/Buenos_Aires` as an example. A `409` identifies the slug
  conflict. The backend remains authoritative.
- After confirmed publication or unpublication, the app requests the public
  clinic catalog again without reloading the browser. A successful unpublication
  removes the clinic and clears dependent detail, professional, service, and
  availability selection. Cancelled or rejected mutations do not refresh it.
- A catalog refresh failure is reported separately as `No se pudo actualizar el
  catálogo público.` and does not claim that the administrative mutation failed.

## Final persistence snapshot

The accepted UAT clinic is `Clínica BookFlow UAT`, slug
`bookflow-uat-clinic`, ClinicId `32e4659f-d184-45a4-ac32-af9d929a55c9`, timezone
`America/Argentina/Buenos_Aires`, and final status `draft`.

The final membership state is:

- `700c4fa8-2f2b-4f68-abad-d7f67531590f`: inactive, no roles.
- `53891b29-38cc-4f38-b720-8e69592b9b8a`: active, `owner` role.

The audit inventory contains exactly nine effective operations: one global
authority grant, one clinic creation, two effective Owner assignments, one
effective Owner revocation, two effective publications, and two effective
unpublications. Rejected and idempotent operations do not appear as mutation
audit rows.

The final automated regression is 283 Rust tests and 55 frontend tests. The
Rust total includes 114 library tests, 3 CLI tests, no main-binary tests, and
the integration suites listed in the M5 specification. Manual UAT and six
corrective reacceptance checks were accepted by the user; automated regression
results are reported separately.
