# BookFlow — M5.1 Global Administration Specification

Status: binding M5.1 implementation baseline. Documentation only; no M5 production behavior is implemented.

The product owner approved M5-D01 through M5-D06 below. They are normative business decisions, not unresolved proposals.

## 1. Baseline and existing architecture

M4 is binding. Authentication validates a bearer JWT and maps external issuer/subject through `IdentityRepository` to an internal `UserId`; clients cannot choose the trusted actor. Keycloak roles are provider data, not local authorization. `Clinic` validates slug, IANA timezone, publication status, and immutable `created_at`. Memberships are scoped to `(ClinicId, UserId)`, use only `Owner`, `Secretary`, and `Professional`, and have `Active`/`Inactive` status. Inactive memberships have no operational roles. Patients and appointments are independent of clinic membership.

M4 persistence uses migrations `0001`–`0006`, PostgreSQL repositories, `READ COMMITTED`, and a clinic-row `FOR UPDATE` lock before guarded membership invariant reads. The last-active-owner invariant is enforced in that transaction; membership deletion is not an application capability. M5.2.1 adds the global-authority aggregate, migration, and persistence foundation only; operator commands, audit persistence, HTTP, publication, and booking changes remain later increments.

## 2. Objectives and scope

Define a narrow platform-administration boundary for clinic catalog administration and explicit ownership recovery, reusing the existing Clinic and ClinicMembership aggregates and transaction protocol. Specify authority, bootstrap, permissions, lifecycle, ownership, persistence, locking, audit, application/API contracts, threats, tests, ADRs, decisions, and implementation order.

## 3. Non-goals

No production code, migration, route, frontend CRUD, authentication provider, Keycloak change, generalized RBAC, automatic first-user elevation, patient/appointment/calendar administration, ordinary non-owner membership management, physical membership deletion, automatic booking cancellation, or automatic retry. M5.2 is not started.

## 4. Global authority domain model

**M5-ADR-001 [Proposed] — Separate platform authority.** Persist a minimal platform record `(user_id, status, created_at, revoked_at)` with `status ∈ {active, inactive}` and a foreign key to the internal user. `UserId` is the only subject key; email and external identity values are not authority keys.

At most one record exists per user; only `active` authorizes; inactive records remain history; clinic roles never imply platform authority; platform authority never implies clinic membership; PatientProfile is irrelevant; and there is no wildcard permission. Every request resolves `UserId` from validated identity and reads local authority fresh. Realm roles, request fields, cached grants, and caller-supplied role claims are ignored.

## 5. Administrative permission matrix

| Operation | Proposed permission | Global administrator | Clinic roles |
|---|---|---:|---:|
| List/read all clinics | `AdminListClinics` / `AdminReadClinic` | Yes | No implicit access |
| Create a clinic | `AdminCreateClinic` | Yes | No |
| Publish/unpublish | `AdminPublishClinic` | Yes | No |
| Assign/revoke Owner | `AdminAssignOwner` / `AdminRevokeOwner` | Yes | No |
| Recover ownerless clinic | `AdminRecoverOwnerlessClinic` | Yes | No |
| Read patients, appointments, calendars | Not granted | No | No implicit access |
| Manage ordinary non-owner memberships | Not granted in M5.1 | No | Existing M4 rules unchanged |

Permissions are explicit, not an unconditional wildcard. Additional administrator grants are operator-managed under approved M5-D01; they are not clinic-role operations.

## 6. Bootstrap and authority lifecycle

**M5-ADR-002 [Proposed] — Operator-selected bootstrap.** An operator-executed command accepts an existing internal `UserId`, verifies that the user and linked verified identity exist, then inserts the first active authority. It never accepts email, JWT claims, first-user heuristics, or a public request. Missing/unlinked users fail without a write. Repeated execution for the same active user is idempotent. A singleton/bootstrap lock plus unique key makes concurrent first provisioning safe; operator identity and reason belong in security logs, not credentials/tokens.

Revocation sets `inactive` and retains history; it is not physical deletion. Additional grants for different eligible users are permitted through the operator command. Protected mutations re-read authority after their transaction lock, so a committed revocation denies a subsequent fresh read.

## 7. Clinic lifecycle

**M5-ADR-003 [Proposed] — Explicit lifecycle.** Only an active Global Administrator creates a clinic, initially `Draft`. Existing slug uniqueness, IANA timezone validation, database-generated immutable `created_at`, and public catalog behavior remain binding. Publication is `Draft → Published` and requires at least one active Owner. Unpublication is `Published → Draft`. Historical published ownerless clinics are preserved; migration never auto-unpublishes them.

Valid idempotent transitions are Draft→Draft and Published→Published; invalid transitions return typed validation/business conflicts. Unpublishing never cancels, deletes, edits, or reassigns existing appointments. Approved M5-D02 requires Draft booking rejection; the atomic enforcement is deferred to M5.3.2.

## 8. Ownership administration

Ownership is a platform operation, never an ordinary clinic-Owner operation, and never physically deletes memberships.

- Initial assignment creates an active Owner membership for an existing user, or explicitly adds Owner to an existing active membership.
- An inactive membership is reactivated only under the approved explicit policy; no silent elevation occurs.
- Additional assignment is idempotent and preserves other valid roles.
- Revocation removes only Owner; remaining roles survive, and no remaining role makes the membership inactive under existing rules.
- Revoking the last active Owner of a managed clinic is rejected by the existing invariant.
- Recovery is an explicit assignment for a historical ownerless clinic; provenance never grants ownership.

Nonexistent users fail without mutation. Repeated assignment/revocation is idempotent. Existing M4 guarded membership rules and last-owner protection remain authoritative.

## 9. Persistence model

**M5-ADR-004 [Proposed].** Add a reviewed authority migration only in a later implementation increment, with a table equivalent to `global_administrators(user_id PK, status, created_at, revoked_at)` and appropriate retained-history foreign keys. Do not alter appointments, patients, professionals, services, or Keycloak tables. Use shared transaction-aware helpers: no pool reads, unrestricted writes, or stale grants inside protected transactions.

## 10. Transaction and lock protocol

Every protected mutation begins `READ COMMITTED`, locks the authority/bootstrap resource, reads fresh active authority, locks the clinic row using the existing M4 `FOR UPDATE` protocol, reads fresh clinic and membership state, validates the explicit permission and domain transition, persists business state and audit atomically, then commits or rolls back.

Lock order is authority resource, clinic row, membership rows; multi-clinic operations lock clinic IDs in sorted order. Helpers must be transaction-aware and must not reacquire the same clinic lock through a pool repository. Deadlock/serialization failures map to typed `ConcurrencyConflict`; no automatic retry. Concurrent owner/publication changes serialize on the clinic row. Revocation is effective for operations whose fresh authority read occurs after its commit. Bootstrap uniqueness plus the singleton lock yields one first administrator.

## 11. Administrative auditing

**M5-ADR-005 [Accepted for later M5 implementation].** Persist successful privileged mutations atomically with actor `UserId`, operation type, target clinic/user IDs when applicable, compact previous/resulting state, database timestamp, and an optional safe correlation ID. Never store tokens, credentials, patient data, or unnecessary personal information. Rejected attempts belong to operational security logs, not successful business audit rows. No automatic deletion or retention expiry is introduced; audit persistence is not implemented in M5.2.1.

## 12. Application use cases

Candidate trusted-actor contracts:

```text
list_admin_clinics(actor, filter) -> Result<Vec<AdminClinicView>, AdminError>
read_admin_clinic(actor, clinic_id) -> Result<AdminClinicView, AdminError>
create_clinic(actor, CreateClinicCommand) -> Result<ClinicView, AdminError>
publish_clinic(actor, clinic_id) -> Result<ClinicView, AdminError>
unpublish_clinic(actor, clinic_id) -> Result<ClinicView, AdminError>
assign_owner(actor, clinic_id, target_user_id) -> Result<MembershipView, AdminError>
revoke_owner(actor, clinic_id, target_user_id) -> Result<MembershipView, AdminError>
recover_ownerless_clinic(actor, clinic_id, target_user_id) -> Result<MembershipView, AdminError>
```

Dependencies: identity resolution, fresh authority repository, existing clinic/membership repositories, transaction-aware guarded mutation, and audit port. Typed errors: `Unauthenticated`, `UnlinkedIdentity`, `Forbidden`, `NotFound`, `Validation`, `BusinessConflict`, `ConcurrencyConflict`, `PersistenceFailure`. No implicit escalation or retry.

## 13. Proposed HTTP contracts

Candidate namespace `/api/v1/admin` (not implemented):

| Method/path | Use case |
|---|---|
| `GET /api/v1/admin/clinics` | List clinics |
| `GET /api/v1/admin/clinics/{clinic_id}` | Read administrative clinic |
| `POST /api/v1/admin/clinics` | Create Draft clinic |
| `POST /api/v1/admin/clinics/{clinic_id}/publish` | Publish |
| `POST /api/v1/admin/clinics/{clinic_id}/unpublish` | Unpublish |
| `PUT /api/v1/admin/clinics/{clinic_id}/owners/{user_id}` | Assign Owner |
| `DELETE /api/v1/admin/clinics/{clinic_id}/owners/{user_id}` | Revoke Owner |
| `POST /api/v1/admin/clinics/{clinic_id}/owner-recovery` | Recover ownerless clinic |

Identity mapping precedes authority enforcement. Proposed responses: `401` unauthenticated, `403` unlinked/non-admin, `404` invisible target, `400` validation, `409` business/concurrency conflict, `500 internal_error`. Actor fields, role claims, and permission claims are rejected or ignored according to the approved contract. M4 HTTP contracts remain unchanged.

## 14. Security threat analysis

| Threat | Control |
|---|---|
| First-user escalation | Operator-selected internal `UserId` |
| Forged claims/realm-role confusion | Validated identity plus local authority only |
| Cross-clinic mutation | Clinic-scoped authorization and row lock |
| Stale grant after revocation | Fresh authority read in transaction |
| Last-owner loss | Existing locked invariant |
| Duplicate bootstrap | Unique key and deterministic lock |
| Audit leakage | Minimal state; no tokens/patients |
| Enumeration | Uniform safe not-found policy |
| Deadlock | Deterministic locks and typed conflict |

## 15. Acceptance criteria

Named scenarios and exact assertions: `bootstrap_existing_linked_user` creates one active row for the selected user; nonexistent/unlinked bootstrap leaves state unchanged; repeated/concurrent bootstrap yields one row; non-admin/inactive admin and forged claims receive `403` with no mutation; clinic roles and platform authority remain separate; valid creation stores Draft, unique slug, valid timezone, immutable timestamp; invalid creation and slug conflict leave no partial row; publication without Owner and invalid transitions leave status unchanged; publish/unpublish changes only clinic status; initial/additional/repeated Owner operations produce the requested membership idempotently; inactive/nonexistent targets follow explicit policy or fail without mutation; last-owner revocation conflicts with one Owner remaining; other roles survive Owner revocation; ownerless recovery adds only the explicitly named Owner; cross-clinic access changes nothing; failed transactions leave business and audit state unchanged; successful mutations have exactly one audit row; concurrent revocation/ownership/publication obey fresh reads and locks; all M4 patient, appointment, identity, clinic, and membership regressions pass.

## 16. Test strategy

Domain unit tests cover authority status, permissions, clinic transitions, owner commands, idempotency, and errors. Application unit tests cover identity-derived actors and safe mappings. PostgreSQL integration tests cover schema, uniqueness, timestamps, publication prerequisites, atomic rollback, and audit. Concurrent PostgreSQL tests use synchronized real transactions for bootstrap, revocation, ownership, and publication contention. HTTP request-level tests cover auth, forged fields, statuses, bodies, and M4 regression. HTTP/PostgreSQL integration tests use the real Axum router. Frontend acceptance is out of scope until a separately approved UI increment; no screens are added here.

## 17. ADR status

Accepted for M5.2.1: separate local platform authority; operator-managed lifecycle; persistent authority records; persistent singleton coordination resource; deterministic lock order; `READ COMMITTED`; and typed concurrency errors. M5-ADR-001 through M5-ADR-006 are accepted technical decisions for this increment. BF-M5-011 remains a documentation issue to resolve before M5.3.3. No HTTP scope is added.

## 18. Unresolved business decisions

No additional business decisions are required for M5.2.1. BF-M5-011 and later implementation details remain outside this increment; they must not change M5-D01 through M5-D06.

## 19. Implementation sequence

1. Approve business decisions and ADRs.
2. Add domain/application contracts and typed errors.
3. Add reviewed authority/audit migrations with isolated tests.
4. Implement and race-test the operator bootstrap.
5. Implement transaction-aware services using existing clinic locks/helpers.
6. Add lifecycle/ownership/concurrency tests.
7. Add only approved `/api/v1/admin` routes.
8. Run backend, PostgreSQL, HTTP regression, and approved frontend checks.

## 20. Approved business decisions

**M5-D01 [APPROVED] — Global administrator lifecycle.** Multiple administrators are permitted. Initial provisioning, additional grants, and revocation use only an authorized operator command. There is no public bootstrap endpoint, web-based privilege management, or automatic elevation. The last active administrator cannot be revoked.

**M5-D02 [APPROVED] — Clinic publication.** New clinics start Draft. Draft clinics cannot accept new appointments. Published clinics retain existing booking rules. Unpublishing preserves existing appointments and never cancels or deletes them. Publication requires an active Owner.

**M5-D03 [APPROVED] — Historical ownerless clinics.** Existing published ownerless clinics remain published and unchanged. Recovery is explicit. New Draft-to-Published transitions require an active Owner.

**M5-D04 [APPROVED] — Ownership lifecycle.** Owner assignment preserves active Secretary/Professional roles. Assigning Owner to an inactive membership explicitly reactivates it with Owner, without restoring historical roles. Owner removal preserves remaining roles; with none remaining, membership becomes inactive. Equivalent operations are idempotent. The last active Owner cannot be removed. Clinic Owners cannot manage ownership.

**M5-D05 [APPROVED] — Administrative audit.** Persistent audit is included in M5. Effective privileged changes and audit rows are atomic. No automatic deletion/expiry is introduced. Idempotent no-op operations create no mutation audit row. Audit contains no credentials, tokens, or patient information.

**M5-D06 [APPROVED] — Least privilege.** Global authority is separate from ClinicMembership and is not a ClinicRole. It grants no implicit patient, appointment, calendar, or all-Owner access. Organizational operations still require clinic membership and explicit permission.

## 21. Normative ownership transition table

| Current state | Operation | Result | Audit/error |
|---|---|---|---|
| No membership | Assign Owner | Active Owner membership | Mutation audit |
| Active Secretary | Assign Owner | Active Owner + Secretary | Mutation audit |
| Active Professional | Assign Owner | Active Owner + Professional | Mutation audit |
| Active multi-role non-owner | Assign Owner | Active Owner plus existing roles | Mutation audit |
| Inactive membership | Assign Owner | Active Owner only; historical roles not restored | Mutation audit |
| Active Owner | Assign Owner | No state change | Safe no-op; no audit |
| Owner plus remaining roles | Revoke Owner | Active membership with remaining roles | Mutation audit |
| Owner only | Revoke Owner | Inactive only when not the last active Owner | Mutation audit |
| Last active Owner | Revoke Owner | Rejected; state unchanged | `last_active_owner`; no audit |
| Absent target user | Assign Owner | Rejected; state unchanged | `user_not_found`; no audit |
| Registered user without linked identity | Assign Owner | Rejected; state unchanged | `user_not_linked`; no audit |
| Any state without Owner | Revoke Owner | Safe no-op | No audit |

An absent role is distinct from an absent membership. Existing membership status and remaining roles are evaluated separately. Legacy provenance never restores roles automatically.

## 22. BF-M5-001/BF-M5-002 — Administrative authority coordination

**M5-ADR-006 [Accepted technical decision].** Use a dedicated persistent singleton coordination row that exists before any administrator is provisioned. Bootstrap, grants, revocation, listing, and platform mutations use one protocol: `READ COMMITTED`, lock the coordination row, re-read authority, then continue. Lock order is: (1) platform coordination row, (2) clinic row, (3) membership/other records. M4 organizational operations never acquire the platform lock after a clinic lock. Multi-clinic operations lock clinic IDs in sorted order. No nested transaction or pool helper may reacquire a held clinic lock.

The last-active-administrator invariant is checked after locking and before commit. This serializes platform administrative mutations, trading throughput for fresh authorization; clinic-local work remains concurrent after the shared check. Deadlock/serialization failures are typed `ConcurrencyConflict` with no automatic retry. M4 clinic-row locking remains binding.

## 23. Operator command contracts

The operator is a deployment-level trusted principal with protected command access. Operator identity is attributed by a deployment-provided operator identifier and correlation ID, not an invented application `UserId`; free-text names are not cryptographically verified identities. Deployment access controls, secret handling, and command-log protection are prerequisites.

```text
grant-global-admin --user-id <internal-uuid> [--reason <text>]
revoke-global-admin --user-id <internal-uuid> [--reason <text>]
list-global-admins
```

Grant verifies that the internal user exists and has linked authentication identity; it never links by email. Repeated grant/revoke is safe and idempotent, except revoking the last active administrator, which fails with `last_active_admin`. Concurrent bootstrap/grant/revoke uses the singleton lock. Diagnostics expose stable categories only: `user_not_found`, `user_not_linked`, `last_active_admin`, and `concurrency_conflict`. Operator grant/revoke actions are audited as actor type `operator`, with operator attribution and no credentials or external secrets.

## 24. BF-M5-003 — Administrative audit model

Each record contains generated audit ID, actor type (`operator` or `authenticated_platform_administrator`), actor attribution (operator identifier/correlation or internal `UserId`), operation type, target clinic/user IDs, compact previous state, compact resulting state, and database-generated timestamp. No credentials, tokens, patient/clinical information, email assumptions, or external identity secrets are stored.

Business mutation and audit insert share one transaction; audit failure rolls back the mutation. Application behavior is append-only, with no physical deletion API and no M5 export interface. Retained foreign keys must not erase audit meaning. This does not claim protection against privileged database administrators. Rejected attempts remain separate security logs. Idempotent no-ops have no mutation audit record.

## 25. BF-M5-006 — Publication and booking consistency

Repository inspection found public clinic list/details and availability filter `publication_status = 'published'`. Appointment creation checks publication and validates clinic-owned professional/service/offering, then relies on PostgreSQL's temporal exclusion constraint. It currently does not lock the clinic row around the publication check, so the race guarantee is not yet implemented.

M5.3.2 must make booking and unpublication share the clinic-row protocol: at `READ COMMITTED`, booking locks the clinic row, reads current status, validates, inserts, and commits; unpublication acquires the same lock, re-reads, changes Published→Draft, and commits. A booking committed before unpublication remains valid; one whose read follows unpublication is rejected; concurrent operations serialize; existing appointments remain unchanged. The exclusion constraint remains final overlap protection. The cost is longer booking transactions and serialization per clinic, while different clinics remain concurrent. Required changes are transaction-aware booking/unpublish ports and contention tests only; no automatic cancellation.

## 26. BF-M5-004 — Administrative API contracts

All routes use `/api/v1/admin`; authentication and internal identity mapping precede platform authorization. Unknown mutation fields are rejected. Clients cannot submit actor IDs, roles, permissions, grants, or platform authority changes.

| Method/path | Permission and contract | Errors / audit |
|---|---|---|
| `GET /api/v1/admin/me` | Authenticated actor → `{user_id,status}`; `200` | `401/403`; none |
| `GET /api/v1/admin/clinics` | `AdminListClinics`, bounded page → page; `200` | `400/403`; none |
| `GET /api/v1/admin/clinics/{id}` | `AdminReadClinic` → details; `200` | `404 not_found`; none |
| `POST /api/v1/admin/clinics` | `AdminCreateClinic`, `{name,slug,timezone}` → Draft; `201` | `400 invalid_request`, `409 clinic_slug_conflict`; audit on change |
| `POST /api/v1/admin/clinics/{id}/publish` | `AdminPublishClinic`, empty body → Published; `200` | `409 publication_requires_owner`; no-op no audit |
| `POST /api/v1/admin/clinics/{id}/unpublish` | `AdminPublishClinic`, empty body → Draft; `200` | `404/409 invalid_transition`; no-op no audit |
| `GET /api/v1/admin/clinics/{id}/owners` | `AdminReadClinic`, page → owners; `200` | `403/404`; none |
| `PUT /api/v1/admin/clinics/{id}/owners/{user_id}` | `AdminAssignOwner`, empty body → membership; `200` | `404 user_not_found/user_not_linked`, `409`; idempotent no-op no audit |
| `DELETE /api/v1/admin/clinics/{id}/owners/{user_id}` | `AdminRevokeOwner`, empty body → membership; `200` | `409 last_active_owner`; absent role is no-op |
| `GET /api/v1/admin/users/eligible-owners?query=&cursor=&limit=` | `AdminDiscoverEligibleUsers`, bounded UserId page; `200` | `400/403`; none |

Safe generic messages are “Authentication is required.”, “You are not authorized to perform this operation.”, “The requested resource was not found.”, “The request is invalid.”, “The requested state change conflicts with current state.”, and “An internal error occurred.” Existing M4 contracts remain unchanged. No endpoint grants/revokes Global Administrator authority.

## 27. BF-M5-005 — Eligible owner discovery

## 28. M5.2.2-B.3 final acceptance evidence

The guarded operator lifecycle is implemented and verified by the executable acceptance suites. Grants, revocations, reactivation, idempotent no-ops, last-administrator protection, linked-identity eligibility, mapping removal, and audit rollback are covered. Successful mutations produce one audit row with operator attribution, operation, target user, state snapshots, and a database timestamp; rejected and idempotent operations do not add audit rows.

The operator CLI accepts `grant`, `revoke`, and `list`, rejects duplicate or malformed arguments, does not run migrations, uses safe ordinary error messages, and dispatches against an explicitly configured database. Its executable integration test covers invalid arguments, grant/no-op/list, last-admin rejection, second grant, and successful revocation.

The historical migration acceptance test applies migrations 0001–0006, preserves representative users, clinic, membership, and role data through 0007 and 0008, creates no administrator automatically, verifies the singleton coordination row, verifies an empty audit table, and confirms SQLx migration metadata/checksums remain unchanged after a full rerun.

The three PostgreSQL concurrency scenarios were executed five times each (15 repetitions total). The acceptance evidence observes at least one direct waiter; task completion is bounded, but unfinished tasks are not explicitly aborted. Audit verification primarily uses counts rather than complete snapshots. Audit failure injection covered initial grant rollback, not existing-authority revocation rollback. Historical migration preservation covers selected clinic and membership records. Exhaustive migration rollback/retry and constraint permutations, and exhaustive CLI diagnostic-sanitization checks, remain deferred.

Remaining verification debt: exhaustive permutations of audit SQL constraints, controlled migration failure/retry for 0007 and 0008, and additional low-level persistence fixture permutations. BF-M5-011 remains preserved for HTTP contract consolidation; no M5.3.1 scope is started.

## 29. M5.3.1 transactional platform administration evidence

The dedicated `PlatformAdministrationService` implements clinic listing, clinic detail, owner listing, clinic creation, publication, unpublication, Owner assignment, and Owner revocation. Protected calls acquire the existing platform coordination lock, read fresh active authority, lock existing clinic rows before dependent reads, mutate through the same transaction, append the matching authenticated-platform-administrator audit row, and commit atomically. Clinic creation starts Draft and does not provision an Owner or user. Booking/publication synchronization remains deferred to M5.3.2.

Focused PostgreSQL acceptance covers active/missing/inactive authority, clinic lifecycle, Owner assignment and revocation rules, historical published ownerless clinics, audit rollback for creation and membership mutation, duplicate slugs, no-ops, and matching audit counts. HTTP routes, booking synchronization, and the three dedicated M5.3.1 production-path concurrency scenarios remain pending technical review if not present in the current increment’s executable evidence.

The current identity model persists internal `users.id`, external identity linkage, and external subject data. It does not persist email, display name, or username. Patient profile contact data is not an administrative directory and must not be queried.

The minimal mechanism is a Global-Administrator-only, bounded, paginated directory returning stable internal `UserId` only, optionally filtered by UserId text with an opaque cursor and maximum limit. It has no PatientProfile dependency, provisioning, implicit linking, token/secret exposure, or patient-record access. Human-readable search would require a new identity-data business decision; the privacy-preserving fallback is explicit UserId selection from a deployment-controlled directory.

## 28. Acceptance traceability

| ID | Preconditions / operation | Expected state and audit | Layer |
|---|---|---|---|
| M5-AUTH-001 | Operator grants linked user | One active authority; one operator audit | Command/PG |
| M5-AUTH-002 | Concurrent first grants | Serialized unique authority state | Concurrent PG |
| M5-AUTH-003 | Grant/revoke additional admin | Target state changes; audit on change | Command/PG |
| M5-AUTH-004 | Repeat grant/revoke | Same state; no mutation audit | Command |
| M5-AUTH-005 | Revoke last admin | `last_active_admin`; unchanged | PG |
| M5-AUTH-006 | Inactive/forged/clinic-role admin call | `403`; no state/audit change | HTTP |
| M5-CLINIC-001 | Valid create | Draft, unique slug, immutable timestamp, audit | Domain/PG |
| M5-CLINIC-002 | Publish without Owner | `publication_requires_owner`; Draft unchanged | App/PG |
| M5-CLINIC-003 | Publish/unpublish | Status changes; appointments unchanged; audit only on change | PG/HTTP |
| M5-CLINIC-004 | Historical ownerless clinic | Remains Published and ownerless | PG |
| M5-OWN-001 | Each transition-table row | Exact role/status set and audit behavior | Domain/PG |
| M5-OWN-002 | Concurrent ownership changes | Last-owner invariant holds | Concurrent PG |
| M5-TXN-001 | Revoke authority during mutation | Fresh lock read decides access | Concurrent PG |
| M5-TXN-002 | Publish/ownership concurrency | Serialized valid final state | Concurrent PG |
| M5-TXN-003 | Booking/unpublish race | Before valid; after rejected; no cancellation | Concurrent PG |
| M5-AUD-001 | Audit insert failure | Business mutation rolled back | PG |
| M5-AUD-002 | Successful mutation | Exactly one matching audit row | PG |
| M5-HTTP-001 | Missing/invalid/unlinked/non-admin auth | Exact safe `401/403` envelope | HTTP |
| M5-HTTP-002 | Unknown fields/forged actor | `400` or ignored per contract; no privilege change | HTTP |
| M5-HTTP-003 | Eligible-user discovery | Admin-only, UserId-only, bounded, no patient data | HTTP/PG |
| M5-UI-001 | Unauthorized admin UI | No privileged data/action; M4 patient/clinic regression | Frontend |

These are planned persisted-state and concurrency assertions, not completed verification; compilation alone is insufficient.

## 29. ADR status and implementation sequence

Accepted business decisions are M5-D01 through M5-D06. Binding inherited constraints are the M4 identity boundary, ClinicRole vocabulary, patient identity derivation, `READ COMMITTED` clinic locking, last-owner protection, temporal exclusion, safe HTTP errors, and no physical membership deletion. M5-ADR-001 through M5-ADR-006 are accepted technical decisions for M5.2.1 or their specified later increment; none changes the approved business rules.

M5.2.1 — Global authority domain/persistence: implement the authority model and singleton row; stop after isolated persistence acceptance. M5.2.2 — Operator commands/audit: implement eligibility, last-admin protection, atomic audit and concurrency; stop after command acceptance. M5.3.1 — Transactional platform use cases: implement lifecycle, ownership and locks; stop after PostgreSQL acceptance. M5.3.2 — Publication/appointment consistency: lock booking and unpublication; stop after M5-TXN-003. M5.3.3 — Protected HTTP API: implement only listed routes and strict DTOs; stop before UI. M5.4 — Frontend, acceptance and remote CI: implement approved UI, execute traceability, and publish quality evidence. No increment begins in M5.1.

## 30. M5.2.1 implementation evidence

BF-M5-012 is resolved: `revoke` is idempotent for inactive authority, preserving the complete original entity; reactivation preserves `created_at`, clears `revoked_at`, and a later effective revocation records the new timestamp.

BF-M5-013 is resolved at the schema/foundation boundary: `created_at` is database-generated by migration `0007`; persistence reads preserve it. The public repository is read-only, and no upsert lifecycle method is exposed. Operator lifecycle writes remain M5.2.2.

BF-M5-014 is resolved: transaction-required helpers use `Transaction<Postgres>`, the locked transaction path establishes `READ COMMITTED` and acquires the singleton row, and the public repository exposes only reads. Missing coordination state fails closed as `Integrity` in the internal helper.

BF-M5-015 is resolved: the focused two-transaction test captures both PostgreSQL backend PIDs and verifies the waiting backend through `pg_stat_activity` and `pg_blocking_pids()`. It passed five consecutive executions. The test also verifies the coordination row is available before any authority exists and that the second transaction observes fresh committed state.

BF-M5-016 is resolved by the SQLx migration suite and authority integration suite: migration re-execution, empty initial authority state, singleton uniqueness, status/timestamp checks, duplicate/FK protection, database-generated timestamps, user isolation, rollback fixtures, and persistence error classification are covered. No administrator is automatically provisioned. The final backend regression was 249 passing tests: 114 unit tests, then integration suites of 1, 8, 32, 13, 7, 21, 8, 14, 6, 5, 13, and 7 tests respectively. The authority suite contributed 7 tests. Repeated lock executions are not counted as additional tests.

## 31. M5.2.2 implementation evidence

Migration 0008 adds global_authority_audit with operator or authenticated-platform actor attribution, operation type, target UserId, optional clinic target, compact previous/resulting state, and database-generated timestamp. Actor consistency is enforced by a check constraint. There is no deletion API, retention expiry, payload/token/patient storage, or event-sourcing framework.

GlobalAuthorityApplicationService owns the mutation transaction: READ COMMITTED, singleton coordination lock, fresh eligibility/current-state reads, effective state change, audit insert, and commit. Grant requires an existing user with a linked external identity; inactive records reactivate without changing created_at; active grants are no-ops. Revoke is idempotent for absent/inactive targets and rejects revocation of the last active administrator. Effective changes return persisted state and create exactly one audit record; no-ops and rejected operations create none. The operator CLI is bookflow-admin grant|revoke --user-id UUID --operator-id IDENTIFIER or bookflow-admin list; operator attribution is a deployment trust-boundary label, not an authenticated application identity.

Focused evidence: lifecycle PostgreSQL tests passed 3/3, including audit failure rollback and successful retry; authority persistence tests passed 7/7; coordination lock evidence passed five repetitions with PostgreSQL backend PID/wait metadata; full backend regression passed 254 tests (114 library unit, 2 CLI unit, and integration suites of 1, 8, 32, 13, 3, 7, 21, 8, 14, 6, 5, 13, and 7). Formatting, offline locked check, and Clippy with -D warnings passed. No HTTP or clinic operations were added. BF-M5-011 remains before M5.3.3, and BF-M3-TECH-001, BF-TECH-002, and BF-M4-025 remain preserved.

M5.2.2-A acceptance correction: grant eligibility is authoritative only when user_auth_identities contains at least one issuer-plus-subject mapping for the target UserId. users.external_subject alone, including legacy-only data, is insufficient. The audit schema supports grant, revoke, clinic_create, clinic_publish, clinic_unpublish, owner_assign, and owner_revoke with operation-specific target constraints. Ordinary CLI commands require an already migrated database; they do not run migrations.

## 32. M5.3.2 publication and booking consistency evidence

Appointment creation now performs its final publication check and insert in one `READ COMMITTED` PostgreSQL transaction. The transaction locks the clinic row, re-reads `publication_status`, rejects Draft clinics before insertion, preserves the existing professional/service, schedule, identity, UTC and exclusion-constraint rules, and commits the appointment only after the lock-protected check. Booking does not acquire the platform-authority coordination lock. Existing appointments are not cancelled or modified by unpublication.

The public catalog and availability queries continue to select only Published clinics. Focused PostgreSQL coverage verifies valid Published booking, Draft rejection with no inserted appointment, unpublication preserving an existing appointment, and the two production-path lock orderings: `unpublication_commits_before_waiting_booking_is_rejected` and `booking_commits_before_waiting_unpublication_preserves_appointment`. Each concurrency scenario passed five repetitions (10/10 total); tests capture the clinic-lock control PID and inspect current-database waiters through `pg_stat_activity` and `pg_blocking_pids()`.

The complete backend regression passed 262 tests, and formatting, offline locked compilation, Clippy with warnings denied, and `git diff --check` passed. Remaining limitations are the previously documented M5.3.1 observation and audit-verification debt; HTTP contract consolidation remains BF-M5-011, and booking/publication behavior is not exposed through new M5.3.3 administrative HTTP routes.

## 33. BF-M5-011 — authoritative administrative HTTP contract (preparation only)

This section is authoritative for the later HTTP increment; sections 13 and 26 are retained as historical design context and are superseded where they differ. No routes are implemented here.

All operations use `/api/v1/admin`, require a freshly resolved internal `UserId` with active persisted GlobalAdministrator authority, and perform authorization before target lookup. Clients cannot provide actor IDs, roles, permissions, grants, or authority changes. Unknown mutation fields are rejected. Empty-body mutations accept either no body or `{}` only. Safe errors use these exact pairs: `401 authentication_required` / “Authentication is required.”, `403 forbidden` / “You are not authorized to perform this operation.”, `404 not_found` / “The requested resource was not found.”, `400 invalid_request` / “The request is invalid.”, `409 state_conflict` / “The requested state change conflicts with current state.”, and `500 internal_error` / “An internal error occurred.”

| Method and path | Request/query | Success | Idempotency and audit |
|---|---|---|---|
| `GET /api/v1/admin/me` | none | `200 {user_id,status}` | no audit |
| `GET /api/v1/admin/clinics` | `cursor` optional opaque; `limit` default 50, max 100 | `200 {items,next_cursor}` | deterministic `(name,id)` ordering; no audit |
| `GET /api/v1/admin/clinics/{clinic_id}` | UUID path | `200 AdminClinic` | no audit |
| `POST /api/v1/admin/clinics` | `{name,slug,timezone}` | `201 Draft AdminClinic` | unique slug conflict; one `clinic_create` audit |
| `POST /api/v1/admin/clinics/{clinic_id}/publish` | no body or `{}` | `200 current AdminClinic` | Published→Published returns current state, no audit; effective change audits `clinic_publish` |
| `POST /api/v1/admin/clinics/{clinic_id}/unpublish` | no body or `{}` | `200 current AdminClinic` | Draft→Draft returns current state, no audit; effective change audits `clinic_unpublish` |
| `GET /api/v1/admin/clinics/{clinic_id}/owners` | `cursor` optional; `limit` default 50, max 100 | `200 {items,next_cursor}` | deterministic `(user_id)` ordering; no audit |
| `PUT /api/v1/admin/clinics/{clinic_id}/owners/{user_id}` | no body or `{}` | `200 MembershipView` | existing Owner returns current state with no audit; effective assignment audits `owner_assign`; ownerless recovery uses this operation |
| `DELETE /api/v1/admin/clinics/{clinic_id}/owners/{user_id}` | no body or `{}` | `204 No Content` | effective revocation and absent/non-owner no-op both return 204; effective change audits `owner_revoke`; last Owner is `409 state_conflict` |
| `GET /api/v1/admin/users/eligible-owners` | `cursor` optional; `limit` default 50, max 100; optional `user_id_prefix` | `200 {items:[{user_id}],next_cursor}` | deterministic `(user_id)` ordering; only users with authoritative linked identities; no PatientProfile dependency or audit |

Mutation precedence is authentication, identity linkage, active global authority, path/DTO validation, then target lookup and business validation. Publication requires an active Owner only for Draft→Published; unpublication never requires one. Owner assignment requires an existing user with a linked identity; revocation does not require current identity linkage and treats absent membership or absent Owner as an idempotent no-op. These contracts do not grant or revoke Global Administrator authority and preserve all M4 HTTP contracts.

## 34. M5.3.3-B.1 platform HTTP foundation evidence

The production router now registers `GET /api/v1/admin/me` and `GET /api/v1/admin/clinics` through the existing authentication and identity extensions plus `PlatformAdministrationService`. The authority endpoint returns only the trusted internal `UserId` and active status. Clinic listing applies the default/max limit contract (50/100), deterministic `(name,id)` ordering, cursor validation, PostgreSQL `LIMIT`, and a safe response envelope. No mutation routes are registered in this foundation increment.

Request-level authentication coverage passed 3 tests, and the PostgreSQL router acceptance passed 1 test. It verifies missing/invalid authentication, unlinked identity, missing authority, identity persistence failure, active administrator responses, persisted clinic listing, and invalid limit rejection. Full M5.3.3 route coverage, mutation DTOs, and the remaining administrative workflow are deferred to later increments.

## 35. M5.3.3-B.2 clinic administration HTTP evidence

The clinic administration HTTP slice now exposes clinic detail, creation, publication, and unpublication under the protected platform router. Creation accepts only `name`, `slug`, and `timezone`; publication mutations accept an empty body or `{}` and reject unknown fields. All handlers resolve the authenticated external identity to the persisted internal `UserId` before authorization and return safe typed HTTP errors.

Clinic publication and unpublication return the current persisted clinic from the same authorized transaction for both effective changes and idempotent no-ops. Effective transitions create one audit record; repeated transitions do not. Unexpected unique database violations remain internal persistence failures, while the clinic slug index is mapped to the documented `409 state_conflict` response.

The clinic page implementation now retains the first `limit` rows and builds the opaque cursor from the last returned row, preventing record loss when PostgreSQL returns `limit + 1` rows. The focused PostgreSQL router test uses the production `PostgresIdentityRepository`; request-level authentication tests remain green. Focused evidence passed: HTTP authentication 3/3, PostgreSQL platform router 1/1, platform administration 7/7, offline locked compilation, formatting, and Clippy with warnings denied. Full regression remains deferred to M5.3.3-B.4.

## 36. M5.3.3-B.3 ownership HTTP implementation evidence

The protected router now registers the three ownership endpoints: paginated Owner listing, Owner assignment, and Owner revocation. HTTP authorization is centralized and checks the resolved internal user plus active persisted global authority before path, query, or mutation-body validation. Owner listing returns active Owner memberships with canonical roles and opaque UUID cursors; assignment preserves existing operational roles and is idempotent; revocation returns `204 No Content` for effective and no-op outcomes while preserving last-Owner conflict behavior.

Existing focused suites passed after the authorization-precedence correction: HTTP authentication 3/3, PostgreSQL platform router 1/1, and platform administration 7/7. Offline locked compilation, formatting, and Clippy with warnings denied passed. Dedicated malformed-input precedence and end-to-end ownership workflow coverage remain to be completed in the final B.3 acceptance pass before claiming the increment complete.

## 37. M5.3.3-B.4 final HTTP acceptance evidence

The tenth administrative endpoint is `GET /api/v1/admin/users/eligible-owners`. It returns only internal `user_id` values for users having at least one authoritative `user_auth_identities` mapping, deduplicated with `EXISTS`; legacy-only users, users without mappings, and PatientProfile state do not affect eligibility. It supports PostgreSQL-side UUID pagination with default/max limits of 50/100 and optional validated `user_id_prefix` filtering.

Final HTTP acceptance tests include `platform_http_eligible_owner_discovery_uses_authoritative_identities`, `platform_http_clinic_lifecycle_preserves_publication_and_audit_semantics`, and `platform_http_clinic_pagination_returns_all_records_without_duplicates`, in addition to the B.3 authorization and ownership workflows. They verify authoritative identity discovery, effective/no-op audit behavior, publication lifecycle, and complete deterministic clinic pagination.

The final administrative route matrix is: `GET /admin/me`, `GET /admin/clinics`, `GET /admin/clinics/{clinic_id}`, `POST /admin/clinics`, `POST /admin/clinics/{clinic_id}/publish`, `POST /admin/clinics/{clinic_id}/unpublish`, `GET /admin/clinics/{clinic_id}/owners`, `PUT /admin/clinics/{clinic_id}/owners/{user_id}`, `DELETE /admin/clinics/{clinic_id}/owners/{user_id}`, and `GET /admin/users/eligible-owners`. All use active persisted platform authority and safe HTTP errors; authorization precedes administrative input validation.

## 38. M5.4.4-C.1 final quality and persistence evidence

The isolated acceptance environment is the Compose project `bookflow-m5-uat`,
with frontend `http://localhost:8082`, Keycloak
`http://localhost:8181`, realm `bookflow-local`, and persistent volume
`bookflow_m5_uat_postgres_data`. The ten implemented administrative endpoints
are the route matrix recorded in section 37. The environment uses the existing
OIDC issuer and internal discovery URL; the local client uses Authorization Code
with PKCE, redirect URI `http://localhost:8082/*`, web origin
`http://localhost:8082`, and Direct Access Grants remain disabled.

Read-only verification of the acceptance database found clinic
`bookflow-uat-clinic` with id `32e4659f-d184-45a4-ac32-af9d929a55c9`, name
`Clínica BookFlow UAT`, timezone `America/Argentina/Buenos_Aires`, and final
publication status `draft`. The final active Owner is UserId
`53891b29-38cc-4f38-b720-8e69592b9b8a`; UserId
`700c4fa8-2f2b-4f68-abad-d7f67531590f` is inactive with no roles. The other
acceptance identities have no membership in this clinic.

Authoritative identity mappings were verified for all four local subjects using
issuer-plus-subject keys. The only active global administrator is UserId
`0a4dcea9-64a3-466b-a81c-a14527b91606` (`uat-admin`).

The actual `global_authority_audit` inventory contains exactly nine effective
records, in timestamp order: one operator `grant`, one `clinic_create`, two
`owner_assign`, one `owner_revoke`, two `clinic_publish`, and two
`clinic_unpublish`. Every clinic operation has actor type
`authenticated_platform_administrator`, actor UserId
`0a4dcea9-64a3-466b-a81c-a14527b91606`, and target clinic id
`32e4659f-d184-45a4-ac32-af9d929a55c9`. The bootstrap row has actor type
`operator`, operator id `m5-uat-bootstrap`, target UserId
`0a4dcea9-64a3-466b-a81c-a14527b91606`, null previous state, and active resulting
state. Rejected and idempotent operations are not included as effective audit
records.

Manual UAT accepted all twelve documented scenarios, and corrective
reacceptance accepted all six documented checks. This is distinct from the
automated evidence below; no claim is made here about operational roles outside
the exercised UAT fixture or about existing appointments beyond the automated
booking/persistence suites.

Final local Rust regression with Rust 1.88.0, offline locked Cargo, and a
disposable PostgreSQL 17 database passed 283 executable tests: 114 library
unit tests, 3 CLI unit tests, 0 main-binary tests, and integration suites of
1, 8, 32, 13, 1, 8, 3, 7, 21, 8, 14, 6, 4, 5, 5, 13, 7, and 10 tests. There
were 0 failures, 0 ignored, and 0 filtered tests. `cargo fmt --check`, offline
locked `cargo check`, and Clippy with warnings denied passed.

Final frontend evidence passed with 55 Vitest tests across four files, TypeScript
and Vite production build, ESLint, Prettier, and `npm audit --audit-level=high`
with zero vulnerabilities. The isolated frontend was rebuilt and restarted;
PostgreSQL, Keycloak, and backend services were not restarted or modified.

Preserved technical debt remains BF-M3-TECH-001 (repository separation),
BF-TECH-002 (the approved chrono advisory policy), BF-M4-025 (observability),
and the historical M5 verification/documentation items such as BF-M5-011 where
still tracked. These do not make BookFlow production-ready and are not reopened
by this acceptance increment.
