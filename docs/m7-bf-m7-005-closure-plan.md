# BF-M7-005.1 — Secure Georef acquisition closure plan

**Status:** D-SRC-001 Option C is formally approved. BF-M7-005.3A is `BLOCKED_EXTERNAL`; BF-M7-005.3A-R4 is `DEFERRED`. Live acquisition and operational closure remain unauthorized.

This document does not close BF-M7-005, perform acquisition, alter the accepted snapshot, enable the importer, issue an operational capability, or change implementation decisions accepted by T-011. BF-M7-005 remains OPEN.

The accepted baseline `georef-v2.0-2026-12-16` remains immutable. All acquisition, redirect diagnostics, RAW persistence verification, and R3 source-assessment evidence are preserved. Resumption requires a separate human architectural decision selecting a documented official HTTPS distribution, approving any exact source-policy/schema change, and authorizing a new bounded acquisition.

## Approved normalization decisions

The implementation uses the human-approved decisions:

- **D-NORM-001:** retain `Localidad simple`, `Entidad`, and `Componente de localidad compuesta`; reject unknown categories without discarding or merging records.
- **D-NORM-002:** preserve CABA as an official jurisdiction and preserve its valid records/categories without synthesis or reinterpretation.
- **D-NORM-003:** preserve official department IDs/names and leading zeros; map explicit null departments to two null normalized fields; reject partial/invalid pairs and infer nothing.
- **D-NORM-004:** use `bookflow-georef-normalization-v1`, UTF-8 without BOM, compact JSON, fixed existing normalized field order, display-name then string-ID ordering, authoritative Unicode, explicit null optional fields, no trailing newline, and SHA-256 over exact bytes.

These decisions define the new implementation policy. They are not proof that the historical baseline was produced by this exact procedure.

## Authorization and baseline

T-011 conditional technical acceptance is final for the verified M7.3-FIX.2 scope. The T-011 record and consolidated T-001–T-010 evidence remain the governing technical reference. This plan is preparation only; it does not authorize the live network step.

The accepted baseline is immutable for this procedure:

- snapshot ID: `georef-v2.0-2026-12-16`;
- schema version: `1`;
- provinces: `24`;
- localities: `4,028`;
- normalized province SHA-256: `c774bbad458f88bd6c6ae363f19252f63f101605f6c218488d8cea30f94fb199`;
- normalized locality SHA-256: `c0b40ab493b4220fc450038a3f108e706a1fda3b71fcc16b6919ab8608994242`.

A newly acquired dataset must be written to a newly named, isolated evidence package. It must never replace `backend/data/georef/`, reuse the baseline snapshot ID, or be imported. If normalized content differs, the result requires a separate human snapshot decision and a new identity.

### Read-only baseline comparison

The accepted artifacts were inspected before implementation and were not modified:

- counts are 24 provinces and 4,028 localities;
- observed categories are `Localidad simple=3,098`, `Entidad=678`, and `Componente de localidad compuesta=252`;
- CABA (`province_id=02`) has 49 records;
- all 4,028 localities have a complete department pair in this baseline; no partial pair was observed;
- normalized field order is `id,name` for provinces and `id,province_id,name,department_id,department_name,category` for localities;
- the artifacts are UTF-8 without a BOM, but both end with a line-feed byte, which differs from D-NORM-004's no-trailing-newline policy;
- the first observed locality ordering boundary is `1° de Agosto` followed by `10ma Sección`, so the historical artifact is not byte-for-byte evidence of the approved ordinal string ordering policy;
- normalized hashes remain `c774bbad458f88bd6c6ae363f19252f63f101605f6c218488d8cea30f94fb199` (provinces) and `c0b40ab493b4220fc450038a3f108e706a1fda3b71fcc16b6919ab8608994242` (localities).

This comparison documents differences; it does not alter the accepted baseline or claim that D-NORM-004 reproduces its historical bytes.

## Existing verified evidence

### Approved source policy

The approved allowlist in `docs/m7-t008-secure-georef-acquisition-specification.md` and `AcquisitionPolicy::approved_initial()` is exactly:

- `https://apis.datos.gob.ar/georef/api/v2.0/provincias.json`
- `https://apis.datos.gob.ar/georef/api/v2.0/localidades.json`

The policy rejects non-HTTPS URLs, alternate hosts, credentials, explicit ports outside the test-only loopback seam, alternate paths, query strings, and fragments. Redirect handling is manual: automatic redirects are disabled and each redirect target is revalidated against the exact role-specific allowlist.

### Transport implementation

`backend/src/georef_acquisition_transport.rs` uses `reqwest` 0.12 with `default-features = false, features = ["json", "rustls-tls"]`. The locked dependency graph resolves this to rustls 0.23 with `webpki-roots` 1.0.12; the production constructor adds no custom CA roots and therefore uses reqwest's compiled Mozilla-root bundle, not the host platform trust store. It uses no proxy inheritance, no automatic retries, explicit `Accept-Encoding: identity`, and response content-encoding checks. It records requested/final URLs, redirect chain, response metadata, retrieval time, bytes, and a streaming raw SHA-256. This is TLS chain/name validation against that root bundle; it is not publisher-signature verification.

The approved bounds are:

| Limit | Value |
|---|---:|
| Provinces body | 1 MiB |
| Localities body | 16 MiB |
| Combined body | 17 MiB |
| Connection timeout | 5 seconds |
| Inactivity timeout | 10 seconds |
| Combined acquisition deadline | 60 seconds |
| Redirects | maximum 2; no automatic retries |

T-008.2B deterministic and loopback evidence covers TLS/certificate handling, redirect rejection, response/media validation, streaming, limits, partial content, deadlines, and retry absence. It does not authenticate the official live endpoint or establish publisher signatures.

### Package validation and storage

`georef_acquisition.rs` validates the exact six-entry package shape, raw and normalized hashes, counts, baseline identity, provenance-to-manifest binding, canonical evidence digest, and the absence of a publisher signature claim. `georef_acquisition_storage.rs` provides private staging, 0600/0700 permissions on Unix, link/path rejection, fsync, complete-entry validation, atomic directory publication, collision rejection, and staged cleanup. Existing tests cover injected substitution, unexpected entries, persistence failure, post-rename uncertainty, and link collisions.

The storage module explicitly does not claim resistance to an adversary racing independent filesystem calls. It assumes exclusive ownership of a dedicated native WSL2 root. No live package has been published under this boundary.

### Accepted snapshot and normalization evidence

`backend/data/georef/manifest.json` records raw artifact hashes, normalized artifact hashes, counts, attribution, CC BY 4.0, `modified: true`, and the transformation description: projection of official IDs, names, province references, department context, and categories, sorted by display name then string ID with display names preserved.

The accepted normalized artifacts are compact JSON arrays:

- provinces: `{id,name}`;
- localities: `{id,province_id,name,department_id,department_name,category}`.

The repository contains the resulting normalized artifacts and a validator. BF-M7-005.2 adds `backend/src/georef_normalization.rs` with the approved versioned policy and deterministic tests; the raw downloads are not retained in the repository. The new implementation is evidence for the approved procedure, not proof that the historical baseline was generated by it.

Attribution and transformation metadata are present in the manifest, but live acquisition provenance, protected package storage, independent producer/reference registration, and modification-notice review are not evidenced.

## Outstanding BF-M7-005 criteria

| Criterion | Current status | Closure evidence required |
|---|---|---|
| Exact official endpoint allowlist | Verified statically and by deterministic policy tests | Preserve the exact two URLs and record the requested/final URL chain for each live artifact |
| TLS endpoint authentication | Production client configuration is verified; live endpoint execution is absent | Successful live requests with certificate/name/validity verification; retain response metadata and environment |
| Redirect enforcement | Deterministic rejection is verified; official live redirect behavior is unknown | Record every hop; reject any hop outside the exact allowlist; no downgrade or alternate host |
| Bounded downloads | Limits and deterministic fixtures are verified | Live run records bytes, content lengths, deadlines, no retries, and bounded completion |
| Cancellation and cleanup | Transport cancellation cleanup is not directly evidenced; storage rejection cleanup is tested | Bounded cancellation/timeout run with no orphan staging, no partial publication, and explicit cleanup result |
| Raw evidence retention | Package schema/storage exists; no live raw package is retained | Store exact raw bytes separately from normalized output in a new protected evidence package |
| Normalization reproducibility | Verified for the approved implementation using isolated synthetic fixtures; official raw inputs remain unavailable | Execute the versioned normalizer twice from retained official raw bytes and compare byte-identical outputs/hashes |
| Attribution/transformation provenance | Manifest fields exist; live provenance package absent | Record source, license, attribution, modification notice, policy/tool versions, input/output hashes, counts, and timestamps |
| Independent integrity verification | SHA-256 and canonical digest logic are tested; trusted reference is test-only | Independently recompute raw/normalized/canonical digests outside the acquisition writer and compare before publication |
| Source authenticity versus integrity | Design distinction is documented; no live source evidence | Report TLS endpoint authentication, artifact integrity, acquisition provenance, and publisher signature as separate fields |
| Publisher signature | No signature scheme or evidence exists | Explicitly record `unavailable`; do not infer publisher authenticity from HTTPS, attribution, or checksums |
| Protected evidence storage | Deterministic storage behavior is tested; race resistance is not | Use a dedicated owner-only native WSL2 root, unique package path, atomic publication, and retain cleanup logs |

## Can the existing implementation execute a controlled live acquisition?

**Partially.** The existing public library boundary can construct the production `HttpsAcquisition` with `AcquisitionPolicy::approved_initial()` and acquire the two raw artifacts under the approved limits. It does not itself provide the complete closure workflow:

1. no repository binary or command invokes the live acquisition;
2. no implementation converts the raw official JSON into the checked-in normalized schema;
3. no live provenance document is generated from actual response metadata;
4. no production independent trusted-reference registry or operator authorization exists;
5. `bookflow-georef` is still fail-closed and must remain disabled.

Thus a controlled live fetch is technically feasible without enabling the importer or changing dependencies, but BF-M7-005 closure is not feasible from the current implementation alone. The preparation now includes a non-importing acquisition entry point, deterministic normalization, independently verified isolated quarantine, and a local-fixture workflow test. It does not publish a live package or establish operational authorization. This plan authorizes neither.

## BF-M7-005.2 implementation scope

The authorized preparation scope is:

- `backend/src/georef_normalization.rs` — deterministic raw-to-normalized transformation and isolated acceptance tests;
- `backend/src/bin/bookflow-georef-acquire.rs` — non-importing raw acquisition preparation entry point using the approved transport; it performs no package publication or database write;
- `backend/src/georef_acquisition.rs` and `backend/src/georef_acquisition_storage.rs` — existing package/protected-storage boundaries retained, including isolated changed-content quarantine;
- `backend/src/lib.rs` — module registration only;
- this closure plan — policy, scope, and evidence updates.

The existing six-entry T-005 package schema is unchanged. The preparation does not add a live package builder, trusted producer/reference registry, or operational publication command. No new package entry is introduced here.

This scope must not add importer wiring, database access, operational capability issuance, migrations, dependency changes, runtime synchronization, or baseline replacement.

## BF-M7-005.2 verification record

The authorized offline verification was run in Debian WSL2 with Rust/Cargo 1.88.0, `--offline --locked`, and the approved WSL2-writable target directory. No official Georef request, PostgreSQL activity, importer invocation, dependency change, migration, or baseline write occurred.

| Check | Result |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo check --offline --locked --all-targets --all-features` | PASS |
| `cargo clippy --offline --locked --all-targets --all-features -- -D warnings` | PASS |
| normalization focused tests | PASS — 6 passed, 0 failed |
| acquisition acceptance tests | PASS — 19 passed, 0 failed |
| acquisition transport acceptance tests | PASS — 12 passed, 0 failed |
| storage acceptance tests | PASS — 10 passed, 0 failed |
| validation regression tests | PASS — 17 passed, 0 failed |
| admission regression tests | PASS — 23 passed, 0 failed |
| lifecycle regression tests | PASS — 12 passed, 0 failed |
| quarantine/workflow acceptance tests | PASS — 15 passed, 0 failed |
| `git diff --check` | PASS |

The previously reported BF-M7-005.2 focused and affected deterministic runs remain preserved at 99 successful tests (6+19+12+10+17+23+12). BF-M7-005.2-R1 replaces the storage subset's 10-test result with its corrected 15-test result, adding 5 tests, for 104 successful tests across the combined current runs (6+19+12+15+17+23+12). These are library/unit and loopback/local-fixture results, not successful official acquisition or publisher-authenticity evidence. The all-target compilation check was successful; no aggregate all-target test count is inferred from it.

The successful normalization tests cover required raw fields, malformed JSON, leading-zero IDs, Unicode, province references, duplicate identities, department pairs, approved categories, CABA preservation, deterministic ordering/serialization, repeated byte-identical output, and known-answer output. R1 quarantine tests cover content-derived identity, inconsistent hashes, staged substitution, pre-rename cleanup, post-rename synchronization uncertainty, collision preservation, baseline protection, and changed-content quarantine. The local-fixture workflow supplies raw fixture bytes, preserves metadata in the six-entry package, normalizes twice, independently verifies the package, demonstrates baseline rejection followed by quarantine, and checks baseline hashes remain unchanged.

The official Georef raw JSON schema remains **NOT_VERIFIED** from repository evidence: the repository retains normalized artifacts and no captured official raw pair. The local workflow constructs synthetic Spanish-shaped fixtures from the accepted normalized records solely to exercise the executable contract; it is not official acquisition or source-schema proof. Normalization errors return before package construction and do not fabricate normalized output or a six-entry package.

## Verification procedure — live step remains unauthorized

The following commands are a proposal only. They must not be run until a human approves this closure plan and the live-network step.

### 1. Read-only preflight and quality gate

```text
git status --short
git diff --check
rustup run 1.88.0 cargo fmt --check
rustup run 1.88.0 cargo check --offline --locked --all-targets --all-features
rustup run 1.88.0 cargo test --offline --locked --lib georef_acquisition -- --nocapture
```

Use the existing WSL2-writable `CARGO_TARGET_DIR`; do not use the repository-mounted target directory. These commands do not perform official acquisition, but they are proposed future execution commands and were not run in this preflight.

### 2. Isolated live acquisition

Run from Debian WSL2 with the approved Rust/Cargo 1.88.0 toolchain and offline/locked dependencies, using a newly created owner-only native WSL2 evidence root outside `backend/data/georef/`. The driver must:

1. instantiate only `AcquisitionPolicy::approved_initial()` and `HttpsAcquisition::new` (with the locked rustls/webpki-roots trust configuration described above);
2. request provinces, then localities under the shared 60-second deadline;
3. retain exact raw bytes, status, content type, content length, response headers, requested URL, final URL, redirect chain, retrieval timestamp, and raw SHA-256;
4. fail closed on any TLS, redirect, status, media, encoding, size, timeout, cancellation, or checksum error;
5. never write PostgreSQL, call `bookflow-georef import`, or modify `backend/data/georef/`.

The live run must capture the exact Rust/Cargo versions, WSL2 environment, endpoint URL chain, certificate/TLS result, byte counts, hashes, elapsed time, and cleanup status. A successful TLS connection is endpoint authentication evidence only; it is not publisher-signature evidence.

### 3. Normalization and reproducibility

From the retained raw pair, run the versioned normalizer twice in separate output directories. For each run:

- validate raw JSON shape and required fields;
- preserve official string IDs and Unicode display names;
- project only the approved fields;
- preserve the documented category policy and department pair semantics;
- sort provinces and localities by display name then string ID;
- verify province references, uniqueness, 24 provinces, and the observed 4,028-locality baseline only as an observation;
- compute normalized SHA-256 values and compare the two runs byte-for-byte.

If the normalized output differs from the accepted baseline, retain it under a new evidence identity and stop. Do not reuse `georef-v2.0-2026-12-16` and do not call the output accepted without a separate human snapshot decision.

### 4. Independent verification and package publication

Independently recompute all raw, normalized, and canonical evidence digests from the package after the writer completes. Validate the six required entries, manifest/provenance binding, counts, URLs, transformation policy, attribution, `modified` notice, and explicit absence of publisher signature. Publish atomically to a unique digest directory under the dedicated owner-only root. Verify no staging directory remains and that the accepted baseline is byte-for-byte untouched.

## Requirement-to-test traceability

| Requirement | Existing evidence | Proposed closure evidence |
|---|---|---|
| T008-ACC-001 / 004 | Loopback TLS and certificate fixtures; no official live run | Live official request with recorded TLS verification and typed failure handling |
| T008-ACC-002 / 003 / 005 | Deterministic redirect rejection and loop tests; distinct official redirect not observed | Capture and verify every live hop; reject downgrade, alternate host, path, query, or excessive chain |
| T008-ACC-006 / 007 | Deterministic size/media/truncation tests | Live byte/encoding/content-type/timeout record under approved limits |
| T008-ACC-008 / 009 | Raw and normalized checksum mismatch tests | Independent recomputation from retained raw and normalized package entries |
| T008-ACC-010 / 011 | Candidate validation exists; normalizer reproducibility not verified | Two independent normalizer runs with byte-identical output and policy/tool identity |
| T008-ACC-012 / 013 | Manifest attribution fields exist; no operational modification review | Provenance review records CC BY 4.0 attribution and modification notice for the actual package |
| T008-ACC-021 | Deterministic storage cleanup/publication tests; acquisition cancellation cleanup unverified | Live cancellation/timeout cleanup and no-partial-publication record |
| T008-ACC-022 / 023 | Integrity/authenticity separation and trusted-reference negative tests | Independent package digest verification; no publisher-authenticity inference |
| T008-ACC-024 / 029 / 030 | Package completeness and link/path tests; adversarial race resistance unverified | Complete package, owner-only root, atomic publication, and explicitly bounded race claim |
| T008-ACC-025 / 026 | Snapshot/evidence identity distinction and baseline mismatch tests | New live evidence identity; baseline unchanged; human decision if normalized content differs |
| T008-ACC-032 | Outside BF-M7-005 closure; T-009 evidence is separate | No PostgreSQL or importer action in this plan |

## Risks and human decisions required

1. Approve the live official-network execution and its exact time window/environment.
2. Approve the dedicated evidence-root location, retention, access, and deletion policy.
3. Approve the normalizer implementation or an independently reviewed external normalizer and its version/policy identity.
4. Decide whether any live normalized difference from the accepted 24/4,028 baseline is a new snapshot candidate; no automatic replacement is permitted.
5. Confirm that TLS endpoint authentication and artifact integrity are accepted as separate from publisher authenticity, which remains unavailable.
6. Decide whether cancellation/cleanup evidence must include a process termination test in addition to bounded timeout/cancellation tests.
7. Resolve the independent trusted-reference/producer-registration requirement before any operational authorization is considered.
8. Keep BF-M7-005 and BF-M7-008 open until their own required evidence is accepted; this plan does not authorize importer enablement or capability issuance.

## Recommendation

**NO-GO for official execution now.** The deterministic local-fixture workflow and quarantine integrity procedure are executable and verified, but closure still requires a human-approved live execution window, captured official raw inputs, and review of the resulting evidence. No official acquisition, publisher-signature verification, durable authorization, importer readiness, database activity, or M7.4 work is approved by this plan.

**STOP for human approval before executing the closure plan.**
