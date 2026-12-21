# BookFlow M7.3 Regression Log

**Consolidated closeout:** See [M7 T-001–T-010 consolidated evidence](m7-t001-t010-consolidated-evidence.md) and the formal [T-011 acceptance record](m7-t011-acceptance-record.md). Option A is formally approved; T-011 is documentation-only. M7.3 is **ACCEPTED — ACADEMIC SCOPE ONLY** for the verified evidence. T-009.13 final execution evidence is accepted for the executed scope; this log preserves earlier RED and inconclusive records.

**D-SRC-001 status:** Option C — defer operational closure — is formally approved. BF-M7-005.3A is `BLOCKED_EXTERNAL`; BF-M7-005.3A-R4 is `DEFERRED`. The R3 official-source assessment is accepted as documentation research only.

**Scope:** geographic reference model, normalized snapshot, additive migration, import primitive, directory-profile domain validation, and read persistence. Public HTTP, management HTTP, operational audit extensions, frontend, and patient-profile changes are intentionally absent.

## Baseline

M6 remains CLOSED at `f384099ecd1c4bf42c0e79d74dc869bef298470e`. Accepted remote backend regression is 387; the previously reported local inventory is 386. Coverage executions are separate evidence and are not double-counted. The obsolete “uncommitted working tree” wording in the historical M6 acceptance report is not reopened.

## M7.3 evidence

The Georef snapshot contains 24 provinces and 4,028 localities. Normalized artifact checksums are recorded in `backend/data/georef/manifest.json`. No raw dataset was added.

Snapshot verification passed: manifest counts are 24/4,028 and both normalized SHA-256 values match. Backend formatting passed through the repository's `backend-quality` service. Frontend regression passed: 10 files, 103 tests. Backend compilation and tests could not execute because the quality container lacked the locked `jiff-core` package and crates.io DNS resolution was unavailable; no backend test result is claimed.

FIX.1 static corrections removed the unaudited profile write primitive, separated snapshot DTOs from validated domain records, added snapshot identity/checksum persistence, and strengthened migration constraints. The earlier 154-library-test result remains historical. Final T-009.13 directly captured 356 library tests and 20 separate doctests. The all-target/all-feature command passed, but its aggregate count across all targets is NOT_VERIFIED because the complete captured output does not provide one.

## Final T-009 reconciliation

Actual SQLx/PostgreSQL execution covered `ExactCandidateActive`, `ExactCandidateHistorical`, `IdentityConflict`, `CandidateAbsentExpectedStateUnchanged`, `CandidateAbsentExpectedStateChanged`, and `Unavailable`. `Unavailable` used the observed bounded `ApplicationDeadline` branch with uncertain outcome and reconciliation phase. Controlled deferred-COMMIT failures were confirmation-loss injection, not network-failure reproduction.

Final quality gates passed: formatting, offline locked all-target/all-feature compilation, Clippy with warnings denied, the all-target/all-feature command, 20 doctests, and `git diff --check`. Direct target evidence includes T-009.8: library 341, `professional_account_concurrency` 4, `global_authority_migrations` 3, `clinic_membership_migrations` 8, and `geographic_directory_migrations` 4. PostgreSQL 17.11 isolation markers were authenticated and validated twice before migration execution; the exact disposable container was removed.

T-009.8 historical classification is **PASS for the unfiltered regression**. Its subsequent `cargo fmt --check` was **FAIL**, and the later check, Clippy, and diff checks were not run in that T-009.8 quality sequence. This is distinct from the later T-009.13 quality-gate evidence.

Migration `0001`–`0013` history remains preserved and `0014` is additive. BF-M7-006 and BF-M7-007 are resolved only for their accepted deterministic/domain and migration-integrity scopes. The accepted direct dependency scope is `sha2 = 0.10.9` and `unicode-normalization = 0.1.26`; this documentation phase adds none. All-target results remain individually inventoried in the consolidated evidence document. Historical failures, corrected fixture failures, and inconclusive observations are not erased by the final pass.

## Known follow-up

M7.4 T04-FIX completed the approved academic public-directory backend and existing-frontend-consumer verification; the exact evidence is in `docs/m7.4-t04-verification-evidence.md`. Human decision now records M7.4 as **ACCEPTED — ACADEMIC SCOPE ONLY**. F08 is resolved for the verified frontend compatibility scope: the minimal client adapter consumes all page-envelope results while preserving the existing array contract; no frontend expansion was added. The cursor boundary, verified-case Unicode limitation, test-adapter fallback, unfiltered fixture assumption, missing dedicated repeated-cursor test, and remaining legacy appointment response mocks are accepted non-blocking academic technical debt. Locality-category presentation, CABA selection behavior, and the complete retired-record/conflicting-snapshot import lifecycle remain separate decisions. M7.5 must add guarded profile mutation and reuse `clinic_operational_audit`; M7.3 deliberately does not add those routes or audit mutations. BF-M7-005 and BF-M7-008 remain open production-readiness limitations. The standalone M7.3-FIX.2 specification was not found. T-011 is documentation-only under the formal acceptance record; M7.5 remains unauthorized. No operational acquisition, publisher authenticity, durable authorization, or importer readiness is claimed.

R4 is deferred. Resumption requires a separate human decision selecting a documented official HTTPS distribution, approving any exact source-policy/schema change, and authorizing a new bounded acquisition. The accepted snapshot remains immutable.
