# BookFlow M7.3 Findings

The consolidated execution record is [M7 T-001–T-010 consolidated evidence](m7-t001-t010-consolidated-evidence.md), and the formal [T-011 acceptance record](m7-t011-acceptance-record.md) records the human-approved decisions. M7.3 is **ACCEPTED — ACADEMIC SCOPE ONLY** for the verified evidence; see the [academic-scope acceptance proposal](m7.3-academic-scope-acceptance-proposal.md). T-009.13 final execution evidence is accepted for its executed scope. D-SRC-001 Option C is formally approved: BF-M7-005.3A is `BLOCKED_EXTERNAL` and BF-M7-005.3A-R4 is `DEFERRED`. BF-M7-005 and BF-M7-008 remain open unless independently resolved with approved evidence.

| Finding | Disposition | Evidence/status |
|---|---|---|
| BF-M7-001 | Resolved for executed local compilation | Offline/locked Rust 1.88.0 compilation and final quality gates passed in Debian WSL2. |
| BF-M7-002 | Partially addressed; lifecycle evidence bounded | Deterministic lifecycle and final PostgreSQL reconciliation evidence passed; this does not close every operational import lifecycle gate. |
| BF-M7-003 | Addressed in deterministic boundary evidence | Untrusted DTO and validated-constructor boundaries are covered; this is not an operational acquisition claim. |
| BF-M7-004 | Addressed | `save_profile_primitive` was removed. Profile persistence remains read-only until M7.5 guarded mutation/audit. |
| BF-M7-005 | Open provenance blocker | The accepted files and checksums are recorded, but the official HTTPS endpoint redirected to an unencrypted HTTP IP and was rejected. R3 documentation research found no sufficiently verified replacement. BF-M7-005.3A is `BLOCKED_EXTERNAL`; R4 is `DEFERRED`. The snapshot is not claimed as newly revalidated from a certificate-verified chain. |
| BF-M7-006 | Resolved for accepted deterministic/domain and executed PostgreSQL scope | URL policy rejects credentials, non-HTTP(S), and missing hosts; Unicode normalization preserves Spanish accents/ñ; the accepted domain suite and executed PostgreSQL transaction/admission evidence provide direct executable support. Official acquisition and provenance remain BF-M7-005, not BF-M7-006. |
| BF-M7-007 | Resolved for accepted migration integrity scope | Additive migration 0014 constraints, metadata/checksum behavior, clean install, upgrade/preservation, rollback, and migration target executions passed in the accepted PostgreSQL evidence. No historical migration 0001–0013 was modified. |
| BF-M7-008 | Open verification/operational gate | Final T-009.13 evidence records 356 library tests, a successful all-target command with an unverified aggregate count, 20 doctests, six PostgreSQL reconciliation classifications, quality gates, isolation, and cleanup. It does not prove operational acquisition, durable authorization, filesystem race resistance, or importer readiness. |

M6 remains CLOSED. BF-M7-005 and BF-M7-008 remain open operational blockers and unresolved production-readiness limitations. M7.3 is accepted for academic scope only; the standalone M7.3-FIX.2 specification remains unavailable. D-AUTH-001 through D-AUTH-010 are deferred without inferred mappings to D-008.3A decisions. M7.4 T01–T04 and T04-FIX are formally **ACCEPTED — ACADEMIC SCOPE ONLY**; F08 is resolved for the verified frontend compatibility scope. The documented cursor, Unicode, test-adapter, fixture, repeated-cursor, and legacy-mock limitations remain accepted non-blocking academic technical debt. M7.5 remains unauthorized.

## D-SRC-001 — Option C: Defer operational closure

Human decision: formally approved. BF-M7-005.3A-R3 is accepted as completed documentation research. BF-M7-005.3A is `BLOCKED_EXTERNAL` and BF-M7-005.3A-R4 is `DEFERRED`.

R4 may resume only after a separate human architectural decision identifies an officially documented HTTPS distribution, approves any exact endpoint/format policy change, accepts the source schema and provenance model, and authorizes a new bounded acquisition. The accepted baseline `georef-v2.0-2026-12-16` must remain immutable; no source investigation, acquisition, normalization, import, or operational authorization is implied by this decision.
