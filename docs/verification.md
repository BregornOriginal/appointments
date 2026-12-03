# Verification record

Date: 2026-12-02

Branch: `feat/bookflow-rust-foundation`

Base commit: `f5d00f856af9693dd37cc8ead5214509ccac6efd`

## Quality gate matrix

| Area | Control | Status | Evidence / limitation |
| --- | --- | --- | --- |
| Backend | `cargo fmt --all -- --check` | PASS | Executed in the isolated quality container. |
| Backend | Clippy with `-D warnings` | PASS | Executed in the isolated quality container. |
| Backend | `cargo test --all-targets` | PASS | Unit and integration tests passed. |
| Backend | `cargo llvm-cov` | PASS | Instrumented run completed with exit code 0. |
| Backend | `cargo audit` | BLOCKED | RustSec advisory database contains CVSS 4.0 metadata unsupported by the parser. No advisory was excluded. |
| Backend | `cargo deny check` | NOT RUN | No completed result was obtained. |
| Frontend | Prettier | PASS | `dist` and `coverage` are ignored. |
| Frontend | ESLint | PASS | No errors. |
| Frontend | TypeScript/Vite | PASS | Production build completed locally. |
| Frontend | Jest | PASS | 2 tests passed. |
| Frontend | Jest coverage | PASS | 66.66% global; API client 100%. |
| Frontend | `npm audit --audit-level=high` | PASS WITH FINDINGS | Exit code 0; full report contains 18 moderate transitive vulnerabilities. |
| Docker | Compose config | PASS | `docker compose config` completed. |
| Docker | Frontend/backend images | BLOCKED | Long Docker operations were interrupted before final publication by the execution window. |
| PostgreSQL | Migration and exclusion constraint | PASS | PostgreSQL 17 migration applied in isolated testing. |
| PostgreSQL | Real concurrency | PASS | Two independent connections produced one success, one GiST conflict, and one persisted row. |
| HTTP | Nginx `/api/` proxy | NOT RUN | Configuration exists; complete traversal could not finish. |
| CI | Workflow configuration | PASS | Isolated PostgreSQL service and `TEST_DATABASE_URL` added. |
| CI | Remote Actions | NOT RUN | No push was performed. |

## Security findings

`cargo audit` did not complete because the parser rejected `RUSTSEC-2026-0207`'s CVSS 4.0 field. This is a tool/database compatibility failure, not evidence of a clean dependency graph. The advisory was not ignored.

The npm audit report contains 18 moderate vulnerabilities in development/test transitive dependencies, primarily through `ts-jest` → Jest transform/reporters → `test-exclude`/`glob` → `minimatch`. The proposed `npm audit fix --force` is a breaking Jest upgrade and was not applied. These packages are not copied into the Nginx runtime image.

## Identity limitation

No authentication provider or runtime default identity was introduced. Patient identity exists only through controlled test injection. Production booking remains pending authentication middleware and is not simulated as passing.

## CI changes

The backend job provisions PostgreSQL 17, sets `TEST_DATABASE_URL`, and runs the integration suite with the Rust checks. Remote execution was not performed because no push was authorized.

## Residual limitations

- Cargo Audit needs a parser compatible with the current RustSec CVSS 4.0 format.
- Cargo Deny has no completed result.
- Full Docker publication and browser-to-Nginx-to-Axum traversal remain blocked by the execution window.
