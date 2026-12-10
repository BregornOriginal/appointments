# BookFlow M3 closure

M3 delivers an authenticated patient profile aggregate linked to the internal `UserId`.

## Scope

- `GET /api/v1/me/profile` returns `200` for an existing profile and `404` when absent.
- `PUT /api/v1/me/profile` returns `201` on creation and `200` on update.
- The owner is always derived from the authenticated identity; clients cannot select another user.
- Validation covers names, document type and number, birth date, email, phone, province and locality.
- The frontend supports editing, cancellation, restoration of persisted values, and session isolation.
- Availability rules remain in the clinic timezone; availability, confirmation and appointments are displayed in the browser timezone without changing persisted UTC instants.

## Validation and UAT

UAT accepted labels, controls, presentation, validation, persistence, cancellation, restoration, patient isolation and temporal consistency.

## Quality evidence

Frontend Vitest covers the preserved regression suite and profile/temporal formatting behavior. Rust unit and PostgreSQL HTTP integration tests cover validation, persistence, lifecycle and isolation.

## Resolved incidents and debt

- BF-PAT-002: profile repository methods were not dispatched through the HTTP trait object; explicit delegation fixed the HTTP 500.
- BF-PAT-003 through BF-PAT-008: profile labels, controls, validation, presentation and cancellation behavior were corrected.
- BF-APPT-004 and BF-UI-003: browser-local temporal presentation and Argentina IANA aliases were unified.
- BF-M3-TECH-001: add broader end-to-end coverage for private-session races and profile editing flows.
- BF-QA-002, BF-QA-003 and BF-QA-004 are temporary quality-gate waivers documented below; the controls remain enabled and none is treated as passed.

## Final technical evidence

- Rust regression and integration suite: 71 passed, 0 failed.
- Frontend Vitest: 23 passed, 0 failed.
- Named evidence includes `patient_profile_http_lifecycle_is_persistent_and_isolated`, `profile::tests::rejects_invalid_required_and_optional_values`, `profile::tests::rejects_future_birth_date_and_excessive_names`, `formats the same UTC instant consistently in the selected local timezone`, and `discards a stale clinic response after a newer selection`.
- The existing profile cancellation test covers `Cancelar` without a PUT; the HTTP lifecycle test covers creation, update and isolation.
- Frontend coverage: 71.91% statements, 57.18% branches, 75.53% functions, 74.03% lines. The M2 region baseline of 89.24% is not directly comparable because the current report uses Vitest v8 statement/branch/function/line metrics.
- Rust coverage did not complete in the available runner because the LLVM coverage compilation remained locked/unfinished; no threshold was changed and no module was excluded.
- `cargo audit --no-fetch` could not use an available RustSec database: the quality container has no cached advisory database and DNS resolution for GitHub failed. No PASS was declared.
- `cargo deny check` remained enabled and its retry was blocked by the known external DNS failure. No functional or integration control was waived.

## Authorized quality-gate waivers

### BF-QA-002 — Cargo Deny DNS block

- Evidence: the enabled `cargo deny check` retry could not resolve the external dependency/advisory source from the quality environment.
- Known cause: external DNS/network access. Unconfirmed: the result of the deny rules against a freshly fetched advisory source.
- Residual risk: dependency/license/advisory policy checks were not completed for this closure.
- Pending corrective action: rerun the unchanged control when external DNS access is restored.
- Closure condition: a successful `cargo deny check` run against the current lockfile and configuration.
- M4 review: mandatory during M4 closure.

### BF-QA-003 — Cargo Audit RustSec access block

- Evidence: `cargo audit --no-fetch` could not run because the quality container had no cached RustSec advisory database; fetching it failed on the external DNS/transport path.
- Known cause: unavailable RustSec advisory database and external network access. Unconfirmed: whether the current dependency graph has advisories.
- Residual risk: RustSec vulnerability status is unverified for the current `Cargo.lock`.
- Pending corrective action: provide or fetch a current RustSec advisory database, then rerun `cargo audit --no-fetch`.
- Closure condition: audit completes against a current database with its real result recorded.
- M4 review: mandatory during M4 closure.

### BF-QA-004 — Rust coverage runner/LLVM block

- Evidence: the project coverage command did not complete; the runner remained in the LLVM coverage compilation stage with an unfinished/locked build.
- Known cause: runner resource/lock contention during LLVM instrumentation. Unconfirmed: the final coverage percentage for the current codebase.
- Residual risk: Rust coverage cannot be compared conclusively with the M2 89.24% regions baseline, and threshold compliance remains unverified.
- Pending corrective action: rerun the unchanged project coverage control on a runner that completes LLVM compilation.
- Closure condition: coverage finishes, reports the actual percentage, and satisfies the existing thresholds without exclusions or threshold changes.
- M4 review: mandatory during M4 closure.

## Final status

M3: CLOSED WITH QUALITY GATE WAIVERS.

BF-M3-TECH-001 remains documented architectural debt. No functional scope was expanded, no quality control was disabled, and no global Quality Gate PASS is declared.
