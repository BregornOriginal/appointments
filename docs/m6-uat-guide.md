# BookFlow M6 isolated UAT guide

This is a preparation guide for the M6 release candidate. It does not claim
that manual browser acceptance has been executed.

## Isolated environment

The M6 environment uses only the repository Compose files below:

```powershell
$env:BOOKFLOW_AUTH_SECRET = "set-a-local-value-of-at-least-32-bytes"
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat up --build -d
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat ps
```

The override uses frontend `http://localhost:8083`, Keycloak
`http://localhost:8183`, realm `bookflow-local`, and the dedicated volume
`bookflow_m6_uat_postgres_data`. Do not use `compose.m5-uat.yaml`,
`bookflow-m5-uat`, `bookflow_m5_uat_postgres_data`, or any `appointments-*`
project for this guide. Do not run the commands above until manual UAT is
authorized.

Health checks:

```powershell
Invoke-WebRequest http://localhost:8083/ -UseBasicParsing
Invoke-WebRequest http://localhost:8183/realms/bookflow-local/.well-known/openid-configuration -UseBasicParsing
docker compose -f compose.yaml -f compose.m6-uat.yaml -p bookflow-m6-uat exec database pg_isready -U bookflow -d bookflow
```

Before browser use, configure the imported `bookflow-web` client in
`bookflow-local` with Authorization Code + PKCE S256, redirect URI
`http://localhost:8083/*`, web origin `http://localhost:8083`, and Direct
Access Grants disabled. The M6 frontend must use issuer
`http://localhost:8183/realms/bookflow-local`.

## Identity and authority preparation

Create or import only fictional local acceptance identities in Keycloak. Set
their passwords through the supported Keycloak administration interface or
`kcadm.sh`; do not put passwords or tokens in this document. Each identity must
complete one normal browser login so the backend provisions its internal
`UserId`. Obtain that `UserId` from the application’s authoritative membership
or eligible-user response, never from email, username, or a Keycloak subject.

Use the existing `bookflow-admin` CLI for global authority. Build it with the
established WSL2 Debian/Rust 1.88.0 offline workflow, connect only to the M6
database container, and verify with `bookflow-admin list`. Do not grant global
authority through SQL or Keycloak roles.

## Manual acceptance cases

For every case capture the identity, clinic ID, professional/service IDs,
request/response status, visible result, and a screenshot or sanitized log.

1. **Startup and health.** Prerequisite: isolated project only. Start the
   stack and verify frontend, Keycloak discovery, backend health, database
   readiness, realm, and client redirect/origin configuration.
2. **Identity provisioning.** Create fictional identities, complete normal
   login/logout, and record the authoritative internal UserId returned by the
   application. Expected: no email or external subject is used as UserId.
3. **Global administrator and clinic preparation.** Grant only the intended
   operator through `bookflow-admin`; create or select a draft clinic and record
   its ID and timezone. Expected: CLI list shows the active administrator.
4. **Draft operational configuration.** As an Owner, open the draft clinic and
   confirm persisted Professionals, Services, Associations, Schedules, and
   Staff views. Expected: no fabricated metrics or cross-clinic records.
5. **Professional lifecycle.** Create, rename, deactivate, and reactivate a
   professional. Expected: persisted names/statuses and inactive records remain
   visible where management permits.
6. **Service lifecycle.** Create, update, deactivate, and reactivate a service,
   including zero price where applicable. Expected: integer duration/price and
   persisted response state.
7. **Professional-service associations.** Assign and remove valid same-clinic
   relationships. Expected: both directions refresh from the server; inactive
   new assignments are rejected while existing relationships remain removable.
8. **Weekly schedule.** Read and replace a schedule with local wall-clock
   intervals, including microseconds and an empty replacement. Expected:
   Monday–Sunday presentation, timezone label, explicit empty confirmation, and
   no appointment cancellation.
9. **Membership creation and roles.** As Owner, enter an already-provisioned
   internal UserId and create an active Secretary or Professional membership.
   Expected: exact `{status, roles}` replacement and no Owner-role control.
10. **Explicit account linkage.** As Owner, select an active same-clinic
    Professional membership and explicitly link its UserId. Expected: the
    linkage response is authoritative and a different existing account is never
    silently replaced.
11. **Secretary read-only access.** Log in as Secretary. Expected: staff list,
    professional/service/association/schedule reads are available as permitted;
    membership and linkage mutations are absent.
12. **Professional own schedule.** Link a Professional account, log in as that
    identity, and open Schedules. Expected: only trusted own-professional
    discovery is used, the view is read-only, and unrelated professional IDs are
    not requested.
13. **Membership-driven unlinking.** Remove Professional eligibility by
    deactivating the membership or removing the role. Expected: persisted
    linkage is removed atomically; the professional, services, schedules, and
    historical appointments remain.
14. **Eligibility restoration.** Reactivate or restore the Professional role.
    Expected: access eligibility returns only after authoritative refresh, but the
    previous account linkage is not recreated automatically.
15. **Publication and catalog.** Publish the configured clinic as permitted and
    inspect the public catalog anonymously. Expected: the published clinic and
    active resources are visible; draft clinics are not.
16. **Patient booking.** Log in as a provisioned patient and book a valid future
    slot. Expected: patient identity is derived from authentication, appointment
    is confirmed, and conflicts use the documented `409 appointment_conflict`.
17. **Existing appointment preservation.** Change association, schedule, or
    service operational state after an appointment exists. Expected: the
    appointment remains persisted; no cancellation or rescheduling is performed.
18. **Multi-clinic isolation.** Prepare two clinics and switch between them.
    Expected: lists, details, drafts, memberships, linkages, and schedules never
    cross the verified clinic boundary.
19. **Logout and identity switching.** While requests are pending, log out and
    sign in as another identity. Expected: old responses cannot restore private
    data, drafts, or mutation state.
20. **Platform regression.** As the global administrator, verify existing clinic
    publication and ownership administration. Expected: global authority and
    clinic operational authority remain separate capabilities.

## Completion record

M6.7-FIX.2 corrective acceptance is locally verified against disposable
PostgreSQL only. The live isolated environment remains at frontend
`http://localhost:8083`, Keycloak `http://localhost:8183`, realm
`bookflow-local`, with migrations 0001–0013. The corrected backend and
frontend were redeployed without recreating PostgreSQL or Keycloak. Both
clinics remain draft and the existing confirmed appointment was preserved.
Automated evidence is recorded in
[development-summary.md](development-summary.md); visual/manual acceptance must
remain independently recorded and is not inferred from automated tests.

Manual cases remain **pending** until an independent operator records evidence.
Use [development-summary.md](development-summary.md) for automated evidence and a
separate sanitized browser record for these cases. Do not record tokens,
passwords, private keys, or raw authorization headers.

## M6.7-E.1 operator record

The operator reported satisfactory outcomes for the targeted R01–R07 browser
regression. R02 included minute-only schedule editing followed by restoration
of the original schedule; the temporary Friday removal is operator activity,
not a production defect. R07 confirmed secondary-Owner staff isolation and
clinic-name display, and the operator explicitly confirmed clinic-selector
exclusivity: only Clínica BookFlow M6 Secundaria appeared for
`m6-owner-secondary`. See the consolidated evidence in
[development-summary.md](development-summary.md).
