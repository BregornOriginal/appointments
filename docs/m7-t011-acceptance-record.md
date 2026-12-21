# M7 T-011 documentation-only acceptance record

**Decision:** Option A formally approved by human decision.

**Scope:** T-011 is authorized exclusively as this documentation-only acceptance record. M7.3 is **ACCEPTED — ACADEMIC SCOPE ONLY** for the verified evidence. This does not authorize implementation or operational activity.

## Governing acceptance reference

The consolidated T-001–T-010 specifications and evidence are the governing technical acceptance reference:

- [M7 T-001–T-010 consolidated evidence](m7-t001-t010-consolidated-evidence.md)
- [M7 findings](m7-findings.md)
- [M7 regression log](m7-regression-log.md)
- [T-009 acceptance matrix](m7-t009.9-quality-and-acceptance-matrix.md)
- [M7.3 academic-scope acceptance proposal](m7.3-academic-scope-acceptance-proposal.md)
- [M7.4 academic-scope proposal](m7.4-academic-scope-proposal.md)
- T-005 through T-008 traceability, transaction, acquisition, and authorization specifications cited by those records

M7.3-FIX.2 receives technical acceptance for its verified scope within the academic milestone. The standalone M7.3-FIX.2 specification or approved task-package file was not found in the repository. This record does not invent or retroactively identify that missing reference; the human decisions recorded here are the approval source.

## Subsequent architectural decision

**D-SRC-001 — Option C: Defer operational closure** is formally approved. BF-M7-005.3A-R3 is accepted as completed documentation research. BF-M7-005.3A is `BLOCKED_EXTERNAL`; BF-M7-005.3A-R4 is `DEFERRED`.

This decision preserves the conditional technical acceptance of M7.3-FIX.2 for its verified scope and does not reopen accepted implementation decisions. It requires the accepted baseline `georef-v2.0-2026-12-16` to remain unchanged and preserves all acquisition, diagnostic, and verification evidence.

## Accepted evidence

- 356 successful library tests.
- 20 successful doctests.
- Successful all-target/all-feature execution. The aggregate count across all targets remains `NOT_VERIFIED` because the complete captured output does not expose one verifiable total across library, integration, and binary targets.
- Six actual PostgreSQL reconciliation classifications: `ExactCandidateActive`, `ExactCandidateHistorical`, `IdentityConflict`, `CandidateAbsentExpectedStateUnchanged`, `CandidateAbsentExpectedStateChanged`, and `Unavailable`.
- Quality gates, migration integrity, PostgreSQL isolation, cleanup, T-009.11-R4 admission/preservation evidence, T-009.12 transaction/concurrency evidence, and T-009.13 reconciliation evidence as recorded in the governing documents.

The accepted record preserves historical RED failures, corrected fixture failures, inconclusive observations, controlled fault-injection boundaries, unavailable aggregate counts, and all other evidence limitations. Controlled COMMIT fault injection is not a reproduced network failure.

## Restrictions and disposition

| Item | Disposition |
|---|---|
| BF-M7-005 | **OPEN; operational blocker.** Official acquisition/provenance and publisher authenticity remain unaccepted. |
| BF-M7-008 | **OPEN; operational blocker.** Durable operational authorization, filesystem race resistance, and importer readiness remain unaccepted. |
| Production importer | Disabled; no enablement is authorized by T-011. |
| Official Georef acquisition | Not accepted or authorized. |
| Durable operational authorization | Not accepted or authorized. |
| M6 | CLOSED. |
| M7.4 | Unauthorized pending a separate human decision. |
| M7.3 | **ACCEPTED — ACADEMIC SCOPE ONLY.** Production-readiness limitations remain open. |
| D-AUTH-001 through D-AUTH-010 | Deferred as future production-readiness decisions; no mapping to D-008.3A decisions is inferred. |
| T-011 | Authorized only for this documentation record. |
| BF-M7-005.3A | **BLOCKED_EXTERNAL.** Official source closure is blocked by the rejected redirect and lack of a sufficiently verified documented HTTPS alternative. |
| BF-M7-005.3A-R4 | **DEFERRED.** No further official-source investigation or acquisition is authorized by D-SRC-001. |

No production code, tests, Cargo execution, PostgreSQL provisioning, dependency changes, migrations, network acquisition, commits, or pushes were performed for T-011.

**STOP: human review required.**
