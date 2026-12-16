# M6 UAT findings and corrected candidate notes

## Persisted M6 UAT evidence

The read-only review was performed against the isolated `bookflow-m6-uat`
database only. Migrations 0001 through 0013 were applied. The environment
contains the two expected draft clinics, four active memberships (primary
Owner, Secretary, Professional, and secondary Owner), one active professional,
one active service, one professional-service association, ten persisted weekly
schedule intervals, one patient profile, and one confirmed appointment.

The sole active global administrator is `m6-admin`, UserId
`23ace1d4-bac7-4ab3-a751-4ad1325b5d57`. The persisted global audit grant has
operator `m6-uat-bootstrap`, actor type `operator`, previous state `null`,
resulting state `active`, and timestamp
`2026-12-16 16:42:07.431615+00`. No effective last-owner revoke was found;
the rejected operation therefore has no mutation audit row. Operational audit
history is stored in `clinic_operational_audit`; the review reconciled the
membership, professional, service, association, schedule, and account-linkage
events there without changing data.

This database evidence is distinct from the operator's visual browser evidence.
No credentials, tokens, or secrets are recorded here.

## BF-M6-072 / M6-D35 professional isolation

Professional-only membership now receives only:

- verified clinic context;
- the trusted own-professional schedule read; and
- a trusted own-professional services read.

General professional, service, association, staff, linkage, all-schedule, and
mutation permissions remain unavailable. Owner, Secretary, union-role,
global-administrator, inactive-membership, missing-linkage, and cross-clinic
behavior remain governed by the existing authorization boundary.

The new endpoint is:

```text
GET /api/v1/me/memberships/{clinic_id}/professional/services
```

The server resolves `(issuer, subject)` to the internal user, then resolves the
active clinic membership and persisted professional account link. The client
cannot provide a professional ID to widen this scope. Services are returned in
stable `(name,id)` order with the existing URL-encoded cursor convention.
The existing self-professional response also includes the persisted professional
name for the workspace.

## Frontend corrective findings

The operational workspace now resets navigation on user/clinic changes, labels
the selected clinic with its persisted name when known, exposes “Mis servicios”
and “Mi horario” only for a linked Professional, and presents the linked
professional name. The professional self-service view is read-only. Existing
Owner/Secretary management views and the role-union navigation remain intact.

The appointment list is refreshed after authenticated token readiness, without
an arbitrary timer. It exposes loading, empty, non-empty, and error/retry
states; malformed non-array responses are safe errors rather than empty lists,
and stale requests cannot restore a previous identity's data.

## M6.7-FIX.2 completion

| Finding | Status | Evidence / limitation |
| --- | --- | --- |
| BF-M6-070 | Resolved with automated evidence | New intervals are minute-aligned; `HH:mm` is normalized to backend precision, unchanged sub-second values are preserved, and non-minute precision is shown explicitly. Schedule component tests verify the minute-aligned PUT. |
| BF-M6-071 | Resolved with automated evidence | The integrated Provider/Workspace test performs a membership save, preserves Personal and clinic selection, refreshes authoritative memberships, and rejects stale state. Browser retest remains separate. |
| BF-M6-072 | Resolved with automated evidence | Clinic-locked own-professional hydration and professional-only service/schedule boundaries pass backend and frontend tests. |
| BF-M6-073 | Resolved with automated evidence | Token readiness, loading/empty/error/retry states, stale failure ordering, logout generation invalidation, and manual retry are covered. |
| BF-M6-074 | Partially resolved | Core operational headings, actions, statuses and messages are Spanish; remaining legacy labels in less-traveled management paths require browser retest. |
| BF-M6-075 | Resolved with automated evidence | Authorized clinic options are hydrated with persisted names and selection remains clinic-scoped. |
| BF-M6-076 | Pending browser retest | The duplicate operational logout control was removed; the application retains one authenticated logout control. Visual browser confirmation is still pending. |
| BF-M6-077 | Partially resolved | Membership, service lifecycle and linkage feedback are operation-specific and Spanish; remaining management-path browser confirmation is pending. |
| BF-M6-078 | Resolved with automated evidence | Protected Owner membership entries cannot open or submit the misleading editable form; automated component evidence covers the disabled management control. Browser retest remains separate. |
| BF-M6-079 | Deferred with rationale | Richer appointment presentation is deferred because it requires an API contract extension. Existing appointment visibility and automatic loading remain supported. |
| BF-M6-080 | Resolved with automated evidence | Successful professional creation clears the creation form and retains the persisted result through existing component tests. |

Read-only M6 UAT evidence still shows both clinics as `draft`, the four active
memberships, one professional, one service, one association, ten schedules,
and the existing confirmed appointment. No UAT mutation was performed during
the FIX.2 corrective verification; subsequent operator activity is reconciled
in the M6.7-E.1 section below.

## Local verification

Backend compilation passed with Rust 1.88.0, offline, locked dependencies.
The authorization unit target passed 44/44. Frontend verification passed:
103 tests across 10 files, TypeScript/Vite production build, ESLint, Prettier,
and npm audit with zero vulnerabilities. No M6 UAT container was rebuilt or
restarted for this corrective increment, and no M5 or historical environment
was modified.

Focused HTTP/persistence/migration tests passed 10/10 and the complete serial
backend regression passed 386/386: 150 library, 3 CLI, and 233 integration;
zero failed, ignored, or filtered. Remote CI and independent browser
acceptance remain separate evidence.

## Remaining findings and limits

BF-M6-068 remains the authoritative staff/linkage reconciliation finding.
BF-M6-016 and BF-M6-027 remain deferred pagination/query-duplication debt.
The accepted concurrency evidence retains its documented limitations: fixed
future fixture dates, incomplete assertions over every individual audit JSON
field, and no explicit bounded join timeout around final non-spawned assertions.

## M6.7-E.1 operator-reported browser regression

The operator reported satisfactory targeted browser regression after the
corrected redeployment. This is operator-reported acceptance, not independent
browser automation and not proof of backend authorization by screenshot.

| Case | Reported result |
| --- | --- |
| R01 | Owner navigation, persisted clinic names, and one authenticated logout control behaved as expected. |
| R02 | Schedule values displayed as `HH:mm`; minute-only editing succeeded and the original ten-interval schedule was restored. The temporary Friday removal was operator activity, not a production defect. |
| R03 | Membership changes did not reset navigation; Secretary permissions and the Professional linkage were restored. |
| R04 | Professional-only workspace exposed the linked professional's own services and schedule. |
| R05 | Secretary retained read-only schedule access and administrative navigation. |
| R06 | Appointments loaded automatically after authentication, including for the unpublished clinic, without manual refresh. |
| R07 | Secondary Owner staff isolation and clinic-name display behaved as expected. The operator explicitly confirmed clinic-selector exclusivity: only Clínica BookFlow M6 Secundaria appeared for `m6-owner-secondary`. |

The accidental Friday interval removal and restoration, plus the temporary
Secretary+Professional role union and restoration to Secretary-only, are
recorded as operator activity. They are reconciled below through persisted
state and audit records rather than treated as product defects.

## M6.7-E.1 persisted and audit reconciliation

The final read-only database state contains two Draft clinics, six identity
mappings for issuer `http://localhost:8183/realms/bookflow-local`, four active
memberships, one active `Dra. Ana García` professional, one active `Consulta
clínica general` service of 30 minutes and 2,500,000 cents, one association,
one account linkage, one patient profile, ten schedule intervals, and the
confirmed appointment `d30ef316-0987-4e78-8c04-ee95c2bf73d2` from
`2026-12-17 13:00:00+00` through `13:30:00+00`.

The final schedule is exactly Monday through Friday, 09:00–12:00 and
14:00–18:00, with Saturday and Sunday empty. All persisted times are
`HH:MM:SS.000000`; no sub-minute precision remains in the restored fixture.
The appointment still belongs to the primary clinic, patient
`7e55d6b5-abb4-4ada-8437-ad6aa12d3740`, professional
`fa95173b-3727-4ceb-bde0-9ab40332a62c`, and service
`2f930961-5145-4eda-ae5a-290fdce13e21`.

Global authority audit remains 7 records, including the single bootstrap grant
for `m6-admin`. Operational audit is now 34 records, up from the pre-regression
27. The additional records are three effective schedule replacements and four
membership changes. Their persisted previous/resulting states account for the
Saturday addition and removal, Friday interval replacement/removal/restoration,
and the temporary Secretary+Professional union followed by restoration to
Secretary-only. Audit totals are not inferred from UI click counts. No
appointment mutation or automatic account linkage was recorded.
