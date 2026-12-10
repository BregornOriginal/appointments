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
- BF-M3-TECH-001: segregate repository interfaces so profile persistence is not coupled to unrelated repository responsibilities.
- BF-TECH-002: permitted warning `RUSTSEC-2026-0543` affects `chrono 0.4.45`, which is currently reported as unmaintained.

## Final technical evidence

- Rust regression and integration suite: 71 passed, 0 failed.
- Frontend Vitest: 23 passed, 0 failed.
- GitHub Actions workflow Quality: 7/7 jobs passed for commit `37412c705d632052c4ae43b80519bfedeb9bb542`.
- GitHub Actions `cargo audit`: passed; 1,640 advisories and 267 dependencies analyzed.
- GitHub Actions `cargo deny`: passed for advisories, licenses, bans and sources.
- GitHub Actions Rust coverage: 88.17% regions, 86.48% functions and 88.65% lines. Regions changed by -1.07 percentage points from the M2 baseline of 89.24%.
- CI measures Rust coverage but does not explicitly apply a coverage threshold.
- Named evidence includes `patient_profile_http_lifecycle_is_persistent_and_isolated`, `profile::tests::rejects_invalid_required_and_optional_values`, `profile::tests::rejects_future_birth_date_and_excessive_names`, `formats the same UTC instant consistently in the selected local timezone`, and `discards a stale clinic response after a newer selection`.
- The existing profile cancellation test covers `Cancelar` without a PUT; the HTTP lifecycle test covers creation, update and isolation.
- Frontend coverage: 71.91% statements, 57.18% branches, 75.53% functions, 74.03% lines. The M2 region baseline of 89.24% is not directly comparable because the current report uses Vitest v8 statement/branch/function/line metrics.
- Historical local evidence: Rust coverage previously stopped during LLVM compilation, `cargo audit --no-fetch` lacked RustSec access, and `cargo deny check` was blocked by DNS. These local incidents remain recorded as historical context and were superseded by the successful CI evidence above.
- BF-TECH-002 remains a permitted dependency warning: `RUSTSEC-2026-0543` for `chrono 0.4.45`.

## Quality-gate reconciliation

### BF-QA-002 — Closed by CI evidence

- Evidence: GitHub Actions Quality completed `cargo deny` successfully for advisories, licenses, bans and sources.
- Historical local cause: external DNS blocked the local retry.
- Status: closed by CI evidence.
- M4 review: retain as historical evidence only.

### BF-QA-003 — Closed by CI evidence

- Evidence: GitHub Actions `cargo audit` passed after analyzing 1,640 advisories and 267 dependencies.
- Historical local cause: RustSec advisory database access was unavailable locally.
- Status: closed by CI evidence.
- M4 review: retain as historical evidence only.

### BF-QA-004 — Closed by CI evidence

- Evidence: GitHub Actions reported 88.17% regions, 86.48% functions and 88.65% lines.
- Historical local cause: the local runner stopped during LLVM coverage compilation.
- Status: closed by CI evidence; CI does not explicitly apply a coverage threshold.
- M4 review: retain as historical evidence only.

## Final status

M3: CLOSED — CI QUALITY PASS.

This CI result does not declare production readiness. No functional scope was expanded, no control was disabled, and no local UAT or control was repeated for this reconciliation.
