# T-008.1 — Secure Georef acquisition and authorization design

**Status:** Revised architectural proposal; human architectural approval required. This document is not implementation verification and does not close BF-M7-005 or BF-M7-008. No acquisition, operational approval, importer enablement, PostgreSQL execution, migration, dependency, or M7.4 work is authorized by this document.

**Inputs:** Accepted M7 implementation package, `docs/m7-geographic-data-assessment.md`, `docs/m7-geographic-import-guide.md`, `docs/m7-findings.md`, `docs/m7-t007-transaction-contract.md`, `docs/m7-technical-design.md`, and the BookFlow domain rules.

## 1. Purpose and boundaries

T-008 owns secure acquisition, provenance, operator approval, and production issuance of the encapsulated `ApprovalCapability` required by T-007. It does not own transactional admission, lifecycle policy, reconciliation, public directory behavior, clinic profile mutation, or runtime synchronization with Georef.

The authoritative flow is:

```text
official source -> secure acquisition -> raw evidence
               -> deterministic normalization/manifest
               -> candidate validation -> operator approval capability
               -> T-007 admission boundary
               -> T-007 reconciliation when commit outcome is uncertain
```

Acquisition and approval are separate trust decisions. A matching checksum proves that bytes match the acquired evidence; it does not prove that the bytes came from an authorized official source. Conversely, an official URL does not prove that downloaded bytes were unmodified.

This proposal preserves the accepted T-005, T-006, and T-007 contracts. It does not change the T-005 manifest schema, T-007 candidate identity, T-007 approval binding, lifecycle policy, transaction ownership, or reconciliation boundary.

## 2. Official source identity

The proposed official source identity is:

- **Publisher:** Servicio Georef, Argentina national government.
- **Attribution:** `Servicio Georef – argentina.gob.ar/georef`.
- **License:** CC BY 4.0, including attribution and modification notice when changed data is redistributed.
- **Documentation origin:** `https://www.argentina.gob.ar/georef` and the official download/terms pages recorded in the accepted assessment.
- **Artifact endpoints:**
  - `https://apis.datos.gob.ar/georef/api/v2.0/provincias.json`
  - `https://apis.datos.gob.ar/georef/api/v2.0/localidades.json`

The source identity is a reviewed allowlist entry, not a caller-supplied URL. The allowlist records scheme, host, path, expected media type, artifact role, and the official documentation reference. Query strings, alternate hosts, credentials, non-HTTPS schemes, IP literals, and arbitrary redirects are not accepted by default.

The accepted assessment found no stable publication/version number in the retrieved JSON or download page. Until the publisher exposes one that is independently validated, the snapshot identity remains the accepted T-005 `snapshot_id` plus its schema version and normalized hashes; it is not invented from retrieval time or an unverified provider version.

Three identities must remain separate:

1. **Snapshot identity:** the T-005 manifest identity: `snapshot_id`, `schema_version`, `normalized_sha256.provinces_json`, and `normalized_sha256.localities_json`. Retrieval timestamps are metadata and must not create a new snapshot identity when normalized content is identical.
2. **Acquisition evidence identity:** an immutable evidence-package identifier, such as a separately generated content-addressed package digest, covering raw bytes, transport/provenance records, and the separately versioned provenance document. It identifies how and when evidence was acquired, not a new geographic snapshot.
3. **Approval capability identity:** the private T-007 capability binding the exact validated candidate identity, authorized source, expected active snapshot, operator authorization, expiry, and replay/consumption state. It is neither a snapshot ID nor an evidence ID.

The approved initial identity remains `georef-v2.0-2026-12-16`, schema version `1`, normalized hashes `c774bbad458f88bd6c6ae363f19252f63f101605f6c218488d8cea30f94fb199` and `c0b40ab493b4220fc450038a3f108e706a1fda3b71fcc16b6919ab8608994242`, with 24 provinces and 4,028 localities. Different normalized content is not an automatic refresh: it requires an independent human decision and a new approved snapshot identity.

The source identity does not approve a patient-facing category policy or CABA selection policy. Those remain explicit product decisions: `Localidad simple`, `Entidad`, and `Componente de localidad compuesta` are not interchangeable, and CABA may require a province-only or approved entity/component rule.

## 3. Trusted acquisition boundary

Only the approved controlled acquisition producer—recommended Option A, a reviewed operator-controlled tool running outside BookFlow—may cross the network boundary. A future restricted acquisition service is an alternative, not an implicit authority. Ordinary BookFlow requests, the importer at application startup, and the T-007 transaction driver must not perform acquisition.

The acquisition boundary receives an allowlisted artifact role and a reviewed acquisition policy. It must not accept arbitrary URLs, redirects, output paths, source labels, checksums, normalized records, or manifest claims as caller-authenticated truth.

The producer writes only to a protected staging area and publishes only complete immutable packages to protected evidence storage. The package publication protocol is:

1. Create a newly named package directory beneath a trusted storage root with restrictive owner-only permissions.
2. Reject symlinks, hard links, path traversal, absolute paths, device files, unexpected entries, and files whose real path escapes the storage root. Open and validate files through handles or equivalent no-follow controls where available.
3. Write raw artifacts, normalized artifacts, the T-005 manifest, and the separate provenance document to staging; fsync file contents and the containing directory according to the approved durability policy.
4. Validate every file, digest, count, schema, and cross-reference from the staged handles after writing. Do not validate one path and later read a replaceable path for approval.
5. Atomically publish the complete package by rename into the protected evidence root, then publish an immutable package index/reference. A package is either absent or complete; partially published packages are never eligible.
6. Reopen the published package through the same no-follow and root-containment checks and rehash it before approval. Any time-of-check/time-of-use mismatch invalidates the package.

The boundary returns an immutable acquisition evidence package containing:

1. The allowlisted source identity and final verified URL chain.
2. Request and response metadata available without weakening TLS or redirect policy.
3. Exact raw bytes for each artifact, stored separately from normalized output.
4. Raw byte length and SHA-256 digest.
5. Deterministic normalization output and its SHA-256 digest.
6. The transformation version and category/CABA policy identifiers.
7. Retrieval timestamps and tool/runtime identity sufficient for reproduction.
8. A separate provenance-document identity and version; these fields do not alter the T-005 manifest schema or snapshot identity.
9. Explicit integrity, authenticity, completeness, and authorization statuses.

The package is evidence, not an approval. It becomes eligible for approval only after all validation gates pass.

## 4. HTTPS, TLS, redirects, and download limits

The recommended policy is:

- Require HTTPS for every network request.
- Use the platform trust store and normal certificate/name/validity verification.
- Do not disable certificate verification, hostname verification, revocation checks supplied by the approved client stack, or proxy safety controls.
- Permit redirects only when every hop is HTTPS and remains within the exact reviewed host allowlist for the artifact role.
- Revalidate the destination policy at every hop; an HTTPS first hop followed by HTTP, a different host, credentials, an IP literal, or an unexpected path is a hard failure.
- Bound redirect count, response headers, body size, total acquisition duration, connect duration, idle duration, and decompression expansion if compressed content is later permitted.
- Require an expected content type compatible with the artifact role; do not infer trust from content type alone.
- Stream to a bounded temporary file while hashing; do not load unbounded response bodies into memory.
- Reject truncation, excess bytes, invalid UTF-8 where UTF-8 is required, malformed JSON, unexpected content encoding, and content-length discrepancies when a trustworthy length is supplied.
- Use an isolated temporary directory with restrictive permissions and atomic rename only after validation.

The proposed operational limits are:

| Limit | Proposed bound | Decision/effect |
|---|---:|---|
| Provinces raw artifact | 1 MiB | hard rejection above bound |
| Localities raw artifact | 16 MiB | hard rejection above bound |
| Combined raw artifacts | 17 MiB | hard rejection above bound |
| Connection timeout | 5 seconds | no connection established after bound |
| Inactivity timeout | 10 seconds | no body progress after bound |
| Total acquisition deadline | 60 seconds | package acquisition is cancelled and rejected |
| Redirects per artifact | maximum 2 | third redirect is rejected |
| Automatic retries | none | operator must initiate a new acquisition |
| Transport | HTTPS with mandatory TLS verification | no downgrade or verification bypass |
| Content encoding | identity | compressed/ambiguous encodings are rejected initially |
| Publication | atomic complete-package publication | partial packages are never eligible |

These limits are recommended for human approval. The 16 MiB locality limit is materially above the accepted 1.45 MB reviewed artifact while remaining bounded; the combined 17 MiB limit prevents two individually acceptable files from creating an unbounded package. If a future source requires different limits, that is a new policy decision and acceptance run.

Failures are typed by stage: source-policy rejection, TLS/certificate failure, redirect-policy rejection, connection failure, timeout, size-limit failure, transport truncation, media-type failure, decoding failure, temporary-storage failure, or validation failure. No partial artifact is eligible for normalization, approval, or import.

## 5. Raw preservation and deterministic normalization

Raw artifacts are preserved as immutable evidence, outside the application runtime data path. Raw files are never silently replaced by normalized files, and normalized files are never treated as raw provenance.

The normalization pipeline must:

1. Parse untrusted DTOs without deserializing directly into trusted domain types.
2. Validate required fields, string IDs, nonblank names/categories, province references, uniqueness, 24-province coverage, and approved category policy.
3. Preserve official IDs as strings, including leading zeroes and accents.
4. Apply an explicitly versioned transformation policy for fields retained, discarded, mapped, or reordered.
5. Produce canonical deterministic JSON ordering and encoding.
6. Preserve the approved geographic meaning; it must not substitute municipalities, departments, governments-locales, censal localities, or settlements for official localities.
7. Produce normalized SHA-256 digests and exact record counts.

The manifest must include at least:

```json
{
  "snapshot_id": "georef-v2.0-2026-12-16",
  "schema_version": 1,
  "source": "Servicio Georef – argentina.gob.ar/georef",
  "source_urls": ["...provincias.json", "...localidades.json"],
  "retrieved_at": "...",
  "raw_sha256": {"provincias_json": "...", "localidades_json": "..."},
  "normalized_sha256": {
    "provinces_json": "...",
    "localities_json": "..."
  },
  "record_counts": {"provinces": 24, "localities": 4028},
  "transformation": "reviewed-policy-id",
  "license": "CC BY 4.0",
  "attribution": "Servicio Georef – argentina.gob.ar/georef",
  "modified": true
}
```

This is the accepted T-005 manifest shape. T-008 must not add security-only fields to this manifest, rename fields, change the normalized-hash object, or move retrieval metadata. Security and transport metadata belong in a separately versioned provenance document, for example:

```json
{
  "provenance_schema_version": 1,
  "snapshot_id": "georef-v2.0-2026-12-16",
  "schema_version": 1,
  "normalized_provinces_sha256": "c774...",
  "normalized_localities_sha256": "c0b4...",
  "raw_provinces_sha256": "...",
  "raw_localities_sha256": "...",
  "producer_id": "approved-option-a-tool",
  "provinces_url_chain": ["https://apis.datos.gob.ar/georef/api/v2.0/provincias.json"],
  "localities_url_chain": ["https://apis.datos.gob.ar/georef/api/v2.0/localidades.json"],
  "tls_verified": true,
  "retrieved_at": "...",
  "transformation_policy_id": "t005-normalization-v1",
  "publisher_signature": null
}
```

`evidence_id` and `canonical_evidence_sha256` are optional self-referential declarations in the DTO and are excluded from the versioned canonical representation. A trusted binding requires the declared identity, calculated identity, and an independently supplied trusted reference to agree. `publisher_signature: null` is intentional: no publisher signature is claimed without actual evidence. The provenance document may evolve independently, but its `snapshot_id`, schema version, normalized hashes, raw hashes, and role-specific URL chains must match the unchanged T-005 manifest and package.

The current accepted snapshot contains 24 provinces and 4,028 localities, but those values are validation expectations for the approved snapshot policy, not a reason to accept malformed or incomplete future input. A future refresh must use explicit category and CABA policy decisions.

## 6. Integrity, authenticity, and provenance

Evidence must keep these claims independent:

| Claim | Evidence | What it proves | What it does not prove |
|---|---|---|---|
| Transport security | TLS verification and verified redirect chain | The client established the approved secure transport path | That the content is semantically correct or operator-approved |
| Content integrity | Raw and normalized SHA-256 values | Bytes and deterministic output match recorded digests | That the source was authentic if the evidence package itself is untrusted |
| TLS endpoint authentication | Certificate/name/validity verification for the allowlisted HTTPS endpoint | The network peer matched the verified endpoint identity | That the publisher signed the artifact or that content is complete |
| Acquisition provenance | Protected provenance record, verified redirect chain, producer identity, package publication controls | This package records where/how/when the bytes were acquired | That the publisher authored or endorsed the exact bytes |
| Publisher-signed authenticity | A publisher signature plus independently trusted key and verified signature scope, if actually published | The publisher signed the covered artifact/manifest | Nothing unless the signature, key, scope, and revocation evidence are validated |
| Source authenticity | Allowlisted official identity, verified chain, reviewed endpoint policy | Acquisition came through the approved official boundary | That the publisher's content is complete or suitable for the product |
| Transformation reproducibility | Policy/version, canonical output, counts, tool identity | The normalized result can be reproduced | That the transformation policy is approved for every category/CABA decision |
| Human authorization | Authenticated operator decision bound to evidence and candidate | An authorized person approved this exact candidate/source/state binding | That the candidate bytes were acquired securely without the evidence above |

No single checksum, URL, TLS result, operator boolean, or public `Authorization` value may stand in for the complete provenance chain. The current assessment provides no publisher signature evidence; T-008 must report publisher-signed authenticity as unavailable rather than infer it from HTTPS or attribution.

## 7. Operator authentication and authorization

Operational approval requires an authenticated operator identity from the approved administrative trust boundary. T-008 must not invent an identity provider, accept a caller-supplied `authenticated = true` boolean, or treat possession of a file path as authorization.

The authorization policy must identify:

- the permitted operator role and environment;
- the exact acquisition evidence package or immutable evidence ID;
- the exact validated candidate identity: snapshot ID, schema version, and both normalized hashes;
- the authorized source value used for new province/locality rows;
- the expected active snapshot ID or explicit empty expectation;
- the approval time, policy version, and operator audit reference;
- expiry/revocation behavior before admission begins;
- a one-time approval nonce or equivalent replay-prevention reference;
- cancellation state and whether admission has begun.

Approval must fail closed when the operator is unknown, inactive, unauthorized for Georef refresh, evidence is incomplete, the source is blank or changed, or the candidate/evidence hashes do not match.

## 8. ApprovalCapability issuance

The production issuance boundary should expose an operation conceptually equivalent to:

```text
issue_approval(
    authenticated_operator,
    acquisition_evidence,
    validated_candidate,
    expected_active_snapshot_id,
    authorized_source,
) -> ApprovalCapability | ApprovalRejection
```

The operation must:

1. Verify the operator authorization and approval policy.
2. Verify the acquisition evidence is complete, authentic under the approved source boundary, and internally consistent.
3. Revalidate the candidate from the normalized artifacts; do not trust a caller-provided candidate identity or manifest hash.
4. Require exact equality between candidate identity and the evidence's normalized identity.
5. Require a nonblank authorized source and bind it into the capability.
6. Bind the exact expected active snapshot supplied by the trusted operator workflow; do not derive it from the incoming manifest.
7. Produce an opaque capability with private construction and read-only accessors only.

The capability is consumed by T-007. T-007 checks its identity against the validated candidate before connection acquisition and checks its expected active snapshot against the locked persisted state. The capability must not be serializable as an arbitrary public authorization value, forgeable by struct construction, or recreated from a boolean.

Capability lifecycle requirements:

- **Expiration:** an expired capability is rejected before connection acquisition; expiration is checked again at the trusted boundary immediately before dispatch if the approval model requires a short validity window.
- **Replay protection:** a capability/evidence approval reference is single-use or atomically marked consumed by the trusted approval system. Replaying the same evidence with a new expected state, source, or candidate requires a new approval.
- **Cancellation:** operator cancellation prevents capability issuance or makes an unconsumed capability unusable. Cancellation after T-007 commit dispatch does not claim rollback; T-007 preserves confirmed commit or returns uncertainty and uses explicit reconciliation.
- **Uncertain commit:** T-008 never retries or decides durability. T-007 reconciliation observes actual locked state, performs no domain writes, and never issues committed counters for an uncertain attempt.
- **Binding:** capability identity, acquisition evidence identity, snapshot identity, authorized source, and expected active snapshot are separate structured values with exact cross-checks.

Test-only issuance may remain available for deterministic tests. Production issuance must not be enabled until the operator trust boundary, audit treatment, revocation/expiry policy, and secure evidence storage are approved.

## 9. Rejection and replay rules

Reject before approval, and therefore before admission, when any of the following applies:

- non-HTTPS, unallowlisted host/path, unsafe redirect, certificate/TLS failure, credentials, or IP-literal source;
- download timeout, size/redirect/decompression limit, truncation, unsupported media type, malformed JSON, or incomplete artifact;
- raw checksum mismatch, normalized checksum mismatch, count mismatch, duplicate ID, invalid reference, unsupported category, or non-deterministic output;
- manifest source, URLs, attribution, license, transformation, or modification claims disagree with reviewed policy;
- candidate identity differs in snapshot ID, schema version, or either normalized hash;
- evidence is replayed under a different candidate, source, policy version, or expected active snapshot;
- evidence is expired, revoked, superseded, or already consumed under a one-time approval policy;
- operator authentication or Georef refresh authorization is absent or insufficient;
- authorized source is missing, blank, or changed after issuance;
- expected active snapshot is copied from the candidate rather than bound by the trusted approval workflow.

No automatic retry, force, rebase, restore, snapshot-ID reuse with changed content, source substitution, or silent category remapping is permitted. A new acquisition or changed persisted state requires a new approval.

## 10. Separation of responsibilities

| Boundary | Owns | Must not own |
|---|---|---|
| Acquisition | secure transport, raw evidence, download limits, source authenticity evidence | operator approval, database writes, admission decisions |
| Normalization/validation | deterministic DTO validation, canonical artifacts, candidate identity | source trust, operator authentication, transaction locks |
| Approval | operator authorization, evidence binding, source binding, expected active snapshot binding | downloading, lifecycle policy, SQL writes |
| T-007 admission | locks, T-005/T-006 decisions, lifecycle writes, commit outcome, reconciliation | network acquisition, operator identity discovery |
| Reconciliation | bounded observation and classification after uncertainty, no domain writes | retrying admission, issuing approval, changing state |
| T-009 | PostgreSQL durability, locks, affected rows, SQLSTATE, timeout, disposal evidence | acquiring official artifacts or defining operator policy |

## 11. Future executable acceptance matrix

The following matrix is preparation for a future authorized T-008 implementation. It is not evidence in this documentation-only phase.

| ID | Acceptance case | Expected result | Evidence boundary |
|---|---|---|---|
| T008-ACC-001 | Approved HTTPS source with valid TLS and no redirect | acquisition evidence accepted | deterministic/network fixture |
| T008-ACC-002 | HTTPS redirect remains on exact allowlisted official host/path | accepted with complete chain | transport fixture |
| T008-ACC-003 | HTTP downgrade, unallowlisted host, credentials, or IP redirect | rejected before bytes are trusted | negative security test |
| T008-ACC-004 | Certificate, hostname, or TLS validation failure | typed acquisition rejection; no candidate | network fixture |
| T008-ACC-005 | Redirect loop, excessive redirects, or redirect timeout | bounded rejection | deterministic transport fixture |
| T008-ACC-006 | Body exceeds limit or decompression expands beyond limit | bounded rejection and temporary-file cleanup | deterministic resource fixture |
| T008-ACC-007 | Truncated, malformed, wrong media type, or invalid UTF-8 artifact | rejected before normalization | artifact fixture |
| T008-ACC-008 | Raw SHA-256 mismatch | integrity rejection | deterministic bytes |
| T008-ACC-009 | Normalized SHA-256/count mismatch | reproducibility rejection | deterministic normalizer |
| T008-ACC-010 | Duplicate IDs, missing province reference, unsupported category, or incomplete 24-province coverage | validation rejection | T-005-compatible candidate fixtures |
| T008-ACC-011 | Canonical normalization repeated with same policy | byte-identical output and manifest identity | deterministic reproducibility |
| T008-ACC-012 | Modified data with required attribution and modification notice | accepted only when policy permits | provenance fixture |
| T008-ACC-013 | Modified data without attribution/modification evidence | rejected | negative provenance test |
| T008-ACC-014 | Operator lacks Georef refresh role or is inactive | approval rejected | authorization fixture |
| T008-ACC-015 | Caller supplies public `Authorization` or authentication boolean | cannot establish approval capability | compile/runtime security test |
| T008-ACC-016 | Candidate snapshot ID or either normalized hash differs from evidence | approval rejected | identity-binding test |
| T008-ACC-017 | Authorized source blank or changed after evidence capture | approval rejected | source-binding test |
| T008-ACC-018 | Expected active snapshot copied from manifest rather than trusted workflow | approval rejected | trust-boundary test |
| T008-ACC-019 | Replayed evidence with changed policy, source, candidate, or expected state | rejected; new approval required | replay test |
| T008-ACC-020 | Exact capability consumed by T-007 candidate/state binding | admission receives only bound capability | integration seam; PostgreSQL later |
| T008-ACC-021 | Failed acquisition leaves no eligible raw/normalized promotion | no approval or import possible | cleanup test |
| T008-ACC-022 | Provenance report distinguishes integrity from authenticity | independent structured evidence | evidence-schema test |
| T008-ACC-023 | Attacker edits raw artifact and recomputes raw/normalized hashes but cannot alter protected evidence identity | rejected because protected package/provenance identity and source binding do not match | forged-evidence negative test |
| T008-ACC-024 | Incomplete package omits raw artifact, normalized artifact, manifest, or provenance document | rejected before approval; no promotion | package completeness test |
| T008-ACC-025 | Same normalized content is acquired at a different retrieval time | same snapshot identity; distinct acquisition evidence identity only | identity-stability test |
| T008-ACC-026 | Normalized content differs from the approved 24/4,028 baseline | blocked pending independent human snapshot decision | baseline-mismatch test |
| T008-ACC-027 | Unauthorized caller attempts to issue a capability from evidence, public `Authorization`, or a boolean | issuance rejected; no capability exists | unauthorized-capability test |
| T008-ACC-028 | Capability expiration occurs before admission begins | rejected before connection acquisition | expiration test |
| T008-ACC-029 | Evidence package is substituted after validation but before approval | TOCTOU mismatch detected and rejected | substitution/race test |
| T008-ACC-030 | Evidence package contains symlink, hard link, traversal path, or unexpected file | rejected without reading outside root | filesystem-boundary test |
| T008-ACC-031 | Capability is cancelled before T-007 dispatch | no admission dispatch; no automatic retry | cancellation-binding test |
| T008-ACC-032 | Commit becomes uncertain after capability use | T-007 preserves uncertainty and requires explicit reconciliation; no new capability or retry inferred | T-007 integration/T-009 later |

Negative tests must assert the rejection stage, absence of operational approval, absence of database writes, and preservation/cleanup of raw temporary material. Compile-only probes are not runtime security evidence.

## 12. Alternatives and recommendation

### Alternative A — Operator-controlled offline package

An operator downloads and reviews raw artifacts outside BookFlow, then supplies an immutable evidence directory to a local validation/approval tool.

**Advantages:** smallest network attack surface in BookFlow, straightforward review and archival, no runtime service dependency. **Risks:** operator process quality, evidence-transfer integrity, and unclear secure redirect history unless the tool records it.

### Alternative B — Dedicated acquisition service

A separate restricted service performs HTTPS acquisition, stores raw evidence and manifests, and exposes only immutable evidence references to the approval workflow.

**Advantages:** centralized TLS/redirect/limit policy, auditable operator workflow, controlled credentials and storage. **Risks:** new service, availability and key-management scope, operational complexity.

### Alternative C — Application-runtime acquisition

BookFlow fetches Georef directly during an import command or application operation.

**Rejected recommendation:** it expands the runtime trust boundary, risks unbounded/unaudited network behavior, conflicts with the accepted offline snapshot design, and makes ordinary application behavior dependent on Georef continuity and quotas.

**Recommendation:** adopt **Option A / Alternative A** for the first approved T-008 implementation: controlled acquisition outside BookFlow, followed by offline validation and trusted operator authorization. Keep the runtime application and T-007 completely offline with respect to Georef. A documented path to Alternative B may be considered later if refresh frequency or audit requirements justify it.

## 13. Risks and unresolved decisions

| Risk/decision | Current disposition | Human approval required |
|---|---|---|
| BF-M7-005 secure redirect/TLS chain | Open provenance blocker; accepted snapshot is not newly revalidated | Yes, before operational acquisition |
| BF-M7-008 import/rollback/concurrency/migration verification | Open verification gate; PostgreSQL evidence unavailable | Yes, before importer enablement or M7.4 |
| Georef category inclusion | Open | Yes |
| CABA province-only versus entity/component selection | Open | Yes |
| Department/equivalent display policy | Open | Yes |
| Exact artifact size/time/redirect/decompression limits | Evaluated bounded proposal in Section 4; not operationally approved | Yes |
| Raw evidence retention, encryption, and deletion schedule | Open | Yes |
| Operator identity provider, roles, revocation, and audit record | Open | Yes |
| Approval expiry and one-time consumption | Open | Yes |
| Evidence storage location and review workflow | Open | Yes |
| Existing T-007 `ApprovalCapability` is `Clone` and exposes borrowed accessors; production issuance must define capability ownership/consumption semantics | Blocker for T-008.3 issuance design; no production issuer is added in T-008.2A | Yes |
| Future official publication/version identifier | Not exposed by current assessment | Revisit on refresh |

BF-M7-005 and BF-M7-008 remain unresolved. T-008 must not relabel them as solved through document claims, checksum reuse, compile-only tests, or the existence of the current accepted files.

### Status vocabulary

- **Architectural approval** means humans accept the design direction, boundaries, limits, and decisions requested in Section 15. It does not authorize implementation, acquisition, or importer operation.
- **Implementation verification** means executable evidence demonstrates an implemented behavior under the approved environment. This document contains no such T-008 implementation evidence.
- **Finding closure** means the specific accepted finding has been resolved with the evidence required by its disposition. This specification does not close BF-M7-005 or BF-M7-008; their open status survives architectural approval of T-008.1.1.

## 14. Proposed file scope

Documentation-only now:

- `docs/m7-t008-secure-georef-acquisition-specification.md` — this architectural proposal.
- Later, after human approval, a dedicated acquisition/provenance design and traceability document may be added without changing T-007 or the fail-closed importer until separately authorized.

Future implementation scope, not authorized here:

- dedicated acquisition policy and evidence types;
- bounded HTTPS client and redirect/TLS enforcement;
- raw/normalized evidence storage and manifest builder;
- operator authorization adapter and private capability issuer;
- deterministic security acceptance tests;
- only then, a separately approved controlled import integration.

Explicitly out of scope: migrations, dependency changes, runtime Georef calls, application startup imports, importer enablement, T-007 transaction redesign, PostgreSQL execution, M6, T-009, M7.4, commits, and pushes.

## 15. Human decisions requested

Before T-008 implementation approval, humans must approve:

1. Official endpoint allowlist and whether both API endpoints are the initial artifact set.
2. HTTPS/TLS/redirect policy and the evaluated limits: 1 MiB provinces, 16 MiB localities, 17 MiB combined, 5-second connection, 10-second inactivity, 60-second total deadline, maximum 2 redirects, no retries, identity encoding, and atomic complete-package publication.
3. Locality category inclusion and CABA rule.
4. Raw evidence retention/storage and modification-notice policy.
5. Operator roles, authentication source, audit, revocation, expiry, and one-time approval semantics.
6. The production capability issuance boundary and its relationship to T-007.
7. Resolution or explicit acceptance of BF-M7-005 and BF-M7-008.
8. Whether Alternative A is sufficient or a dedicated acquisition service is required.

Implementation authorization in this section is not finding closure. A human decision may authorize a bounded implementation while BF-M7-005 and BF-M7-008 remain open. Implementation verification requires executed evidence for the specific behavior; architectural approval, deterministic local tests, and compile-fail probes do not authenticate a producer, verify live TLS, close filesystem race risks, or close either finding.

## 16. T-008.2A deterministic foundation evidence

T-008.2A implemented only the network-independent validation foundation in:

- `backend/src/georef_acquisition.rs`
- `backend/src/georef_acquisition_acceptance.rs`
- `backend/src/lib.rs`

The implementation validates exact allowlisted source URLs through immutable policy values, overflow-safe approved resource limits, complete package entry sets, the unchanged T-005 manifest shape, separate role-specific provenance metadata, raw and normalized SHA-256 values, provenance-to-manifest binding, a versioned canonical evidence representation covering manifest/artifact roles/provenance/transformation policy without self-referential fields, independently supplied trusted-reference binding, the approved initial snapshot identity, and the existing T-005 candidate validator. Caller-declared TLS status, producer identity, hashes, and evidence IDs remain untrusted metadata until an independent trusted reference binds the calculated identity. It does not download, authenticate an operator, issue a production capability, publish filesystem packages, consume a capability in T-007, or access PostgreSQL.

The complete 32-case traceability is:

| ID | Evidence in T-008.2A.1 | Status |
|---|---|---|
| 001 | Exact allowlist validation test; live TLS not exercised | PARTIAL |
| 002 | No redirect execution | DEFERRED_T008.2B |
| 003 | Scheme, host, credentials, port, path, and role rejection tests | PARTIAL |
| 004 | No certificate or hostname failure execution | DEFERRED_T008.2B |
| 005 | No redirect-loop or transport-timeout execution | DEFERRED_T008.2B |
| 006 | Inclusive and overflow-safe resource-limit tests | PASS |
| 007 | No live artifact transport/media execution | DEFERRED_T008.2B |
| 008 | Raw checksum mismatch test | PASS |
| 009 | Normalized checksum mismatch test | PASS |
| 010 | Existing T-005 candidate validation and approved baseline | PASS |
| 011 | No approved normalizer/reproducibility execution | NOT_VERIFIED |
| 012 | No independent modified-data policy approval | NOT_VERIFIED |
| 013 | No operational attribution/modification review | NOT_VERIFIED |
| 014 | No operator authentication/authorization | DEFERRED_T008.3 |
| 015 | Compile-fail boundary plus immutable outputs; capability issuance absent | PARTIAL |
| 016 | Independent snapshot/schema/hash identity rejection tests | PASS |
| 017 | No production authorized-source binding | DEFERRED_T008.3 |
| 018 | No trusted expected-state workflow | PARTIAL |
| 019 | Independent trusted-reference/replay rejection test | PASS |
| 020 | No production capability consumption | DEFERRED_T008.3 |
| 021 | No filesystem staging or cleanup execution | DEFERRED_T008.2B |
| 022 | Strict structured provenance and integrity/authenticity separation | PARTIAL |
| 023 | Recomputed package hashes fail against original trusted reference | PASS |
| 024 | Every required package entry independently rejected | PASS |
| 025 | Snapshot identity stable while evidence identity changes with metadata | PASS |
| 026 | Snapshot/schema/hash/count baseline rejection tests | PASS |
| 027 | No unauthorized production capability issuer | DEFERRED_T008.3 |
| 028 | No capability expiration execution | DEFERRED_T008.3 |
| 029 | No filesystem substitution/TOCTOU execution | DEFERRED_T008.2B |
| 030 | No symlink, hard-link, or traversal filesystem execution | DEFERRED_T008.2B |
| 031 | No production capability cancellation execution | DEFERRED_T008.3 |
| 032 | No PostgreSQL uncertain-commit execution | DEFERRED_T009 |

## 17. T-008.2B bounded transport and storage evidence

T-008.2B implementation scope is limited to:

- `backend/src/georef_acquisition_transport.rs` — explicit reqwest/rustls transport, no proxy inheritance, no automatic retries, manual redirect validation, bounded response headers/body/deadlines, streaming SHA-256, rejection of partial content, and typed failures.
- `backend/src/georef_acquisition_storage.rs` — dedicated private staging, exact complete-package entry set, staged T-008/T-005 revalidation, canonical digest identity enforcement, safe paths, restrictive native-filesystem permissions, fsync, collision rejection, atomic directory publication, and rejection cleanup.
- `backend/src/georef_acquisition_transport_acceptance.rs` and `backend/src/georef_acquisition_storage_acceptance.rs` — deterministic and loopback-only test fixtures.
- `backend/src/georef_acquisition.rs` and `backend/src/lib.rs` — shared approved policy accessors, test-only loopback policy seam, and module registration.

The loopback HTTPS test uses an ephemeral test CA and separately signed server certificate with `127.0.0.1` SAN. The CA and private keys are outside the HTTP document root. Production construction does not accept test roots or disable certificate/hostname verification. The test server is RAII-owned from spawn through readiness and temporary-directory cleanup.

The transport deliberately accumulates each response in memory only after enforcing per-artifact and combined limits; the bounded proposal is at most 17 MiB of raw response bytes plus bounded response metadata, never an unbounded body accumulation. The storage writer assumes exclusive ownership of the dedicated native WSL2 root. Existing roots must already be private; the implementation does not silently chmod arbitrary existing directories. Links are rejected, but independent filesystem calls do not prove resistance to an adversary racing the writer.

Evidence counts:

- Foundation acquisition tests: **19 passed, 0 failed, 0 ignored, 304 filtered**.
- Transport tests: **12 passed, 0 failed, 0 ignored, 311 filtered**, including actual loopback HTTPS, certificate, redirect, streaming, partial-content, independent inactivity/combined deadlines, second-artifact deadline, and retry executions.
- Storage tests: **8 passed, 0 failed, 0 ignored, 315 filtered**, including actual completed-write staged substitution and unexpected-entry rejection.
- T-005: **5 passed**; T-006 admission: **5 passed**; T-006 lifecycle: **12 passed**; T-007 deterministic: **72 passed**.
- T-007 preparation: **1 passed**; SQLx compatibility probe: compiled, **0 runtime tests**; compile-fail doctests: **15 passed**.

The locked HTTP configuration is `reqwest = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }`: gzip, brotli, deflate, and zstd features are not enabled. Requests explicitly use `Accept-Encoding: identity`, and every response hop rejects a non-identity `Content-Encoding`.

The 32-case matrix is now classified as follows: 001 `PARTIAL` (loopback TLS only; official source deferred), 002 `NOT_VERIFIED` (no distinct allowed redirect target in the exact endpoint policy), 003 `PASS`, 004 `PASS`, 005 `PARTIAL` (loop detection verified; excessive distinct redirect-count case remains unverified), 006–007 `PASS`, 008–010 `PASS`, 011–013 `NOT_VERIFIED`, 014 `DEFERRED_T008.3`, 015 `PARTIAL`, 016 `PASS`, 017 `DEFERRED_T008.3`, 018 `PARTIAL`, 019 `PASS`, 020 `DEFERRED_T008.3`, 021 `PARTIAL` (bounded staged package cleanup/publication verified; acquisition cancellation cleanup remains unverified), 022 `PARTIAL`, 023–026 `PASS`, 027–028 `DEFERRED_T008.3`, 029–030 `PARTIAL` (race resistance not claimed), 031 `DEFERRED_T008.3`, and 032 `DEFERRED_T009`.

Not verified by this phase: live official Georef acquisition, a distinct allowed redirect target and excessive distinct redirect-count execution, publisher authenticity, operator authentication, normalization reproducibility, filesystem race resistance, production trusted-reference issuance, ApprovalCapability issuance, and PostgreSQL behavior. The previously observed database-dependent `tv01_postgres_sqlstate_classification` failure remains attributable to missing `TEST_DATABASE_URL`; no database execution was performed in this verification pass.

T-008.2B is transport/storage implementation evidence only. BF-M7-005 and BF-M7-008 remain open. No production trusted producer, ApprovalCapability issuer, importer enablement, or operational acquisition is authorized.

**STOP:** T-008.2B verification is complete. Await human acceptance before T-008.3, operational acquisition, importer enablement, or database activity.
