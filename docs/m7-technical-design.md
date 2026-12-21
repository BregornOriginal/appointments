# BookFlow M7 — Technical Design

**Status: M7.3 implementation design; M7-D01–M7-D22 approved.** Public and management HTTP, audit extensions, and frontend remain outside this increment.

## Boundaries and audit compatibility

The existing Clinic aggregate, slug, publication status, memberships, resources, schedules, appointments, patient profiles, and audit history remain authoritative. M7 adds a public directory projection and normalized geographic references. It does not change the existing `GET /api/v1/clinics` collection shape, booking request, patient identity derivation, or publication lifecycle.

Migrations 0009–0013 use typed `clinic_operational_audit` operations/targets with enumerated consistency checks. A directory audit extension must be additive and update those constraints/functions deliberately; global authority audit must not be repurposed.

## Documentation-only relational design

Official IDs are `TEXT`, not numeric types:

```sql
CREATE TABLE geographic_provinces (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  source TEXT NOT NULL DEFAULT 'georef',
  snapshot_version TEXT NOT NULL
);
CREATE TABLE geographic_localities (
  id TEXT PRIMARY KEY,
  province_id TEXT NOT NULL REFERENCES geographic_provinces(id) ON DELETE RESTRICT,
  name TEXT NOT NULL,
  department_id TEXT,
  department_name TEXT,
  category TEXT NOT NULL,
  source TEXT NOT NULL DEFAULT 'georef',
  snapshot_version TEXT NOT NULL,
  available BOOLEAN NOT NULL DEFAULT TRUE
);
CREATE INDEX geographic_localities_province_name_idx
  ON geographic_localities (province_id, name, id);
CREATE TABLE clinic_directory_profiles (
  clinic_id UUID PRIMARY KEY REFERENCES clinics(id) ON DELETE CASCADE,
  locality_id TEXT REFERENCES geographic_localities(id) ON DELETE RESTRICT,
  address_line TEXT, postal_code TEXT, public_phone TEXT,
  public_email TEXT, website_url TEXT, short_description TEXT,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CHECK (short_description IS NULL OR char_length(short_description) <= 1000),
  CHECK ((address_line IS NULL OR length(btrim(address_line)) > 0)
     AND (postal_code IS NULL OR length(btrim(postal_code)) > 0)
     AND (public_phone IS NULL OR length(btrim(public_phone)) > 0)
     AND (public_email IS NULL OR length(btrim(public_email)) > 0)
     AND (website_url IS NULL OR length(btrim(website_url)) > 0))
);
```

Province is derived through locality; it is not duplicated in the profile. Province-only profiles are not required. Null means absent; blank optional values are rejected or normalized to null. PostgreSQL UTF-8 preserves official accents. URL/email validation is application-level; only explicitly approved public schemes/fields are accepted. Geographic rows are never physically deleted while referenced; retirement uses `available = false`.

## Search and pagination

Province and locality filters use exact official string IDs. A locality/province mismatch is `400 invalid_request`. Clinic-name search is case- and accent-insensitive using an explicit normalized search field (Unicode decomposition, combining-mark removal, case folding, whitespace normalization, and a documented character policy). `unaccent` is viable but is a PostgreSQL extension/dictionary dependency and requires separate operational approval; collation-only behavior is not reproducible enough for this design.

Name queries are bounded at 120 Unicode scalar values; empty/whitespace-only means no name filter. Initial matching semantics are proposed as normalized substring search, subject to query-plan validation. Default page size is 50, range 1–100. Ordering is normalized name then immutable clinic UUID. An opaque, versioned cursor contains that ordering tuple and a binding to normalized filters/limit. Valid cursors are retryable; frontend repeated-cursor detection only prevents loops. This is not snapshot-consistent pagination: renames/publication changes can move or remove records between requests.

## Additive API contracts

The existing `GET /api/v1/clinics` remains its unpaginated array contract. Add:

### `GET /api/v1/geography/provinces`

Anonymous read. Returns bounded `{items}` ordered by name/ID, e.g. `{"items":[{"id":"02","name":"Ciudad Autónoma de Buenos Aires"},{"id":"06","name":"Buenos Aires"}]}`. Invalid persistence state is `500`.

### `GET /api/v1/geography/provinces/{id}/localities?limit=100&cursor=`

Anonymous read. Exact string province ID; returns `{items,next_cursor}` ordered by normalized name, department label, and ID. Default 100, maximum 200 (largest observed province has 889). Example verified record: `{"id":"06441030","name":"La Plata","department":{"id":"06441","name":"La Plata"}}`. Unknown province is `404`; invalid cursor/limit is `400`.

### `GET /api/v1/directory/clinics?name=&province_id=&locality_id=&limit=50&cursor=`

Anonymous, published-only, bounded keyset pagination. Drafts are never enumerable. Invalid filters/cursors are `400`; storage failure is `500`; payload is only the approved public projection.

### Management profile

`GET /api/v1/management/clinics/{clinic_id}/directory-profile` requires a bearer identity and permits active Owner or Secretary of the exact clinic to read. Missing profile returns `200` with `profile: null` (recommended). `PUT` permits only active Owner and accepts only approved public fields, never clinic ID, publication state, memberships, user IDs, audit values, or patient data. Unknown/retired locality IDs, mismatches, overlong descriptions, blank optionals, unsupported URLs, and unknown JSON fields are `400`. Equivalent replacement is `200` with no audit; effective replacement is `200` with atomic audit. Existing `401/403/404/409/500` envelope conventions apply.

`GET /api/v1/clinics/{slug}` may add nullable `directory_profile` while preserving every existing field. Existing clients ignore unknown JSON fields; draft remains `404` and absent profile is null.

## Authorization and transactional audit

Mutation order is mandatory: resolve internal UserId; acquire target clinic row lock under READ COMMITTED; read fresh membership; require active exact-clinic Owner; validate geography/profile; compare state; persist only effective change; insert typed operational audit; commit. Secretary reads only. Professional-only and global authority alone do not grant mutation. No platform lock is acquired after the clinic lock.

Proposed audit operation names are `clinic_directory_profile_create` and `clinic_directory_profile_replace`, with target type `clinic_directory_profile`, target clinic ID, and minimal public-state before/resulting JSON. No tokens, identity subjects, memberships, patients, or unnecessary sensitive contact data. Rejected and equivalent updates create no effective mutation record. The exact enum/constraint migration remains pending and is not created here.

## Frontend design

Patient UI: Spanish responsive name search, province selector, dependent locality selector, clear filters, bounded pagination, public detail, and existing booking continuation. Duplicate names show province and department/equivalent context; IDs are stored. Owner UI loads authoritative GET first, uses request-generation isolation, tracks unsaved changes, and exposes only public fields. Secretary is read-only; Professional-only is denied. No React changes are made here.

## ADR set and open technical decisions

- M7-ADR-01 official Georef source and CC BY 4.0 attribution.
- M7-ADR-02 versioned checksummed offline snapshot; no runtime dependency; retired references preserved.
- M7-ADR-03 string-ID normalized model with locality-to-province FK and restricted deletion.
- M7-ADR-04 separate optional clinic public profile.
- M7-ADR-05 explicit normalization and keyset pagination without snapshot claim.
- M7-ADR-06 additive API compatibility.
- M7-ADR-07 Owner-only mutation, Secretary read, clinic-lock/fresh-auth/audit transaction.

Open: locality category policy and CABA behavior; artifact storage/import operation; search-field/index choice; public contact validation; audit enum versus separate table; cursor encoding/signing; migration/backfill procedure.

## Sequence and M6 note

M7.3 closes these technical decisions. Later increments validate/import the approved snapshot, add schema/domain/repository, add APIs/audit, add frontend, then run quality and UAT. M6 remains CLOSED at `f384099ecd1c4bf42c0e79d74dc869bef298470e`; remote backend was 387 versus previously reported local 386, with coverage runs separate. The M6 “uncommitted working tree” wording is obsolete historical wording and does not reopen M6.
