# BookFlow — M4.3.1 Application Services and Contextual Authorization

Status: M4.3 closed; remote CI quality evidence is recorded below. This document remains M4-only.

## 1. Scope and non-goals

M4.3 introduces application services that coordinate authenticated identity, clinic membership, contextual permissions, domain validation, and repository operations. The application layer is responsible for use-case orchestration and authorization decisions; domain types remain responsible for local invariants; repositories remain responsible for persistence and transaction guarantees.

This increment does not implement HTTP endpoints, frontend behavior, migrations, Keycloak configuration, global administrators, M5 functionality, or physical membership deletion. It does not replace the existing authentication middleware or identity repository. Patient operations remain independent of ClinicMembership: patients can book using authenticated identity without organizational membership, and PatientProfile is not a prerequisite for clinic authorization.

## 2. Existing architecture assessment

The current reusable boundaries are:

- `auth::AuthenticatedIdentity` validates a bearer JWT, issuer, audience, type, algorithm, key, and external issuer/subject values. It returns an external identity, not an authorization role.
- `identity::IdentityRepository::find_user_id` resolves the validated external identity to the internal `UserId`. A missing mapping is currently surfaced by HTTP as forbidden; persistence failures remain internal errors.
- `identity::IdentityRepository::provision_identity` is the explicit identity-provisioning path. It must not be silently invoked by clinic authorization.
- `clinic::{ClinicId, Clinic, ClinicRole, MembershipStatus, ClinicMembership}` provide typed clinic identity, role vocabulary, active/inactive membership state, canonical role sets, and contextual `has_role_in` checks.
- `clinic_persistence::ClinicRepository` reads and saves clinics. `ClinicMembershipRepository` reads memberships by clinic/user and atomically saves a complete membership status and role set.
- Membership writes use explicit `READ COMMITTED`, lock the clinic row before invariant reads, and enforce last-active-owner protection. Migration provenance is separate from operational membership data.
- `application.rs` currently contains appointment/profile repository contracts plus booking and availability orchestration. M4.3 should add clinic application contracts without expanding `AppointmentRepository` with unrelated membership responsibilities.
- `http::router` currently resolves the authenticated internal user before profile, appointment, and identity operations. Existing `ApiError` maps forbidden, not-found, invalid request, appointment conflict, and internal failures to stable HTTP responses.

The application layer should receive an authenticated internal `UserId` from a shared identity-resolution boundary. It must not parse bearer tokens, inspect Keycloak realm roles, accept actor IDs from request bodies, or duplicate external-identity lookup logic.

## 3. Authorization model

Every protected clinic operation evaluates this tuple:

```text
Authenticated internal UserId
Target ClinicId
Active ClinicMembership for that same (ClinicId, UserId)
Required Permission
Contextual ClinicRole held by that membership
```

Authorization is deny-by-default. A request is authorized only when the authenticated internal user has an active membership for the target clinic and that membership contains a role that grants the required permission. The target clinic is part of the authorization input; a role held in another clinic never authorizes this clinic.

The model supports Owner, Secretary, and Professional roles, multiple roles on one active membership, and memberships in multiple clinics. Inactive memberships have no operational roles and never authorize an operation. Missing memberships, ownerless legacy clinics, and historical provenance do not create implicit privileges. Provenance is audit/history data only.

Client-provided actor identifiers, user IDs, roles, clinic ownership claims, and permission claims are untrusted input. The actor is always derived from the authenticated request identity. A client may identify a target clinic/resource, but the service must verify that resource belongs to the authorized clinic before use.

Keycloak realm roles remain authentication/provider concerns. They are not a replacement for local clinic memberships and cannot grant clinic-scoped permissions.

## 4. Permission matrix

The following is the proposed M4.3 baseline. A blank cell means deny by default, not inherited permission.

| Permission family | Permission | Owner | Secretary | Professional | M4.3 status |
|---|---|---:|---:|---:|---|
| Clinic metadata | Read authorized clinic metadata | Yes | Yes | Yes | M4.3 |
| Clinic metadata | Update clinic name, slug, timezone | Deferred | No | No | Future reviewed mutation |
| Membership | List memberships for the authorized clinic | Yes | Yes | No | M4.3 |
| Membership | Add/deactivate/reactivate non-owner membership | Yes | No | No | M4.3 policy; execution deferred to M4.3.3 |
| Membership | Change membership status for non-owner membership | Yes | No | No | M4.3 policy; execution deferred to M4.3.3 |
| Role management | Grant/revoke Secretary or Professional on non-owner membership | Yes | No | No | M4.3 policy; execution deferred to M4.3.3 |
| Role management | Grant/revoke Owner | No | No | No | Reserved for global administrator in M5 |
| Role management | Modify own roles | No | No | No | M4.3 deny-by-default |
| Services | Read clinic services | Deferred | Deferred | Deferred | Not implemented in M4.3 |
| Services | Create/update/deactivate services | Yes | Yes | No | Deferred mutation implementation |
| Appointments | Read clinic appointments | Deferred | Deferred | Deferred | Patient privacy policy required |
| Appointments | Create appointment for authenticated patient | Independent | Independent | Independent | Existing authenticated patient path; no ClinicMembership required |
| Appointments | Cancel or complete another patient's appointment | Yes | Yes | No | Deferred policy decision |
| Professional calendar | Read own calendar | Deferred | Deferred | Deferred | Future reviewed policy |
| Professional calendar | Modify own availability | Yes | No | Yes | Deferred mutation implementation |
| Professional calendar | Modify another professional's availability | Yes | Yes | No | Deferred policy decision |

No role hierarchy is assumed. Holding multiple roles grants the union of explicitly assigned permissions. Owners may manage only non-owner memberships and may assign/remove only Secretary and Professional roles. Owners cannot modify themselves or any membership containing Owner, cannot indirectly remove ownership, and cannot publish or approve clinics. Secretary and Professional cannot manage memberships or roles. Publication and ownerless-clinic recovery are reserved for the global administrator in M5.

Unresolved matrix decisions are listed in section 10 and must be accepted before implementing mutations.

## 5. Application service contracts

The following are contracts, not Rust implementations. All service methods receive the actor from trusted application context, not from request payloads.

### Resolve authenticated actor

```text
resolve_actor(AuthenticatedIdentity) -> Result<ActorContext, ApplicationError>

ActorContext {
  user_id: UserId,
  external_identity: ExternalIdentity, // optional for audit only
}
```

The service delegates external identity mapping to `IdentityRepository::find_user_id`. Missing linkage returns `UnlinkedIdentity`; persistence failure remains `Persistence`. No patient profile lookup is performed.

### List my memberships

```text
list_my_memberships(actor: ActorContext)
  -> Result<Vec<ClinicMembershipView>, ApplicationError>
```

Dependencies: `ClinicMembershipRepository::list_for_user(actor.user_id)`. The result includes clinic ID, membership status, and canonical roles. Inactive memberships may be listed for account visibility but are never treated as authorized. Historical provenance is excluded unless a future audit-specific service explicitly requests it.

### Read an authorized clinic

```text
get_authorized_clinic(actor: ActorContext, clinic_id: ClinicId)
  -> Result<AuthorizedClinicView, ApplicationError>
```

Dependencies: membership lookup followed by `ClinicRepository::get_by_id`. The service must authorize the actor for the requested clinic before returning clinic data. For anti-enumeration, a missing membership and a clinic that is not visible to the actor should use the same externally safe not-found/forbidden policy selected by the HTTP contract.

### Evaluate a contextual permission

```text
authorize(actor: ActorContext, clinic_id: ClinicId, permission: Permission)
  -> Result<AuthorizationGrant, ApplicationError>
```

Dependencies: `ClinicMembershipRepository::get(clinic_id, actor.user_id)`. The evaluator requires `MembershipStatus::Active`, the target clinic ID, and an explicit role-to-permission mapping. It returns no grant for inactive, missing, or cross-clinic membership.

### Guarded membership mutation port

```text
change_membership(
  actor: ActorContext,
  target: MembershipTarget,
  proposed: ClinicMembershipChange,
) -> Result<MembershipView, ApplicationError>
```

Inputs:

- `actor.user_id`: derived from validated authentication.
- `target.clinic_id` and `target.user_id`: resource identity; never actor identity claims.
- `proposed.status` and complete proposed role set: validated domain input.

The dedicated `GuardedMembershipMutationPort` accepts only the trusted internal actor `UserId` and a complete typed proposed membership. It does not accept client claims, actor roles, a prior `AuthorizationGrant`, caller-supplied current state, or an authorization boolean. The PostgreSQL adapter revalidates authorization and the last-owner invariant inside the write transaction. A separate authorization read followed by an unguarded save is prohibited.

The target user may not self-assign privileges. Any self-change policy must be explicit; the baseline denies self-role modification and owner transfer through an implicit self-service path.

## 6. Error contracts

The application error should distinguish these categories:

| Application error | Meaning | Safe HTTP mapping |
|---|---|---|
| `Unauthenticated` | No valid authenticated identity reached the service | Existing auth `401` contract |
| `UnlinkedIdentity` | JWT identity is valid but has no internal `UserId` mapping | `403 forbidden` or an approved non-enumerating equivalent |
| `Forbidden` | Internal user lacks active membership or required contextual permission | `403 forbidden` |
| `NotFound` | Target resource does not exist or is intentionally hidden by anti-enumeration policy | `404 not_found` |
| `Validation` | Input violates application/domain validation | `400 invalid_request` |
| `BusinessConflict` | Valid request violates a business invariant, including last active owner | `409` with a stable conflict code |
| `ConcurrencyConflict` | SQLSTATE serialization/deadlock conflict or equivalent retryable conflict | `409` or approved retryable mapping |
| `PersistenceFailure` | Unexpected repository/database failure | `500 internal_error` |

For protected clinic resources, an absent clinic and a clinic not visible to the actor both return uniform `404 not_found`; neither case discloses whether the other tenant exists. An operation denied within an already visible clinic is distinct and returns `403 forbidden`. Future HTTP handlers must preserve this distinction without leaking resource existence. Existing `appointment_conflict` behavior remains unchanged.

## 7. Security and transaction strategy

### Cross-tenant access

Every repository lookup and write carries the same `ClinicId` that was authorized. Resource IDs must be checked against that clinic before use. A user’s membership in clinic A cannot authorize clinic B, even when the user has a matching role in A.

### Privilege escalation and forged actors

The actor is derived once from validated JWT identity and internal identity mapping. Request fields named `user_id`, `actor_id`, `roles`, `permissions`, or equivalent cannot override it. Keycloak realm roles are not accepted as local clinic authorization.

### Effective transaction boundary

For protected membership mutations, authorization must be coupled to the write transaction. The preferred future repository/service contract is a guarded mutation that:

1. Begins `READ COMMITTED`.
2. Locks the target clinic row with `SELECT ... FOR UPDATE`.
3. Reads the current actor membership and target membership after the lock.
4. Re-evaluates the actor’s active role and required permission.
5. Re-evaluates the proposed membership and last-active-owner invariant.
6. Persists the complete status/role set atomically.
7. Commits or rolls back as one unit.

The existing D.1 repository write already serializes membership state and last-owner decisions with the clinic-row lock. The implemented `PostgresGuardedMembershipMutationAdapter` owns the transaction boundary and uses private transaction-aware persistence helpers. It never calls pool-based repository reads or the public `ClinicMembershipRepository::save` from inside the guarded transaction.

### Revocation and stale decisions

An authorization result is valid only for the operation that consumes it. Do not cache grants across requests or use a membership read from an earlier transaction to authorize a later mutation. Concurrent revocation must be resolved by the locked, effective transaction read. No automatic retry is introduced by this specification.

### Last-active-owner protection

The application may reject obviously unauthorized requests early, but the persistence transaction remains authoritative for the last-active-owner invariant. Ownerless clinics remain valid; adding the first owner is permitted. Inactive roles and historical provenance never count as operational owners.

## 8. Acceptance and regression scenarios

### Unit/application-service scenarios

- Authenticated actor resolves to the expected internal `UserId`.
- Missing identity linkage returns `UnlinkedIdentity`.
- Active Owner, Secretary, and Professional receive only their explicit permissions.
- Multiple roles grant the union of permissions without creating a hierarchy.
- Inactive membership is denied every operational permission.
- Missing membership is denied.
- Membership in another clinic is denied for the target clinic.
- Historical provenance alone never grants a permission.
- Client-supplied actor ID, role, or permission cannot change the actor context.
- Self-role assignment and unauthorized role elevation are denied.
- Repository `LastActiveOwner` is mapped to a business conflict.
- Repository concurrency, not-found, validation, and persistence errors are preserved by the application service.

### PostgreSQL integration scenarios

- Authorized clinic read uses the authenticated internal user and target clinic.
- Cross-clinic resource substitution returns the safe denial/not-found contract.
- Membership management rechecks actor authorization after acquiring the clinic lock.
- M4.2.2 persistence tests already verify concurrent owner removal/deactivation, leaving one active owner and returning exactly one `LastActiveOwner` result; M4.3 does not authorize these as organizational mutations.
- Concurrent revocation cannot commit based on stale authorization state.
- Inactive and historical memberships do not authorize writes.
- Repository failures roll back status and roles together.

### HTTP integration scenarios

- Missing bearer token returns existing authentication `401` behavior.
- Valid but unlinked identity returns the approved non-enumerating forbidden behavior.
- Authorized and unauthorized clinic reads map to stable HTTP responses.
- Forged actor fields are ignored or rejected.
- Appointment authorization derives patient identity from authentication and never accepts `patient_id` from the request.
- HM-01 through HM-17 protected membership mutation scenarios pass through the production Axum router and PostgreSQL, including rollback and retry after SQLSTATE `23514` failure injection.

## 9. Accepted ADRs

- **M4-ADR-010 — Application authorization context [Accepted]:** every protected use case uses authenticated internal `UserId` plus target `ClinicId`; authorization is deny-by-default and patient operations remain independent of organizational membership.
- **M4-ADR-011 — Explicit permission vocabulary [Accepted]:** the only M4.3 permissions are `ReadClinic`, `ListClinicMemberships`, `ManageMemberships`, and `ManageRoles`; roles contribute the union of their explicit mappings and have no implicit hierarchy.
- **M4-ADR-012 — Guarded membership mutation [Accepted]:** M4.3.3 must recheck actor authorization, target state, resource restrictions, and last-owner protection inside one `READ COMMITTED` transaction after clinic-row locking.
- **M4-ADR-013 — Uniform protected-resource response [Accepted]:** unauthorized cross-clinic resources use uniform `404 not_found` behavior where disclosure is prohibited, while operations within visible clinics use `403 forbidden` when denied.
- **M4-ADR-014 — Identity/provider boundary [Accepted]:** Keycloak validates external identity; local memberships authorize clinic operations; realm roles do not replace memberships; unlinked identities preserve existing `403 forbidden` behavior.

## 10. Unresolved business decisions

- Whether a user may hold multiple active roles while one role is being changed requires an audit/event policy.
- Appointment visibility for Secretaries and Professionals requires patient privacy boundaries.
- Whether Professional may manage only their own calendar or assigned professionals’ calendars is unresolved.
- Audit requirements for role grants, revocations, owner changes, and authorization failures are not yet defined.
- Observability and audit requirements remain deferred; BF-M4-025 is tracked as observability debt.

## 11. Implementation sequence

1. Accept M4.3.1 architecture and M4.3.2 policy decisions.
2. Define the guarded-mutation application port for M4.3.3.
3. Execute authorization and membership persistence in one `READ COMMITTED` transaction with clinic-row locking and fresh actor/target reads.
4. Add PostgreSQL integration tests for authorization rechecks, revocation, resource restrictions, and last-owner protection.
5. Integrate only the minimum approved HTTP handlers and stable error mappings after the mutation boundary is proven.
6. Run backend/frontend quality gates and update documentation with actual evidence.

## 12. Compatibility and preservation constraints

M4.3 must preserve the M4.2.2 persistence architecture: migrations `0001`–`0006`, explicit `READ COMMITTED`, clinic-row locking, SQLSTATE classification, migration provenance isolation, database-generated clinic timestamps, rollback guarantees, and no physical membership deletion API. Existing technical debt BF-M3-TECH-001, BF-TECH-002, and the approved advisory policy remain unchanged.

No historical or acceptance database may be accessed. No automatic retries, global administrator, Keycloak role replacement, frontend scope expansion, or M5 functionality is introduced by this specification.

## 14. M4.3.4 final acceptance

The protected HTTP API is implemented with four routes: personal membership listing, authorized clinic read, authorized clinic membership listing, and guarded membership replacement. Protected requests derive the actor from the validated identity mapping; client-supplied clinic, user, role, and authorization fields are rejected. The public contracts are `401` for missing authentication, `403 forbidden` for denied operations in visible clinics or unlinked personal listing, `404 not_found` for invisible protected resources, `400 invalid_request` for validation failures, and generic `500 internal_error` for persistence failures. The earlier permission-matrix wording for “Read clinic services” is corrected: clinic-service reading is not an implemented M4.3 scope item.

The accepted permission matrix is: Owner, Secretary, and Professional may read visible clinic metadata; Owner and Secretary may list clinic memberships; only Owner may manage non-owner memberships and Secretary/Professional roles; Owner assignment, owner modification, self-modification, publication, and ownerless-clinic recovery remain prohibited or deferred to M5. Patient authorization remains independent of organizational clinic membership.

Final evidence: 236 backend tests and 23 frontend Vitest tests passed, for 259 total. PostgreSQL verification used a disposable PostgreSQL 17 instance; no historical or acceptance database was accessed. Residual HTTP limitations: the published HTTP mutation test does not independently exercise every inactive-actor scenario; the equivalent authorization rule is covered at the guarded-adapter layer. Full persisted-state snapshot assertions are concentrated in anti-enumeration and rollback scenarios. HM numbering must not imply stronger traceability than the published tests provide.

M4 LOCAL QUALITY PASS and CI QUALITY PASS: closed. Preserve BF-M3-TECH-001, BF-TECH-002, and BF-M4-025. Chrono remains installed; only chrono-tz was replaced by jiff. The existing security advisory exception and its review date are unchanged.

## 13. M4.3.3 implementation finalization

The approved M4.3.2 policy remains implemented in `backend/src/clinic_authorization.rs` as a database-independent permission model, contextual authorization evaluator, pure membership-change policy, and read-only membership authorization service. M4.3.3 adds `backend/src/clinic_application.rs`, which defines `ClinicApplicationService`, `GuardedMembershipMutationPort`, typed application errors, and `PostgresGuardedMembershipMutationAdapter`. The supported permissions are exactly `ReadClinic`, `ListClinicMemberships`, `ManageMemberships`, and `ManageRoles`.

The pure policy rejects missing or inactive actors, identity/clinic mismatches, self-modification, current Owner targets, proposed Owner roles, and cross-clinic target changes. It permits only Owner operations on non-owner memberships, subject to the existing domain invariants. It does not persist and is not a durable authorization grant.

The read-only service loads membership using both `ClinicId` and actor `UserId`, evaluates the typed policy, denies missing/inactive/unrelated memberships, and propagates repository failures distinctly. It does not use PostgreSQL directly and does not expose mutation execution.

The guarded mutation executes within one PostgreSQL transaction: establish `READ COMMITTED`, lock the clinic row, read fresh actor and target memberships, evaluate resource restrictions and last-owner protection, persist atomically, and commit. The application adapter never uses the unguarded `save` path for protected writes. The private helpers share the existing SQLSTATE classification and membership replacement logic without duplicating the business rule in the application layer.

The following are deferred to M5 or later reviewed work: global administrator ownership administration, Owner assignment/removal, ownerless-clinic recovery, clinic publication/approval, appointment visibility policy, professional calendar mutation policy, and persistent role-change auditing.

The authorization module has 35 passing unit tests. M4.3.3 adds application-service and guarded-adapter contracts; the full regression suite remains 183 tests when the verified PostgreSQL environment is configured. Formatting, offline locked compilation, and Clippy with `-D warnings` pass. Transaction-bound authorization must be verified by dedicated PostgreSQL integration and contention tests before this package can be closed.

## 14. Baseline evidence

M4.2.2 closed at commit `453cdc45a47a11d7b5731a729d127b8e51f82324`. GitHub Actions run `48697114571` passed 7/7 jobs. M4.3 CI closure was verified for commit `85637af93bafaa24c7b1e412ea582d0949db4f0f` in run `48908063330`: 7/7 jobs passed, 259 tests passed, Rust coverage was 90.85% regions, 87.70% functions, and 92.60% lines; frontend coverage was 71.91% statements, 57.18% branches, 75.53% functions, and 74.03% lines. This is M4 closure evidence, not M5 implementation evidence.
