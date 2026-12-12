# BookFlow — M4.2.2 Persistence Specification and Quality Closure

Status: local quality closure completed for M4.2.2. CI quality remains unverified.

## 1. Historical pre-0006 schema baseline

This section records the legacy schema before migration `0006`; it is historical context, not the final persistence model.

Migration `0001_initial.sql` creates `clinics`, `users`, `clinic_memberships`, `professionals`, `services`, and `appointments`. The current membership table is:

- `clinic_id UUID NOT NULL REFERENCES clinics(id)`.
- `user_id UUID NOT NULL REFERENCES users(id)`.
- `role TEXT NOT NULL CHECK (role IN ('owner', 'admin'))`.
- Primary key `(clinic_id, user_id)`.

There is no membership status, no separate role relation, no membership-specific index beyond the primary key, and no `ON DELETE` action explicitly declared. PostgreSQL therefore uses its default `NO ACTION` behavior for these foreign keys. The table is not assumed to be empty.

Migration `0002` adds the required, uniquely indexed, PostgreSQL-compatible clinic slug and the catalog/schedule structures. Clinic publication status remains the `clinic_publication_status` enum (`draft`, `published`), and `clinics.created_at` is a non-null `timestamptz` with a database default. Migrations `0003` and `0004` establish issuer/subject identity mapping and make the legacy `users.external_subject` nullable. Migration `0005` adds independent patient profiles keyed by `users.id`.

Current consumers of `clinic_memberships` and its `role` column are limited to the schema/fixture surface: repository-wide search finds the table definition but no current Rust query or HTTP route that reads or mutates it. `backend/src/clinic.rs` is the domain consumer planned for persistence: it defines `ClinicRole::{Owner, Secretary, Professional}`, `MembershipStatus::{Active, Inactive}`, contextual role checks, and aggregate-local validation. `AppointmentRepository` currently owns appointment/catalog/availability behavior and must not be extended for clinic membership persistence. Existing appointment queries rely on clinic-owned professionals/services and the existing temporal exclusion constraint; this design does not modify those structures.

The disposable fixture creates a published clinic and catalog resources but does not create membership rows. Existing identity and PostgreSQL integration tests migrate the database and exercise appointments, patient profiles, and identity provisioning. No historical or acceptance database volume is inspected by this design.

## 2. Proposed normalized schema

The target model separates membership state from the contextual roles held by that membership:

```text
clinic_memberships
  clinic_id UUID NOT NULL REFERENCES clinics(id) ON DELETE RESTRICT
  user_id   UUID NOT NULL REFERENCES users(id)   ON DELETE RESTRICT
  status    clinic_membership_status NOT NULL
  PRIMARY KEY (clinic_id, user_id)

clinic_membership_roles
  clinic_id UUID NOT NULL
  user_id   UUID NOT NULL
  role      clinic_membership_role NOT NULL
  PRIMARY KEY (clinic_id, user_id, role)
  FOREIGN KEY (clinic_id, user_id)
    REFERENCES clinic_memberships(clinic_id, user_id) ON DELETE CASCADE
```

The migration should introduce enum types (or equivalently constrained text domains) for `active|inactive` and `owner|secretary|professional`. Enums are preferred because the allowed vocabulary is domain data and invalid persisted role strings must fail at the database boundary. A role row without its parent membership is prohibited by the composite foreign key. A membership may have several distinct roles, and the composite primary key prohibits duplicate role rows.

Recommended lookup indexes are:

- `clinic_memberships_user_id_idx` on `(user_id, clinic_id)` for membership lookup by internal `UserId`.
- `clinic_membership_roles_role_lookup_idx` on `(clinic_id, role, user_id)` for authorization queries by clinic and role.
- The primary keys remain the indexes for lookup by clinic and by `(clinic_id, user_id)`.

The proposed foreign-key actions intentionally prevent deletion of a referenced clinic or user while membership data exists, while deleting a membership removes only its role rows. The migration must preserve clinic IDs, user IDs, slugs, publication status, timestamps, all patient profiles, appointments, professionals, services, schedules, and existing identity mappings.

The schema must not add columns or relationships to appointments or professionals. A membership role of `professional` is authorization context; it does not replace the existing `professionals` row or establish a new professional-linking workflow.

## 3. Migration `0006` strategy

Migration `0006` should be a transactional, compatibility-reviewed transformation. It must not be run against an existing application database as part of this increment.

### Preconditions and preparation

Before altering the legacy table, an operator must verify:

1. The database is at schema version `0005`.
2. Legacy rows have non-null, existing clinic and user references (already enforced by foreign keys).
3. Every legacy role is exactly `owner` or `admin`.
4. No unexpected duplicate key or orphan data exists.
5. A backup/snapshot and a rollback procedure exist for the target environment.

The migration should create the new status and role types/tables, then copy legacy rows into the new representation while retaining the original legacy data in a durable provenance structure. The old role value must not be discarded before verification. A practical design is a migration-owned table such as `clinic_membership_legacy_roles` containing `(clinic_id, user_id, legacy_role, source_migration, migrated_at)` with a unique key on `(clinic_id, user_id)` and foreign keys to the preserved entities. This is provenance, not an authorization table.

### Data policy

- Legacy `owner` becomes an `active` membership with the `owner` role.
- Legacy `admin` becomes an `inactive` membership with no role rows.
- No admin row becomes an owner, secretary, or professional automatically.
- The retained provenance row records that the membership originated as legacy `admin` and remains available for explicit reconciliation.
- Clinics with no owner remain valid and are not backfilled with a synthetic owner or user.
- No patient, appointment, clinic, professional, service, schedule, identity, slug, publication-status, or timestamp row is rewritten except for the new membership representation itself.

An explicit reconciliation mechanism is deferred to the application/service increment. It must be an authorized, auditable command or service operation that names the clinic, user, intended role, and acting principal, validates the user and clinic, and performs an explicit transition in one transaction. It must never infer privileges from the legacy provenance row. Until reconciliation, a legacy admin has no membership privileges because the new membership is inactive and has no roles.

### Transaction and failure behavior

DDL and data copy should run in one migration transaction where PostgreSQL permits the required operations. The migration must fail closed on an unexpected role, missing reference, duplicate, or verification mismatch. It must not partially publish the new authorization model. Verification should compare row counts and key sets, confirm every legacy row has exactly one provenance row, confirm every legacy owner has exactly one owner role, confirm every legacy admin has no role rows and is inactive, and confirm counts/checksums for unaffected tables are unchanged. Any failure rolls the transaction back; an operational rollback after commit requires restoring the pre-migration backup or a separately reviewed down/forward plan.

Because existing application databases may contain real membership data, the migration must not be generated, executed, or tested against historical/acceptance volumes in this increment. The integration scenarios below use isolated test databases and synthetic rows only.

## 4. Repository contracts

Persistence should expose two independent contracts, separate from `AppointmentRepository` and `PatientProfileRepository`.

### Clinic repository

`ClinicRepository` should provide operations equivalent to:

- `get_by_id(ClinicId) -> Result<Option<Clinic>, ClinicPersistenceError>`.
- `get_by_slug(&str) -> Result<Option<Clinic>, ClinicPersistenceError>`.
- `save(&Clinic) -> Result<Clinic, ClinicPersistenceError>`; PostgreSQL is authoritative for the persisted creation timestamp.

Rehydration must map the stored UUID, name, slug, IANA timezone, publication status, and `created_at` into validated domain values. It must preserve `draft` versus `published`; `new` is not an acceptable substitute for rehydration because it defaults to draft. PostgreSQL generates `created_at` for new rows and updates never replace it; the returned aggregate contains the authoritative persisted value.

### Clinic membership repository

`ClinicMembershipRepository` should provide operations equivalent to:

- `get(ClinicId, UserId) -> Result<Option<ClinicMembership>, ClinicMembershipPersistenceError>`.
- `list_for_clinic(ClinicId) -> Result<Vec<ClinicMembership>, ClinicMembershipPersistenceError>`.
- `list_for_user(UserId) -> Result<Vec<ClinicMembership>, ClinicMembershipPersistenceError>`.
- `save(&ClinicMembership) -> Result<(), ClinicPersistenceError>`.

Reads join the membership table to its role table and group rows by `(clinic_id, user_id)`. Roles are returned as the canonical `ClinicRole` values, with no duplicate and no cross-clinic interpretation. The internal `UserId` is reused; external identity subjects are not accepted as membership keys.

`save` is an atomic operation for status and the complete role set. It must write the parent membership and role set in one transaction, replace roles deterministically, and roll back both tables on any failure. It must not expose membership mutations through HTTP in this increment.

Typed errors should distinguish at least: not found, invalid persisted enum/role/status, invalid aggregate (`active` without a role or duplicate role), clinic/user foreign-key violation, protected last-owner transition, concurrency/serialization conflict, and unexpected database failure. Invalid persisted data is a data-integrity error, not silently ignored or converted to an empty role set.

## 5. Transactional invariants and locking strategy

Database constraints and repository guarantees have different responsibilities:

| Invariant | Database enforcement | Transactional repository enforcement |
| --- | --- | --- |
| Membership key is unique | Composite primary key | N/A |
| Role is allowed and unique | Role enum plus composite primary key | N/A |
| Role belongs to a membership | Composite foreign key | N/A |
| Active membership has a role | Not expressible with a simple row check across tables | Validate final state in one transaction |
| Inactive membership grants no privileges | Inactive membership has no operational role rows by migration/repository policy | Domain and repository writes reject inactive role sets; authorization reads require active status |
| Last active owner is protected | Not safely expressible as a simple check across rows | Lock clinic row, inspect final owner set, reject unsafe transition |
| Cross-clinic roles are prohibited | Composite key/foreign key includes clinic ID | Always query and write using the same clinic key |

The canonical write protocol is:

1. Begin a transaction at explicit `READ COMMITTED` isolation.
2. `SELECT id FROM clinics WHERE id = $1 FOR UPDATE`; absence is a typed not-found error.
3. Lock and read the target membership and its roles, then compute the proposed final state.
4. Validate role vocabulary, uniqueness, active-role requirement, clinic ownership, and the last-active-owner rule against the locked state.
5. Upsert the membership status, replace/insert its role rows, and delete obsolete role rows.
6. Commit. Any database or validation failure rolls back all changes.

Every operation that can remove the last active owner, deactivate an owner, or alter owner roles must lock the clinic row first, in this order. Concurrent operations for the same clinic therefore serialize on the clinic row: one commits its owner decision, and the other re-reads the now-current state and either succeeds safely or returns `LastActiveOwner`. Operations for different clinics do not contend on that lock. A serialization/deadlock error must be surfaced as a typed retryable persistence error, not treated as success.

The last-owner rule applies to managed clinics once an owner exists: an operation cannot leave a managed clinic with zero active owners. Ownerless clinics created or preserved by migration are a valid legacy state and must remain ownerless until an explicit reconciliation/add-owner operation. The repository must not silently repair them. If a future policy distinguishes a clinic's managed state, that marker requires a separate reviewed design; this document does not invent one.

Inactive memberships have zero operational role rows. Deactivation removes all operational roles atomically, and reactivation requires an explicit valid role set. Historical provenance is separate audit data and never grants operational privileges.

Application validation alone is insufficient: concurrent transactions can both observe an owner before either writes. The clinic-row lock and a single transaction are the required serialization strategy; PostgreSQL constraints remain the final protection for key, role, and referential integrity.

## 6. PostgreSQL integration test matrix

Tests should run against isolated PostgreSQL databases and apply migrations from a clean state. They should use named scenarios with the following expected outcomes:

| Scenario | Expected outcome | Invariant covered |
| --- | --- | --- |
| `fresh_database_migration` | All migrations apply; new tables/types/indexes exist; appointment exclusion constraint remains | Baseline compatibility |
| `migration_from_0005` | A database stopped at `0005` migrates to the target schema without changing unaffected rows | Forward migration safety |
| `historical_owner_is_preserved` | Legacy owner becomes active owner; same clinic/user IDs and provenance retained | Legitimate owner preservation |
| `historical_admin_requires_reconciliation` | Legacy admin becomes inactive with no role and provenance; no privilege is granted | No implicit privilege escalation |
| `ownerless_clinic_is_preserved` | Clinic remains present and has zero owners; no synthetic user/owner appears | Legacy ownerless validity |
| `multiple_roles_round_trip` | One active membership persists and rehydrates owner plus professional (or secretary) | Canonical multi-role model |
| `duplicate_role_rejected` | Duplicate role insert/save fails and leaves state unchanged | Role uniqueness |
| `active_membership_without_roles_rejected` | Save fails and no empty active membership is committed | Active-role invariant |
| `inactive_membership_has_no_privileges` | Role lookup/auth query returns no effective roles | Inactive authorization semantics |
| `cross_clinic_membership_isolation` | A role in clinic A cannot authorize clinic B; mismatched composite references fail | Contextual isolation |
| `clinic_rehydration_preserves_status_and_created_at` | Published/draft and original creation instant round-trip unchanged | Aggregate rehydration |
| `membership_round_trip_by_clinic_and_user` | Lookup by `(clinic_id,user_id)` and by `user_id` returns the same canonical aggregate(s) | Repository contracts |
| `transaction_rolls_back_status_and_roles` | Injected role/write failure leaves both membership status and roles unchanged | Atomic persistence |
| `concurrent_last_active_owner_removal` | Exactly one unsafe transition is rejected; no managed clinic ends with zero active owners | Locking/concurrency |
| `appointments_and_patient_profiles_survive_migration` | Counts, keys, and representative rows remain identical | Preservation of unrelated data |

The migration scenarios must assert both data and constraints, including foreign-key actions and index definitions. The concurrency test must use two real transactions and synchronize them around the clinic-row lock rather than simulate concurrency with sequential calls.

## 7. Open design decisions and risks

1. M4-ADR-001: Inactive memberships have no operational role rows; reactivation requires an explicit role set.
2. M4-ADR-002: Historical provenance is retained until a reviewed retention policy exists.
3. M4-ADR-003: Legacy-admin reconciliation and actor authorization are deferred; provenance never grants authorization.
4. M4-ADR-004: PostgreSQL generates `created_at` for new clinics; persisted timestamps are immutable.
5. M4-ADR-005: Membership writes use `READ COMMITTED` and clinic-row locking.
6. M4-ADR-006: Clinics with active owners are protected; legacy ownerless clinics remain ownerless without a management flag.
7. M4-ADR-007: Migration `0006` is transactional and verifies its copy before removing the renamed legacy table.
8. M4-ADR-008: Repository APIs do not physically delete memberships.
9. M4-ADR-009: Historical provenance references clinics and users directly with `ON DELETE RESTRICT`; it is independent of operational membership existence. Operational role rows use `ON DELETE CASCADE` from memberships. Provenance never grants operational privileges, and ADR-008 continues to prohibit physical membership deletion through repository APIs.

The approved implementation choices remove operational roles on deactivation, use permanent provenance, keep new clinic timestamps database-generated, use explicit immutable creation metadata on rehydration, and use explicit `RESTRICT`/`CASCADE` foreign-key actions as described above. Migration duration for large production tables remains an operational rollout risk for review.

## 8. Architectural decisions and implementation status

The M4.2.2 review decisions are recorded as M4-ADR-001 through M4-ADR-009 above. The approved implementation adds migration `0006_clinic_memberships.sql`, validated clinic rehydration, and independent SQLx repository adapters. Membership writes use explicit `READ COMMITTED`, lock the clinic row before reading membership state and active-owner count, remove operational roles on deactivation, and do not expose physical deletion APIs.

Package B.2 uses an actual SQLx `Migrator` limited to migrations `0001`–`0005`, inserts synthetic historical rows, then runs the complete migrator to apply `0006`. The migration has no explicit transaction markers; SQLx's migrator owns the migration transaction. The migration-side `DO` block compares each legacy `(clinic_id,user_id)` pair and role with its provenance, normalized status, and owner-role result before dropping the renamed legacy table.

The migration suite has 8 passing tests, including actual SQLx fresh-database and upgrade execution, metadata/checksum verification, idempotent rerun, rollback, appointment/patient/user preservation, exact provenance, and referential restrictions. BF-M4-004 through BF-M4-010 are resolved locally: membership rehydration, last-active-owner concurrency protection, inactive-membership invariants, migration atomicity, SQLSTATE classification, database-generated clinic timestamps, and clinic create/update semantics.

Membership concurrency was verified with three production-repository integration tests using real PostgreSQL transactions: concurrent owner-role removals, concurrent owner deactivations, and independent clinic locking. PostgreSQL `pg_stat_activity` and recursive `pg_blocking_pids()` polling confirmed database-level wait chains. Each contention test produced exactly one success and one `LastActiveOwner` rejection, leaving exactly one active owner. Each focused test passed 5/5 repetitions, for 15 repeated executions.

The M4.3 local closure result is 236 backend tests passed and 23 Vitest tests passed. Backend formatting, offline locked compilation, Clippy with `-D warnings`, and all-target/all-feature tests passed. Frontend formatting, ESLint, TypeScript/build, and Vitest passed. Frontend coverage was previously recorded as 71.91% statements, 56.86% branches, 75.53% functions, and 74.03% lines. The existing Rust coverage command was unavailable because `cargo-llvm-cov` is not installed; no tool was installed.

The following are non-blocking concurrency observations: final join timeout is not explicitly bounded in both owner-contention tests; database cleanup is not guaranteed following an assertion panic; and the short independent-clinic timeout may require adjustment if CI demonstrates scheduling instability. These observations do not waive or weaken the accepted invariants.

At final local acceptance, M4 is recorded as LOCAL QUALITY PASS. CI QUALITY PASS remains pending remote verification for the publication commit. BF-M4-025 remains deferred observability debt.

M4.2.2 CI closure was subsequently verified for commit `453cdc45a47a11d7b5731a729d127b8e51f82324` in GitHub Actions run `48697114571`: 7/7 jobs passed, 171 tests passed, Rust coverage was 89.58% regions, 85.34% functions, and 90.52% lines. This recorded CI evidence supersedes the earlier local-only statement above; the M4.3.1 specification remains documentation-only.

## 9. Modified files and git status

Modified files for this increment:

- `docs/m4-persistence-specification.md` (decisions, migration behavior, and verification status updated).
- `backend/migrations/0006_clinic_memberships.sql` (transactional normalized membership migration).
- `backend/src/clinic.rs` (validated rehydration and canonical role ordering).
- `backend/src/clinic_persistence.rs` (independent clinic and membership repository contracts/adapters).
- `backend/src/lib.rs` (module export).
- `backend/tests/clinic_membership_migrations.rs` (SQLx migration integration coverage).
- `backend/tests/clinic_membership_repository.rs` (membership lifecycle and concurrency coverage).
- `backend/tests/clinic_repository.rs` (clinic persistence coverage).

This implementation increment changes the migration, Rust domain/repository support, migration integration tests, and this specification. No frontend, HTTP, authentication, dependency, workflow, `README.md`, or `LICENSE` file is changed. No application, historical, or acceptance database volume is accessed.

Verification performed in WSL2 Debian with Rust 1.88.0, the existing Cargo cache, and disposable PostgreSQL 17. Migrations `0001` through `0005` remain unchanged; migration `0006` was exercised through the SQLx migrator and all 8 migration tests passed. No dependency versions, audit/advisory policy, frontend code, HTTP/authentication scope, physical membership deletion API, or automatic retry behavior was changed. No historical or acceptance database volume was accessed, and disposable PostgreSQL resources were cleaned up.

Preserved technical debt: BF-M3-TECH-001, BF-TECH-002, and the existing approved advisory policy remain unchanged.
