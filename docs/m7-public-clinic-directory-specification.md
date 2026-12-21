# BookFlow M7 — Public Clinic Directory Specification

**Status: M7-D01–M7-D22 approved; M7.3 implementation recorded.** Public and management HTTP, audit extensions, and frontend remain outside this increment. It does not authorize M7.4 work, commit, or push.

## 1. Business objectives

M7 should let an anonymous patient discover published Argentine clinics by clinic name and geographic information, inspect a clinic's public presentation, and continue through the existing professional/service/availability/booking flow. The increment should improve discovery without changing clinic identity, booking invariants, publication lifecycle, operational membership, or patient privacy.

Success means that a patient can find a published clinic with predictable results, while a draft clinic and all private operational data remain invisible. The first release should support Argentina but avoid embedding an unmaintainable or provider-dependent geographic authority into the booking path.

## 2. Accepted baseline and documentation observations

M6 remains **CLOSED** at accepted HEAD `f384099ecd1c4bf42c0e79d74dc869bef298470e`, with independent remote CI at [run 49936735924](https://github.com/BregornOriginal/appointments/actions/runs/49936735924). The accepted evidence is 387 backend tests, 103 frontend tests, backend line coverage 90.15%, frontend line coverage 81.96%, seven successful CI jobs, and targeted UAT 7/7. Existing advisory exceptions and documented M6 technical debt remain accepted and are not reopened by this proposal.

The local M6 acceptance report records 386 backend tests (`150 library, 3 CLI, 233 integration`), while the accepted remote baseline records 387. This is a test-inventory discrepancy, not an additional coverage run: coverage executions must not be counted as regression tests or double-counted in M7 reporting. Before implementation, reconcile the one-test difference from the exact accepted commit and command output.

The M6 acceptance report contains obsolete wording that says clinic, authorization, and related work is present in the **uncommitted working tree**. That wording conflicts with the accepted published commit and CLOSED status. M7 documentation should treat M6 as accepted at the stated HEAD and preserve the report as historical evidence; correction of the M6 report is outside this increment.

## 3. Current architecture assessment

BookFlow is a React/TypeScript client, Rust/Axum HTTP API, application/domain services, SQLx persistence, and PostgreSQL. The existing clinic aggregate owns UUID, validated name, slug, IANA timezone, publication status, and creation time. The database retains the original clinic ID and unique slug, with `draft` and `published` statuses.

The current public contracts are:

- `GET /api/v1/clinics`: published clinic summaries only.
- `GET /api/v1/clinics/{slug}`: published clinic detail with public professionals and services.
- `GET /api/v1/clinics/{slug}/availability`: existing availability path.
- `POST /api/v1/appointments`: authenticated patient identity is derived server-side; `patient_id` is not accepted.

The frontend loads the entire public clinic list into a selector, then loads detail, availability, and booking. It also maintains a patient profile whose optional `province` and `city` values are free text (province is currently selected from a frontend list; locality is a text input). Those profile values are patient data and are not a clinic-directory source.

Reusable components include the clinic aggregate and slug lookup, publication filtering, public detail projection, existing professional/service association and availability queries, public anonymous route boundary, and the established opaque keyset pagination shape `{ items, next_cursor }`, normally default 50 and maximum 100. Existing management list ordering uses stable primary display text plus UUID.

Gaps are clinic geographic metadata, public address/contact/presentation fields, public filtered pagination, a geographic reference-data policy, an authority and audit policy for directory edits, and a frontend search/filter experience. Existing public listing should not be overloaded with membership or management projections.

## 4. Scope

### In scope for the proposed M7 implementation

- Public geographic and clinic-information discovery for Argentina.
- Published-only directory listing and published clinic detail.
- Name, province, and locality filtering.
- Deterministic bounded pagination.
- Public presentation fields with explicit privacy boundaries.
- Authorized maintenance by a reviewed clinic/platform authority.
- Additive compatibility for clinics without geographic metadata.
- Tests for tenant isolation, publication filtering, pagination, search, redaction, and backward compatibility.

### Out of scope unless separately approved

- Branches, multi-location clinics, map tiles, routing, geocoding, distance/radius search, reviews, ratings, patient messaging, clinic ownership transfer, new authentication providers, appointment redesign, and CRUD screens for unrelated resources.

## 5. Functional and non-functional requirements

### Functional requirements

FR-01. Anonymous users can list only clinics whose current publication status is `published`.

FR-02. Anonymous users can retrieve only the public projection of a published clinic by its existing slug.

FR-03. The directory supports case-insensitive, accent-aware or explicitly normalized search by clinic name, plus exact normalized province and locality filters. The chosen comparison and normalization rules require approval and must be documented in the API contract.

FR-04. Results have deterministic ordering: proposed default is normalized clinic name ascending, then immutable clinic UUID ascending. Slugs and IDs are stable; renaming must not silently change identity.

FR-05. Requests have bounded pagination. Proposed `limit` range is 1–100, default 50, with an opaque cursor tied to the ordering/filter shape. Invalid, mismatched, repeated, or over-limit cursors are safe client errors.

FR-06. A clinic may be published without geographic metadata during the compatibility period. Such clinics remain discoverable in the unfiltered published directory and by name, but are absent from province/locality-filtered results unless the approved contract defines an explicit “unknown” option.

FR-07. Draft clinics are absent from every anonymous list, search result, and detail response, regardless of metadata completeness.

FR-08. The public projection may include approved clinic name, slug, timezone, province, locality, public address, public contact channels, website, description, and approved presentation assets/URLs. It must not include memberships, roles, user IDs, identity mappings, patients, appointments, audit records, private contacts, or internal notes.

FR-09. Existing availability and booking constraints continue to apply. Directory visibility does not authorize booking, and booking still derives patient identity and requires published, valid, active, same-clinic professional/service eligibility.

FR-10. Directory maintenance is authenticated, clinic-scoped, explicitly authorized, validated, and audited as an effective mutation. The exact authority is pending decision; no role is inferred silently.

### Non-functional requirements

NFR-01. No external runtime dependency is introduced for the first release without an approved threat, operational, licensing, and maintenance justification.

NFR-02. Search and pagination are indexable and bounded; no unbounded public query or in-memory full-table sort is acceptable at the persistence boundary.

NFR-03. Public responses are safe against tenant and identity enumeration. Private and missing/draft clinics use the approved externally safe not-found behavior.

NFR-04. Input length, Unicode normalization, cursor size, result size, and request rate expectations are explicit before implementation.

NFR-05. Directory edits and publication transitions preserve audit integrity and do not rewrite appointments, professionals, services, schedules, identities, memberships, or patient profiles.

NFR-06. The implementation remains compatible with the existing Rust toolchain, SQLx/PostgreSQL architecture, API error envelope, frontend API client, and CI quality gates.

## 6. Proposed domain model

The existing `Clinic` aggregate remains authoritative for identity, slug, timezone, and publication status. The proposed additive `ClinicDirectoryProfile` is a clinic-owned public projection/configuration, with a one-to-one relationship to the clinic:

```text
ClinicDirectoryProfile
- clinic_id: existing ClinicId, immutable and unique
- province: approved Argentine province value or null during compatibility period
- locality: approved/validated locality representation or null
- address_line: public address or null
- postal_code: public postal code or null
- public_phone: public phone or null
- public_email: public contact address or null
- website_url: validated public URL or null
- short_description: bounded public text or null
- updated_at / updated_by: audit-supporting metadata, subject to privacy review
```

This is a proposal, not an approved schema. Internal operational contact data must not be reused automatically. The public profile should use a separate write/read model or clearly separated columns so accidental serialization of clinic management data is difficult.

### Geographic data alternatives

**Alternative A — normalized reference data (preferred for canonical filtering).** Store stable province/locality references, with an application-owned snapshot of Argentina's provinces and approved locality identifiers/names. Benefits: consistent filtering, spelling, accents, and future analytics. Costs: provenance, licensing, update cadence, administrative changes, aliases, and the need to handle localities that are not in the snapshot. The source license and redistribution rights must be recorded in-repository; the data must not be copied from an unclear provider.

**Alternative B — free text.** Store validated bounded province/locality text and normalize at search time or write time. Benefits: no geographic dataset license or synchronization job and easy legacy compatibility. Costs: duplicates, spelling variants, accent/case ambiguity, difficult filtering and maintenance, and weaker reporting.

**Proposal pending approval:** use a small versioned, application-owned Argentine province reference set and a locality representation that initially preserves a validated display name plus normalized search key. Do not claim a complete locality authority until a source, license, update owner, and correction process are approved. If that provenance cannot be secured, use bounded free text for M7.1 and defer canonical locality IDs. No geocoding or external runtime lookup is required.

## 7. Explicit pending architectural and domain decisions

1. **Geographic authority:** approve normalized province/locality references, bounded free text, or a staged hybrid. Pending business and legal review.
2. **Data provenance and license:** select an authoritative Argentine source, record redistribution rights, version, update owner, and correction SLA. Pending.
3. **Locality semantics:** decide whether “locality” means municipality, city, town, or a source-specific administrative unit. Pending.
4. **Legacy compatibility:** decide whether clinics without metadata can remain published and discoverable globally (proposed yes) and whether operators must complete metadata before future publication. Pending.
5. **Public address:** decide whether one address is sufficient and whether street/number, postal code, neighborhood, and free-form directions are separately stored. Branches remain out of scope. Pending.
6. **Public contact:** decide which channels are allowed, whether contact email/phone are clinic-owned or user-owned, and whether verification is required. Pending.
7. **Presentation:** decide description length, logo/image hosting, accessibility text, and moderation. Proposed first release: text-only bounded fields; pending.
8. **Search semantics:** decide accent/case folding, token matching, substring/prefix behavior, and whether province/locality filters are exact after normalization. Pending.
9. **Maintenance authority:** decide whether active Owner, Secretary, a dedicated directory editor, or platform authority may update public profile fields. Proposed: active Owner only for first release, with platform publication authority remaining separate; pending.
10. **Publication coupling:** decide whether publishing requires complete directory metadata. Proposed no for backward compatibility; pending.
11. **Audit payload:** decide retention and exact before/after fields. Existing operational audit conventions should be reused; pending.
12. **Privacy and regulatory review:** approve public contact/address exposure and retention against applicable Argentine privacy obligations before implementation. Pending.

## 8. Authorization matrix

| Operation | Anonymous | Patient | Professional | Secretary | Owner | Global administrator |
|---|---:|---:|---:|---:|---:|---:|
| List published directory | Yes | Yes | Yes | Yes | Yes | Yes |
| Read published public profile | Yes | Yes | Yes | Yes | Yes | Yes |
| Read draft/private profile | No | No | No, unless separately authorized | No, unless separately authorized | Clinic-scoped only | No implicit bypass |
| Create/update directory profile | No | No | No | Pending; proposed No | Pending; proposed Yes in own clinic | Pending; platform policy only |
| Publish/unpublish clinic | No | No | No | No | Preserve existing policy | Preserve existing M6 policy |
| Read memberships, identities, patients, appointments, audit | No | No | Existing M6 rules only | Existing M6 rules only | Existing M6 rules only | Existing global policy only |

The public routes never resolve or return membership data. Active membership, clinic ID, target clinic ownership, and the selected permission must be checked before a protected mutation. Global authority must not silently become clinic operational authority. The final matrix requires approval before API implementation.

## 9. Proposed API contracts

All responses remain JSON and use the existing `{ "error": { "code", "message" } }` envelope. These contracts are proposals pending approval.

### List

`GET /api/v1/clinics?name=&province=&locality=&limit=50&cursor=`

Response `200`:

```json
{
  "items": [
    {
      "id": "uuid",
      "slug": "clinica-ejemplo",
      "name": "Clínica Ejemplo",
      "timezone": "America/Argentina/Buenos_Aires",
      "province": "Buenos Aires",
      "locality": "La Plata",
      "short_description": "Atención ambulatoria"
    }
  ],
  "next_cursor": "opaque-or-null"
}
```

Only published clinics are queried. The response must not expose an internal status field if the only valid public state is published. `400 invalid_request` covers malformed filters, limits, and cursors; `500 internal_error` covers persistence failures.

### Detail

`GET /api/v1/clinics/{slug}` continues to use the existing slug and returns the existing public professionals/services plus the approved directory profile. A draft or absent clinic returns the existing safe `404 not_found` behavior. The response must not expose internal membership, account linkage, patient, or audit fields.

### Protected profile maintenance (candidate)

`GET /api/v1/management/clinics/{clinic_id}/directory-profile`

`PUT /api/v1/management/clinics/{clinic_id}/directory-profile`

The candidate body contains only approved public fields and never accepts clinic ID, publication status, memberships, user IDs, audit values, or patient data as mutable payload. The server derives actor identity from authenticated request identity and enforces the approved clinic-scoped permission. Candidate responses distinguish `401`, `403`, `404`, `400`, `409`, and `500` using existing conventions. Route shape and authority remain pending.

## 10. Migration and backward compatibility strategy

No migration is performed in M7.1. For a later implementation, prefer an additive table or additive nullable columns, preserve all accepted migrations, and backfill no invented geography. Existing clinic IDs, slugs, names, timezones, publication status, timestamps, professionals, services, associations, schedules, appointments, users, profiles, memberships, and audit records remain unchanged.

The compatibility plan is:

1. Introduce the model and read projection without changing existing clinic identity or publication enum.
2. Treat absent profile rows/nullable metadata as “location not provided,” not as a fake province/locality.
3. Keep the existing unfiltered published directory behavior available during rollout.
4. Add filtered queries and indexes only after search semantics and provenance are approved.
5. Update the frontend and API client additively; preserve the existing selector/booking path as a fallback during transition.
6. Add protected maintenance and audit atomically; do not make directory edits part of appointment transactions.
7. Roll back by disabling the new filters/projection while retaining legacy clinic rows and slugs.

## 11. Frontend behavior proposal

The public catalog should become a searchable directory: name search, province selector, locality input or selector according to the approved geographic model, clear filters, loading state, empty state, error/retry state, and bounded “next page” behavior. Published clinics should be shown as cards or rows containing only public profile fields. Selecting a result must preserve slug-based detail loading and the existing professional/service/availability/booking flow.

The UI must never render drafts, internal roles, patient information, account linkage, audit data, or private contact fields. It should preserve selected-clinic reset behavior when a result disappears or becomes unpublished. If metadata is absent, show a neutral “location not provided” state rather than guessing from the patient's province/city. Accessibility requires labeled controls, keyboard navigation, status announcements for loading/errors, and non-color-only state communication.

## 12. Acceptance criteria

- [ ] Architectural/business decisions 1–12 are explicitly approved or marked deferred with an owner.
- [ ] Anonymous list and detail expose published clinics only; draft clinics are not enumerable through filters, slugs, or pagination.
- [ ] Existing clinic IDs, slugs, publication lifecycle, booking, schedules, associations, and appointments remain behaviorally compatible.
- [ ] Name/province/locality filtering follows one documented normalization contract.
- [ ] Results are deterministic and bounded with validated opaque keyset cursors.
- [ ] Clinics without geography remain compatible under the approved policy.
- [ ] Public payloads contain no memberships, internal identity mappings, patients, appointments, or audit records.
- [ ] Directory mutations use approved clinic-scoped authority, validate tenant ownership, and atomically write audit evidence.
- [ ] No external runtime dependency is added without approval and licensing/maintenance evidence.
- [ ] Frontend supports search, filters, pagination, no-result/error states, and existing booking continuation.
- [ ] Tests cover unit/domain, persistence, HTTP, authorization, frontend, redaction, and compatibility behavior.
- [ ] Relevant quality commands pass; results report regression tests separately from coverage runs.

## 13. TDD test matrix

| Area | Required scenarios |
|---|---|
| Domain | Valid/invalid province and locality values; normalization; field bounds; public URL/contact validation; absent metadata; immutable clinic identity; publication projection. |
| Search | Name matching; accent/case behavior; exact province/locality behavior; combined filters; empty filters; malformed Unicode/oversized input; deterministic tie ordering. |
| Pagination | Default/max/min limit; opaque cursor; filter mismatch; invalid/replayed cursor; duplicate prevention; stable ordering; empty and final pages. |
| Publication | Draft excluded from list/detail/search; publish makes it visible; unpublish removes it; no draft existence leak; existing slug preserved. |
| Compatibility | Legacy clinic without profile row remains listable/detailable; existing public response fields remain present; existing booking and availability contracts pass unchanged. |
| Authorization | Anonymous reads only public data; cross-clinic mutation denied; inactive/missing membership denied; approved role only; global authority does not imply clinic access; protected errors do not leak. |
| Security/privacy | No membership/user/patient/audit fields in JSON; no private contact leakage; no patient profile geography used as clinic geography; safe 404 behavior. |
| Persistence | Same-clinic foreign keys; uniqueness; nullable legacy state; index-supported query plan; atomic profile/audit mutation; rollback and concurrent update policy. |
| HTTP | Exact query/body validation; status/error envelope; slug behavior; anonymous access; protected mutation auth order; bounded response shape. |
| Frontend | Search/filter state; pagination; loading/error/empty states; draft absence; metadata absence; keyboard/accessibility behavior; selection and booking regression. |

## 14. Incremental implementation roadmap

1. **M7.1 discovery/specification (this document):** architecture inventory, decisions, contracts, risks, and review.
2. **M7.2 decision closure:** approve geography source/provenance, privacy fields, authority, search semantics, and publication compatibility; produce an ADR and migration design.
3. **M7.3 domain and persistence:** implement validated profile/reference model and additive persistence with compatibility tests; no UI expansion yet.
4. **M7.4 public API:** implement filtered published-only list/detail, bounded keyset pagination, indexes, redaction, and HTTP/TDD coverage.
5. **M7.5 protected maintenance and audit:** implement approved authorization, atomic audit, and management contract; verify tenant isolation and concurrency policy.
6. **M7.6 frontend directory:** add search/filter/pagination UX while preserving existing selection, availability, and booking behavior.
7. **M7.7 quality and UAT:** run backend/frontend quality gates, reconcile test inventory, perform targeted privacy/publication/legacy UAT, and record coverage without double-counting.

## 15. Risks and unresolved decisions

- Geographic data may become legally or operationally burdensome if provenance, license, update ownership, and correction workflow are not fixed first.
- A locality reference set can become stale or ambiguous; free text weakens consistency. The staged hybrid proposal is intentionally pending.
- Public addresses and contact channels create privacy, abuse, and data-quality exposure; publication and moderation rules are unresolved.
- Requiring metadata before publication would break existing clinics; allowing incomplete profiles weakens discovery. The compatibility trade-off needs business approval.
- Name normalization and cursor encoding can cause surprising page movement on edits; snapshot pagination is not proposed for the first iteration.
- Directory data can accidentally serialize internal clinic aggregates; separate public DTOs and redaction tests are mandatory.
- Existing frontend language is partly Spanish while repository content must remain English; M7 should preserve behavior and plan localization separately.
- Existing pagination debt (including documented M6 items BF-M6-016 and BF-M6-027) must not be silently broadened into a general refactor. Reuse the established pattern only where it is directly relevant.
- The M6 local/remote backend test-count discrepancy must be reconciled before M7 acceptance reporting; coverage runs remain separate evidence.

## 16. M7.2 approved decision record

The operator approved M7-D01 through M7-D12. The approved baseline is: normalized PostgreSQL province/locality references from official Georef snapshots; string official IDs including leading zeroes; no invented legacy locations; one institutional address; optional explicitly public institutional phone/email/website; plain-text description up to 1,000 characters; accent/case-insensitive clinic-name search; exact geographic-ID filters; deterministic bounded keyset pagination; active exact-clinic Owner-only mutation; Secretary read-only management access; no Professional-only or global-authority operational bypass; unchanged Draft/Published lifecycle; atomic effective mutation audit; and strict public/private DTO separation. Technical implementation details and Georef locality-category/CABA handling are documented in the M7.2 deliverables and remain architectural acceptance items.

See [the Georef assessment](m7-geographic-data-assessment.md) for verified source evidence and [the technical design](m7-technical-design.md) for documentation-only DDL, additive API contracts, locking, audit, search, pagination, and implementation sequencing.

## 17. M7.3 approved technical decisions

M7-D13 preserves every official Georef locality category, identifier, name, province reference, available department/equivalent context, and category; distinct IDs are never deduplicated by name. M7-D14 represents CABA by province ID `02` and actual Georef locality records only; no synthetic CABA locality is created. M7-D15 stores one deterministic normalized snapshot, manifest, and attribution under `backend/data/georef/`; runtime network access is prohibited. M7-D16 uses an explicit validated, atomic, idempotent, operator-controlled import; retired referenced rows remain readable and are not remapped or deleted automatically. M7-D17 derives province through locality; profiles are optional and do not support province-only state. M7-D18 defines one documented Unicode normalization policy for future name search, preserves `ñ`, and does not claim arbitrary-substring B-tree acceleration. M7-D19 fixes clinic pagination at default 50/max 100 and locality pagination at default 100/max 200, with versioned filter-bound keyset cursors and retryable valid cursors. M7-D20 fixes Unicode-scalar field limits, blank/control-character rules, multiline descriptions, and absolute credential-free HTTP(S) website validation without outbound checks. M7-D21 reuses `clinic_operational_audit` in M7.5 and adds no unaudited route in M7.3. M7-D22 keeps an optional one-to-one profile, treats an entirely empty absent request as no row, and treats clearing a populated profile as an effective change.

**Review gate:** M7-D01–M7-D22 are approved and M7.3 implementation is complete within scope. Stop for architectural and implementation review before M7.4.
