# Quality commands

## Continuous integration and verification

GitHub Actions is the authoritative remote quality execution. The workflow runs frontend formatting, linting, build, tests, coverage, and security checks, plus backend formatting, Clippy, tests, coverage, release build, Cargo Audit, and Cargo Deny checks for advisories, licenses, bans, and sources. CI uses its own toolchains and disposable PostgreSQL test infrastructure.

An older accepted historical baseline is commit `d29d4ec04ff7b0f8fd75c482aef34345673ca846`, with recovery tag `bookflow-pre-delivery-cleanup` and GitHub Actions run `50965603424`. It is not the current checkpoint.

Current human-approved policy places all automated test and coverage execution in GitHub Actions. Local verification is limited to separately authorized static and code-quality checks. Local test suites and aggregate commands that execute tests are not authorized. Windows, WSL2, and Docker remain available only for separately authorized diagnostics or reproduction. Human UAT is a distinct evidence category.

The following commands describe technical capabilities from the repository root; their presence does not authorize local execution:

| Command | Purpose |
| --- | --- |
| `npm run quality:format` | Check frontend formatting and backend formatting in Docker. |
| `npm run quality:lint` | Run ESLint and Clippy. |
| `npm run quality:security` | Run npm audit, cargo audit, and cargo deny. |
| `npm run quality:test` | Run Jest and Rust tests. |
| `npm run quality:coverage` | Produce frontend and Rust coverage reports. |
| `npm run quality:all` | Execute the aggregate quality gate. |

Node tooling is technically available through npm. Rust quality commands can use the `backend-quality` Docker Compose service; this does not authorize local test, coverage, or aggregate execution. The Rust quality image is not the production runtime image.

Coverage thresholds are intentionally not fixed before a baseline exists. The acceptance criterion for this scaffold is focused coverage of the booking interval and database exclusion rules; the actual measured result is reported after execution.

## Current published evidence and controlled deferral

The current checkpoint is `bcd2fc7ffc08405cf8a1eedb814786f02dff2c5b` on `feat/bookflow-rust-foundation`. Quality #53 ([run 52661155625](https://github.com/BregornOriginal/appointments/actions/runs/52661155625)) is terminal failure: `frontend-quality`, `backend-quality`, `cargo-audit`, `cargo-deny-advisories`, `cargo-deny-bans`, `cargo-deny-licenses`, and `cargo-deny-sources` succeeded; `georef-oauth-integration` failed. The focused job reached the disposable Keycloak 26.8.2 realm, disposable PostgreSQL, compiled Rust test and login POST. Its bounded marker recorded `status=400 location=absent content_type=html login_form=absent additional_form=absent`; no automated callback or token exchange was observed. Cleanup succeeded and diagnostic extraction reported `parser_failure`.

The focused OAuth integration remains an acceptance requirement and is deferred as DT-08. It is not successful verification, risk acceptance, or a production authentication defect. The last independently accepted fully successful seven-job checkpoint is Quality #48, run `52437150526`, at SHA `0b4d7c3e32b09cea1a9b81256fb7601f6762d987`. PC-04.3-C1 separates the workflows in the unpublished working tree: `Quality` retains its seven mandatory jobs on its existing triggers; `Georef OAuth Integration` contains the existing focused job and only `workflow_dispatch`, with real failure propagation. This source arrangement has not run in CI. Independent review and publication remain pending. Branch protection inspection returned HTTP 403; moving the job does not automatically remove any configured required check. Read-only repository metadata identifies `main` as the default branch; the new workflow exists only in the unpublished feature-branch working tree, so manual dispatch availability is not established.
