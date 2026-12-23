# Quality commands

## Continuous integration and verification

GitHub Actions is the authoritative remote quality execution. The workflow runs frontend formatting, linting, build, tests, coverage, and security checks, plus backend formatting, Clippy, tests, coverage, release build, Cargo Audit, and Cargo Deny checks for advisories, licenses, bans, and sources. CI uses its own toolchains and disposable PostgreSQL test infrastructure.

The accepted baseline is commit `d29d4ec04ff7b0f8fd75c482aef34345673ca846`, with recovery tag `bookflow-pre-delivery-cleanup`. The associated accepted GitHub Actions run is `50965603424`.

Local verification should use the commands below or the Docker quality service; this documentation-only cleanup does not rerun them. Remote execution requires a push and is not part of local verification.

Run commands from the repository root:

| Command | Purpose |
| --- | --- |
| `npm run quality:format` | Check frontend formatting and backend formatting in Docker. |
| `npm run quality:lint` | Run ESLint and Clippy. |
| `npm run quality:security` | Run npm audit, cargo audit, and cargo deny. |
| `npm run quality:test` | Run Jest and Rust tests. |
| `npm run quality:coverage` | Produce frontend and Rust coverage reports. |
| `npm run quality:all` | Execute the aggregate quality gate. |

Node tooling runs locally through npm. The Rust commands execute in the `backend-quality` Docker Compose service, so a local Rust installation is optional. The Rust quality image is not the production runtime image.

Coverage thresholds are intentionally not fixed before a baseline exists. The acceptance criterion for this scaffold is focused coverage of the booking interval and database exclusion rules; the actual measured result is reported after execution.
