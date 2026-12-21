# T-005 case-level traceability

This document records only assertions executed in the T-005.7 reviewer package and the existing T-005 tests. A PASS identifies a concrete test assertion; compilation or source inspection alone is not evidence. Focused reruns are not additional unique tests.

## Reviewer package results

| Requirement | Executed case | Evidence assertion | Status |
|---|---|---|---|
| ADM-01 authorization binding | `georef_admission::acceptance::acceptance_c001_precedence_and_rejection_preservation` | Four independent authorization mismatches return `AuthorizationMismatch`; inputs/state are cloned and compared | PASS |
| ADM-02 exact active no-op | same | Exact active candidate returns `NoOp` with current, stale, and absent expected-active values | PASS |
| ADM-03 same-ID conflict | same | Active and historical IDs with changed content return `SnapshotIdentityConflict` before stale CAS | PASS |
| ADM-04 historical replay | same | Exact inactive historical candidate returns `HistoricalReplay` before stale CAS | PASS |
| ADM-05/06 content aliases | same | Active and historical content aliases return `ContentAlias` before stale CAS | PASS |
| ADM-07 stale CAS | same | Novel candidate with stale CAS returns `StaleCas`; current CAS is eligible | PASS |
| ADM-08 initial approved baseline | `acceptance_real_initial_admission_and_independent_baseline_mismatches` | Real artifacts, identity, schema, counts, and both approved hashes return `Eligible` | PASS |
| ADM-09 baseline mismatches | same | Wrong ID and isolated hash/count predicates return `InitialBaselineMismatch`; inputs/state preserved | PASS |
| ADM-11 catalog invariants | `acceptance_catalog_invariants_at_constructor` | Invalid active history, duplicate content/IDs, cross-province duplicate IDs, overlap, and nonempty initial inventory reject | PASS |
| ADM-12 state encapsulation | `CatalogState` compile-fail doctests | External construction and private-field mutation fail compilation | PASS |
| COMP-02..06 metrics/outcomes | `acceptance_global_and_provincial_vectors_via_decide` | Seven vectors with/without ballast assert projections, missing IDs, net reduction, flags, and decisions | PASS |
| COMP-07 deterministic ordering | `acceptance_deterministic_order_and_empty_denominators` | Reversed insertion order returns province 06 with exact metrics | PASS |
| COMP-08 empty denominators | same | Empty provincial and global available sets do not falsely reject | PASS |
| COMP-10 rejection preservation | `reject` helper used by reviewer admission cases | Candidate, authorization, and catalog state equal pre-call clones for every explicit negative case | PASS |
| VAL-01 schema and blank ID | `georef_validation::acceptance::acceptance_schema_and_blank_snapshot_id` | Schema 0/2 and ASCII/Unicode blank IDs return exact variants | PASS |
| VAL-02..04 manifest shape | `acceptance_manifest_required_nested_and_optional_semantics` | Missing/null required fields and unknown top-level/nested fields reject; optional omission/null semantics are equal | PASS |
| VAL-05/06 hashes | `acceptance_all_four_hash_declarations_and_byte_checks` | All four declarations reject uppercase, short, long, and non-hex values; normalized mismatches are distinct | PASS |
| VAL-07 artifact/domain errors | `acceptance_artifact_json_contract_and_domain_failures` | Province/locality JSON errors, unknown/missing/null fields, optional department pair, and incomplete pair are asserted | PASS |
| VAL-09..15 collections/identity | `acceptance_structural_rejections_reach_exact_branches` | Empty collections, duplicate IDs, invalid references, missing/extra/replaced jurisdictions, leading-zero IDs, and names are asserted | PASS |
| VAL-16 candidate encapsulation | `ValidatedCandidate` compile-fail doctests | External construction and mutation through read-only accessor fail compilation | PASS |

## Existing tests and scope gates

| Requirement | Existing evidence | Status |
|---|---|---|
| COMP-01 threshold arithmetic | Existing `exact_threshold_helper_is_overflow_safe` | PASS (existing suite) |
| SEC-01 fail-closed importer | Existing `operational_import_is_fail_closed_until_t007` | PASS (existing suite) |
| Full relational foundation | T-004 accepted runner and relational suite | PASS (prior accepted evidence; not rerun as a unique T-005 case) |
| Production behavior unchanged | `git diff`/status review; reviewer modules and doctest-only additions | PASS |
| T-005 acceptance closure | All supplied reviewer cases execute green | PASS |

## Execution inventory

The reviewer package contributed 10 unique acceptance test functions: five admission and five validation. The focused command executed 10 passed, 0 failed, 190 filtered. Existing tests run in separate commands are not added to that count. Final T-005 status depends on the full regression commands reported with this change.
