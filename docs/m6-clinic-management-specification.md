# BookFlow M6 — Clinic Management Domain Specification

**Status:** Approved M6 architecture contract with the M6.3-A domain and authorization inventory increment recorded below. Persistence, HTTP, booking, availability, and frontend implementation remain out of scope for M6.3-A.

## 1. Accepted baseline and scope

M5 is accepted at commit `a8987c61ec6fe247f1824031aec4c5051cfac8f4` on `feat/bookflow-rust-foundation`. The isolated `bookflow-m5-uat` environment, its data, and the appointments-* environments are out of scope and must remain unchanged.

M6 extends the existing clinic and authorization model to manage professionals, services, schedules, and account linkage. M6.3-A adds only the service aggregate, explicit service permissions, executable domain/authorization tests, and this inventory; it does not add SQL, migrations, persistence adapters, HTTP routes, booking behavior, frontend screens, Docker changes, dependencies, or an identity provider.

Approved decisions M6-D11 through M6-D18 were recorded on 2026-12-12.

## 2. Existing implementation inventory

| Existing capability | Evidence | M6 implication |
|---|---|---|
| Clinic identity and value objects | `backend/src/clinic.rs`: `ClinicId`, `ClinicName`, `ClinicSlug`, `ClinicTimezone`, `Clinic` | Extend existing clinic context; do not create a second clinic model. |
| Membership and roles | `clinic.rs`: `ClinicMembership`, `ClinicRole`, `MembershipStatus`; migration 0006 | Preserve active/inactive membership and Owner, Secretary, Professional roles. |
| Membership persistence and contextual authorization | `clinic_persistence.rs`, `clinic_authorization.rs`, `clinic_application.rs` | Reuse repository/application patterns and deny cross-clinic access. |
| Professionals and services | migrations 0001/0002 and `backend/src/persistence.rs` | Professionals now have the accepted M6.2 aggregate; services had catalog/booking records and receive the M6.3-A domain aggregate, but no service persistence/application adapter exists. |
| Schedules and availability | `professional_schedules`, `get_availability` | Existing schedule ownership is through `professional_id`; no `clinic_id` is stored on schedules. |
| Appointment integrity | `appointments` exclusion constraint and appointment repositories | Existing appointments must remain valid when resources are edited or deactivated. |
| Auth identity mapping | migration 0003, nullable legacy subject in 0004 | Account linkage must use authoritative issuer/subject mappings, never email matching. |
| Global authority and audit | migrations 0007/0008 and M5 services | Global authority remains separate from clinic operations; it does not imply operational clinic permissions. |
| HTTP and frontend scaffold | `backend/src/http.rs`, `frontend/src/App.tsx`, `PlatformAdministration.tsx` | Candidate management contracts may be specified; routes/UI are not implemented here. |

Missing capabilities include account-link lifecycle, association/schedule management application services, management HTTP routes, and the corresponding frontend workflow. M6.3-B now provides guarded service persistence and extends operational audit persistence; existing records remain distinct from those management capabilities.

## 3. Ubiquitous language

- **Clinic:** tenant and boundary for memberships, professionals, services, schedules, and appointments.
- **Clinic membership:** a user's contextual relationship with one clinic, with active/inactive status and one or more roles.
- **Owner, Secretary, Professional:** clinic roles; they are not Keycloak roles and do not imply global administration.
- **Professional record:** clinic-owned operational resource used by catalog and booking. It is distinct from a user account.
- **Professional account linkage:** an explicit relationship between a professional record and a BookFlow `UserId`; it is not an email match.
- **Service:** clinic-owned bookable catalog resource with active state and business attributes.
- **Schedule:** professional availability rule expressed in the clinic timezone; generated availability is not a persisted appointment.
- **External identity:** exact `(issuer, subject)` mapping in `user_auth_identities`.
- **Global administrator:** platform authority from the M5 global authority model, independent of clinic membership.

## 4. Aggregate and transaction boundaries

1. **Clinic context** owns clinic identity, slug, timezone, and lifecycle/publication state.
2. **Membership** owns a user's clinic roles and status. Owner assignment/revocation remains an audited, protected operation.
3. **Professional** owns professional profile, clinic ownership, active state, and at most one account-link reference.
4. **Service** owns service name, duration in minutes, price in cents, and active state. The current schema has no description or currency column; M6.3-A does not invent either field. Links to professionals must be same-clinic.
5. **Schedule/availability** owns normalized weekly rules and validates day, time, timezone, overlap, and ownership.
6. **Account linkage** is an explicit identity relationship, resolved by `UserId` and exact issuer/subject mapping. Email is never an identity key.

Resource mutations must be authorized in clinic context and committed transactionally. Repositories should remain separate from `AppointmentRepository`; existing appointment and patient data must not be rewritten by management operations.

## 5. D01–D10 classification

| Decision | Classification | Specification position |
|---|---|---|
| D01 membership key | Already established by M4 | Preserve multiple clinic memberships, normalized membership roles, and clinic/user tenant identity. |
| D02 professional ownership | Already established | Keep `professionals.clinic_id`. |
| D03 account reference | Compatible proposal | Do not add email-based identity; use explicit `UserId` linkage. |
| D04 linkage cardinality | Approved M6-D11 | Zero/one link per professional; one professional link per UserId per clinic; cross-clinic reuse is allowed; Professional membership is required. |
| D05 lifecycle | Approved M6-D13 | Create, modify, deactivate, and reactivate; no physical deletion; history is preserved. |
| D06 appointment preservation | Already established | Keep appointment rows and exclusion constraints intact. |
| D07 time handling | Approved M6-D15 | Weekly half-open intervals, adjacent allowed, overnight prohibited, clinic IANA timezone, UTC appointments. |
| D08 public exposure | Approved M6-D16 | Draft clinics may configure resources; new bookings require published clinic and active/associated resources. |
| D09 contextual authorization | Already established | Reuse active membership and M5 authorization patterns. |
| D10 global authority | Already established | Keep global authority independent of Keycloak roles and clinic roles. |

## 6. Proposed authorization matrix

| Action | Owner | Secretary | Professional | Global administrator |
|---|---:|---:|---:|---:|
| Read clinic and authorized management resources, active or inactive | Yes | Yes | Yes | No, unless independently authorized by clinic membership |
| List memberships | Yes | Yes | No | No, unless independently authorized by clinic membership |
| Manage permitted non-owner memberships | Yes | No | No | No, unless independently an active clinic Owner |
| Create/update/deactivate/reactivate professionals | Yes | No | No | No, unless independently authorized by clinic membership |
| Read services | Yes | Yes | Yes | No, unless independently authorized by clinic membership |
| Create/update/deactivate/reactivate services | Yes | No | No | No, unless independently authorized by clinic membership |
| Read professional-service associations | Yes | Yes | Yes | No, unless independently authorized by clinic membership |
| Manage professional-service associations | Yes | No | No | No, unless independently authorized by clinic membership |
| Link/unlink professional account | Yes | No | No | No, unless independently authorized by clinic membership |
| Create/update/deactivate/reactivate services and associations | Yes | No | No | No, unless independently authorized by clinic membership |
| Configure professional schedules | Yes | No | No | No, unless independently authorized by clinic membership |
| Read all clinic schedules | Yes | Yes | No | No, unless independently authorized by clinic membership |
| Read own linked professional schedule | Yes | Yes | Yes, linked record only | No, unless independently authorized by clinic membership |

Every sensitive operation must authenticate first, resolve the exact clinic context, verify the active membership and union of roles, then validate the requested resource. Missing, inactive, and cross-clinic memberships grant no permissions. Global authority alone grants no operational access to professionals, services, schedules, staff, patients, or appointments. No direct-access-grant change is implied.

M4 rules remain normative: users may have multiple clinic memberships and multiple roles within an active membership; Secretary may list memberships; only Owner may administer permitted non-owner memberships; self-management and Owner-target restrictions remain unchanged. M5 rules remain normative: global administrators exclusively manage Owner assignment/revocation and clinic publication, with last-active-Owner protection. There is no implicit authority transfer between platform and clinic scopes.

## 7. Domain invariants

- Every managed resource belongs to exactly one clinic; cross-clinic references are rejected.
- Names, slugs, duration, price, and active-state transitions obey existing domain rules and approved contracts.
- A service-professional association is same-clinic and cannot silently create a second clinic ownership.
- A professional account link uses `UserId` backed by exact issuer and subject; email is not sufficient.
- Weekly schedule rules use valid day values, positive half-open intervals, clinic IANA timezone, no overlaps, adjacent intervals allowed, and no overnight intervals. DST gap/fold behavior must be documented from the actual chrono/timezone implementation before schedule coding; M6 does not add timezone editing, holidays, or exceptions.
- Availability excludes inactive professionals/services, unpublished clinics, invalid associations, and existing appointments, while preserving appointment history.
- Services and professionals are clinic-owned and many-to-many; cross-clinic associations are rejected and association removal preserves appointments. Existing service/appointment data must be inventoried before migration design; never assign every existing service implicitly.
- Operational mutations reuse the clinic-row coordination lock: begin transaction, lock clinic, reload current actor membership, authorize, validate tenant/resource identity, mutate and audit, then commit. The platform authority lock must not be acquired after the clinic lock. Booking creation must use the same clinic coordination strategy and eligibility checks so deactivation cannot race into an invalid booking.

## 8. M6.2-C professional HTTP contracts

Base path: `/api/v1/management/clinics/{clinic_id}`.

| Method | Candidate resource | Purpose |
|---|---|---|
| GET | `/` | Read authorized clinic context. |
| GET | `/memberships` | List memberships. Secretary may list; mutation remains Owner-only. |
| PUT | `/memberships/{user_id}` | Change an allowed non-owner membership state/roles. |
| GET/POST | `/professionals` | List/create clinic professionals. |
| GET/PATCH | `/professionals/{id}` | Read/update a professional. |
| POST | `/professionals/{id}/deactivate` | Deactivate without deleting history. |
| POST | `/professionals/{id}/reactivate` | Reactivate without deleting history. |
| PUT/DELETE | `/professionals/{id}/account` | Link/unlink an exact BookFlow user. |
| GET/POST | `/services` | List/create services. |
| GET/PATCH | `/services/{id}` | Read/update a service. |
| POST | `/services/{id}/deactivate` | Deactivate without deleting history. |
| GET/PUT | `/professionals/{id}/schedule` | Read/replace normalized schedule rules. |

M6.2-C registers the six professional routes under the namespace above: collection GET/POST, item GET/PATCH, and explicit deactivate/reactivate POST routes. Responses expose only `professional_id`, `clinic_id`, `name`, and `active`. Creation and rename accept exactly `{ "name": "..." }`; lifecycle routes accept an empty body or `{}` and reject unexpected fields. Collection reads include active and inactive records, default to limit 50, accept limits 1–100, and use the existing opaque `name|UUID` keyset cursor. Cursor values are validated independently of the original record's existence.

The implemented HTTP behavior uses: 401 missing/invalid authentication; 403 valid but unlinked identity or insufficient permissions in a visible clinic; 404 absent/invisible clinic or absent professional in an authorized clinic; 400 invalid request; 409 supported business/concurrency conflict; 500 unexpected persistence/integrity failure; and 503 identity-provider unavailability. Authentication and exact identity resolution precede sensitive path/body validation and resource lookup. Global authority does not bypass clinic membership. Corrupt persisted domain values map to a safe 500 response.

## 9. Persistence and transaction questions

M6.2 and M6.3-B use additive operational-audit migrations only; later increments must review whether the current schema needs explicit service-professional ownership constraints, account-link uniqueness, or schedule overlap protection. Preserve all existing IDs, appointments, patient profiles, identity mappings, and M5 audit records. Do not modify accepted historical migrations.

Use explicit transaction boundaries and the approved clinic-row lock order for membership/resource mutations. Do not grant authority through SQL. Any M6 audit extension must identify authenticated internal actor UserId, clinic, operation, target, previous/resulting state, and persisted timestamp before coding. Rejected operations and effective no-ops do not create mutation audit records.

## 10. Test strategy

Tests should cover value-object and aggregate invariants, same-clinic and cross-clinic authorization, account-link identity resolution, deactivation with historical appointments, schedule overlap/timezone/DST behavior, PostgreSQL constraints and concurrency, HTTP error contracts, and frontend authorization/tenant isolation. Report actual executable counts and coverage from the command output; do not invent inventory totals.

## 11. M6.2 professional management contract

### Existing persistence findings

The actual schema in `backend/migrations/0001_initial.sql` stores `professionals` with `id`, `clinic_id`, `name`, and `active`; the clinic foreign key is enforced. Migration 0002 adds the active catalog/schedule model. Appointments reference `professional_id`, `service_id`, and clinic context and retain temporal exclusion integrity. The existing Rust domain exposes professional summaries and booking/availability behavior, but no complete Professional management aggregate or account-link field. Existing professional-service persistence and constraints must be inspected during M6.2 before proposing a relationship migration; no blanket association of existing services is permitted.

M6.2-B persists professionals through a focused repository using the existing `professionals` table and its `(id, clinic_id)` integrity key. Creation always generates a server-side UUID; duplicate names are allowed; creation is not idempotent and has no idempotency-key infrastructure. Management reads include active and inactive records. Lists use deterministic `(display_name ASC, id ASC)` keyset ordering, default limit 50, maximum limit 100, and an opaque cursor containing the ordering values. Invalid cursors are rejected safely. A name change between requests can move a record across a page boundary; snapshot pagination is deliberately not introduced.

### Normative aggregate and contract

The Professional aggregate has a typed `ProfessionalId`, `ClinicId`, validated non-empty name, and active state. `id` and `clinic_id` are immutable. The name is mutable. Active-to-inactive and inactive-to-active are explicit, idempotent lifecycle operations; physical deletion is not supported. Deactivation must preserve existing appointments and removes the professional from new booking eligibility. Reactivation makes the professional eligible only when all other publication, service-association, schedule, and appointment constraints pass.

Creation requires an authorized Owner, clinic identity, and validated name. M6.2 does not implement account linkage, service associations, or schedules; linkage is deferred to M6.5. Candidate endpoints are `POST /api/v1/management/clinics/{clinic_id}/professionals`, `GET /professionals`, `GET /professionals/{professional_id}`, `PATCH /professionals/{professional_id}`, and explicit `POST .../deactivate` and `POST .../reactivate`. Owner-only mutation is required. A global administrator without active clinic membership is subject to normal clinic visibility and receives 404 when the clinic is not visible; valid but insufficient clinic context receives 403.

List responses require deterministic ordering (name, then typed ID) and bounded pagination with explicit limit/cursor semantics. Safe classifications are 400 invalid input, 401 unauthenticated, 403 insufficient contextual permission, 404 authorized-but-absent resource, 409 supported business or concurrency conflict, and 500 unexpected persistence or integrity failure. Cross-clinic identity must not leak through error details. Typed persistence error sources must remain intact and distinguish invalid client input from persisted integrity failures.

Mutation idempotency is required for deactivate/reactivate: repeating the effective state request returns the current representation and creates no audit mutation. Create/update semantics and any idempotency-key support must be fixed before implementation. Every effective mutation and its operational audit record commit atomically.

### Operational audit foundation

M6.2 requires a new additive migration unless review proves an existing table can safely support the model. It should introduce an independent operational audit table with a typed operation, `actor_user_id`, `clinic_id`, target type/ID, previous-state and resulting-state JSON (or equivalent typed payload), and `occurred_at` timestamp. Foreign keys to internal actor and clinic, non-null operation/actor/clinic/target fields, bounded payload size, and indexes by clinic/time and target are candidates for review. Tokens, external identity secrets, and unnecessary patient information are prohibited.

The repository/application boundary accepts a transaction-scoped audit helper. Migration 0009 adds independent operational audit records for professional create, rename, deactivate, and reactivate, with actor, clinic, typed operation/target, minimal previous/resulting state, database timestamp, clinic/time and target indexes, and same-clinic target referential integrity. Business mutation and audit insert share one transaction; rollback of either rolls back both. Rejected operations and effective no-ops create no mutation record. Audit records have no automatic expiration or deletion in M6. M6.5 must extend the same model to existing M4 membership mutations without misrepresenting them as global-authority operations. Do not create an event-sourcing framework or modify accepted migrations.

**BF-M6-016 — deferred technical debt:** repository list SQL and pagination logic are currently duplicated between `PostgresProfessionalRepository::list` and the authorized service list boundary. Refactoring this duplication is deferred; it is not a reason to expand the repository API or redesign the persistence architecture in M6.2.

### First executable TDD scenarios

Immediately test in M6.2: valid creation; invalid name/domain values; modification; deactivate/reactivate; idempotent lifecycle operations; cross-clinic rejection; Owner authorization; Secretary mutation rejection; Professional mutation rejection; global administrator without clinic membership rejection; existing appointment preservation; audit rollback; actor-authority revocation while waiting for the clinic lock; and concurrent booking versus professional deactivation. These final persistence scenarios are mandatory M6.2 acceptance scenarios. Booking eligibility is checked after the clinic-row lock inside the booking transaction. Automatic mutation retries are not introduced; persisted integrity failures remain internal persistence failures rather than arbitrary 400/409 classifications.

## 12. Technical debt and sequencing

| Item | Recommendation |
|---|---|
| BF-M3-TECH-001 | Address only alongside the affected repository increment; avoid a broad refactor. |
| BF-TECH-002 | Preserve the documented defer policy unless M6 makes it a direct blocker. |
| BF-M4-025 | Revisit with the relevant authorization/operations increment. |
| BF-M5-033 | Resolve before the first concurrent mutation implementation if it concerns transaction safety. |
| BF-M5-034 | Resolve with the first M6 persistence adapter if it concerns resource persistence. |
| BF-M5-041 | Defer unless the selected M6 path reuses it; do not duplicate an existing solution. |
| BF-M5-060 | Resolve with the first M6 frontend test increment. |

The issue tracker/source documents must be checked before labeling any item an active blocker.

## 13. Approved roadmap

- **M6.1 — Architecture specification:** this approved normative contract; acceptance is documented decisions, boundaries, matrix, contracts, risks, and review evidence.
- **M6.2 — Professional management and minimum operational audit foundation:** professional lifecycle/domain, repository/application contract, additive audit foundation, authorization, persistence tests, and the scenarios above.
- **M6.3 — Service management and professional-service associations:** service lifecycle and explicit many-to-many associations; no silent historical reassignment.
- **M6.4 — Weekly schedule management:** recurring half-open intervals, overlap rules, clinic IANA timezone, DST behavior, and availability integration.
- **M6.5 — Staff management and professional account linkage:** membership operations and exact UserId linkage with transactional unlink on role revocation/deactivation.
- **M6.6 — Operational management frontend:** approved workflows, existing authentication/styling, and frontend regression tests.
- **M6.7 — UAT, regression and remote CI:** isolated acceptance, evidence classification, quality gates, and remote verification.

Each increment requires its own domain, persistence, authorization, HTTP/UI (where applicable), regression, and acceptance criteria. No arbitrary test-count target is imposed.

## 14. Approved decision register

M6-D11 through M6-D18 are **APPROVED on 2026-12-12** and are normative: professional account linkage; operational permissions; resource lifecycle; professional-service associations; weekly schedules; publication and availability; concurrency; and operational audit. Their full rules are recorded in sections 3, 6, 7, 8, 9, and 11.

Remaining implementation decisions are limited to concrete schema representation (including whether an association table is needed), exact typed payload/error shapes, pagination cursor format, audit payload encoding/retention, and the documented DST gap/fold behavior. These are implementation details and must not weaken the approved decisions.

## 15. M6.2-B/C acceptance status

M6.2-B persistence acceptance is complete locally. BF-M6-020 is resolved: Cargo `--list` confirms the accepted 166-test M5 integration inventory remains present, and the three M6 professional suites add 6 persistence, 1 migration, and 3 concurrency tests. The final pre-M6.2-C inventory is therefore 121 library, 3 CLI, and 176 integration tests, for 300 executable Rust tests. The earlier 295 report was a documentation arithmetic error.

The professional persistence acceptance covers authorized reads and mutations, deterministic pagination validation, strict persisted-name hydration, rejection isolation, direct operational authorization, migration 0009 preservation and constraint checks, and atomic creation/rename audit rollback. BF-M6-019 is resolved: the patient-without-membership fixture now persists and verifies a valid `patient_profiles` row while retaining no clinic membership, and all read/list/mutation `NotFound` and before/after snapshot assertions remain in place.

The three concurrency executables remain preserved and passed five internal repetitions each, for fifteen successful scenario iterations: actor revocation while waiting, professional deactivation before booking, and booking before professional deactivation. Evidence distinguishes local acceptance from remote CI verification; no remote CI result is asserted here.

Known concurrency-test limitations are documented and accepted for this increment: the appointment fixture uses fixed future dates; audit assertions do not yet inspect every individual audit field in every repetition; and spawned-task completion is awaited without an explicit bounded join timeout after the control lock is released. These limitations do not reopen the accepted production lock ordering or concurrency implementation.

BF-M6-016 remains deferred technical debt: repository list SQL and authorized-service pagination logic are duplicated. Historical TDD evidence remains limited to the executable unit, persistence, migration, and concurrency assertions reported above; it is not a substitute for remote CI verification or future HTTP/frontend acceptance.

M6.2-C local HTTP acceptance adds two focused suites: authentication/route-registration coverage and real PostgreSQL router integration. The suites verify all six routes, authentication precedence, unlinked and unavailable identities, safe error envelopes, draft-clinic creation, generated IDs, normalized no-op rename, lifecycle idempotency, role-based reads/mutations, global-administrator visibility, cross-clinic isolation, inactive listing, cursor pagination, validation, audit effects, and corrupt persisted-name handling. Local acceptance is distinct from remote CI verification; no remote CI evidence is claimed.

The final local M6.2-C.1 Cargo inventory is 121 library tests, 3 CLI tests, and 181 integration tests, for 305 executable Rust tests. The complete `--all-targets --all-features` regression passed 305/305 with zero failures, ignored tests, or filtered tests. The additional integration test is the BF-M6-021 cursor round-trip regression.

Professional cursors remain opaque `name|UUID` values. The server decodes from the final separator with `rsplit_once('|')`, validates the strict persisted name and UUID, and clients send the cursor as a URL-encoded query parameter. Names containing separators, Unicode, and URL-sensitive characters are valid.

## 16. M6.3-A service domain and persistence inventory

### Actual schema and runtime behavior

The authoritative service schema is in `backend/migrations/0001_initial.sql` and `0002_catalog_availability.sql`:

| Concern | Verified implementation |
|---|---|
| Identity and tenant | `services.id UUID PRIMARY KEY`, `services.clinic_id UUID NOT NULL REFERENCES clinics(id)`, plus `UNIQUE (id, clinic_id)`. |
| Business attributes | `name TEXT NOT NULL`, `duration_minutes INTEGER NOT NULL CHECK (duration_minutes > 0)`, and `price_cents INTEGER NOT NULL CHECK (price_cents >= 0)`. There is no description and no currency column. |
| Lifecycle | Migration 0002 adds `active BOOLEAN NOT NULL DEFAULT TRUE`. Existing catalog reads filter `active`; availability and booking reject inactive services through their service lookup. |
| Professional association | `professional_services` has primary key `(professional_id, service_id)` and composite foreign keys `(professional_id, clinic_id)` to `professionals` and `(service_id, clinic_id)` to `services`. This already prevents a cross-clinic association and duplicate pair. |
| Appointment integrity | `appointments` has clinic-scoped composite foreign keys to both professional and service, preserves `starts_at`/`ends_at`, and uses the existing professional/time exclusion constraint. Association removal therefore must not delete appointments; the current default foreign-key behavior also prevents deleting referenced resources. |
| Catalog/availability/booking | `backend/src/persistence.rs` loads active services for clinic detail, requires active service plus an existing `professional_services` row for availability, and repeats active/association checks before appointment insertion. |

The existing fixtures are explicit rather than inferred: `backend/tests/postgres_availability.rs` inserts a clinic, professional, service, and association; migration and persistence tests insert representative appointments and associations. Appointments prove a valid historical service reference, not that every current service is offered by every professional. No M5 UAT data was inspected or modified.

### M6.3-A aggregate contract

`backend/src/clinic.rs` now contains the typed `ServiceId`, validated `ServiceName`, and clinic-owned `Service` aggregate. It preserves the existing database semantics without introducing arbitrary maximum lengths, currency rules, descriptions, or required fields:

- `ServiceId` and `ClinicId` are immutable.
- Names reject blank input and normalize surrounding whitespace; internal Unicode and punctuation remain valid.
- Duration must be positive and price in cents must be non-negative.
- Creation is active; rehydration preserves the stored active state.
- Detail updates return `Updated` or `NoOp` and leave the aggregate unchanged on invalid numeric input.
- Deactivate/reactivate are explicit and idempotent; physical deletion is not part of the aggregate.

The aggregate is deliberately not wired to SQL, application services, HTTP, booking, availability, or frontend code in this increment. The existing `ServiceSummary` remains the read model used by catalog/availability code.

### Explicit authorization contract

`backend/src/clinic_authorization.rs` adds `ReadServices`, `CreateService`, `UpdateService`, `DeactivateService`, `ReactivateService`, `ReadProfessionalServiceAssociations`, and `ManageProfessionalServiceAssociations`. Authorization continues to require the exact actor and clinic, an active membership, and the union of all roles in that membership. Owner grants all seven permissions; Secretary and Professional grant only the two read permissions; global authority alone grants none. Unit tests cover the Owner, Secretary, Professional, active/inactive, missing, and contextual-identity rules through the existing authorization boundary.

### Association strategy for a future persistence increment

The current `professional_services` table already implements the required many-to-many relationship, duplicate prohibition, and same-clinic integrity. A future management adapter should reuse it rather than add a parallel association table. It should retain the composite clinic foreign keys, a pair uniqueness constraint, and indexes suitable for both professional-to-services and service-to-professionals reads. Association removal must be a logical relationship removal only and must preserve appointments. New booking eligibility must require active clinic publication, active professional, active service, and an existing same-clinic association.

The following decisions remain intentionally deferred: whether management may create an association while either resource is inactive, whether deactivation should retain or separately mark an existing association, and the exact audit operation payload for association changes. The safe compatibility default is to preserve rows and reject new bookings until all eligibility conditions hold. No migration is justified by the M6.3-A inventory.

### Historical compatibility and future transactions

Existing associations are the only authoritative historical offering evidence. The implementation must not create a Cartesian product of existing professionals and services and must not infer current offerings solely from appointment rows. A future migration/adapter should preserve all existing association, appointment, service, and professional IDs, and require an explicit reviewed configuration or data mapping for any historical repair.

Future service and association mutations must follow the accepted M6 transaction contract: begin a transaction, lock the clinic coordination row, reload current membership, authorize the exact clinic context, validate resource ownership and active/publication rules, mutate and write an operational audit record atomically, then commit. Rejected operations and effective no-ops write no mutation audit. Booking must perform its eligibility check under the same clinic lock; the platform authority lock must never be acquired after the clinic lock. These requirements are recorded only; they are not implemented here.

### M6.3-A executable evidence and BF-M6-023

The new unit coverage is in `backend/src/clinic.rs` and `backend/src/clinic_authorization.rs` and covers service attribute validation, identity/tenant preservation, rehydration, update/no-op behavior, lifecycle idempotence, and the service permission matrix. A separate RED transcript was not retained because this increment was implemented as a small domain-contract addition rather than a behavior change to an existing executable path; the focused tests provide the GREEN evidence below.

The actual integration inventory resolves BF-M6-023 at 181 tests, not 180. The 23 named integration executables and counts are: `appointment_rules` 1; `clinic_membership_migrations` 8; `clinic_membership_repository` 32; `clinic_repository` 13; `global_authority_cli` 1; `global_authority_lifecycle` 8; `global_authority_migrations` 3; `global_authority_persistence` 7; `guarded_membership_mutations` 21; `http_auth` 8; `http_clinic_auth` 14; `http_clinic_postgres` 6; `http_platform_auth` 4; `http_platform_postgres` 5; `http_postgres` 5; `http_professional_auth` 3; `http_professional_postgres` 2; `identity_persistence` 13; `platform_administration` 7; `postgres_availability` 10; `professional_audit_migrations` 1; `professional_concurrency` 3; and `professional_persistence` 6. The actual M6.3-A `cargo --list` inventory is 126 library tests, 3 CLI tests, and 181 integration tests, for 310 executable Rust tests; the three new service tests and two new authorization tests account for the library increase from 121.

M6.2 accepted behavior and technical debt remain unchanged, including BF-M6-016 and the documented concurrency-test limitations. M6.3-A local quality evidence is distinct from remote CI evidence; no remote CI result is claimed.

## 17. M6.3-B service persistence and operational audit acceptance

M6.3-B resolves BF-M6-024 through BF-M6-026. `ServiceName::from_persisted` now follows the strict ProfessionalName hydration convention: blank, whitespace-only, and noncanonical persisted names are integrity failures; valid Unicode and internal whitespace are preserved without rewriting historical rows. Service tests cover exact update attributes, zero price, invalid numeric creation/update/rehydration, complete lifecycle state, no-op transitions, identity, and clinic ownership. Authorization tests exercise every service and association permission for missing/inactive memberships, wrong actor, wrong clinic, and multiple-role union.

`backend/src/service_persistence.rs` adds `PostgresServiceRepository` and `GuardedServiceService`. It supports clinic-scoped reads, deterministic `(name,id)` pagination with limits 1–100, active/inactive management listing, server-generated IDs, draft-clinic configuration, strict hydration, create/update/deactivate/reactivate, and Owner-only mutation. Secretary and Professional roles are read-only. Global authority without an independent clinic membership has no service access. Rejected and effective no-op mutations create no audit rows.

Migration `0010_service_operational_audit.sql` extends the existing `clinic_operational_audit` enums and table. It does not modify migrations 0001–0009 and does not create a service audit table. Existing professional rows retain their audit behavior; typed professional/service target columns and database-enforced composite foreign keys preserve same-clinic integrity for both target kinds. The migration uses textual enum comparisons and does not consume newly added enum values before the migration transaction commits. Migration metadata, rerun behavior, historical application data, service target SQLSTATE, and focused audit constraints are covered by the existing migration acceptance suite plus `service_persistence.rs`.

The actual booking path is `book_at` → `PostgresAppointmentRepository::service_duration_and_offering` → `PostgresAppointmentRepository::create`. The pre-lock lookup remains useful for schedule validation, while `create` now rechecks, after the clinic `FOR UPDATE` lock, service existence/active state, same-clinic professional-service association, and current duration. A stale precomputed end instant is rejected safely as an invalid professional-service request; existing appointment IDs, references, timestamps, status, and price semantics are unchanged. Service deactivation therefore cannot create a new appointment, and duration changes cannot silently persist an interval calculated from stale data. Association mutation and deterministic service concurrency acceptance remain deferred to M6.3-B.1.

Focused acceptance passed: `service_persistence` 4/4, `professional_persistence` 6/6, and `professional_audit_migrations` 1/1. The complete local regression passed 315/315: 127 library tests, 3 CLI tests, and 185 integration tests, with zero failures, ignored, or filtered tests. The four new integration tests are in `service_persistence.rs`; the prior 181 integration tests remain present. Local evidence is distinct from remote CI evidence.

Remaining limitations: association lifecycle mutations are not implemented; service HTTP/frontend workflows are not implemented; service-specific deterministic concurrency scenarios are deferred to M6.3-B.1; and no price snapshot or payment model is introduced because none exists in the current schema.

## 18. M6.3-B.1 service booking concurrency acceptance

M6.3-B.1 resolves BF-M6-028, BF-M6-029, and BF-M6-030 through `backend/tests/service_concurrency.rs`. The four executable scenarios each ran five iterations, for 20/20 successful iterations:

- `service_deactivation_precedes_waiting_booking`: deactivation committed first; the waiting booking returned `NotFound`; service became inactive; association/professional state remained unchanged; exactly one `service_deactivate` audit recorded the active-to-inactive transition.
- `booking_precedes_service_deactivation_and_is_preserved`: booking committed first; the appointment's full identity, references, timestamps, and status were preserved; deactivation then committed; reactivation restored eligibility and a later booking used the active service.
- `service_duration_update_rejects_stale_waiting_booking`: the update committed 30 to 45 minutes; the waiting booking with its original precomputed end was rejected as `InvalidProfessionalService`; no appointment was inserted; a fresh booking used 45 minutes.
- `booking_precedes_duration_update_and_is_preserved`: the original 30-minute appointment remained unchanged after the update; a later non-overlapping booking used the new 45-minute duration.

The tests use the accepted recursive `pg_blocking_pids` observer, independent operation connections, a deterministic control transaction, bounded waiter observation, distinct backend PIDs, and recorded direct/transitive blocker chains. The first failed attempt was diagnosed as disposable-test pool exhaustion under parallel scenario setup; the second exposed an invalid `min(jsonb)` test query. Neither indicated a production defect. The final focused run used one test thread to serialize disposable databases and passed all 20 iterations.

BF-M6-027 remains grouped with BF-M6-016: pagination/query duplication is deferred technical debt. Association-removal concurrency is not accepted here and belongs to M6.3-C after association management exists. No association mutations, HTTP, frontend, migration, or production synchronization changes were made in this increment.

## 19. M6.3-C.1 professional-service association management

M6-D19 through M6-D25 are now implemented: effective assignment requires active professional and service resources; deactivation preserves relationships; removal is allowed for inactive resources; repeated assignment is a no-op even for inactive existing relationships; removing an absent relationship is a no-op when both resources exist in the authorized clinic; management reads include inactive-resource associations; and only effective assignment/removal writes audit records.

`backend/src/professional_service_persistence.rs` provides guarded bidirectional listing, assignment, and removal over the existing `professional_services` table. Queries require `ReadProfessionalServiceAssociations`; mutations require `ManageProfessionalServiceAssociations`. Operations use the clinic coordination lock, reload membership, resolve both resources inside the authorized clinic, and commit effective join-row plus audit changes atomically. Pagination is deterministic by UUID with limits 1–100. Missing/cross-clinic resources are `NotFound`, insufficient membership is denied, and inactive-resource assignment is a business conflict.

Migration `0011_professional_service_audit.sql` extends the existing audit enums and stores immutable professional/service IDs with clinic-scoped foreign keys. It deliberately does not reference the mutable association row, so audit history survives association removal. Existing professional and service audit constraints remain preserved. No association table or historical backfill was added.

Dedicated PostgreSQL acceptance covers bidirectional associations, duplicate and absent no-ops, inactive-resource rules, cross-clinic isolation, role authorization, deterministic listing, audit exactness, assignment/removal rollback, appointment preservation, removal-driven booking rejection, availability restoration after reassignment, and deactivation preservation. The focused suite passed 4/4. Association concurrency, HTTP, and frontend acceptance remain outside this increment; deterministic removal-versus-booking belongs to M6.3-C.2. BF-M6-031 remains a concurrency-test robustness limitation until that increment.

The current executable inventory after this increment is 127 library tests, 3 CLI tests, and 193 integration tests, for 323 executable Rust tests. The prior 319 baseline is preserved plus this four-test association suite and the two migration-metadata updates do not add executable tests.

## 20. M6.3-C.2 association booking concurrency acceptance

The focused suite `backend/tests/professional_service_concurrency.rs` passed both required scenarios for five iterations each, 10/10 total:

- `association_removal_precedes_waiting_booking`: removal committed before the waiting booking revalidated eligibility. The association disappeared, professional/service state remained active, the booking returned `InvalidProfessionalService`, no appointment was inserted, and exactly one removal audit contained the correct actor, clinic, professional/service targets, and associated true-to-false state.
- `booking_precedes_association_removal_and_is_preserved`: booking committed first, removal then committed, the complete appointment identity/reference/timestamp/status snapshot remained unchanged, a subsequent booking was rejected, reassignment through the guarded production service restored eligibility, and a fresh booking succeeded.

The tests use independent bounded pools, dynamic future Thursday fixtures matching the persisted schedule, a control transaction, recursive `pg_blocking_pids` observation, distinct backend PIDs, transitive blocker evidence, bounded task completion, and no production synchronization. Association removal was demonstrated to reject only after the post-lock booking eligibility check.

The current local executable inventory is 127 library tests, 3 CLI tests, and 195 integration tests, for 325 executable Rust tests. The complete regression remains deferred to final M6.3 persistence acceptance.

BF-M6-031 is addressed by the bounded, identity-based concurrency harness described above. BF-M6-032, BF-M6-033, and BF-M6-034 remain open until the targeted C.3a acceptance below is executed; the C.2 scenarios themselves do not constitute complete association persistence acceptance.

## 21. M6.3-C.3 final persistence quality gate

The final persistence increment closes the association acceptance scope without changing production authorization or booking design. BF-M6-031 was corrected in the test harness: all nine concurrency tests use future Thursday fixtures matching the persisted weekly schedule, recursive `pg_blocking_pids` evidence, distinct waiter PIDs, bounded waiter observation, and bounded task cleanup with abort on timeout. The three concurrency executables retain five internal repetitions each, for 15 successful association/professional scenarios plus the four service scenarios already accepted; internal repetitions are not additional executable tests.

Association acceptance now covers draft clinics, multiple resources, inactive-resource listings, repeated assignment no-ops, inactive removal, role authorization, global authority without membership, missing/inactive membership, actual cross-clinic resources, and complete bidirectional deterministic pagination. The sequential availability regression verifies eligibility, booking, removal-driven availability/booking rejection, appointment preservation, reassignment restoration, and deactivation preservation. BF-M6-032 is closed by `owner_manages_bidirectional_associations_and_noops` and `inactive_and_cross_clinic_lifecycle_rules_are_enforced`. BF-M6-033 is closed by `association_audit_failure_rolls_back_assignment_and_removal`, which compares complete association and operational-audit snapshots for both injected failures and asserts exact successful audit fields. BF-M6-034 is closed by `migrations_0010_and_0011_preserve_history_and_enforce_association_audit`, which stages the actual SQLx migrator through 0009, 0010, and 0011, compares seeded historical snapshots, validates service and association audit constraints, verifies rerun/checksum metadata, and confirms audit history survives association deletion.

The local final inventory remains 127 library tests, 3 CLI tests, and 196 integration tests, for 326 executable Rust tests. Concurrency acceptance is 45/45 internal iterations across nine executable tests: Professional 15, Service 20, and Association 10. Local acceptance is separate from remote CI verification; no remote result is claimed here. BF-M6-016 and BF-M6-027 remain technical debt for pagination duplication. The concurrency evidence still has the documented limitations of fixed future appointment dates within each run, incomplete assertions over every individual audit JSON field, and no explicit bounded join timeout for the final non-spawned assertions.

## 22. M6.3-D.1 service application and HTTP integration

The production router now exposes six authenticated service-management endpoints under `/api/v1/management/clinics/{clinic_id}/services`: collection GET/POST, item GET/PATCH, and deactivate/reactivate POST routes. `main.rs` composes these routes with the existing clinic, platform, and professional routers through `router_with_platform_and_professionals_and_services`; association HTTP routes remain deferred to M6.3-D.2.

Service responses contain `service_id`, `clinic_id`, `name`, `duration_minutes`, `price_cents`, and `active`. Create and PATCH requests require exactly `name`, `duration_minutes`, and `price_cents`; lifecycle requests accept an empty body or `{}`. ServiceName validation remains strict without an arbitrary length limit, integer duration/price validation rejects invalid values while allowing zero price, and normalized equivalent PATCH requests are no-ops without additional audit. Existing GuardedServiceService authorization and clinic-lock re-evaluation remain authoritative.

Service pagination uses deterministic `(name,id)` keyset ordering, default limit 50, explicit limits 1–100, opaque URL-encoded cursors, final-separator decoding, and strict canonical-name/UUID validation. Service cursors containing Unicode, pipes, and URL-sensitive characters round-trip through HTTP. Safe error envelopes preserve the established 401/403/404/400/409/500 semantics without exposing persistence diagnostics.

The focused targets `http_service_auth` and `http_service_postgres` passed 1/1 each. They cover all six route registrations, authentication precedence, unlinked and identity-failure responses, draft-clinic creation, generated identity, zero price, read/update/no-op/lifecycle behavior, effective audit counts, inactive management state, duplicate-name pagination, cursor encoding, and invalid DTO validation. The complete local inventory is now 127 library tests, 3 CLI tests, and 198 integration tests, for 328 executable Rust tests. All 328 passed with no ignored or filtered tests; format, check, clippy, and diff checks passed. Remote CI remains unverified.

The targeted residual acceptance corrections also passed: the global administrator without clinic membership is persisted and denied operational association access, complete association page IDs are compared against UUID-ordered persistence, and service audit records are compared field-for-field across migration 0011 while additive typed columns are accounted for. BF-M6-016 and BF-M6-027 remain deferred pagination technical debt. Association HTTP endpoints, frontend work, schedule management, account linkage, and audit APIs remain outside this increment.

## 23. M6.3-D.2 association HTTP and final M6.3 acceptance

The production router now exposes four authenticated association endpoints under `/api/v1/management/clinics/{clinic_id}`: GET professional services, GET service professionals, PUT assignment, and DELETE removal. The routes use `GuardedProfessionalServiceAssociationService`, preserve clinic-lock authorization, and are composed by `main.rs` with the public, clinic, platform, professional, and service routes. No association repository or parallel authorization path was introduced.

Association listings return UUID-only `items` plus an opaque `next_cursor`, use UUID keyset ordering, default limit 50, explicit limits 1–100, and reject malformed or nil cursors. PUT and DELETE accept no body or `{}`, return empty 204 responses for effective operations and authorized no-ops, and preserve the established 400/401/403/404/409/500/503 error classifications. Inactive-resource listing and removal follow the accepted persistence contract; assignment of a new inactive pair remains a conflict.

The focused association targets `http_association_auth` and `http_association_postgres` passed 1/1 each. They verify all four routes, authentication precedence, unlinked and identity-failure responses, draft-clinic assignment/removal, empty 204 bodies, both listing directions, UUID continuation, repeated PUT/DELETE no-ops, effective audit count, and unexpected-body rejection. The final minor pagination correction preserves returned UUID order when comparing against the expected persisted order; actual results are no longer sorted before assertion.

BF-M6-035 service HTTP acceptance remains covered by `http_service_auth` and `http_service_postgres`, including persisted lifecycle/audit effects, cursor and duplicate-name pagination, validation, and authenticated routing. The final local inventory is 127 library tests, 3 CLI tests, and 200 integration tests, for 330 executable Rust tests; all passed with zero failures, ignored, or filtered tests. Format, check, clippy, and diff checks passed. Local evidence is distinct from remote CI evidence. BF-M6-016 and BF-M6-027 remain deferred pagination technical debt. M6.3-D.2 completes local M6.3; frontend work and M6.4 remain out of scope.

## 24. M6.4-A weekly schedule domain and authorization

### Preflight acceptance

Before this increment, the existing service and professional-service association HTTP targets were rerun against a disposable PostgreSQL 17 instance. `http_service_postgres` passed 1/1 and `http_association_postgres` passed 1/1. Their previously accepted route, persistence, tenant, pagination, lifecycle, audit, and safe-error assertions remain green. No M5 UAT or historical database was used. The broader BF-M6-035/BF-M6-036 matrix remains an integration-acceptance follow-up where the existing targets do not yet expose every requested role/provider/body permutation; this increment does not claim those unimplemented HTTP assertions.

### Schedule schema and current timezone behavior

The current authoritative table is `professional_schedules` from migration `0002_catalog_availability.sql`: it has an immutable UUID row identity, `professional_id`, PostgreSQL `SMALLINT day_of_week` constrained to `0..6`, SQL `TIME start_time`/`end_time`, `end_time > start_time`, uniqueness by professional/day/start/end, and a professional lookup index. `0` is Sunday because the existing availability query uses PostgreSQL `EXTRACT(DOW ...)`. The new domain type `DayOfWeek` preserves that numbering. Empty schedules are allowed by the current schema and represent no weekly windows.

The existing availability implementation interprets schedule times as local clinic wall-clock values and converts them with `AT TIME ZONE` using the clinic's IANA timezone. Appointment instants remain `timestamptz` and intervals remain half-open. DST gaps/folds are therefore characterized by PostgreSQL's current timezone conversion behavior; M6.4-A does not introduce a new gap/fold policy, and a future persistence/availability increment must characterize and test the exact chosen behavior before changing it.

### Pure schedule aggregate

`backend/src/schedule.rs` adds `WeeklyScheduleInterval`, `ProfessionalWeeklySchedule`, `ScheduleReplacementTransition`, and the database-compatible `DayOfWeek`. Construction rejects invalid intervals, duplicate intervals, and overlaps; adjacency is accepted. Intervals normalize deterministically by day/start/end. Replacement validates the complete candidate before mutating, preserves professional identity, returns `NoOp` for an equivalent normalized candidate, and leaves the prior aggregate unchanged for an invalid replacement. Multiple intervals and an empty schedule are supported. This is domain-only: no schedule repository, migration, HTTP route, availability change, booking change, or frontend change is included.

### Schedule authorization contract

`Permission` now includes `ReadClinicSchedules`, `ReadOwnProfessionalSchedule`, and `ManageProfessionalSchedules`. Owners can read and manage; Secretaries can read all schedules but cannot manage; Professionals receive only the own-record read permission. `authorize_professional_schedule_read` requires an independently resolved internal `ProfessionalId` linkage and an exact match to the requested professional. It never infers linkage from a username, email, display name, or external/resource identifier. Missing, inactive, wrong-clinic, or mismatched linkage is denied. No account-linkage schema or workflow is introduced here; that remains M6.5 scope.

### Deferred persistence, audit, and booking coordination design

The future schedule adapter must preserve schedule row identity and clinic/professional ownership, use the existing `professional_schedules` constraints, and replace a professional's complete normalized weekly set atomically. Effective replacements should record a typed operational audit with actor, clinic, professional target, complete previous/resulting state, and database timestamp; rejected validation and equivalent no-ops must not create mutation records. The adapter must acquire the clinic coordination lock before authorization/resource reload and commit schedule rows plus audit atomically. Booking/availability must read the committed schedule under the accepted clinic coordination protocol and retain the existing active-resource, clinic-timezone, half-open-interval, and PostgreSQL concurrency guarantees. These are design requirements only and are not implemented in M6.4-A.

### Executable evidence and limitations

The M6.4-A baseline library suite passed 135/135 with `TEST_DATABASE_URL` configured. The schedule unit tests cover database day numbering, deterministic normalization, multiple intervals, half-open adjacency, invalid/duplicate/overlap rejection, empty schedules, replacement no-op, identity immutability, and unchanged state after invalid replacement. Authorization unit tests cover Owner/Secretary/Professional scope and explicit professional linkage. The focused preflight PostgreSQL HTTP targets passed 1/1 each. The complete integration regression is intentionally deferred by the M6.4-A brief; remote CI is not verified here.

BF-M6-016 and BF-M6-027 remain deferred pagination/query duplication technical debt. BF-M6-035 and BF-M6-036 remain tracked for a later complete HTTP acceptance matrix where not already covered by the existing focused targets. No schedule persistence, HTTP, availability, booking, frontend, migration, dependency, account-linkage, or M6.4-B work was started.

## 25. M6.4-A.1 schedule domain acceptance and temporal characterization

BF-M6-037 is resolved. `WeeklyScheduleInterval` now encapsulates its day, start, and end fields behind read-only getters; callers cannot construct or mutate an interval without the validated constructor. Zero-length, reversed, and overnight intervals are rejected. Sorting remains deterministic, multiple intervals per weekday remain supported, adjacency remains distinct and accepted, and no intervals are silently merged.

BF-M6-038 is resolved. `ProfessionalWeeklySchedule` now carries immutable typed `ClinicId` and `ProfessionalId` values plus normalized intervals. Replacement requires both identities to match; a clinic or professional mismatch returns `IdentityChanged` and leaves the complete aggregate unchanged. The domain clinic identity is expected to be derived from the persisted professional-to-clinic relationship by a future adapter; no database column or migration was added.

The strengthened unit suite covers nested and partial overlaps, duplicates, reversed/overnight intervals, adjacency, independent weekdays, complete ordering, equivalent replacement with reordered input, effective replacement state, empty replacement and repeated-empty no-op, invalid replacement snapshot preservation, and both identity boundaries.

### PostgreSQL TIME and Chrono characterization

The disposable PostgreSQL 17 characterization recorded:

| Input/operation | Actual result |
|---|---|
| `00:00:00` | SQLx round-trips as `NaiveTime 00:00:00`. |
| `23:59:59.999999` | SQLx round-trips with nanoseconds `999,999,000`. |
| `12:34:56.123456789` | PostgreSQL/SQLx rounds to `12:34:56.123457` (`123,457,000` ns); the schema has microsecond precision. |
| PostgreSQL `24:00:00` | PostgreSQL text remains `24:00:00`; SQLx `NaiveTime` decodes it as `00:00:00`. |
| PostgreSQL `23:59:60` | PostgreSQL accepts it and normalizes text to `24:00:00`; Chrono can represent a leap second as `23:59:59` plus a nanosecond value of `1,000,000,000`. |

BF-M6-039 therefore requires a future persistence contract to accept only values representable without ambiguity by the selected domain representation, preserve at most PostgreSQL's six fractional digits, and reject or explicitly normalize `24:00`/leap-second inputs before round-trip persistence. No arbitrary 15-minute or 30-minute granularity is imposed. Existing historical fixtures use minute-aligned values and contain no observed problematic `24:00`, leap-second, or sub-microsecond schedule values. A future adapter must choose whether end-of-day is represented as an explicit next-day boundary or rejected; it must not silently map `24:00` to midnight as a normal same-day interval.

### PostgreSQL timezone/DST characterization

The actual production conversion remains `($date + start_time) AT TIME ZONE clinic.timezone`, with appointment instants stored as `timestamptz`. Reproducible PostgreSQL 17 results were:

| Fixture | UTC result |
|---|---|
| `2027-07-01 09:00` in `America/Phoenix` | `2027-07-01 16:00Z` (non-DST zone). |
| `2027-03-14 02:30` in `America/New_York` (spring gap) | `2027-03-14 07:30Z`; PostgreSQL normalizes the nonexistent local time using its current timezone rules. |
| `2027-11-07 01:30` in `America/New_York` (fall fold) | `2027-11-07 06:30Z`; PostgreSQL selects the later/standard-time occurrence. |
| `2027-03-14 01:30..03:30` in New York | `06:30Z..07:30Z`, one elapsed hour. |
| `2027-11-07 01:30..02:30` in New York | `06:30Z..07:30Z`, one elapsed hour under the selected offsets. |

These are PostgreSQL's current conversion results, not an approved BookFlow gap/fold business policy. The future schedule/availability increment must choose and document whether gaps are rejected, shifted, or represented by no slots, and whether folds expose one or both occurrences. Changing that policy could alter availability and booking compatibility; it is intentionally not selected here.

### Adjacent-interval eligibility

The existing availability implementation merges adjacent UTC windows for slot generation, but the existing booking eligibility SQL checks a single `professional_schedules` row with `start_time <= local_start` and `end_time >= local_end`. Executable characterization with Monday `09:00–10:00` and `10:00–11:00` confirmed a `09:30–10:30` / 60-minute request is **not eligible** even though the raw window envelope is `09:00–11:00`. This is current behavior, not a new policy. Alternatives for M6.4-C are to retain per-row eligibility, make eligibility operate on the merged normalized window, or prohibit appointments spanning source intervals; no option is selected here, and intervals are not silently merged in the domain.

### Complete schedule authorization contract

Owners may read any professional schedule and manage schedules. Secretaries may read any schedule but cannot manage. Professionals may read only the explicitly linked internal `ProfessionalId`; linkage is resolved by a future trusted account-linkage/persistence boundary. `ReadOwnProfessionalSchedule` alone is insufficient: the requested clinic, active membership, authenticated actor, and independently resolved professional linkage must all match. Missing/inactive membership, wrong actor, wrong clinic, absent linkage, and another professional's record are denied. Multiple roles use the existing explicit union semantics; a Secretary role permits clinic-wide reads even when a Professional role is also present. No account linkage was implemented.

Focused evidence: the temporal characterization target passed 2/2; the library suite passed 137/137; formatting and all-target checks passed. The current `--all-targets --all-features -- --list` inventory is 342 tests: 137 library, 3 CLI, and 202 integration tests (the prior 200 plus the 2 temporal characterization tests). The full integration regression remains deferred to M6.4-B. BF-M6-035 and BF-M6-036 remain open as separate HTTP acceptance findings and are not closed by unchanged reruns. At the M6.4-A.1 boundary, no persistence, migration, HTTP, availability, booking, frontend, timezone, holiday, exception, or account-linkage implementation had been added; M6.4-B persistence is recorded in the following section.

## 26. M6.4-B weekly schedule persistence and operational audit

M6.4-B implements the approved weekly-schedule persistence boundary without changing HTTP, availability, booking, account linkage, or frontend behavior. The accepted temporal contract is microsecond precision: sub-microsecond values, leap seconds, `24:00`, overnight intervals, zero-length intervals, duplicates, and overlaps are rejected; adjacent intervals remain distinct. The domain preserves the PostgreSQL Sunday-based day numbering and normalizes interval order deterministically.

Migration `0012_professional_schedule_persistence.sql` is the first migration after 0011. It adds the schedule operational-audit enum values, schedule-specific integrity checks, the clinic-scoped professional target, and the GiST exclusion constraint `professional_schedules_no_overlaps`. Existing migrations 0001 through 0011 are unchanged. The dedicated migration acceptance suite applies the actual SQLx migrator, preserves schedule/appointment/global-audit snapshots, verifies checksum/version metadata and rerun behavior, and exercises the relevant SQLSTATEs for duplicate, overlap, invalid time/day, actor, clinic, operation, and target violations. A deliberately incompatible historical overlap fails migration 0012 without advancing the schema version.

`PostgresScheduleRepository` strictly hydrates persisted time text before constructing the domain aggregate, preventing PostgreSQL's `24:00` decode behavior from silently becoming midnight. `GuardedScheduleService` reads and replaces a complete professional schedule under the existing clinic coordination lock, reloads current membership, verifies the exact clinic/professional relationship, and commits schedule rows and operational audit atomically. Owners may manage schedules; Secretaries may read clinic schedules; Professionals may read only an independently linked own professional record. Global authority without clinic membership does not grant schedule access. Rejected operations and equivalent normalized replacements are no-ops with no mutation audit.

Effective replacement retains row UUIDs for unchanged `(day,start,end)` intervals, removes obsolete rows, creates UUIDs only for new intervals, and records complete previous/resulting schedule state with actor, clinic, professional target, operation, and database timestamp. The focused persistence suite passed 3/3, including authorization, identity retention, no-op behavior, rollback on injected audit failure, and corrupt-time rejection. The migration suite passed 2/2. The complete local backend regression passed 348/348 executable tests: 138 library, 3 CLI, and 207 integration tests, with zero failures, ignored, or filtered tests. This includes the three professional concurrency executables and two service/association concurrency families; their internal repetitions are not additional executable tests.

The final static checks passed: `cargo +1.88.0 fmt --all -- --check`, offline locked all-target/all-feature `cargo check`, offline locked all-target/all-feature `cargo clippy -- -D warnings`, the executable inventory listing, and `git diff --check`. Local evidence is distinct from remote CI verification.

M6-D27 and M6-D28 were subsequently implemented in M6.4-C.1, documented in the following section. The fixed-future-date, incomplete individual-audit-field, and lack-of-explicit-bounded-join assertions documented for earlier concurrency suites remain test limitations. BF-M6-035 and BF-M6-036 remain open.

## 27. M6.4-C.1 temporal eligibility and booking integration

M6-D27 and M6-D28 are implemented on the production availability and booking paths. The authoritative resolver is Jiff 0.2.46 with its bundled IANA time-zone database (`tzdb-bundle-always`), shared by both paths. PostgreSQL `AT TIME ZONE` is no longer used to decide recurring schedule eligibility.

For a specific local calendar date, each persisted schedule interval is resolved with Jiff's ambiguous conversion followed by `unambiguous()`. A nonexistent spring-forward endpoint or ambiguous fall-back endpoint is rejected; the resolver never silently shifts a gap or chooses an earlier/later fold offset. It then inspects the zone's transition iterator and excludes any interval containing an offset transition in its strict interior, even when both endpoints individually resolve. The resulting UTC interval must be strictly increasing and retains microsecond-compatible precision. Invalid persisted clinic time zones or malformed schedule times are typed as persistence/integrity failures and surface as the existing safe internal error. Invalid local occurrences are excluded while unaffected intervals on the same date remain eligible.

Availability now reads raw persisted schedule text, resolves each occurrence through this policy, and generates slots independently per eligible occurrence. Adjacent intervals are not merged, so no candidate can span two source intervals. Empty schedules produce no recurring slots. Existing publication, active-resource, association, duration, occupied-appointment, and past-time rules remain intact; occupied appointments are filtered against generated UTC candidates without a second time-zone conversion policy.

Booking retains the existing order: begin the transaction, acquire the clinic `FOR UPDATE` coordination lock, then revalidate publication, professional, service, association, and duration. After those checks, it resolves the current clinic timezone and schedule through the same shared policy and requires the requested `[starts_at, ends_at)` to fit wholly inside one eligible occurrence. It does not resize or move requests, does not modify historical appointments, and never acquires the platform authority lock after the clinic lock. The pre-lock service lookup no longer makes an independent schedule decision; post-lock validation is authoritative.

Production-path evidence includes ordinary UTC and clinic-timezone availability/booking coverage, multiple intervals and weekdays, exact boundary behavior, adjacent-interval rejection, empty schedules, and the existing appointment conflict rules. `temporal_eligibility` passed 1/1 and covers a New York spring gap, a fall fold, a transition-spanning interval, an unaffected same-day interval, a normal day, and booking rejection. The sequential `schedule_replacement_revalidates_booking_without_rewriting_existing_appointments` test passed and verified unchanged appointment identity, references, timestamps, status, stale-schedule rejection, successful booking in the replacement schedule, public availability, and empty replacement. `postgres_availability` passed 10/10. The temporal unit tests passed 2/2.

The complete local inventory is now 352 executable Rust tests: 140 library, 3 CLI, and 209 integration tests. All passed with zero failures, ignored, or filtered tests. Formatting, offline locked all-target/all-feature check, clippy with `-D warnings`, executable inventory listing, and `git diff --check` passed. The earlier temporal characterization supplied genuine evidence of PostgreSQL's silent `24:00`/DST behavior; no historical RED transcript was invented for the new resolver. Local evidence remains distinct from remote CI verification.

This increment does not implement deterministic concurrent schedule-replacement-versus-booking scenarios; those remain M6.4-C.2. BF-M6-040 (incomplete persisted schedule authorization and audit assertions), BF-M6-041 (incomplete migration-0012 historical operational-audit preservation fixture), BF-M6-035, and BF-M6-036 remain open. BF-M6-016 and BF-M6-027 remain pagination/query-duplication technical debt. No migration, HTTP endpoint, account linkage, frontend, timezone editing, holiday, exception, or M6.4-C.2 work was added.

## 28. M6.4-C.2 schedule replacement and booking concurrency

M6.4-C.2 adds two executable PostgreSQL concurrency scenarios in `backend/tests/schedule_concurrency.rs`, with five bounded iterations per scenario (10 internal iterations total):

- `schedule_replacement_precedes_waiting_booking`: the schedule replacement acquires the clinic coordination lock first, the booking waits behind it, replacement commits, and the booking is rejected as `OutsideSchedule` against the replacement schedule.
- `booking_precedes_schedule_replacement_and_is_preserved`: the booking acquires the clinic lock first and commits, the replacement then commits, and the appointment remains unchanged while later eligibility uses the replacement schedule.

The harness uses separate application-named pools, records the control and operation backend PIDs, observes recursive `pg_blocking_pids` relationships before releasing the control transaction, distinguishes the first and second waiters, and uses bounded joins with cleanup. The observed first-scenario chains were control → replacement → booking in every iteration; the second scenario observed control → booking in every iteration. Each iteration asserted the persisted schedule UUID retention, appointment identity and complete persisted appointment fields where applicable, exact actor/clinic/professional/operation audit fields, previous/resulting schedule state, and final business state. The focused target passed 2/2 executable tests and reported 10/10 internal iterations.

BF-M6-042 is resolved through the shared temporal policy and production-path acceptance: fold and gap endpoints are rejected, transition-spanning occurrences are excluded, adjacent intervals are not combined, exact boundaries remain valid within one occurrence, and empty schedules remain empty. BF-M6-043 is resolved for the affected fixtures: future Thursday dates are derived dynamically in availability, persistence, and concurrency tests, while `FixedClock` is injected where deterministic “now” behavior is required; explicit DST dates remain only for transition characterization. BF-M6-044 is resolved without a migration change. A genuine RED test demonstrated that an invalid persisted timezone with no schedule rows incorrectly returned empty availability; `temporal::validate_timezone` now validates the clinic timezone before schedule-row processing, and the corrected availability and booking paths return the safe internal error.

The focused local acceptance targets passed: `temporal_eligibility` 2/2, `schedule_concurrency` 2/2, `schedule_persistence` 4/4, and `postgres_availability` 10/10. The current executable inventory is 355 tests: 140 library, 3 CLI, and 212 integration tests. Formatting, offline locked all-target/all-feature check, clippy with `-D warnings`, executable inventory listing, and `git diff --check` passed. Full backend regression remains deferred to M6.4-D; local evidence is distinct from remote CI verification.

BF-M6-040, BF-M6-041, BF-M6-035, and BF-M6-036 remain open. BF-M6-016 and BF-M6-027 remain pagination/query-duplication technical debt. The accepted concurrency tests still have the previously documented limitations: fixed future appointment fixture dates where required by the scenario, incomplete assertions over every individual audit JSON field outside the asserted schedule mutation fields, and no explicit bounded join timeout around final non-spawned assertions. No HTTP, frontend, migration, dependency, M5 environment, or historical-volume changes were made.

## 29. Source references

- `docs/domain-rules.md`
- `docs/m4-persistence-specification.md`
- `docs/m4-application-authorization-specification.md`
- `docs/m5-global-administration-specification.md`
- `backend/src/clinic.rs`
- `backend/src/clinic_persistence.rs`
- `backend/src/clinic_authorization.rs`
- `backend/src/clinic_application.rs`
- `backend/src/domain.rs`
- `backend/src/persistence.rs`
- `backend/src/http.rs`
- `backend/src/service_persistence.rs`
- `backend/src/schedule.rs`
- `backend/src/schedule_persistence.rs`
- `backend/src/professional_account.rs`
- `backend/src/identity/domain.rs`
- `backend/src/identity/persistence.rs`
- `backend/src/temporal.rs`
- `backend/tests/schedule_temporal_characterization.rs`
- `backend/tests/schedule_persistence.rs`
- `backend/tests/schedule_audit_migrations.rs`
- `backend/tests/temporal_eligibility.rs`
- `backend/tests/schedule_concurrency.rs`
- `backend/tests/http_schedule_auth.rs`
- `backend/tests/http_schedule_postgres.rs`
- `backend/tests/http_service_auth.rs`
- `backend/tests/http_service_postgres.rs`
- `frontend/src/App.tsx`
- `frontend/src/PlatformAdministration.tsx`
- `backend/migrations/0001_initial.sql` through `0008_global_authority_audit.sql`
- `backend/migrations/0009_clinic_operational_audit.sql` through `0012_professional_schedule_persistence.sql`
- `backend/migrations/0002_catalog_availability.sql`

## 30. M6.4-D schedule HTTP and final acceptance

BF-M6-045 is resolved. Both schedule concurrency scenarios now demonstrate contention using independent application-named pools, backend PIDs from `pg_stat_activity`, and actual `pg_blocking_pids` relationships before the control transaction is released. The reverse scenario observes booking waiting first and replacement waiting behind booking in all five iterations; it then verifies booking success, replacement success, complete appointment preservation, exact replacement state and audit fields, stale non-overlapping rejection as `OutsideSchedule`, replacement availability, and a fresh booking inside the replacement schedule. The accepted replacement-first scenario remains green. The two executable tests therefore provide 10/10 internal successful iterations; internal iterations are not additional executable tests.

BF-M6-042 is complete. Production-path tests now cover booking rejection in a fall DST fold, transition and adjacent-interval containment, exact valid boundaries, stable generated availability candidates, non-overlapping stale requests returning specifically `OutsideSchedule`, empty replacement rejection, and unchanged appointment snapshots after subsequent replacements. BF-M6-040 is complete through persisted professional-only, multiple-role, inactive, global-without-membership, patient-without-membership, and rejected/no-op audit assertions in the guarded schedule and professional persistence targets. BF-M6-041 is complete through valid pre-0012 professional operational audit records, complete historical snapshots, explicit additive-column handling, checksum/version verification, rerun verification, and SQLSTATE/constraint assertions; absent historical records are not claimed as preserved.

The production schedule HTTP contract is available at `/api/v1/management/clinics/{clinic_id}/professionals/{professional_id}/schedule`. GET returns the clinic and professional UUIDs plus the complete normalized weekly interval collection. PUT replaces that collection through `GuardedScheduleService`; empty collections are valid, equivalent replacements are no-ops, adjacent intervals remain distinct, and unchanged interval row UUIDs are retained internally. Responses use Sunday-based day values 0–6 and fixed six-digit microsecond local times. Request objects deny unknown or missing fields. Invalid UUIDs, weekdays, JSON, time precision, leap seconds, `24:00`, zero-length/reversed, duplicate, and overlapping intervals return the safe 400 contract. No row UUID is client-controlled.

Schedule routes are integrated into the same composed router used by `main.rs`, alongside clinic, platform, professional, service, and association routes. Owners may read and replace; Secretaries may read but not replace; professional-only memberships, inactive/missing memberships, cross-clinic targets, and global authority without clinic membership do not grant schedule access. Authentication remains authoritative and precedes path/body validation. The focused authentication target verifies 401, 403, 503, safe provider-error envelopes, and authentication precedence. The PostgreSQL target verifies persisted state, normalization, microsecond round-trip, no-op audit suppression, empty replacement, audit effects, and retained interval identity.

The final local backend inventory is 358 executable tests: 140 library, 3 CLI, and 215 integration tests. The complete `cargo +1.88.0 test --offline --locked --all-targets --all-features` regression passed 358/358 with zero failures, ignored tests, or filtered tests. Focused schedule, temporal, migration, concurrency, authentication, and PostgreSQL HTTP targets also passed. Formatting, offline locked all-target check, clippy with `-D warnings`, inventory listing, and `git diff --check` passed. This is local acceptance only; no remote CI acceptance is claimed.

BF-M6-035 and BF-M6-036 remain open for a separate final HTTP acceptance pass before M6 closure. BF-M6-016 and BF-M6-027 remain deferred pagination/query-duplication debt. Account linkage, timezone editing, holidays, exceptions, frontend work, new migrations, and dependency changes remain out of scope.

## 31. M6.5-A staff management and professional account linkage domain

The authoritative identity foundation is `UserId(Uuid)` in `backend/src/identity/domain.rs`; external identity is the exact `(issuer, subject)` pair and is resolved by `user_auth_identities` in `backend/src/identity/persistence.rs`. Clinic membership identity is the `(clinic_id, user_id)` primary key with roles in `clinic_membership_roles`; active memberships must have roles and inactive memberships have none. `ClinicMembership` exposes the canonical role/status state used by `clinic_authorization.rs`. Professional identity is the immutable `(ProfessionalId, ClinicId)` pair in `clinic.rs`; `Professional` owns its name and active state, while services, associations, schedules, appointments, and audit records retain their existing clinic boundaries.

The actual membership mutation paths are:

- `ClinicApplicationService::change_membership` → `PostgresGuardedMembershipMutationAdapter::change` in `clinic_persistence.rs`, which begins a READ COMMITTED transaction, locks the clinic row, reloads actor and target membership, applies M4 Owner/self/target restrictions, persists membership and roles, and commits.
- `PlatformAdministrationService::assign_owner` / `assign_owner_state` and `revoke_owner` in `platform_administration.rs`, which first lock platform authority and then the clinic. These are the M5 Owner assignment/revocation paths and must not acquire a platform lock after a clinic lock in future combined workflows.
- `GuardedScheduleService::read` / `replace` in `schedule_persistence.rs`, which lock the clinic, reload membership and authorize schedule permissions. Current own-schedule authorization is pure policy in `authorize_professional_schedule_read`; it requires an independently resolved linked `ProfessionalId`, but no linkage persistence exists yet.

`professional_account.rs` introduces only the pure domain relationship. `ProfessionalAccountLinkage` contains immutable `ClinicId` and `ProfessionalId` plus an optional internal `UserId`. It supports initial linkage, equivalent repeated-link no-op, explicit unlink, repeated-unlink no-op, membership-driven unlink, and conflict on a different replacement account. Linking validates an active Professional record and an active membership for the exact same clinic and user containing the Professional role. Owner+Professional membership is eligible. Cross-clinic reuse of the same UserId is valid. Invalid transitions leave the complete linkage state unchanged. No email, name, username, external subject, automatic matching, patient-profile requirement, or automatic relinking is present.

Pure invariants are limited to aggregate identity, active professional state, membership clinic/user/role eligibility, one optional link per professional, and no silent replacement. Per-clinic UserId uniqueness across professionals, same-clinic foreign keys, authoritative user existence, and transaction atomicity are persistence/transaction invariants and are not claimed by the pure constructor.

The authorization model now includes `ReadProfessionalAccountLinkage` and `ManageProfessionalAccountLinkage`. The implemented policy grants both only to an active Owner in the exact clinic. Secretary and Professional memberships, including their explicit role union, receive neither permission; global authority alone receives neither permission. This Owner-only read decision avoids disclosing linked account identifiers to existing professional responses and remains the proposed visibility contract for technical review. Existing membership self-management and Owner-target restrictions are unchanged and are not silently applied to linkage operations.

Membership-driven unlinking is a required future same-transaction integration: deactivation or removal of the linked user's Professional role must unlink atomically; changes that preserve active Professional eligibility preserve the link; reactivation does not recreate a removed link; unlinking never changes professional identity, services, associations, schedules, or appointments; and no replacement account is selected automatically. The integration must cover M4 membership changes and M5 Owner assignment/revocation whenever they alter Professional eligibility. An initiating membership mutation and its resulting linkage removal must remain distinguishable operational events: the membership change records its own actor/clinic/target state, while the linkage removal records the same internal actor and clinic with the professional target and explicit previous/resulting linkage state. No platform-authority audit record should represent a clinic linkage mutation.

The recommended persistence representation is a dedicated `professional_account_links` relation rather than an optional column on `professionals`. It can provide a same-clinic foreign key to `professionals`, a foreign key to `users`, a nullable-safe one-to-one constraint on `professional_id`, and a clinic-scoped unique constraint on `(clinic_id, user_id)`, while keeping linkage history and audit semantics separate from the professional profile. Active membership and Professional-role eligibility cannot be guaranteed by a normal foreign key; they require validation under the clinic coordination lock. Future mutations should begin READ COMMITTED, lock the clinic, reload actor authority, resolve same-clinic professional and UserId, validate membership/cardinality, mutate linkage and audit atomically, and commit. No migration 0013, adapter, backfill, or audit persistence was added here.

Future own-schedule authorization should resolve the authenticated internal UserId, requested ClinicId, current active Professional membership, and current persisted linkage in one authoritative application boundary, then pass the independently resolved ProfessionalId to `authorize_professional_schedule_read`. Owner and Secretary retain all-clinic schedule read access; a Professional receives only the linked record; no Professional schedule mutation privilege is implied. Removed, stale, inactive, wrong-clinic, or invalid linkage must fail closed.

Unresolved business decisions for architectural review are explicit: whether linkage to an inactive Professional should be rejected (the pure domain currently rejects it), whether Owner+Professional self-linkage remains allowed (the pure domain currently allows it), whether replacement requires explicit unlink before relink (the pure domain rejects silent replacement), and whether professional deactivation should immediately unlink or only prevent future linkage (the pure domain currently preserves the existing link and leaves automatic deactivation integration for review). The approved material is silent on the last lifecycle choice; no additional restriction has been silently imposed.

Domain and authorization TDD is executable in the library suite: valid/unlinked state, linkage and no-op transitions, explicit and membership-driven unlinking, replacement conflict, immutability, active Professional membership eligibility, wrong clinic/target, Owner+Professional union, eligibility-preserving changes, and no automatic relinking are covered. The new library tests are pure and do not claim database uniqueness, persistence, or transaction atomicity. The final M6.5-A inventory is 150 executed library tests, 3 discovered CLI tests, and 215 discovered integration tests, for 368 discovered executable tests; only the library suite was executed in this increment. Full integration regression is deferred to M6.5-B.

The following acceptance findings remain visible for the final backend acceptance pass: BF-M6-035 and BF-M6-036 service/association HTTP coverage; BF-M6-040 persisted schedule authorization evidence pending review; BF-M6-041 migration 0012 service/association audit preservation coverage; and BF-M6-046 residual schedule HTTP acceptance. BF-M6-016 and BF-M6-027 remain deferred pagination technical debt. M6.4-D local evidence is not remote CI acceptance.

## 32. M6.5-B/C professional account linkage persistence and membership integrity

M6.5-B/C implements the approved professional-to-account linkage persistence boundary without adding HTTP endpoints or own-schedule integration. The authoritative account identity is the internal `UserId`; no email, username, external subject, or Keycloak role is used as a linkage key. The accepted decisions are: a new link requires an active professional and an active same-clinic membership with the Professional role; an equivalent repeated link is a no-op even after professional deactivation; deactivation preserves an existing link and reactivation does not recreate a removed link; Owner+Professional memberships are eligible, including self-linkage; roles are not changed by linkage; and replacement requires explicit unlink before a new link.

Migration `0013_professional_account_linkage.sql` creates `professional_account_links` with immutable clinic/professional identity, an internal `user_id`, same-clinic professional and membership foreign keys, and the constraints `professional_account_links_pkey`, `professional_account_links_professional_uidx`, and `professional_account_links_clinic_user_uidx`. The database enforces identity, user, clinic, and membership referential integrity, but active status and Professional-role eligibility remain application invariants validated under the clinic coordination lock. The migration preserves pre-existing clinics, professionals, memberships, appointments, and operational audit records; it has no linkage backfill. Its migration acceptance test verifies SQLSTATE/constraint behavior, checksum/version metadata, rerun safety, and preservation of complete historical audit fields.

`GuardedProfessionalAccountService` reads and mutates linkage only for an active Owner in the exact clinic. Each operation starts a READ COMMITTED transaction, locks the clinic, reloads the actor membership, resolves the professional in that clinic, validates the target membership and current linkage, writes the linkage and its audit record atomically, and commits. Effective events are `professional_account_link`, `professional_account_unlink`, and `professional_account_membership_unlink`; membership mutations additionally record `clinic_membership_change`. Audit rows contain internal identifiers, database timestamps, and previous/resulting state only; no tokens or secrets are persisted. Rejected operations and effective no-ops do not create mutation audit records.

The M4 integration is in `PostgresGuardedMembershipMutationAdapter::change`: after the membership and roles are persisted, loss of active Professional eligibility removes the linkage and records a membership-driven unlink in the same transaction, followed by the membership audit. Eligibility-preserving role changes retain the link; reactivation does not relink. The M5 `assign_owner`/`revoke_owner` paths were inspected: they preserve the Professional role and therefore do not introduce a second unlink path. They acquire the platform authority lock before the clinic lock, preserving the established ordering.

BF-M6-047 is resolved by the persisted linkage schema, exact UserId validation, Owner-only guarded service, cardinality constraints, and lifecycle tests. BF-M6-048 is resolved by atomic membership-driven unlinking and paired membership/linkage audit records. BF-M6-049 is resolved by migration preservation and constraint acceptance. The focused targets passed `professional_account_persistence` 4/4 and `professional_account_migrations` 1/1; the existing focused M4/M5 regression also passed: `global_authority_migrations` 3/3, `global_authority_persistence` 7/7, `guarded_membership_mutations` 21/21, and `platform_administration` 7/7.

The final local backend regression passed `373/373`: 150 library tests, 3 CLI tests, and 220 integration tests. The zero-test `src/main.rs` executable is included in the discovered executable count but contributes no test functions. Formatting, offline locked all-target/all-feature check, Clippy with `-D warnings`, and `git diff --check` passed. This is local evidence only; remote CI verification is not claimed. No M5 UAT or historical database was used; only the disposable PostgreSQL 17 test container was used and removed after verification.

M6.5-B/C does not implement HTTP linkage routes or future own-schedule integration. The remaining tracked debt includes BF-M6-016 and BF-M6-027 pagination/query duplication, BF-M6-035 and BF-M6-036 final HTTP acceptance coverage, BF-M6-040/BF-M6-041 historical schedule evidence, BF-M6-046 residual schedule HTTP acceptance, and BF-M6-016/BF-M6-027 as previously documented. Future own-schedule authorization must resolve the authenticated internal UserId, active same-clinic Professional membership, and current persisted linkage in one authoritative boundary before passing the ProfessionalId to schedule policy. No automatic relinking or account replacement is implied.

Sources for this increment: `backend/src/professional_account.rs`, `backend/src/professional_account_persistence.rs`, `backend/src/clinic_persistence.rs`, `backend/migrations/0013_professional_account_linkage.sql`, `backend/tests/professional_account_persistence.rs`, `backend/tests/professional_account_migrations.rs`, `backend/src/identity/domain.rs`, and `backend/src/identity/persistence.rs`.

## 33. M6.5-D own-schedule authorization and linkage concurrency

The membership caller inventory is now explicit. `ClinicApplicationService::change_membership` calls `PostgresGuardedMembershipMutationAdapter::change`, which is the authoritative M4 path: READ COMMITTED, clinic coordination lock, actor/target authorization, membership persistence, membership-driven unlink, operational audit, and commit. `PostgresClinicMembershipRepository::save` is a lower-level repository path used by repository/application fixtures and read-model wiring; it has no actor identity and therefore cannot fabricate an audit actor. BF-M6-050 was demonstrated and corrected: raw `save` now rejects an eligibility-revoking change when a professional account link exists, leaving both membership and linkage unchanged. Supported authorized mutations continue through the guarded adapter. M5 `assign_owner`, `assign_owner_state`, and `revoke_owner` use the platform lock before the clinic lock and preserve Professional eligibility when changing only Owner authority.

BF-M6-049 is complete at the authoritative-use boundary. `GuardedProfessionalAccountService::link` now validates an already hydrated persisted linkage before applying even a repeated-link transition. The shared trusted schedule helper validates exact clinic/professional/user identity, current active same-clinic Professional membership, and the professional target. Corruption fails as typed persistence integrity, not as a business conflict. Professional deactivation alone does not invalidate an otherwise eligible link. BF-M6-047 is defined as idempotency after professional deactivation; BF-M6-048 is defined as wrong-clinic/wrong-user membership classification; BF-M6-049 is persisted linkage integrity.

`GuardedScheduleService::read` now performs own-schedule authorization in the same READ COMMITTED transaction and clinic lock as the schedule read. Owners and Secretaries retain all-clinic read access through explicit `ReadClinicSchedules`; Professional-only actors resolve the current link from their authenticated internal `UserId` and exact `ClinicId`, validate it, and pass only the independently resolved `ProfessionalId` to `authorize_professional_schedule_read`. The requested professional ID is never used as proof of ownership. Professional-only users cannot replace schedules, and no linkage identifier is exposed in schedule responses. Inactive professional records remain readable through a valid linkage.

`professional_schedule_authorization.rs` verifies linked own-read, cross-professional denial, missing-link denial, immediate unlink denial, membership deactivation and Professional-role removal denial, non-relinking on reactivation, explicit relinking, inactive-professional read preservation, mutation denial, Secretary/Owner role behavior, and outsider denial. Existing schedule HTTP acceptance was extended with linked-Professional GET success and PUT denial; no route was added.

`professional_account_concurrency.rs` contains four executable scenarios, each repeated five times (20/20 internal iterations): `membership_revocation_precedes_waiting_linkage`, `linkage_precedes_membership_revocation_and_is_removed`, `revocation_commits_first_and_waiting_own_schedule_read_is_denied`, and `authorized_own_schedule_read_completes_before_revocation`. Each uses separate application-named pools, distinct backend PIDs, a clinic control transaction, recursive `pg_blocking_pids` observation including indirect chains, bounded waiter detection, and actual guarded production operations. The first two preserve linkage, membership, professional, schedule, and audit assertions; the schedule scenarios assert the post-revocation denial boundary and final linkage state. Internal iterations are not additional executable test functions.

BF-M6-051 migration acceptance now seeds identity mappings, clinics, memberships, professionals, services, professional-service associations, schedules, appointments where applicable, and pre-0013 operational audit history. It compares complete historical audit snapshots, explicitly preserves `association_professional_id` and `association_service_id`, verifies the post-0013 trigger for a new association audit, checks the real foreign-key resources, checksum/version metadata, rerun safety, no backfill, and constraints. The migration itself remains unchanged.

Focused evidence passed: `professional_account_persistence` 5/5, `professional_account_migrations` 1/1, `professional_schedule_authorization` 1/1, `professional_account_concurrency` 4/4 with 20/20 internal iterations, `schedule_persistence` 4/4, `http_schedule_postgres` 1/1, and `guarded_membership_mutations` 21/21. The complete local regression passed 379/379: 150 library tests, 3 CLI tests, and 226 integration tests, with zero failures, ignored tests, or filtered tests. Format, check, Clippy with `-D warnings`, and `git diff --check` passed. This is local evidence only; remote CI verification is not claimed. BF-M6-035, BF-M6-036, BF-M6-040, BF-M6-041, and BF-M6-046 remain visible for final backend acceptance; BF-M6-016 and BF-M6-027 remain deferred pagination debt. No HTTP linkage endpoints, frontend changes, new migrations, dependencies, Keycloak changes, or M6.5-E work were added.

## 34. M6.5-E staff and professional account linkage HTTP

M6.5-E exposes the existing guarded linkage service through the production router used by `main.rs`. The routes are:

- `GET /api/v1/management/clinics/{clinic_id}/professionals/{professional_id}/account` returns `{clinic_id, professional_id, user_id}` and returns `user_id: null` for an existing unlinked professional.
- `PUT` on the same path accepts only `{ "user_id": UUID }` and delegates to `GuardedProfessionalAccountService::link`.
- `DELETE` on the same path delegates to `unlink` and returns HTTP 204 with an empty body. Empty input or `{}` is accepted; unexpected fields and malformed JSON are rejected.

The handlers accept only internal `UserId` UUIDs. Authentication and identity resolution happen before path/body validation. The service remains responsible for clinic visibility, Owner-only permissions, active professional and membership eligibility, no-op behavior, replacement conflicts, cardinality, audit, and transactionality. The HTTP mapping is: missing/invisible resources 404, valid but insufficient access 403, typed linkage validation and malformed requests 400, supported cardinality/replacement/concurrency conflicts 409, persisted integrity or unexpected persistence failures 500, and authentication-provider unavailability 503. SQL diagnostics, tokens, external subjects, emails, usernames, and linkage identifiers are not exposed in error responses or existing professional/catalog responses. `DifferentAccountAlreadyLinked` is mapped to the approved 409 conflict contract.

Existing staff management remains the M4 workflow: a provisioned internal UserId is addressed directly by `PUT /api/v1/management/clinics/{clinic_id}/memberships/{user_id}` with `{status, roles}`; the Owner can manage permitted non-owner memberships, Secretaries can list but not mutate, Professionals cannot manage memberships, and self/Owner-target restrictions remain enforced. No user directory, search, invitation, email matching, or automatic account creation was added. Staff onboarding is therefore: provision the identity, obtain its authoritative internal UserId, create or update the clinic membership through the existing membership endpoint, then explicitly link the professional account through the new Owner-only PUT. Removing the Professional role or deactivating the membership atomically removes the linkage; reactivation does not relink.

The HTTP acceptance suites cover missing/invalid authentication, unlinked identities, identity persistence failure, provider unavailability, authentication precedence, persisted GET/PUT/DELETE lifecycle, no-op audit suppression, replacement/cardinality conflicts, cross-clinic reuse and isolation, inactive professionals, Owner+Professional eligibility, Secretary/Professional denial, malformed DTOs, empty 204 bodies, invalid persisted linkage, and effective audit actor/clinic/professional/operation/state assertions. The end-to-end schedule path remains protected: an explicitly linked Professional can read only the linked schedule, cannot replace it, loses access after membership-driven unlink, and regains access only after explicit relinking.

The complete local regression passed `382/382`: 150 library tests, 3 CLI tests, and 229 integration tests, with zero failures, ignored tests, or filtered tests. The three new HTTP executables passed: `http_professional_account_auth` 2/2 and `http_professional_account_postgres` 1/1; affected schedule and linkage suites also passed. Formatting, offline locked all-target check, Clippy with `-D warnings`, executable inventory listing, and `git diff --check` passed. This is local acceptance only; remote CI evidence is not claimed. The frontend remains out of scope; it will require a trusted own-professional lookup and must not obtain it by broad linkage disclosure or schedule probing.

The following findings remain intentionally open for the separate final backend acceptance pass: BF-M6-035 and BF-M6-036 service/association HTTP coverage; BF-M6-040 schedule persistence authorization and audit acceptance; BF-M6-041 migration 0012 historical audit preservation; BF-M6-046 schedule HTTP acceptance; BF-M6-051 residual migration 0013 fixture/constraint assertions; BF-M6-052 bounded concurrency joins and failure cleanup; BF-M6-053 exact authorization errors and missing-role/cross-clinic scenarios; and BF-M6-016/BF-M6-027 deferred pagination debt. No frontend implementation, new migration, dependency, Keycloak, M5, historical-volume, commit, push, or M6.6 work was performed.

## 35. M6-QA final backend acceptance

The final local QA gate completed without functional or static-quality failures. The executable inventory is 385 tests: 150 library, 3 CLI, and 232 integration tests. The complete `cargo +1.88.0 test --offline --locked --all-targets --all-features` run passed 385/385 with zero failed, ignored, or filtered tests. `cargo fmt --all -- --check`, offline locked all-target check, Clippy with `-D warnings`, `--list`, and `git diff --check` passed. The disposable PostgreSQL 17 resource was removed. Coverage and dependency-security commands were not executed because `cargo-llvm-cov`, `cargo-audit`, and `cargo-deny` are unavailable in the established offline environment; no tools or dependencies were installed. The existing chrono advisory configuration was not changed.

Finding traceability:

- **BF-M6-035 — service HTTP coverage:** `http_service_auth::service_routes_require_authentication_before_validation` and `http_service_postgres::service_management_http_persists_lifecycle_pagination_and_safe_validation` verify authentication precedence, persisted lifecycle, pagination, validation, and safe errors. Status: partially resolved; the complete role/provider matrix and every requested duplicate-name assertion remain a final acceptance limitation.
- **BF-M6-036 — association HTTP coverage:** `http_association_auth::association_routes_authenticate_before_path_or_body_validation` and `http_association_postgres::association_http_persists_idempotent_mutations_and_uuid_pagination` verify router authentication and persisted bidirectional/idempotent behavior. Status: partially resolved; the full inactive-resource, availability-restoration, appointment-preservation, and raw-204 matrix remains limited in the existing executable target.
- **BF-M6-040 — schedule persistence authorization/audit:** `schedule_persistence::guarded_schedule_replacement_preserves_identity_audit_and_authorization` and `professional_schedule_authorization::own_schedule_uses_current_trusted_linkage_and_role_boundaries` verify persisted authorization, trusted linkage, exact typed denials, normalized state, audit fields, and no-op suppression. Status: partially resolved; global-administrator and every historical authorization fixture are not independently represented in one target.
- **BF-M6-041 — migration 0012 historical audit preservation:** `schedule_audit_migrations::migration_0012_preserves_history_checksums_and_schedule_constraints` verifies complete seeded schedule, appointment, operational-audit, and global-audit preservation, checksum, rerun, and constraints. Status: resolved locally.
- **BF-M6-046 — schedule HTTP acceptance:** `http_schedule_auth::schedule_authentication_precedes_path_and_body_and_unlinked_is_forbidden` and `http_schedule_postgres::schedule_http_authorization_validation_normalization_and_persistence` verify the composed router, temporal validation, microsecond round-trip, empty replacement, retained IDs, audit, and linked Professional read/mutation denial. Status: resolved locally.
- **BF-M6-051 — migration 0013 preservation and constraints:** `professional_account_migrations::migration_0013_preserves_history_and_enforces_linkage_and_audit_constraints` verifies valid historical resources, both association target columns, new trigger population, no backfill, SQLSTATE/constraint names, checksum, and rerun. Status: resolved locally.
- **BF-M6-052 — bounded concurrency cleanup:** all five concurrency executables retain five internal iterations; `professional_account_concurrency` now uses bounded final joins with abort cleanup, and the existing professional, service, association, and schedule suites already use bounded join helpers. Status: resolved locally; 75/75 internal iterations pass.
- **BF-M6-053 — exact authorization errors:** `professional_schedule_authorization::own_schedule_uses_current_trusted_linkage_and_role_boundaries`, the account HTTP authentication/PostgreSQL targets, and existing M4/M5 HTTP targets assert exact NotFound/Forbidden/BadRequest/Conflict/provider-error envelopes. Status: partially resolved; the complete cross-role HTTP matrix remains a final acceptance limitation.
- **BF-M6-054 — linkage audit atomicity:** `professional_account_persistence::linkage_and_membership_audit_failures_roll_back_business_state`, `explicit_unlink_audit_failure_rolls_back_linkage_and_audit_state`, `ordinary_membership_audit_failure_rolls_back_membership_and_linkage_state`, and `membership_driven_unlink_audit_failure_rolls_back_both_mutations` independently inject each failure and compare persisted business/audit state. Status: resolved locally.

BF-M6-047, BF-M6-048, and BF-M6-049 remain confirmed by the current domain and persistence sources: deactivation-safe idempotency, typed membership validation, and fail-closed persisted linkage integrity. The supported staff workflow remains identity provisioning → authoritative internal UserId → clinic membership PUT → explicit Owner linkage PUT. Future frontend work requires a trusted self-professional lookup; schedule probing and broad linkage disclosure are not acceptable substitutes.

BF-M6-016 and BF-M6-027 remain explicitly deferred pagination/query-duplication technical debt. Local acceptance is distinct from remote CI acceptance. No new endpoint, migration, dependency, frontend, Keycloak, M5, historical-volume, commit, push, or M6.6 work was performed.

## 36. M6.6-A operational frontend foundation

The frontend architecture remains the existing React 18, TypeScript, Vite, Vitest and Keycloak client application. `frontend/src/api/client.ts` remains the single authenticated HTTP client and retains in-memory token refresh and identity invalidation behavior. The operational entry point is `OperationalClinicProvider` plus `OperationalWorkspace`, integrated into the existing `App` without replacing patient, public-catalog, booking, or platform administration flows.

The trusted self-professional contract is `GET /api/v1/me/memberships/{clinic_id}/professional`, returning `{ clinic_id, professional_id }` with a nullable professional identifier. The backend resolves the authenticated internal `UserId`, locks and reloads the clinic membership, requires active Professional eligibility, and validates the linkage through the existing trusted persistence helper in the same transaction. It does not accept a target user or professional identifier and does not derive authority from global administration. Management clinic metadata now includes the existing persisted publication status.

`OperationalClinicProvider` loads only active memberships, automatically selects the sole active clinic, supports explicit in-memory switching, loads authorized clinic metadata, and invokes trusted self-professional discovery only for memberships containing the Professional role. Generation and request guards clear data on logout/identity change, prevent stale clinic responses, and invalidate selected access on safe 403/404 responses. No linkage or schedule probing fallback exists.

The pure capability model is conservative and role-union based: Owner receives read/manage operational capabilities; Secretary receives clinic/professional/service/association/schedule reads and membership listing only; Professional receives clinic/professional/service/association reads and own-schedule navigation only; unknown, inactive, absent, and global-only authority produce no clinic capability. The shell shows clinic selection, clinic name, publication state, effective roles, and only permitted Overview/Professionals/Services/Schedules/Staff destinations. It contains no CRUD forms, fake metrics, or management data.

The focused backend safety preflight passed after adding a second same-clinic professional and asserting exact `Forbidden` with no schedule result. The ordinary membership-audit failure test now starts with a valid link, removes Professional eligibility, and uses a test-only trigger to verify that the linkage and membership-driven unlink audit are already present before the injected membership audit failure. Complete membership/status-role, linkage, and audit snapshots (including actor, clinic, operation, target, states, and `occurred_at`) are unchanged after rollback. The independent membership-driven unlink-audit failure test remains preserved.

The trusted self-professional HTTP target now passes on the disposable PostgreSQL 17 database. It verifies a linked Professional, an eligible unlinked Professional returning `professional_id: null`, Owner+Professional and Secretary+Professional unions, Owner/Secretary-only denial, inactive and missing membership handling, missing identity, revoked eligibility, independent same-UserId linkage in a second clinic, malformed-path validation, and authentication precedence. The route is exercised through `router_with_platform_and_professionals_and_services_and_associations_and_schedule`, the production composition used by `main.rs`. Existing persisted-linkage HTTP tests continue to cover corrupt linkage integrity and safe error envelopes.

Frontend acceptance currently has 67 executable tests: the existing 55, five pure capability tests, and seven component-level OperationalClinicProvider/OperationalWorkspace tests. The context contract invalidates clinic requests on selection/deselection and cleanup, rejects unauthorized selections, gates visible state by the current authenticated identity, reconciles 403/404 membership loss, distinguishes self-professional discovery failures, exposes an explicit refresh mechanism, and preserves Owner/Secretary all-schedule access independently of Professional linkage. `npm run build`, `npm run quality:lint`, `npm run quality:format`, the complete Vitest run, `npm audit --audit-level=high`, and `git diff --check` pass. The build emits the existing Vite production CSS and JavaScript assets. The Vitest setup now enables React act diagnostics; existing tests still emit unwrapped-update warnings from legacy test interactions, so BF-M5-060 remains visible and was not hidden with warning suppression.

The final local backend regression passed 386/386: 150 library tests, 3 CLI tests, and 233 integration tests, with zero failures, ignored tests, or filtered tests. Formatting, offline locked all-target check, Clippy with `-D warnings`, executable inventory, the focused safety/HTTP targets, and the complete regression passed. WSL2 Debian and Docker were recovered without global shutdown or resource pruning; the disposable PostgreSQL 17 container passed readiness, authentication, CREATEDB, and WSL connectivity checks and was removed afterward. Remote CI, BF-M6-035, BF-M6-036, BF-M6-040, BF-M6-041, BF-M6-046, BF-M6-016, and BF-M6-027 remain distinct limitations or technical debt as previously recorded. No new migration, dependency, Keycloak, M5 UAT, historical volume, commit, or push was performed in M6.6-A.

## 37. Conclusion

M6 extends the existing clinic, membership, identity, appointment, authorization, audit, service, professional, association, weekly-schedule, availability, booking, and schedule-management foundations. Schedule persistence, operational audit, temporal eligibility, availability integration, post-lock booking revalidation, deterministic schedule-replacement-versus-booking concurrency, and schedule HTTP management are accepted locally through M6.4-D. BF-M6-035 and BF-M6-036 remain open for final HTTP acceptance; BF-M6-016 and BF-M6-027 remain deferred pagination debt.

## 38. M6.6-B professional, service, and association management

The operational workspace now provides functional management views for Professionals, Services, and professional-service Associations using the existing production HTTP contracts. The authenticated client centralizes these calls, URL-encodes clinic/resource identifiers and opaque cursors, sends cursor pagination through `URLSearchParams`, and accepts empty 204 mutation responses without attempting JSON decoding. No new backend endpoint, migration, dependency, authentication mechanism, or public booking flow was added.

Professionals and Services show authorized inactive records, details, stable cursor continuation, and owner-only create/rename-or-update/deactivate/reactivate controls with confirmation and pending-state protection. Service duration and price are submitted as integer minutes and cents; zero cents remains valid and no floating-point conversion is used. Duplicate names remain separate records. Associations expose both professional-to-service and service-to-professional persisted views, allow only owners to assign/remove, retain inactive existing associations for explicit removal, and prohibit assignment to inactive resources. Effective mutations request a public-catalog refresh; rejected resource-level requests do not revoke the whole operational session.

BF-M6-058 is addressed by bounded clinic-context reconciliation: a 403/404 metadata result clears visible context, refreshes membership state once, and blocks immediate re-selection of the same stale sole clinic until an explicit retry or valid alternative selection. BF-M6-059 is preserved through generation/request guards, identity-gated visibility, clinic-keyed management state, and deselection clearing. BF-M6-060 remains explicit: logout and identity transitions clear operational data without remounting the provider as an authorization mechanism; capability visibility is derived from the active persisted membership roles. Existing legacy component tests continue to emit React act warnings; they are not suppressed.

Local frontend evidence for this increment is 74/74 Vitest tests, TypeScript/Vite production build, ESLint, Prettier, `npm audit --audit-level=high` with zero vulnerabilities, and `git diff --check`. The existing backend local baseline remains 386/386 (150 library, 3 CLI, 233 integration). This is local evidence only; remote CI and independent browser acceptance are not claimed. Schedule and staff destinations were placeholders at the M6.6-B baseline; schedule management is recorded in section 40 and staff remains out of scope.

## 40. M6.6-C weekly schedule management

The operational workspace now replaces the Schedules placeholder with `ScheduleManagement`. The centralized client uses the existing authenticated GET and PUT routes: `/management/clinics/{clinic_id}/professionals/{professional_id}/schedule`. Responses and requests are typed as `{clinic_id, professional_id, intervals}`, with `day_of_week` using the backend numbering Sunday `0` through Saturday `6`, and `start_time`/`end_time` representing recurring local wall-clock values. No endpoint, migration, dependency, timezone-editing, exception, booking, or staff/account-linkage feature was added.

Owners and Secretaries load all active and inactive professionals through opaque cursor traversal and can read the selected professional schedule; only Owners receive schedule mutation controls. Professional-only users never receive a general selector and use only the trusted `professionalId` resolved by `OperationalClinicProvider`; null linkage, unresolved discovery, and discovery failure remain distinct user-visible states. Role unions remain explicit: Owner+Professional retains Owner management and own-schedule behavior, while Secretary+Professional retains all-clinic reads and own linkage behavior.

The editor maintains a draft separate from the authoritative server schedule. It supports add, edit, remove, cancel/restore, complete replacement, explicit empty replacement confirmation, duplicate-submission protection, and post-save replacement by the server-normalized response. Existing appointments are not canceled by removing recurring coverage. The weekly presentation is Monday through Sunday for usability while preserving backend numbering; it shows the clinic IANA timezone, inactive status, multiple intervals, adjacent boundaries, empty days, and empty weeks. No browser `Date` or timezone conversion is used for recurring local times.

`scheduleValidation.ts` accepts empty schedules, weekday values 0–6, `HH:MM:SS` and up to six fractional digits, midnight starts, latest valid time, and adjacent intervals. It rejects invalid weekdays, reversed/zero-length/overnight intervals, duplicates, overlaps, leap seconds, `24:00`, and sub-microsecond precision. Comparisons use integer microseconds; no artificial 15/30-minute granularity is imposed. The backend remains authoritative for DST gaps, folds, transitions, and persisted normalization.

Schedule GET and PUT requests capture clinic, professional, and request generation. Clinic, identity, selection, deselection, cancel, unmount, and pending mutation transitions invalidate obsolete UI completions. Returned identifiers are checked before state hydration. A committed but obsolete PUT still invokes the existing catalog refresh without repopulating another professional's UI. Resource-specific schedule failures do not automatically revoke all clinic membership.

Acceptance traceability: `scheduleValidation.test.ts` covers weekday numbering, deterministic ordering, microsecond round-trip, latest time, midnight, invalid temporal forms, duplicate/overlap rejection, adjacent intervals, and empty schedules. `scheduleManagement.test.tsx` covers owner load/edit/normalized PUT, empty-save confirmation, trusted Professional-only read-only access, and confirmed unlinked behavior. Existing schedule HTTP and trusted own-professional targets cover persisted authorization, normalized response, audit, linked inactive-professional reads, and route authentication. The complete local frontend inventory is 82 executable tests (74 previous plus four temporal helper tests and four schedule component tests); the complete Rust inventory remains 386 (150 library, 3 CLI, 233 integration).

BF-M6-040 and BF-M6-046 remain visible as acceptance findings even though their existing focused persistence/HTTP targets pass locally; the new UI does not replace backend authorization or audit evidence. BF-M5-060 remains visible for legacy React act warnings. BF-M6-035, BF-M6-036, BF-M6-016, and BF-M6-027 remain as previously recorded. Manual browser UAT and remote CI verification remain pending. M6.6-D is recorded in section 41; M6.7 remains out of scope.

## 39. M6.6-B.1 management views acceptance traceability

BF-M6-058 is covered by `operationalContext.test.tsx` authorization-loss coverage and the bounded blocked-clinic reconciliation in `OperationalClinicContext`: a persistent 403/404 clears verified clinic state, preserves a recoverable retry error, performs bounded membership reconciliation, and does not automatically reselect the same clinic. Explicit retry clears the block; capabilities remain empty until metadata verification succeeds.

BF-M6-059 and BF-M6-060 are covered by the context identity/logout and stale-selection tests. Visible memberships, clinic metadata, professional linkage, roles, capabilities, loading, and errors are gated by the current identity and verified clinic request generation. The provider is not remounted by a test-only React key to establish authorization. Existing act diagnostics remain visible; warnings are not suppressed.

BF-M6-061 is implemented through the reusable request-generation scope in `ManagementViews.tsx`. List, cursor, detail, association, and mutation completions validate originating clinic/resource scope before updating UI state. A completed server mutation still triggers the authoritative public-catalog refresh even when its obsolete UI result is ignored.

BF-M6-062 is implemented by bounded cursor traversal with repeated-cursor detection for professional and service choices and both association directions. Assigned resource names and selected-pair state are shown; inactive existing associations remain removable, inactive new assignments are disabled, and successful PUT/DELETE reloads both directions. Empty 204 responses remain accepted by the centralized client.

BF-M6-063 is covered by explicit create/edit/cancel modes, read-only selected details, duplicate-submission guards, integer `i32` validation, zero-price support, lifecycle synchronization, inactive preservation, confirmation before deactivation, and no automatic mutation retry.

BF-M6-064 is covered by `frontend/src/test/managementViews.test.tsx`: owner professional/service lifecycle interactions, opaque pagination, zero price, invalid numeric input, duplicate submission prevention, inactive associations, bidirectional association reads, removal, and 204 mutation handling. The complete frontend suite now executes 74 tests (67 prior, six management-view tests, and one persistent-reconciliation test).

BF-M6-035 focused evidence: `http_service_auth::service_routes_require_authentication_before_validation` and `http_service_postgres::service_management_http_persists_lifecycle_pagination_and_safe_validation` passed 1/1 each against disposable PostgreSQL 17. They verify persisted lifecycle, read-only route authentication, duplicate-name pagination, inactive listings, attributes, validation, and effective-only audit behavior. BF-M6-036 focused evidence: `http_association_auth::association_routes_authenticate_before_path_or_body_validation` and `http_association_postgres::association_http_persists_idempotent_mutations_and_uuid_pagination` passed 1/1 each, covering production-router authorization, UUID cursor pagination, idempotent mutations, and empty-body mutation responses. Existing persistence acceptance continues to cover inactive-resource conflicts, appointment preservation, and public availability changes; the complete backend run also passed those targets.

The complete local backend regression executed 386 tests: 150 library, 3 CLI, and 233 integration tests, with zero failures, ignored tests, or filtered tests. Format, offline locked check, Clippy with `-D warnings`, inventory listing, focused HTTP acceptance, and the complete regression passed. The disposable PostgreSQL 17 container was removed. These are automated local results only; independent browser UAT and remote CI remain pending. BF-M6-058 through BF-M6-064 are locally implemented and tested; BF-M6-035 and BF-M6-036 are locally covered by the focused targets above, while independent manual UAT remains outstanding. No schedule editor, staff/account-linkage forms, endpoint, migration, dependency, Keycloak change, M5 database, commit, push, or M6.6-C work was performed.

## 41. M6.6-D staff and professional account linkage management

The operational workspace now exposes Staff for users with the existing `listMemberships` capability and keeps the existing membership API as the onboarding workflow. The operator must first provision the identity through the established identity process, obtain its authoritative internal `UserId`, and then use `PUT /management/clinics/{clinic_id}/memberships/{user_id}` with the complete `{status, roles}` replacement DTO. The UI never matches email addresses, usernames, names, or Keycloak subjects, and it does not provide invitations, a global directory, or Owner-role grants. Owner memberships and self-management remain protected; Secretaries can list but cannot mutate, and Professionals receive no administrative staff or linkage controls.

The Owner-only Professional account linkage section uses the existing paginated professional list, the membership list, and the existing GET/PUT/DELETE account routes. Eligible targets are active same-clinic memberships containing the Professional role, including Owner+Professional memberships. Initial linkage requires an active professional; inactive professionals with an existing valid link remain visible and removable. A different existing account is never silently replaced: it must be explicitly unlinked first. Repeated equivalent linkage and repeated unlink are delegated to the existing idempotent backend contract. Linkage does not grant roles, and membership reactivation does not recreate a removed link.

After membership mutations the frontend requests authoritative refresh and reconciles operational context. Membership-driven unlinking preserves the professional record, services, schedules, and historical appointments. Staff and linkage requests capture clinic, resource, identity, and generation scope; returned clinic/professional/user identifiers are checked before hydration. Clinic, identity, logout, unmount, selection, and resource changes invalidate obsolete completions. Duplicate mutations are disabled, failed mutations are not retried, and recoverable PUT failures preserve the current form state.

BF-M6-065 is resolved in `ScheduleManagement`: an empty baseline is no longer treated as an authoritative empty schedule. Editing and PUT are enabled only after a successful GET matching the selected clinic and professional; a confirmed empty GET remains editable; failed or mismatched GETs expose a targeted retry and cannot issue PUT. Authorization failures reconcile through `OperationalClinicProvider`, stale GET/PUT completions are ignored, and recoverable PUT failures preserve drafts.

BF-M6-066 was diagnosed using isolated disposable PostgreSQL 17 runs. The two previously failing professional concurrency scenarios each passed five repetitions independently, and the complete `professional_concurrency` target passed all three functions and 15 internal iterations with observed backend PIDs and recursive blocking chains. The earlier full parallel run timed out while other tests were executing; isolated and serial reruns passed, but the exact cause of that parallel-only timeout is not claimed as conclusively isolated. No timeout, assertion, or production locking change was made. The complete backend regression then passed serially with 386/386 executable tests: 150 library, 3 CLI, and 233 integration tests. Rust format, offline locked check, Clippy with `-D warnings`, and inventory listing passed.

Frontend acceptance at the M6.6-D baseline totals 90 executable tests: the previous 82, four authoritative schedule safety tests, and four staff/linkage component tests. Existing React act warnings remain visible and unsuppressed under BF-M5-060. Remote CI and independent browser UAT remain pending.

## 42. M6.6-E final frontend integration and UAT preparation

BF-M6-067 is resolved in `StaffManagement`. Create and edit are distinct modes; an existing target UserId is immutable while editing; reset/cancel returns to create mode; canonical UUID syntax is validated; active memberships require at least one valid non-owner role; inactive memberships submit an explicit empty role set; Owner targets and self-management are rejected; and the UI never exposes Owner-role assignment. Backend identity existence and all other eligibility rules remain authoritative. `staffManagement.test.tsx` covers exact payloads, inactive empty-role replacement, active empty-role rejection, protected Owner display, and read-only Secretary behavior.

BF-M6-068 is addressed through authoritative reloads and the shared verified-clinic boundary. Staff mutations refresh the operational context and membership collection; linkage selection reloads the actual account response; explicit link/unlink uses the existing PUT/DELETE contracts; returned clinic and professional identifiers are checked; and stale generations cannot hydrate a different clinic or professional. Eligibility restoration does not infer or recreate a linkage. The integrated staff/linkage component test mounts both views against the same clinic context and verifies their independent authoritative requests.

BF-M6-069 acceptance covers staff creation/edit semantics, inactive and invalid active membership validation, protected and read-only roles, same-clinic Professional eligibility, unauthorized request suppression, and integrated staff/linkage rendering. Linkage behavior remains Owner-only and does not silently replace an existing account. Existing backend HTTP and persistence targets remain the authoritative evidence for conflict, cardinality, membership-driven unlinking, and empty 204 behavior; no duplicate backend suite was created.

The operational navigation now treats Overview as a real destination with an active `aria-current` state, alongside Professionals, Services, Associations, Schedules, and Staff. No management placeholder remains. Workspace rendering remains gated by authenticated identity, active membership, and verified clinic metadata; global administration remains a separate capability. Public catalog, patient profile, booking, platform administration, and authentication composition were preserved.

Final local frontend execution passed 96/96 tests across 10 files, with zero failed, ignored, or filtered tests. TypeScript/Vite build, ESLint, Prettier, bounded npm audit, and `git diff --check` passed; npm audit reported zero vulnerabilities. React act diagnostics remain enabled. Remaining warnings are from asynchronous test lifecycle/interactions in `auth.test.tsx`, `operationalContext.test.tsx`, `platformComponent.test.tsx`, and schedule component tests; they are documented in `docs/m6-regression-log.md` and were not suppressed.

The five concurrency targets passed 15 executable scenarios and 75 internal iterations using the serial local command and disposable PostgreSQL 17. The complete backend inventory remains 386/386: 150 library, 3 CLI, and 233 integration. GitHub Actions uses the default Cargo/Vitest concurrency configuration and additionally provides coverage, Cargo Audit, and Cargo Deny evidence; remote CI is pending. Manual browser UAT is prepared but pending in `docs/m6-uat-guide.md`; M6.7 deployment was not started.

| Finding | Current evidence | Status |
| --- | --- | --- |
| BF-M6-059/060 | Operational context identity, clinic, logout, and capability tests | Locally covered; legacy act warnings remain |
| BF-M6-061/062/064 | Management scope, association, staff/linkage, and stale-response tests | Locally covered |
| BF-M6-065 | Failed/mismatched/empty/retry/stale schedule tests | Resolved locally |
| BF-M6-066 | Five concurrency targets, 75 internal iterations, serial full regression | Resolved locally; remote parallel CI pending |
| BF-M6-067/068/069 | Staff/linkage component tests and existing backend HTTP/persistence targets | Resolved locally |
| BF-M6-035/036/040/046/053/054 | Existing focused backend targets and documented matrices | Partial coverage remains where previously recorded |
| BF-M6-016/027 | Cursor/query duplication debt | Deferred |
| BF-M5-060 | React act diagnostics | Open technical debt |

## 43. M6.7-FIX UAT findings and professional isolation

The read-only persisted M6 UAT review is recorded in
`docs/m6-uat-findings.md`. It verified the isolated two-clinic fixture,
active memberships, professional, service and association, ten schedule
intervals, patient profile, appointment, global administrator, and the
membership/linkage operational-audit history. The rejected last-owner revoke
has no mutation audit row because no state changed.

BF-M6-072 / M6-D35 is resolved by narrowing Professional-only authorization.
Professional-only membership can read its verified clinic, its trusted linked
professional's services through
`GET /api/v1/me/memberships/{clinic_id}/professional/services`, and its own
schedule. It cannot read general professionals, services, associations, other
schedules, staff, account linkage, or perform mutations. The server resolves
the persisted account link and does not accept a client-supplied professional
ID. Owner, Secretary, union-role, global-admin isolation, and cross-clinic
boundaries remain unchanged.

The operational frontend now has linked-professional “Mis servicios” and “Mi
horario” views, displays persisted clinic/professional names, preserves valid
selection during authoritative refresh, and refreshes appointments only after
token readiness with explicit loading, empty, error, and retry states. Schedule
inputs use Spanish weekdays and `HH:mm`; minute-only edits normalize to backend
precision without changing unedited sub-second values. The demonstrated own-
professional hydration defect was `professionals.name` versus the actual
`display_name` field; the minimum alias correction is covered by the focused
HTTP test.

Local corrective evidence: frontend 103/103 tests, build, ESLint, Prettier and
zero npm audit vulnerabilities; focused backend HTTP/migration/persistence
10/10; complete serial backend regression 386/386 (150 library, 3 CLI, 233
integration). The concurrency limitations remain fixed future dates, incomplete
individual audit-field assertions, and no explicit bounded join timeout around
final non-spawned assertions. Remote CI and independent browser acceptance
remain separate gates.

## 44. M6.7-E.1 final UAT consolidation

The operator reported satisfactory R01–R07 browser regression after the
corrected isolated deployment. The report covers Owner navigation and logout,
minute-only schedule editing and restoration, membership refresh and role
restoration, Professional-only services/schedule, Secretary read-only access,
automatic appointment loading for an unpublished clinic, and secondary-Owner
staff isolation with persisted clinic names. Clinic-selector exclusivity was
explicitly confirmed for `m6-owner-secondary`, with only Clínica BookFlow M6
Secundaria visible. This is operator evidence; screenshots
are not independent backend authorization evidence.

The final persisted fixture remains two Draft clinics, six authoritative
identity mappings, one active global administrator, four active memberships,
one active professional, one active service, one association, one account
linkage, one patient profile, ten Monday–Friday schedule intervals, and the
confirmed appointment `d30ef316-0987-4e78-8c04-ee95c2bf73d2`. The restored
schedule is exactly 09:00–12:00 and 14:00–18:00 Monday through Friday, with
Saturday and Sunday empty; persisted temporal precision is six zero
microseconds. The appointment remains 13:00–13:30 UTC on 2026-12-17.

Global authority audit remains 7 records. Operational audit is 34 records,
up from 27 before browser regression. The increase is reconciled from actual
audit state to three additional schedule replacements and four additional membership changes,
covering the Saturday addition/removal, Friday removal/restoration activity,
and temporary Secretary+Professional union/restoration. No appointment
mutation or automatic account linkage occurred.

The final local quality gate passed with backend 386/386 (150 library, 3 CLI,
233 integration) and frontend 103/103. Rust format, check, Clippy with denied
warnings, inventory listing, TypeScript/Vite build, ESLint, Prettier, npm audit
(zero vulnerabilities), and `git diff --check` passed. The workflow defines
backend and frontend coverage, Cargo Audit, and Cargo Deny jobs; no remote run
was executed in this increment.

Remaining technical debt is explicit: incomplete Spanish localization,
generic or missing operation feedback in some paths, deferred richer
appointment metadata, missing professional name in the general workspace
header, editing instructions in read-only schedule views, BF-M5-060 React act
warnings, BF-M6-016/BF-M6-027 pagination debt, and the documented concurrency
test limitations. BF-M6-079 remains deferred. No M7 work is included.
