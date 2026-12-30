# M7 operational geographic provisioning

Status: approved architecture D01–D19; implementation is staged. This document governs the local academic/demo operation only. M7-R3-A builds trust and persistence foundations. Geographic dispatch remains subject to separate integration and review.

## Decisions and boundaries

| Decisions | Normative requirement |
| --- | --- |
| D01–D02 | Local academic/demo scope, existing `bookflow-georef` CLI; no production, HTTP, UI, or new permanent service claim. |
| D03, D09 | Keycloak public CLI client with authorization code and PKCE S256; BookFlow local mapping and active global administrator authority. Database access alone never authorizes. |
| D04, D10 | Exact human-approved academic trio, distinct from official acquisition evidence. Do not recreate raw files or claim publisher authenticity. |
| D05, D11–D13 | Five-minute PostgreSQL-time capability, single use, durable narrow attempt ledger and audit. |
| D06, D14, D16 | T-007 owns geographic transaction, same-transaction success/no-op audit, lock order and restart-safe reconciliation. |
| D07 | Structural changes require exact human authorization. |
| D08, D15 | Repeatable existing/new local environment procedure; verify the target before issuance and dispatch. |
| D17 | Temporary one-off CLI container on `bookflow` and `edge`, callback bound to host `127.0.0.1:18082`; resident backend remains on `bookflow` only. |
| D18 | The local academic admission-domain geographic source is the internal, deterministic `local_academic_baseline`; it does not assert official acquisition provenance or resolve D-SRC-001, BF-M7-005 or BF-M7-008. Official source semantics remain unchanged. |
| D19 | Recovery requires a freshly authenticated, locally mapped executor with active global administrator authority. The executor may differ from the original attempt actor; the original actor's current authority is not required. Attempt `actor_user_id` and reconciliation audit `actor_user_id` retain original attribution. Every new reconciliation audit event includes `event_data.recovery_executor_user_id` from the validated executor. Application validation enforces this metadata; 0020 is unchanged. Missing or inconsistent attribution prevents outcome persistence. Never impersonate the original actor or accept caller-supplied executor metadata. |
| D20 (approved 2026-12-28, Alternative A) | Preserve the existing issuance contract. Uncertain issuance is `issuance_unresolved` with no unconfirmed identifier and stops before consumption or dispatch pending authorized ledger review. Uncertain consumption preserves the known identifier, stops before dispatch, and requires ledger-state review without unconditionally recommending reconciliation. Uncertain dispatch preserves the identifier and directs the existing authenticated B2 reconciliation command. Uncertain reconciliation permits only a separately initiated authenticated observation. No retries, replacement capabilities, inferred rollback, or lifecycle, authorization, or schema changes. Issuance identifier traceability across uncertain commit is deferred technical debt. D01–D19 are unchanged. |

The approved snapshot is `georef-v2.0-2026-12-16`, schema 1, with 24 provinces and 4,028 localities. SHA-256 values are `fd32bf1cb377447e66992934b1c2deae1e965c83ff5ac4095183e63b8d51e581` for `manifest.json`, `c774bbad458f88bd6c6ae363f19252f63f101605f6c218488d8cea30f94fb199` for `provinces.json`, and `c0b40ab493b4220fc450038a3f108e706a1fda3b71fcc16b6919ab8608994242` for `localities.json`. Verification compares exact bytes with these independent values and then calls `validate_candidate` using the same retained bytes. Academic evidence is restricted to operation `local_academic_provision` and the approved local target. The existing six-entry raw/provenance official evidence contract is unchanged; BF-M7-005, BF-M7-008 and D-SRC-001 Option C remain open.

## Authentication and target

The CLI client is public, permits standard code flow with PKCE S256, disables direct access grants, and registers only `http://127.0.0.1:18082/callback`. The browser uses Keycloak's host origin. The one-off container uses the internal Keycloak origin for token exchange and JWKS but validates the configured public issuer, RS256 signature, `bookflow-api` audience, expiry, bearer type, and external issuer/subject. Tokens, code and verifier remain in memory. The local mapping must already exist; privileged auto-provisioning is forbidden.

The local target check binds the configured alias/project, database service host, live database name and user, successful migration through 0020, completed administrative bootstrap, and catalog singleton. Check before issuance and dispatch. Compose identity and live SQL checks are targeting safeguards, not application authorization. A coordinated compromise of local Compose and database configuration remains outside this local safeguard.

The realm import JSON is for new realms. A persistent initialized realm needs a separately approved, explicit Keycloak client update and read-back; editing the import file does not update it. Never reset the demo realm or volume to apply this client.

For a future authorized update of the persistent demo realm: (1) record the existing realm/client export and recovery point; (2) sign in to the existing Keycloak administration console through its already published loopback origin; (3) in `bookflow-local`, create a **new** OpenID Connect client `bookflow-georef-cli` as a public client, enable Standard Flow and PKCE S256, disable Direct Access Grants, and set the single exact redirect `http://127.0.0.1:18082/callback`; (4) add a client audience mapper that includes `bookflow-api` in the access token only; (5) read back the saved client settings, redirect list and mapper, and compare them field by field with the reviewed realm JSON; (6) test the authorization flow against disposable isolated infrastructure before an approved demo login. Stop on an existing conflicting client ID, unexpected redirect, mapper mismatch, or realm export failure. No import-file edit, realm restart or reset substitutes for this read-back.

## Capability, locks and audit

Issuance binds actor, external identity, exact candidate/evidence, operation, environment, target, state witness, issuance time, expiry, and correlation ID in one durable transaction. Consumption acquires `platform_authority_coordination('global')`, then the actor's global authority row, then the attempt row. It verifies active authority and `issued` state, checks expiry using PostgreSQL time, changes to `consumed`, writes audit, and commits. The consumption commit is the revocation linearization point. Revocation after it affects future operations but does not cancel in-flight T-007 work. An uncertain consumption commit yields no dispatchable permit. Consumed capabilities are never restored.

M7-R3-B must validate the attempt inside T-007 under the existing geographic advisory lock, then the attempt row, then the catalog singleton. Reconciliation uses the same order. A paused pre-dispatch process cannot use a permit after reconciliation closes the attempt. In-flight geographic execution excludes concurrent closure. T-007 owns begin/commit/rollback and its uncertain-outcome classifications. Success/no-op markers are written in its geographic transaction. An absent marker alone never proves rollback.

For the foundation audit contract, `commit_confirmed` may be inserted only after the attempt row has transitioned to `confirmed_committed` in the same T-007 transaction; `noop_confirmed` follows the analogous `confirmed_noop` transition. The future transaction must hold the T-007 advisory lock, attempt row lock, and catalog singleton lock while it loads state, performs geographic writes or establishes the exact-active no-op, transitions the attempt, inserts the matching marker, and commits. The marker, outcome transition, and geographic writes must commit atomically in M7-R3-B. A marker row alone never authorizes or proves a geographic outcome.

The 0020 attempt ledger stores a versioned, lossless pre-state and expected post-state witness, including whether the candidate was already exactly active. The state sequence is `issued -> consumed|revoked|expired`; consumed may become confirmed commit, confirmed no-op, confirmed non-commit, reconciliation required or inconclusive, then a definitive reconciliation outcome where supported. Terminal states never return to issued or consumed. A process killed after consumption remains recoverable. Reconciliation performs no geographic or business writes; a separate attempt-outcome/audit write is permitted after read-only geographic comparison.

For initial admission, a correlated success marker and complete expected post-state establish confirmed commit. For an exact-active no-op, the same-transaction no-op marker and unchanged complete state establish confirmed no-op. If no marker exists, complete pre-state matches and the attempt is closed under the shared locks, classify non-commit even when the candidate was active before the attempt. Any mismatch or unavailable comparison is inconclusive. No automatic admission retry or capability reuse is allowed.

## Operational and acceptance gates

Proposed future commands are `provision plan`, `provision apply`, and `provision reconcile`; none is enabled by M7-R3-A. `apply` and `reconcile` require fresh authenticated global authority. `apply` requires explicit target and snapshot confirmation. A new local environment and an existing demo database with no geography use the same validated operation. No manual geographic SQL, test adapter, authentication bypass, or automatic clinic geographic assignment is allowed. Preserve existing clinic, appointment, membership, and locality history.

| Criterion | Required later evidence |
| --- | --- |
| AC-01–03 | PKCE/token negative cases, existing local mapping, authority, and revoke/consume schedules. |
| AC-04–06 | Exact three-artifact binding, official-evidence separation, five-minute expiry, replay, restart and concurrent single consumption. |
| AC-07–08 | Atomic initial admission/audit; exact-active no-op; T-005/T-006/T-007 regressions. |
| AC-08a/b | Interrupted and uncertain exact-active no-op classifications and audit markers. |
| AC-09–10 | Every crash window, uncertain commit, durable witness, reconciliation, and audit failure. |
| AC-09a–c | Paused permit versus closure, in-flight exclusion, and restart after transactional lock release. |
| AC-11–12 | Wrong-target rejection, preserved business rows, 24/4,028 catalog and locality `0676001001` in province `06` available, separately authorized local and human acceptance. |
| AC-01a | Host callback reachable only on loopback using temporary topology. M7-R3-A0 observed the network feasibility only, not OAuth. |

R4 outstanding obligations: B1-I3-F01 integrated positive T-007 admission and exact-active no-op; B1-I3-F02 geographic and audit atomicity; B2-O03 connection disposal failure after confirmed commit; B2-O04 inconsistent evidence classification; B2-O05 full persisted-content preservation; B3-F02 fresh authentication and no-issuance/no-admission reconciliation call-path tests; B3-F03 end-to-end sensitive-output verification; and D20 uncertain issuance and consumption under controlled failure injection. These obligations remain unpassed and unclosed.

PC-04.3 controlled deferral: the isolated OAuth verification remains unpassed at the current checkpoint `bcd2fc7ffc08405cf8a1eedb814786f02dff2c5b`. Quality #53 established a disposable Keycloak 26.8.2 login POST HTTP 400 with no `Location`, but did not establish callback, token, JWT, identity-mapping or protected-state evidence. The causal investigation ended with root cause `UNDETERMINED`; this does not waive R4, D-SRC-001, or any authentication, authorization, target, snapshot, protected-state, durable-outcome, D19, D20 or provenance prerequisite. `provision apply` remains separately authorized only after the applicable human decisions and evidence gates. No provision command is authorized by this deferral record.

Tests requiring destructive migration, concurrency fault injection, or crash simulation use disposable PostgreSQL and Keycloak infrastructure. The existing demo database and realm are not test harnesses. Source inspection, test existence, local passage, exact-SHA CI and human UAT are distinct evidence classes. Human acceptance, publication and GitHub checkpoint require separate approval.
