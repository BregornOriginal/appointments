# BookFlow milestone traceability

This is the central evidence record for the current delivery branch. It is based on repository source, SQL migrations, named tests, and recorded documents. Original milestone specifications were removed from the working tree, so objectives marked reconstructed are not claims about exact historical wording.

## Evidence vocabulary

`SOURCE_VERIFIED` is directly visible in current source. `MIGRATION_VERIFIED` means that the SQL migration definition has been inspected and its schema constraints, invariants, and database guarantees have been identified. It does not establish that the migration was successfully applied to PostgreSQL or that migration integration tests were executed or passed. `TEST_EXISTS` means a named test is present; it does not imply compilation or execution. `TEST_COMPILED`, `TEST_EXECUTED`, and `TEST_PASSED` require observed results. `CI_EXECUTION_VERIFIED` requires an independently verified GitHub Actions run. `UAT_VERIFIED` requires recorded functional acceptance. `HISTORICAL`, `PARTIALLY_VERIFIED`, `UNVERIFIED`, and `PLANNED` identify historical evidence, gaps, unavailable evidence, or future work.

## Traceability matrix

| Milestone | Requirement / capability | Implementation | Database | API | Tests / evidence | Status |
|---|---|---|---|---|---|---|
| M1 | Initial booking foundation; exact original scope unavailable | `backend/src/domain.rs`, `application.rs`, `persistence.rs` | `0001_initial.sql` and foundation migrations | Health and booking routes in `backend/src/http.rs` | `appointment_rules.rs`, `http_postgres.rs`; original acceptance unavailable | PARTIALLY_VERIFIED / HISTORICAL |
| M2 | Local runtime, frontend/API integration, demonstration OIDC; exact original scope unavailable | `frontend/src/auth/`, `backend/src/auth.rs`, Compose and Keycloak fixtures | `0001`–`0005` | Health, public, booking, identity routes | README M2.4 record and Keycloak smoke documentation; current execution unavailable | HISTORICAL / PARTIALLY_VERIFIED |
| M3 | Authenticated patient profile and isolation | `backend/src/profile.rs`, identity modules, `http.rs` profile handlers | `0003_identity_foundation.sql`, `0004_identity_provisioning.sql`, `0005_patient_profiles.sql` | `/api/v1/me`, `/profile`, `/provision`, appointments | `identity_persistence.rs`, `http_auth.rs`, profile tests | SOURCE_VERIFIED / TEST_EXISTS |
| M4 | Clinic authorization, memberships, role boundaries | `clinic_authorization.rs`, `clinic_application.rs`, clinic persistence | `0006_clinic_memberships.sql` | Membership and clinic management routes | `clinic_membership_migrations.rs`, `clinic_membership_repository.rs`, `http_clinic_auth.rs`, `guarded_membership_mutations.rs` | SOURCE_VERIFIED / TEST_EXISTS |
| M5 | Global authority, clinic lifecycle, auditability | `global_authority*.rs`, `platform_administration.rs` | `0007_global_authority.sql`–`0010_service_operational_audit.sql` | `/api/v1/admin/*` | `global_authority_*`, `platform_administration.rs`, `http_platform_auth.rs` | SOURCE_VERIFIED / TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M6 | Professionals, services, associations, schedules, linkage, frontend workspace | `professional*.rs`, `service_persistence.rs`, `schedule*.rs`, `professional_account*.rs`, `frontend/src/operational/` | `0011_professional_service_audit.sql`–`0013_professional_account_linkage.sql` | Operational routes in `http.rs` | professional/service/schedule/association/account/concurrency tests; M6 UAT has pending/manual limits | SOURCE_VERIFIED / TEST_EXISTS / PARTIALLY_VERIFIED; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M7 | Geographic directory and controlled preparation/admission | `georef_*`, `geographic*.rs`, `public_directory.rs`, `backend/src/bin/bookflow-georef*.rs`, `frontend/scripts/prepare-georef.mjs` | `0014_geographic_directory.sql`–`0016_clinic_directory_profile_audit_constraints.sql` | Public directory and clinic profile routes | Geographic migration, acquisition, validation, admission, lifecycle, transaction, storage, authorization, and HTTP tests | SOURCE_VERIFIED / MIGRATION_VERIFIED / TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M9.1 | Simplified unauthenticated landing and authentication-dependent workspace initialization | `frontend/src/app/App.tsx`, `frontend/src/styles.css`; frontend regression tests | N/A | Existing frontend API consumption; no contract change | 150 frontend tests across 15 files; local format, lint, build and diff checks; Quality run 36 / ID `51649314627`; human acceptance controls | SOURCE_VERIFIED / TEST_EXECUTED / TEST_PASSED / CI_EXECUTION_VERIFIED / UAT_VERIFIED for 14 specific controls |
| M9.2 | Shared authenticated layout, patient navigation, and capability-aware operational visibility | `frontend/src/app/App.tsx`, `frontend/src/operational/OperationalWorkspace.tsx`, `frontend/src/styles.css`; `frontend/src/test/appointments.test.ts` | N/A | Existing frontend API consumption; no contract change | 152 frontend tests across 15 files; local format, lint, test, build and diff checks; human functional acceptance, UAT-C1, and approved documentation review | SOURCE_VERIFIED / TEST_EXECUTED / TEST_PASSED / UAT_VERIFIED; publication authorized; no CI_EXECUTION_VERIFIED |

### M9.2 implementation and acceptance record

M9.2 was implemented in the cumulative working-tree files listed in the milestone row. The implementation provides a shared authenticated BookFlow header with profile and logout controls, semantic in-memory patient navigation, booking and appointment view separation, capability-aware operational visibility based on existing trusted membership derivation, preserved platform administration, session-boundary navigation reset, responsive wrapping and visible keyboard focus styling, preservation of the M9.1 anonymous landing, and preservation of unsaved profile edits during navigation. It preserves existing booking, appointment, reservation, operational, authorization, and API behavior. The record does not claim complete profile/booking/appointments mutual exclusion: M9.2-UAT-O03 defers complete profile presentation separation and active navigation styling to M9.6.

RF01–RF08 are represented respectively by the shared header; header profile access; existing logout behavior; patient navigation; trusted capability-aware operational visibility; preserved administration; responsive wrapping/focus styling; and unchanged anonymous landing. D01–D05 are implemented through in-memory buttons and state preservation, existing profile form ownership, existing capability derivation, flexible layout, and unchanged reservation/session guards.

AC01–AC10 are supported by source inspection, named frontend tests, local execution, and human acceptance as recorded below. These evidence classes do not establish exhaustive browser, viewport, accessibility, request-count, or concurrency coverage.

### M9.2 correction history

The implementation sequence was: initial M9.2 implementation; M9.2-C1 targeted corrections; M9.2-C2 remaining corrections; M9.2-C3 test coverage closure; and M9.2-UAT-C1 profile navigation correction. C1 resolved duplicate logout, navigation session reset, and unreachable operational messaging; view separation and profile presentation were only partially corrected. C2 completed directory filter gating and conditional profile container rendering, and partially repaired the stale appointment regression test. C3 corrected the stale formatted-date assertion and response ordering, and added focused navigation/logout coverage. Human acceptance identified UAT-F01, where the profile remained open when selecting booking or appointments; UAT-C1 corrected profile closure during navigation and added focused unsaved-draft and request-count coverage. F05 was closed with non-blocking evidence limitations, not exhaustive automated coverage. Findings F01–F05 and O01 are resolved; the remaining observations are recorded below.

### M9.2 local evidence and exact test mappings

Reported local execution: `npm run quality:format` exit 0; `npm run quality:lint` exit 0; `npm run quality:test` exit 0 with 152 tests across 15 files; `npm run build` exit 0; and `git diff --check` exit 0. Georef negative-test diagnostics were expected and did not fail the suite. This is local `TEST_EXECUTED` / `TEST_PASSED` evidence, not CI evidence; no `CI_EXECUTION_VERIFIED` claim is made before observing the new checkpoint workflow.

Relevant exact tests include:

- `logout and identity switching invalidate pending appointment responses`: opens appointments explicitly, resolves current identity data first, asserts its formatted date, resolves obsolete data, and asserts the current date remains while the obsolete formatted date is absent.
- `patient navigation keeps booking and appointments content mutually exclusive`: asserts directory filters are present only in booking, appointments are present only in appointments, and exactly one logout control exists.
- `patient navigation closes profile and preserves unsaved edits without requests`: asserts the closed profile container is absent, header activation opens it, navigation closes it, request count does not change from navigation alone, and the draft remains after reopening.
- Existing profile tests cover profile loading, empty 404 handling, save, cancel, and validation; existing appointment, operational capability, platform, reservation, and authentication tests remain part of the 152-test result.

The mapping is intentionally partial: dedicated automated evidence for full filter/pagination/selection/availability preservation and exhaustive navigation request counts remains incomplete. Test names and aggregate counts are not treated as proof of every acceptance control.

### M9.2 human acceptance and residual observations

Human functional acceptance was recorded on 2026-12-24. The user confirmed correct booking/appointments navigation and satisfactory remaining functionality, with a non-blocking profile navigation styling observation. This is aggregate `UAT_VERIFIED`, not a claim that every individual control, viewport, request count, or accessibility property was manually verified. Browser screenshot observations, automated UAT-C1 regression assertions, and aggregate human functional acceptance are distinct evidence types. UAT-C1 automated assertions cover profile closure during navigation, unsaved-draft preservation, and a specific request-count transition; they do not establish comprehensive manual verification or exhaustive navigation coverage.

Residual observations:

- **M9.2-O05 — PARTIALLY_VERIFIED:** dedicated automated evidence for booking-state preservation across navigation is partial.
- **M9.2-O06 — PARTIALLY_VERIFIED:** request-count coverage is partial; UAT-C1 covers a specific profile navigation transition, not exhaustive navigation paths.
- **M9.2-O07 — PARTIALLY_VERIFIED:** some profile and operational capability behaviors have generic automated traceability rather than dedicated criterion-level assertions.
- **M9.2-UAT-O01 — UAT_VERIFIED / PARTIALLY_VERIFIED:** `GET /api/v1/me/profile` may return 404 when no profile exists; the frontend handles it as an empty editable profile. Human browser evidence later observed HTTP 200 for an existing profile.
- **M9.2-UAT-O02 — UAT_VERIFIED / SOURCE_VERIFIED:** `GET /api/v1/admin/me` returning 403 for identities without global administrative authority is expected authorization discovery behavior. No API or authorization changes were made.
- **M9.2-UAT-O03 — PLANNED:** browser screenshot observation recorded that opening “Mi perfil” can leave the previously selected patient navigation button active and its content visible beneath the profile. Complete profile presentation separation and active navigation styling are deferred to M9.6; unsaved draft preservation is retained.

### M9.1 human acceptance record

Human acceptance was completed on 2026-12-24: 14/14 controls approved. `UAT_VERIFIED` applies only to these specific controls:

1. Anonymous landing contains only the approved heading and actions.
2. No authenticated workspace information is exposed in the anonymous UI.
3. Patient login.
4. Directory and geographic initialization.
5. Clinic search and filter clearing.
6. Clinic, professional and service selection.
7. Availability and booking.
8. Booking displayed in patient appointments.
9. Logout returns to the simplified landing page.
10. Reauthentication without residual session state.
11. Global administrator access.
12. Clinic owner access.
13. Secretary access.
14. Professional access.

This is not comprehensive UAT.

### M9.1 capability-level traceability

| Capability | Implementation and symbols | Exact tests / assertions | Evidence limitation |
|---|---|---|---|
| Anonymous landing and authentication actions | `frontend/src/app/App.tsx` `App`; `frontend/src/styles.css` `.unauthenticated-landing` | `directory.test.tsx`: `renders only the simplified landing page while anonymous`, `keeps login and registration callbacks on the simplified landing page`; asserts exact heading, two labels, callbacks, and no requests | Component tests and UAT cover the approved behavior; no exhaustive browser/device matrix is claimed |
| Authenticated directory/geographic initialization | `App` auth-dependent initialization effect, `startDirectorySearch`, `loadGeographicCatalog` | `directory.test.tsx`: `initializes the directory after authentication without remounting`; asserts clinic and geographic request URLs | Aggregate local/CI evidence does not provide per-request production telemetry |
| Logout and reauthentication lifecycle | `App` session reset effect and authentication-gated workspace | `directory.test.tsx`: `clears the session directory and reinitializes after logout and reauthentication`; asserts anonymous landing and a subsequent clinic initialization | Direct identity-switch geographic behavior remains O02 |
| Stale session/identity response protection | `catalogRequest`, `clinicRequest`, `availabilityRequest`, `sessionGeneration`, `sessionActive` guards in `App` | `directory.test.tsx`: `ignores obsolete directory and geographic callbacks across an identity switch`; `appointments.test.ts`: `discards a stale clinic response after a newer selection`, `logout and identity switching invalidate pending appointment responses` | These are targeted regressions, not exhaustive concurrency coverage |
| Reservation lifecycle and duplicate-submission protection | `confirmReservation`, `reservationPendingRef`, `privateGeneration`, session-generation checks in `App` | `appointments.test.ts`: `does not retry a failed reservation automatically`, `selecting a slot opens confirmation without posting`, plus booking request contract assertions | O01 remains an unresolved static observation |
| Preservation of authenticated workspaces | `PlatformAdministration`, `OperationalWorkspace`, patient profile and appointment sections in `App` | Existing appointment/profile and platform/operational frontend tests; M9.1 CI aggregate frontend job | Existing workspace behavior is preserved by scope; this matrix does not claim exhaustive role or concurrency coverage |

O01 and O02 remain unresolved, non-blocking static observations. O01 concerns a potential stale reservation error after awaited availability refresh during a session or identity transition. O02 concerns potential geographic initialization inconsistency during a direct authenticated identity change without an `authStatus` transition. Neither was experimentally reproduced or resolved.

### M9.1 CI evidence

Independently verified CI evidence for M9.1 is:

- Commit: `4f289e5ca1bb580934ed93725c4b9bb5a173e4ca`
- Branch: `feat/bookflow-rust-foundation`
- Workflow: `Quality`
- Run: 36; Run ID: `51649314627`
- URL: <https://github.com/BregornOriginal/appointments/actions/runs/51649314627>
- Status: completed; conclusion: success

Jobs, all completed/success: `frontend-quality` (`159651020567`), `backend-quality` (`159651020527`), `cargo-audit` (`159651020021`), `cargo-deny-advisories` (`159651020486`), `cargo-deny-sources` (`159651020533`), `cargo-deny-bans` (`159651020636`), and `cargo-deny-licenses` (`159651020648`). The frontend-quality job completed format, lint, build, tests, coverage, and security steps successfully. The locally reported 150/150 frontend tests across 15 files remain distinct from independently verified CI conclusions; no execution dates, coverage percentages, or individual CI test results are inferred.

## Capability-level audit

The following rows are deliberately narrower than the milestone summary. `TEST_EXISTS` means the named function is present; it does not mean compilation, execution, or passage.

| Milestone | Capability | Requirement source | Implementation path/symbol | Migration | API | Exact tests | Test prerequisites | Execution evidence | Acceptance status |
|---|---|---|---|---|---|---|---|---|---|
| M1 | Appointment creation and domain validation | Reconstructed from current domain/README; original spec unavailable | `backend/src/application.rs::book`, `backend/src/domain.rs::BookingRequest` | `0001_initial.sql` plus appointment schema | `POST /api/v1/appointments` | `backend/tests/appointment_rules.rs`; `backend/tests/http_postgres.rs` | Rust; PostgreSQL for HTTP/persistence test | Historical CI record only | SOURCE_VERIFIED / TEST_EXISTS / PARTIALLY_VERIFIED |
| M1 | Overlap and temporal integrity | `docs/adr/0001-postgresql-temporal-integrity.md` | `backend/src/persistence.rs`, `domain.rs::booking_end` | Appointment exclusion/temporal constraints in foundation migrations | Appointment create | `backend/tests/service_concurrency.rs`, `temporal_eligibility.rs`, `http_postgres.rs` | PostgreSQL integration database | Historical CI record only | SOURCE_VERIFIED / TEST_EXISTS |
| M2 | Local runtime and frontend/backend integration | README M2 records; exact spec unavailable | `compose.yaml`, `frontend/src/api/client.ts`, `backend/src/http.rs` | Foundation migrations | `/health`, public and booking routes | frontend Vitest suite; `scripts/keycloak-smoke.ps1` | Node/npm; Docker for runtime smoke | Historical README/smoke records; current run unavailable | HISTORICAL / PARTIALLY_VERIFIED |
| M2 | OIDC validation | README M2.1c; exact spec unavailable | `backend/src/auth.rs`, `frontend/src/auth/`, `infra/keycloak/` | Identity migrations | Protected routes | `backend/src/auth.rs` unit tests, `backend/tests/http_auth.rs` | Rust; Keycloak only for smoke; test JWKS fixtures for unit tests | Historical smoke documentation | SOURCE_VERIFIED / TEST_EXISTS / HISTORICAL |
| M3 | Identity provisioning | Development summary | `backend/src/identity/`, `http.rs::provision_me` | `0003_identity_foundation.sql`, `0004_identity_provisioning.sql` | `POST /api/v1/me/provision` | `backend/tests/identity_persistence.rs`, `http_auth.rs` | PostgreSQL for persistence tests | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M3 | Patient profile and isolation | Development summary | `backend/src/profile.rs`, profile handlers | `0005_patient_profiles.sql` | `GET/PUT /api/v1/me/profile` | `identity_persistence.rs`, HTTP auth/profile tests | PostgreSQL and authenticated test identity | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M4 | Membership lifecycle | Development summary | `clinic_application.rs`, `clinic_persistence.rs` | `0006_clinic_memberships.sql` | membership routes | `clinic_membership_migrations.rs`, `clinic_membership_repository.rs`, `guarded_membership_mutations.rs` | PostgreSQL | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M4 | Role and clinic isolation | Development summary | `clinic_authorization.rs::authorize_permission` | `0006_clinic_memberships.sql` | clinic management routes | authorization unit tests, `http_clinic_auth.rs` | Rust unit tests; PostgreSQL HTTP tests | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M5 | Global authority and administration | Development summary | `global_authority*.rs`, `platform_administration.rs` | `0007`–`0010` | `/api/v1/admin/*` | `global_authority_*`, `platform_administration.rs`, `http_platform_auth.rs` | PostgreSQL; CLI tests where named | Historical CI only | SOURCE_VERIFIED / TEST_EXISTS / PARTIALLY_VERIFIED |
| M5 | Auditability | Development summary | audit application/persistence modules | `0008`–`0010` | Administrative mutation routes | audit migration and HTTP tests | PostgreSQL | No current execution | MIGRATION_VERIFIED / TEST_EXISTS |
| M6 | Professional management | Development summary | `professional.rs`, `professional_persistence.rs` | `0011`–`0013` | professional routes | `professional_persistence.rs`, `professional_concurrency.rs`, `http_professional_postgres.rs` | PostgreSQL | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M6 | Service management | Development summary | `service_persistence.rs` | `0010`, `0011` | service routes | `service_persistence.rs`, `service_concurrency.rs`, `http_service_postgres.rs` | PostgreSQL | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M6 | Associations and schedules | Development summary | `professional_service_persistence.rs`, `schedule*.rs` | `0011`–`0012` | association/schedule routes | association, schedule persistence/concurrency/authorization tests | PostgreSQL | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M6 | Professional account linkage | Development summary | `professional_account*.rs` | `0013_professional_account_linkage.sql` | professional account routes | `professional_account_*`, `http_professional_account_*` | PostgreSQL | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M6 | Operational frontend workspace | Development summary | `frontend/src/operational/` | N/A | frontend API client routes | `frontend/src/test/operationalCapabilities.test.ts`, management view tests | Node/npm; generated georef assets for full frontend build | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M7 | Acquisition/transport | M7 implementation records unavailable; source-derived | `backend/src/georef_acquisition_transport.rs` | N/A | CLI/internal only | `georef_acquisition_transport_acceptance.rs` functions for policy, TLS, limits, deadlines | Rust unit/acceptance target; no external service for loopback fixtures | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M7 | Raw storage and quarantine | Source-derived | `georef_acquisition_raw_storage.rs`, `georef_acquisition_storage.rs` | N/A | CLI/internal only | raw-storage/storage acceptance functions for collision, substitution, cleanup, uncertainty | Rust; temporary filesystem | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M7 | Normalization, validation, provenance | Source-derived | `georef_normalization.rs`, `georef_validation.rs`, `georef_acquisition.rs` | 0014 snapshot hash fields | CLI/internal only | normalization/validation/acquisition acceptance functions | Rust; JSON fixtures | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M7 | Admission authorization | Source-derived | `georef_admission.rs`, `georef_authorization.rs` | 0014 catalog state | CLI/internal only | `georef_admission_acceptance.rs`, `georef_authorization_acceptance.rs` named acceptance functions | Rust; in-memory candidate fixtures | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M7 | Snapshot persistence and transaction management | Source-derived | `georef_transaction.rs`, `georef_transaction_sqlx.rs` | `0014_geographic_directory.sql` | CLI/internal; no direct public admission route | `georef_transaction_acceptance.rs`, `georef_transaction_api_compatibility.rs` | Rust; SQLx API compatibility; PostgreSQL for SQLx integration | No current execution | SOURCE_VERIFIED / MIGRATION_VERIFIED / TEST_EXISTS |
| M7 | Lifecycle and retirement | Source-derived | `georef_lifecycle.rs::plan_lifecycle` | 0014 locality lifecycle/triggers | Internal/public consumption only | `georef_lifecycle_acceptance.rs` named retirement/conflict/no-op functions | Rust fixtures; PostgreSQL for migration tests | No current execution | SOURCE_VERIFIED / TEST_EXISTS |
| M7 | Public directory and profiles | Development summary / source-derived | `public_directory.rs`, `geographic_persistence.rs`, directory handlers | `0014`–`0016` | public clinic routes and directory-profile routes | `public_directory_persistence.rs`, `http_public_directory.rs`, `clinic_directory_profile_audit_migrations.rs` | PostgreSQL; HTTP tests use `TEST_DATABASE_URL` | No current execution | SOURCE_VERIFIED / MIGRATION_VERIFIED / TEST_EXISTS |

## Test-status interpretation

The repository contains test functions, but this audit did not execute them.
Accordingly, named tests support `TEST_EXISTS` only. `TEST_COMPILED`,
`TEST_EXECUTED`, `TEST_PASSED`, `CI_EXECUTION_VERIFIED`, and `UAT_VERIFIED` are
not claimed unless a recorded result explicitly supports them. The historical
CI run in `docs/quality.md` is evidence about its recorded commit, not current
branch status.

## Cross-milestone constraints

- PostgreSQL is the temporal/concurrency boundary; see `docs/adr/0001-postgresql-temporal-integrity.md`.
- Keycloak/OIDC authenticates external identity; local identity, memberships, clinic isolation, and global authority remain BookFlow responsibilities.
- Appointment creation derives the patient from authenticated identity and must not accept client `patient_id`.
- Audit rows, ordered migrations, geographic provenance, and geographic lifecycle protections are current architectural constraints.

## Contradictions and evidence limits

The earlier architecture document described identity-provider selection as deferred; I2 corrected it for the implemented local/demo Keycloak integration. The initial API document described only a narrow subset; I3 added the registered route inventory while retaining partial DTO labels. README material contains historical M2 acceptance and quality exceptions, not current CI evidence. M6 records retain pending/manual acceptance limitations. No current production deployment is recorded. Historical milestone rows retain their prior CI limitations; M9.1 is the specifically recorded exception with independently verified Quality run evidence listed above.

## Exact high-priority test mappings

These mappings identify test intent only. The repository does not provide individual current execution results for these functions; the CI command is aggregate `cd backend && cargo test --all-targets --all-features` in the `backend-quality` job.

| Capability | Exact test function(s) | Infrastructure / fixture | What is asserted | Evidence |
|---|---|---|---|---|
| M6 professional-service associations | `backend/tests/professional_service_associations.rs` and `backend/tests/professional_service_concurrency.rs`; exact functions are listed in the exact-mapping subsection below | PostgreSQL via `TEST_DATABASE_URL`; seeded clinic/professional/service rows | Association persistence, authorization, and concurrency; individual pass unavailable | TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M6 schedules | `backend/tests/schedule_persistence.rs`, `schedule_concurrency.rs`, `schedule_temporal_characterization.rs`, `professional_schedule_authorization.rs` | PostgreSQL and schedule fixtures | Persistence, concurrent replacement, temporal characterization, and authorization boundaries | TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M6 professional account linkage | `backend/tests/professional_account_persistence.rs`, `professional_account_concurrency.rs`, `professional_account_migrations.rs`, `http_professional_account_auth.rs`, `http_professional_account_postgres.rs` | PostgreSQL, authenticated identity fixtures | Linkage persistence, concurrency, migration structure, HTTP authorization and persistence | TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M7 admission authorization | `backend/src/georef_admission_acceptance.rs`, `backend/src/georef_authorization_acceptance.rs` acceptance functions for precedence, operator authentication, cancellation, expiry, single-winner consumption, and reapproval | Rust in-memory candidate/capability fixtures | Admission decisions and capability state transitions | TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M7 transaction/reconciliation | `backend/src/georef_transaction_acceptance.rs`: `t007_acc_003_novel_candidate_matching_cas_commits`, `cross_cutting_exact_active_noop_has_zero_writes_and_counters`, `bf_m7_033_connection_failure_does_not_attempt_rollback`, `bf_m7_034_cancellation_is_checked_after_start_lock_and_write`, `bf_m7_035_reconciliation_classifies_all_six_outcomes`, `t007_acc_041_rejection_reports_rollback_and_zero_writes`, `t007_acc_050_confirmed_commit_survives_cleanup_failure`, `t007_acc_051_post_dispatch_cancellation_is_uncertain_without_counters` | Rust recording driver; SQLx API compatibility test; PostgreSQL for database tests | Transaction phases, zero-write rejection, cancellation/deadline checks, uncertain commit, reconciliation, and cleanup outcomes | TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M7 public directory | `backend/tests/public_directory_persistence.rs`: `public_directory_queries_filter_order_paginate_and_preserve_profiles`, `postgres_native_normalization_matches_the_rust_policy`, `invalid_cursor_shape_is_rejected_before_persistence`; `backend/tests/http_public_directory.rs`: `public_directory_http_contract_is_complete` | PostgreSQL via `TEST_DATABASE_URL`; HTTP test router and seeded rows | Filtering/order/pagination, normalization agreement, cursor rejection, and HTTP contract | TEST_EXISTS; CI_EXECUTION_VERIFIED: UNVERIFIED |
| M7 migration/lifecycle protections | `backend/tests/geographic_directory_migrations.rs`: `clean_install_enforces_relational_and_lifecycle_invariants`, `upgrade_preserves_historical_rows_and_migration_records`, `failed_transaction_rolls_back_schema_changes`; `backend/src/georef_lifecycle_acceptance.rs` named lifecycle cases | PostgreSQL 17 harness for migration tests; Rust fixtures for lifecycle planner | SQL constraints/triggers, upgrade history, rollback, retirement, conflicts, and exact no-op planning | TEST_EXISTS / MIGRATION_VERIFIED; CI_EXECUTION_VERIFIED: UNVERIFIED |

Where a test name is not listed exactly, the referenced file is evidence only that
further inspection is required; it is not evidence of coverage or success.

For M7 admission and authorization, file-level references in the capability
matrix provide partial traceability where exact functions are not listed. Full
capability-level traceability still requires mapping each exact test function to
its assertions. Test existence does not establish compilation, execution,
passage, or functional acceptance. These missing granular mappings are recorded
limitations, not blockers for I4 closure.

### Exact M6 test mappings

- Associations: `backend/tests/professional_service_associations.rs` contains
  `owner_manages_bidirectional_associations_and_noops`,
  `inactive_and_cross_clinic_lifecycle_rules_are_enforced`,
  `association_audit_failure_rolls_back_assignment_and_removal`, and
  `removing_association_preserves_appointment_and_sequential_booking_requires_reassignment`.
  `backend/tests/professional_service_concurrency.rs` contains
  `association_removal_precedes_waiting_booking` and
  `booking_precedes_association_removal_and_is_preserved`. These use PostgreSQL
  fixtures and concurrency sessions via `TEST_DATABASE_URL`.
- Schedules: `backend/tests/schedule_persistence.rs` covers guarded replacement,
  audit rollback, corrupt-time rejection, and booking revalidation;
  `schedule_concurrency.rs` covers schedule-replacement/booking ordering; and
  `professional_schedule_authorization.rs::own_schedule_uses_current_trusted_linkage_and_role_boundaries`
  covers role/linkage authorization. These use PostgreSQL fixtures and locks.
- Professional account linkage: `backend/tests/professional_account_persistence.rs`
  covers linkage lifecycle, inactive professionals, role-loss unlinking, and
  rollback; `professional_account_migrations.rs::migration_0013_preserves_history_and_enforces_linkage_and_audit_constraints`
  covers migration constraints; `http_professional_account_auth.rs` covers
  authentication ordering; and
  `http_professional_account_postgres.rs::professional_account_http_persists_authorization_conflicts_and_empty_deletes`
  covers HTTP persistence and authorization. These use PostgreSQL and
  authenticated fixtures.

## T004 evidence status

`KNOWN FAILURE — NOT REPRODUCIBLE AS-IS`: `scripts/t004-verify.ps1` exports
`TEST_DATABASE_URL`, `T004_EXPECTED_PORT`, and `T004_EXPECTED_MARKER`, but
`backend/tests/geographic_directory_migrations.rs` also requires
`T004_EXPECTED_SERVER_VERSION`. The GitHub workflow supplies `170012`. The local
procedure therefore fails during test setup unless the missing variable is
provided by a future authorized script correction. This is an environment
configuration failure, not evidence of a PostgreSQL product defect. The script,
test, and workflow remain unchanged.

## GitHub Actions evidence

The original M1–M7 audit lacked independently accessible CI run metadata. Its historical CI evidence classifications remain unchanged. M9.1 has independently verified CI evidence for commit 4f289e5ca1bb580934ed93725c4b9bb5a173e4ca, as recorded in the M9.1 CI evidence section. Do not infer individual capability passage from aggregate CI jobs or apply this evidence to later commits.

## Independent recovery

Expected branch: `feat/bookflow-rust-foundation`. Read `AGENTS.md`, `docs/architecture.md`, `docs/domain-rules.md`, this matrix, `docs/geographic-directory-architecture.md`, `docs/api-contracts.md`, `docs/database-migrations-0014-0019.md`, and `docs/quality.md`. Verify routes in `backend/src/http.rs`, authentication in `backend/src/auth.rs`, authorization in `backend/src/clinic_authorization.rs`, persistence in `*_persistence.rs`, migrations in `backend/migrations/`, and intent in `backend/tests/`. Original milestone specifications can only be recovered from Git history if exact historical requirements are needed.

## PC-04.3 evidence and deferral record

At checkpoint `bcd2fc7ffc08405cf8a1eedb814786f02dff2c5b`, Quality #53 ([run 52661155625](https://github.com/BregornOriginal/appointments/actions/runs/52661155625)) completed with the seven original jobs successful and the focused OAuth job failed. The focused test compiled, disposable Keycloak 26.8.2 and PostgreSQL initialized, and cleanup succeeded. The positive login POST returned HTTP 400 with HTML content and no `Location`; no callback, token exchange, JWT validation, identity mapping, protected-state comparison, or negative PKCE result was observed. Extraction was incomplete with `parser_failure`. Exact-version Keycloak analysis did not establish an actionable cause; the root cause remains `UNDETERMINED`.

The following matrix retains the canonical PC-04.3 evidence identifiers and classifications. Automated provenance for every row is Quality #53, workflow `Quality`, SHA `bcd2fc7ffc08405cf8a1eedb814786f02dff2c5b`, [run 52661155625](https://github.com/BregornOriginal/appointments/actions/runs/52661155625), focused job `162969560790`, terminal **failure**. The bounded positive-login marker was `status=400 location=absent content_type=html login_form=absent additional_form=absent error=unknown`; diagnostic extraction reported `parser_failure`. Manual resident observations below were recorded in the earlier PC-04.3 assessment and are historical/manual evidence, separate from disposable CI.

| ID | Original evidence requirement | Current classification | Observed automated evidence | Applicable manual resident evidence | Missing evidence or limitation and provenance |
| --- | --- | --- | --- | --- | --- |
| E01 | Approved real Keycloak instance in disposable infrastructure | `PARTIALLY_VERIFIED` | Keycloak 26.8.2 started from approved pinned image; login endpoint responded HTTP 400. | Existing resident realm was used in the earlier manual flow. | Disposable instance reached, but positive flow failed; Quality #53. |
| E02 | Dedicated CLI OAuth client loaded and used | `PARTIALLY_VERIFIED` | Fixture validation and realm import ran; login POST reached Keycloak. | Dedicated client used for the recorded resident flow. | Successful end-to-end client use in isolated CI absent; Quality #53 and earlier PC-04.3 manual assessment. |
| E03 | Authorization Code flow with dedicated public client | `PARTIALLY_VERIFIED` | Authorization/login sequence began; login POST returned HTTP 400. | Authorization Code flow observed manually. | No isolated authorization code or completed flow; Quality #53. |
| E04 | PKCE S256 challenge and verifier exchange | `PARTIALLY_VERIFIED` | Positive PKCE attempt began; login failed before code/verifier exchange. | PKCE S256 and successful token exchange observed manually. | No completed isolated verifier exchange; Quality #53. |
| E05 | Authorization code delivered to intended callback | `UNVERIFIED` | No `Location` or callback observed after HTTP 400. | Manual flow completed, but does not prove isolated callback delivery. | Intended callback unobserved in CI; Quality #53. |
| E06 | Callback binding, reachability and D17 topology | `PARTIALLY_VERIFIED` | Disposable networks, loopback binding and topology checks ran before login. | Resident flow completed using its configured callback path. | Isolated callback delivery and reachability were not exercised; Quality #53. |
| E07 | Actual Keycloak token-endpoint exchange | `UNVERIFIED` | No isolated token exchange; positive flow stopped at login. | Successful token exchange observed manually. | Production Rust path in isolated CI not exercised; Quality #53. |
| E08 | Keycloak access token with expected `bookflow-api` audience | `UNVERIFIED` | No isolated access token issued to the test. | Manual token checks found expected audience. | No isolated CI token or audience validation; Quality #53. |
| E09 | Production issuer, JWKS, RSA signature, expiry, audience and token-type validation | `UNVERIFIED` | Focused Rust test compiled but authentication path did not reach token validation. | Manual issuer, audience, subject and authorized party checks, JWKS retrieval and RSA signature verification were recorded. | Manual checks do not execute production Rust validation in isolated CI; Quality #53. |
| E10 | Local identity mapping, active global administrator authorization and protected-state preservation | `PARTIALLY_VERIFIED` | Focused Rust test compiled and disposable database initialized; login failure prevented mapping and protected-state assertions. | Existing resident operational identity checks were reported separately. | No isolated CI mapping or protected-state comparison; Quality #53. |
| E11 | Negative PKCE rejection and relevant negative authentication cases | `UNVERIFIED` | Negative scenario not reached after positive failure. | No equivalent isolated negative result. | Negative assertions unexecuted; Quality #53. |
| E12 | Sensitive-output controls and absence of prohibited diagnostic disclosure | `PARTIALLY_VERIFIED` | Bounded marker and output allowlists were present; diagnostic extraction produced `parser_failure`. | Earlier manual review did not establish CI output safety. | Full output-control conclusion limited by parser failure; Quality #53. |
| E13 | Disposable infrastructure isolation and cleanup | `CI_EXECUTION_VERIFIED` for recorded cleanup checks | Disposable infrastructure and separate cleanup verification reported success. | Resident environment is not the disposable CI environment. | Verification applies to observed Quality #53 cleanup, not overall OAuth success. |
| E14 | Exact CI provenance and individual outcomes | `CI_EXECUTION_VERIFIED` | Exact SHA, Quality run, focused job and terminal failure recorded; seven original jobs succeeded. | Manual observations have separate provenance and status. | Provenance establishes execution and failure, not OAuth acceptance; Quality #53. |

The recorded manual resident flow established Authorization Code, PKCE S256, successful token exchange, valid issuer/audience/subject/authorized-party claims, JWKS retrieval and RSA signature verification. No credentials, codes, tokens, verifiers or callback URLs are retained here. These historical/manual observations do not establish isolated CI execution of production Rust authentication or identity mapping. Compilation of the focused Rust test is not runtime verification.

PC-04.3-B3.12 terminated the causal investigation. B3.8-F01, B3.8-O01, PC043-F01, PC043-O01, PC03-O03, R4, D-SRC-001 and M9.3-G4.2-UAT-F01 remain open; B3.8-F02 and B3.7.1-F01 are closed at their recorded evidence levels; B3.10-O01–O04 retain their existing observations; DT-07 remains deferred. DT-08 records the deferred automated OAuth verification. Deferral is distinct from risk acceptance, finding closure and successful verification. PC043-F01 and R4 do not authorize provisioning.

PC-04.3-C1 corrects C-F01, C-F02 and C-F03 in the unpublished candidate; each is `CORRECTED_PENDING_INDEPENDENT_REVIEW`, not closed. B3.8-F01 remains `OPEN` with investigation terminated; B3.8-F02 and B3.7.1-F01 remain `CLOSED`; B3.8-O01, PC043-F01 (verification deferred), PC043-O01, PC03-O03, R4, D-SRC-001 and M9.3-G4.2-UAT-F01 remain `OPEN`. B3.10-O01–O04 retain their prior classifications. DT-07 and DT-08 remain `DEFERRED`. Provisioning prerequisites, including authorization, authentication, protected state, geographic provenance, R4 and D-SRC-001, are unchanged.
