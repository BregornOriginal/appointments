# BF-M7-008.1 — Operational authorization gap analysis and closure plan

**Status:** Read-only architectural assessment. BF-M7-008 remains **OPEN**. BF-M7-005 remains **OPEN** and is an external dependency for operational acquisition/provenance. D-SRC-001 Option C is preserved: BF-M7-005.3A is `BLOCKED_EXTERNAL` and R4 is `DEFERRED`.

This document does not issue authorization, register a producer, enable an importer, change the accepted baseline, or claim operational readiness. The accepted baseline remains `georef-v2.0-2026-12-16`.

## 1. Governing specifications and evidence inventory

### Governing architectural records

- `docs/m7-t008.3a-operator-authorization-specification.md` — proposed T-008.3A architecture and decisions D-008.3A-01 through D-008.3A-07. It explicitly states that it does not authenticate operators, issue operational approvals, or perform database work.
- `docs/m7-t008-secure-georef-acquisition-specification.md` — secure acquisition, evidence integrity, source policy, and protected-storage boundary.
- `docs/m7-t007-transaction-contract.md` — T-007 transaction and admission contract, including the opaque dispatch permit and uncertain-outcome boundary.
- `docs/m7-t011-acceptance-record.md` — conditional technical acceptance of the verified M7.3-FIX.2 scope; BF-M7-005 and BF-M7-008 remain operational blockers.
- `docs/m7-bf-m7-005.3a-r3-official-source-assessment.md` — D-SRC-001 source research; operational closure deferred.

### Existing implementation

- `backend/src/georef_authorization.rs` implements a deterministic authorization foundation: opaque capability construction at the module boundary, candidate/evidence/source/environment binding, expiration, revocation, cancellation, single-use consumption, concurrent in-memory linearization, and controlled reapproval decisions.
- The same module explicitly has no production authentication provider, durable evidence registry, or operational issuer. Its `test_support` constructors are test-only.
- `backend/src/georef_acquisition.rs` validates the six-entry T-005 package, hashes, provenance bindings, baseline identity, and test-only trusted-reference binding. It does not register a producer or create a durable reference.
- `backend/src/georef_acquisition_raw_storage.rs` provides versioned RAW evidence retention and atomic local publication, but no official evidence was retained and the protected-root implementation documents a race-resistance limitation.
- `backend/src/georef_transaction.rs` consumes an owned, single-use `DispatchPermit`, binds the validated candidate and expected catalog state, and exposes explicit uncertain-commit reconciliation.
- `backend/src/global_authority.rs` provides an active/inactive global-administrator domain model. No approved operator authentication adapter connects a deployment-authenticated principal to this model for Georef approval.
- The production importer remains disabled. No operational authorization route or capability issuance command is enabled.

### Existing executable evidence

- `georef_authorization_acceptance.rs` covers invalid/inactive operators, untrusted producers, substituted evidence, candidate/source/environment mismatches, expiration boundaries, revocation, cancellation, concurrent consumption, clone replay, permit binding, dispatch observations, and controlled reapproval.
- Acquisition acceptance tests cover package integrity, trusted-reference negative cases, baseline mismatch, canonical evidence identity, and separation of checksums from trusted binding.
- Storage acceptance tests cover private permissions, atomic publication, collisions, staged substitution, cleanup, and post-rename uncertainty. They do not prove adversarial filesystem race resistance.
- T-009.13 evidence records actual PostgreSQL reconciliation classifications and controlled fault injection. It does not prove durable authorization, producer registration, authenticated operator execution, filesystem race resistance, or importer readiness.
- No evidence demonstrates a process restart with durable capability state, crash recovery of a registry reservation, or an operationally authenticated approval.

## 2. Requirement-to-evidence traceability

| Requirement | Governing decision/specification | Existing implementation and evidence | Remaining gap | BF-M7-005 dependency | Proposed boundary and acceptance tests | Risks |
|---|---|---|---|---|---|---|
| Operator authentication | D-008.3A-01 | `AuthenticatedOperator` has an ID and boolean active-global-admin field; test constructors exercise invalid/inactive cases | No selected production authentication source, deployment trust channel, correlation ID, or re-read of active authority at the authorization boundary | Independent in design, but real approval must not proceed without trustworthy evidence | Add a narrow adapter/port only after human selection of the existing trusted source. Test forged names, caller booleans, stale roles, inactive/revoked administrators, missing correlation IDs, and deny-by-default behavior | Treating a request field, JWT claim, email, or public `UserId` as proof would let callers manufacture authority |
| Global administrator authority | D-008.3A-01; M5 authority model | `global_authority.rs` models active/inactive authority and revocation; no Georef adapter exists | No verified mapping from authenticated principal to active global administrator at issuance and consumption boundaries | Independent | Test active/inactive/revoked authority, concurrent revocation, and authorization-boundary re-read using the approved M5 adapter | Role drift between authentication and issuance; clinic roles accidentally accepted |
| Trusted producer registration | D-008.3A-02 | Package metadata has `producer_id`; deterministic policy checks a fixed test producer; trusted binding is test-only | No protected deployment registry, producer lifecycle, source-policy binding, or independent registration record | Registration can be designed independently, but official producer evidence is blocked by BF-M7-005 | Add a protected producer registry abstraction. Test unknown producer, source-policy mismatch, revocation, duplicate registration, and package-declared producer substitution | Package self-claims or checksums could be mistaken for trusted producer identity |
| Independent evidence reference | D-008.3A-03 | Canonical evidence digest and package validation exist; `TrustedEvidenceReference` is opaque and test-only | No durable append-only registry, protected path binding, retention record, revocation reason, registry version, or independent registration operation | The reference may be tested with synthetic evidence; official registration cannot be accepted without BF-M7-005 evidence | Define registry record and immutable append/revoke API. Test content substitution, missing package, path reuse, digest mismatch, incomplete package, and independent recomputation | Registry could bind to package-declared identity or a mutable path |
| Candidate/evidence binding | D-008.3A-04 | Capability and `DispatchPermit` bind candidate identity, counts, source, environment, operator, producer, evidence, and expected state; deterministic mismatch tests pass | No durable independent registry record and no production issuer | Depends on BF-M7-005 for an acceptable official evidence identity | Keep binding at the issuance and T-007 boundary. Test every identity/hash/count/source/environment mismatch and stale catalog state | A valid checksum alone does not establish authorization or publisher authenticity |
| Expiration | D-008.3A-05 | In-memory five-minute test policy and exact-boundary tests exist; expiration checked in consumption | Lifetime, clock source, clock skew, and production time authority are not approved; `AtomicU64` is test infrastructure | Independent | Approve lifetime/clock policy; use one trusted clock source; test issuance boundary, skew, restart, and expired registry state | Clock substitution or rollback could extend authority |
| Revocation and cancellation | D-008.3A-05 | In-memory mutex transitions and deterministic tests exist | No durable monotonic revocation record, actor/reason/timestamp audit, or crash-safe visibility across processes | Independent in state-machine design | Persist monotonic transitions and test revocation races, cancellation before dispatch, cancellation after dispatch, restart, and audit retention | A process-local revocation disappears on restart or is invisible to another worker |
| Atomic single-use consumption | D-008.3A-06 | Mutex linearization and two-thread test prove one in-memory winner; owned permit prevents reuse | No durable reservation before dispatch; no cross-process atomicity or crash recovery | Independent of source identity, but operational dispatch must bind accepted evidence | Implement durable `issued -> consumed` reservation or equivalent transaction. Test two processes, crash after reservation, crash before dispatch, and no automatic release | In-memory success can be mistaken for durable single-use protection |
| Concurrent authorization attempts | D-008.3A-06 | In-memory concurrent test has exactly one winner | No database/registry concurrency evidence and no process-level test | Independent | Add multi-process or durable-store concurrency tests with unique capability IDs and exactly one dispatchable permit | Mutex scope may not cover multiple workers or restarts |
| Process restart and crash recovery | D-008.3A-05/06 | No production restart or crash-recovery implementation; deterministic state disappears with process | Durable state model, recovery rules, orphan reservation handling, and audit continuity are absent | Independent for registry, but cannot recover an official operation that lacks accepted evidence | Define recovery states and test termination at issuance, reservation, dispatch, commit confirmation, and cleanup; require explicit reconciliation for ambiguity | Crash recovery could release or duplicate authority after dispatch |
| Uncertain transaction outcomes | D-008.3A-07; T-007 | T-007 preserves attempt/evidence/candidate/state evidence; six reconciliation classifications were executed, including `Unavailable`; controlled commit fault injection is explicit | No operational authorization registry integration, durable permit state correlation, or production reapproval workflow | Reconciliation can be tested independently with synthetic candidates; official reapproval remains blocked by BF-M7-005 | Bind registry state to attempt ID, require definitive non-commit classification, unchanged state, valid evidence, and fresh human authorization. Test all six classes and zero writes during reconciliation | Fault injection is not a network failure; uncertain must never become automatic success |
| Filesystem race resistance | T-008 storage boundary | Link/path checks, private permissions, staging, fsync, atomic rename, substitution tests, and collision tests exist | Existing implementation explicitly assumes exclusive ownership and does not claim adversarial race resistance | Independent of BF-M7-005, though official evidence cannot be accepted without it | Choose a race-resistance model: exclusive owner-only root, OS-level open-handle verification, or stronger storage primitive. Test symlink/hard-link swaps, rename races, directory substitution, and post-rename uncertainty | A protected root may still be mutable by a same-user process between checks |
| Operational importer readiness | T-007/T-008.3A and T-011 restrictions | T-007 boundary is fail-closed and production importer is disabled; deterministic admission and PostgreSQL evidence exist | No authenticated command, durable registry, accepted official evidence, operator audit, restart recovery, or production readiness review | Directly depends on BF-M7-005 and BF-M7-008 | Only after all prior gates: dry-run, authenticated operator path, accepted evidence binding, durable reservation, import isolation, rollback/reconciliation, audit, and explicit enablement decision | Enabling importer would convert technical acceptance into operational authority without accepted provenance |

## 3. Independent versus externally blocked requirements

### Can progress independently of BF-M7-005

- Select and document the trusted operator authentication boundary, without enabling it.
- Design the durable evidence-reference and producer-registry contracts using synthetic evidence only.
- Implement and test durable capability state transitions, revocation, expiration, and single-use reservation after a human-approved persistence boundary.
- Add process-restart and crash-recovery tests for the registry and capability state.
- Strengthen filesystem race-resistance guarantees for the protected evidence root.
- Exercise T-007 reconciliation against synthetic attempt-bound evidence, preserving the six existing classifications.

These activities still require human architectural approval where they introduce a new adapter, persistence boundary, audit store, or migration. Deterministic synthetic success must not be reported as operational authorization.

### Externally blocked or coupled requirements

- Trusted producer registration for an official acquisition remains blocked by the absence of accepted official source/provenance evidence under BF-M7-005 and D-SRC-001 Option C.
- Independent registration of an official evidence reference remains blocked because no official RAW evidence was retained.
- End-to-end authenticated official import and importer readiness remain blocked by BF-M7-005 and the unresolved BF-M7-008 operational gate.
- Publisher authenticity remains unavailable regardless of checksum or TLS evidence.

## 4. Architectural decisions requiring human approval

The following decisions must be resolved before implementation expands beyond deterministic test foundations:

1. **Authentication source:** select the existing trusted deployment/application channel and define how its non-forgeable operator ID and correlation ID are obtained.
2. **Authority scope:** confirm that only active global administrators may approve Georef operations and define the boundary-time recheck.
3. **Registry persistence:** approve the durable store, retention, append-only record model, revocation model, audit location, and path/content binding.
4. **Producer registration:** define who registers producers, how source policy is bound, how producer revocation works, and how registration is independently reviewed.
5. **Capability policy:** approve lifetime, clock source, skew handling, cancellation, revocation, and supersession rules.
6. **Single-use reservation:** approve durable consumption-before-dispatch semantics and crash recovery; no automatic release after dispatch.
7. **Audit atomicity:** decide whether issuance/reservation and the audit event must share one durable transaction and how failed audit writes block dispatch.
8. **Filesystem security model:** choose whether owner-only protected storage is sufficient or whether stronger race-resistant primitives are required.
9. **Uncertain reapproval:** approve the exact reconciliation classifications eligible for a new human decision, with no automatic reuse.
10. **Operational enablement:** separately decide when an authenticated importer may be enabled; T-011 does not authorize it.

No decision above is inferred from existing deterministic tests or from D-SRC-001. BF-M7-005 and BF-M7-008 remain open.

## 5. Incremental implementation roadmap

### Stage 0 — Architecture approval

Resolve the ten decisions above, select Alternative A or another approved model from T-008.3A, and define the persistence/audit boundary. No code or migration is authorized by this plan.

### Stage 1 — Deterministic registry and authorization contracts

Implement only private contracts for producer/reference records, independent digest binding, capability issuance, revocation, expiration, and single-use state. Use synthetic evidence and test-only authentication seams. Acceptance must prove binding and state-machine behavior without claiming operational trust.

### Stage 2 — Durable state and crash recovery

Add the approved durable registry/audit boundary only after its retention and migration decisions are approved. Verify atomic issuance/reservation, concurrent workers, restart, crash points, revocation persistence, and no duplicate dispatch.

### Stage 3 — Trusted authentication integration

Connect the selected existing authentication/authority adapter. Verify active global-administrator rechecks, deny-by-default behavior, audit correlation, and rejection of caller-supplied identity/role claims. Do not expose a public capability constructor.

### Stage 4 — Evidence and acquisition integration

Resume only after a separate human decision resolves D-SRC-001 and BF-M7-005. Register only retained, independently verified evidence. Verify source policy, package identity, producer binding, and baseline/change handling without automatically replacing the baseline.

### Stage 5 — Operational readiness review

Run a separately authorized dry-run and importer-readiness review covering isolation, rollback, reconciliation, audit, cleanup, restart recovery, and explicit enablement. A technical pass is not operational approval.

## 6. Acceptance criteria and stop conditions

The plan must stop and preserve evidence if any of the following occurs:

- authentication source or operator authority is unavailable, ambiguous, stale, or caller-controlled;
- producer identity is package-declared rather than independently registered;
- evidence reference cannot independently recompute and bind exact protected contents;
- registry persistence, audit, revocation, or single-use reservation is not durable;
- concurrent or crash-recovery tests permit two dispatches or silently release a consumed capability;
- filesystem checks can be bypassed by link, path, directory, or same-user race;
- uncertain transaction state lacks attempt-bound reconciliation or is treated as success;
- official evidence is missing, changed, unverified, or dependent on BF-M7-005 closure;
- any test result is presented as operational authentication, durable authorization, publisher authenticity, or importer readiness;
- a source change, dependency, migration, database, network, or importer action lacks separate human authorization.

Before BF-M7-008 can close, all of the following must be evidenced and independently reviewed:

- authenticated operator execution through the approved boundary;
- active global-administrator authorization at the issuance boundary;
- independently registered producer and evidence reference;
- exact candidate/evidence/source/environment/state binding;
- durable expiration, revocation, cancellation, and single-use consumption;
- process-restart and crash-recovery behavior;
- concurrent-attempt serialization across the actual deployment boundary;
- filesystem race-resistance claim matching the selected storage model;
- all uncertain outcomes reconciled explicitly with no automatic reuse;
- accepted official acquisition/provenance under BF-M7-005 or an approved replacement decision;
- importer readiness reviewed and separately authorized.

## Final status

BF-M7-008 remains **OPEN**. BF-M7-005 remains **OPEN**. D-SRC-001 Option C remains in force. M7.3 is **ACCEPTED — ACADEMIC SCOPE ONLY** for its verified scope; the production importer remains disabled, and M7.4 remains unauthorized.

**STOP for human architectural review.**
