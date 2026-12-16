# M6.7-B UAT identity record

Recorded 2026-12-16 for the isolated `bookflow-m6-uat` environment.

## Account preparation

The following fictional accounts were created in the isolated
`bookflow-local` realm through the Keycloak administrative API. All are enabled,
have no required actions, have no Keycloak realm roles, and use non-temporary
local passwords. The existing `patient` development fixture was preserved.

| Username | Intended purpose | Internal BookFlow UserId | Provisioning | Global administrator |
| --- | --- | --- | --- | --- |
| `m6-admin` | UAT global administrator operator | `23ace1d4-bac7-4ab3-a751-4ad1325b5d57` | verified: one issuer/subject mapping | active global administrator |
| `m6-owner` | UAT clinic owner | `1fa4e0a0-9b8a-4a8a-8e54-341de83e4251` | verified: one issuer/subject mapping | none |
| `m6-secretary` | UAT clinic secretary | `d9183bc5-d669-4200-974c-bc9f620c3da9` | verified: one issuer/subject mapping | none |
| `m6-professional` | UAT professional account | `a11cadfa-c01e-4399-a278-b74c337c0dea` | verified: one issuer/subject mapping | none |
| `m6-patient` | UAT patient | `7e55d6b5-abb4-4ada-8437-ad6aa12d3740` | verified: one issuer/subject mapping | none |
| `m6-owner-secondary` | UAT secondary owner | `6a2b8f4f-ae3a-480c-8690-62216c9039d2` | verified: one issuer/subject mapping | none |

No identity mappings, users, clinics, memberships, professionals, services,
schedules, account links, appointments, or authority records were inserted by
SQL. No BookFlow business role was assigned through Keycloak. Direct Access
Grants remain disabled.

## Operator handoff

The operator must complete one normal browser login and logout for each account
at [http://localhost:8083](http://localhost:8083), using the private credential
handoff supplied with this record. After each successful login, obtain the
authoritative internal UserId from the authenticated application response or
eligible-user/membership response. Do not use the Keycloak subject, username,
or email as the internal UserId.

Repeat provisioning once for each identity and verify that the same
`user_auth_identities` mapping and UserId are returned. The authoritative
issuer for all six mappings is
`http://localhost:8183/realms/bookflow-local`. Each mapping was matched by the
exact Keycloak subject and issuer; database email and username fields were not
used for correlation. Each internal UserId is distinct, each has exactly one
identity mapping, and repeated authentication did not create a second mapping.
All six users have zero clinic memberships and zero patient profiles; the M6
patient profile was intentionally not created.

## Global administrator bootstrap

The inspected CLI accepts `grant|revoke|list` and requires
`--user-id UUID --operator-id IDENTIFIER`. The successful isolated invocation
was:

```text
DATABASE_URL=postgres://bookflow:***@bookflow-m6-uat-database-1:5432/bookflow /tmp/bookflow-admin grant --user-id 23ace1d4-bac7-4ab3-a751-4ad1325b5d57 --operator-id m6-uat-bootstrap
```

The CLI returned `grant applied`, and `list` returned exactly one active
administrator: `23ace1d4-bac7-4ab3-a751-4ad1325b5d57`. The persisted audit row
has id `dbef4b6a-b91d-4762-b6bf-ec206a49990e`, actor type `operator`, operator
id `m6-uat-bootstrap`, operation `grant`, target `m6-admin`'s UserId,
`previous_state = null`, resulting active state, and timestamp
`2026-12-16 16:42:07.431615+00`.

The other five UAT identities have no global authority. There are no clinic
memberships, clinics, or clinic operational audit rows in the M6 database.
Visual browser authentication acceptance and persisted identity verification
are separate evidence: the former was confirmed by the operator, while the
latter is recorded above from PostgreSQL and the CLI.

Clinic creation and all operational UAT cases remain pending.

Passwords, tokens, and authorization headers are intentionally excluded from
this document.
