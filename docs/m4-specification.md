# M4.1 Domain Foundation Specification

## Existing schema

Migration 0001 creates `clinics`, `clinic_memberships`, and `professionals`. Clinics have a name, IANA timezone text, and `draft`/`published` publication status. Memberships currently use one `role` constrained to `owner` or `admin`, keyed by `(clinic_id, user_id)`. Professionals belong to one clinic. Migration 0002 adds a required unique slug with PostgreSQL format `^[a-z0-9]+(-[a-z0-9]+)*$`. Migrations 0003–0005 add identity mapping and patient profiles.

Existing `admin` memberships are not silently mapped to `secretary`. M4.2 should propose an explicit, reviewed data migration with a policy for each existing admin row. Clinics without owners, including the acceptance fixture, remain valid. No synthetic owners or patient administrative privileges are created.

## Domain model

`Clinic` is an aggregate containing `ClinicId`, validated name, slug, IANA timezone, and publication status. `ClinicMembership` is an aggregate identified by clinic and internal `UserId`, with `Active`/`Inactive` status and zero or more distinct contextual roles: `Owner`, `Secretary`, and `Professional`. A membership may hold multiple roles. `PatientProfile` is independent from clinic membership.

An inactive membership grants no role privileges. Authorization uses `ClinicMembership::has_role_in(clinic_id, role)`, which requires the membership's clinic, active status, and requested role to match. Roles never cross clinic boundaries. Application services must also validate the authenticated `UserId` and the resource's clinic ownership. No global administrator role exists.

## Invariants

Aggregate-local invariants implemented here: non-empty clinic names, PostgreSQL-compatible slugs, actual IANA timezone identifiers, active memberships having at least one role, no duplicate roles, inactive memberships granting no privileges, and contextual membership checks.

Transactional application-service invariants deferred: last-active-owner protection, database-wide ownership uniqueness/policy, concurrent membership changes, and migration of legacy `admin` rows. An isolated aggregate cannot enforce these across rows or concurrent transactions.

## Acceptance criteria

- The domain types and tests compile without HTTP, repository, migration, authentication, or frontend changes.
- Existing draft/published semantics remain intact.
- Internal `UserId` is reused and patient profiles remain independent.
- Existing clinics and memberships are not rewritten.
- Timezone validation is independent of runtime filesystem files.
- Rust regression tests remain green.

## Scope

M4.1 establishes domain values, aggregates, local invariants, and specification only. The following remain deferred to M4.2: clinic rehydration with existing publication status, `created_at` persistence semantics, canonical role representation, an explicit legacy `admin` migration policy, and last-active-owner transactional enforcement. M4.2 may introduce reviewed schema/migration work. M4.3 may add application services and persistence integration. HTTP endpoints, registration, approval workflow, authentication changes, professional linking, appointments, and frontend work remain out of scope.

## Dependency rationale

`jiff` is used only for timezone identifier validation. Version 0.2.46 is compatible with the project's Rust 1.88 toolchain, is actively maintained, and with the `tzdb-bundle-always` feature validates against an embedded IANA timezone database rather than runtime zoneinfo files or a manually maintained catalog. `TimeZone::get` accepts UTC and IANA aliases while rejecting invalid identifiers and timezone catalog filenames. Jiff is dual-licensed MIT or Unlicense; the project selects the permitted MIT option. Its runtime dependencies are limited to Jiff's core and bundled timezone data crates. The existing `chrono` dependency is unchanged.
