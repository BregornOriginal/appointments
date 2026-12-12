# M5.4.4-C.1 regression log

The backend commands ran in WSL2 Debian with Rust 1.88.0, offline locked
Cargo, `CARGO_TARGET_DIR=/home/marcelo/.cache/cargo-target/bookflow`, and
`TEST_DATABASE_URL=postgres://bookflow:bookflow@127.0.0.1:55432/bookflow_test`.
The PostgreSQL 17 database was disposable and was removed after the run.

```text
cargo +1.88.0 fmt --check                         PASS
cargo +1.88.0 check --offline --locked --all-targets --all-features PASS
cargo +1.88.0 clippy --offline --locked --all-targets --all-features -- -D warnings PASS
cargo +1.88.0 test --offline --locked --all-targets --all-features -- --list PASS
cargo +1.88.0 test --offline --locked --all-targets --all-features PASS
```

The actual Cargo output reconciles to 283 executable tests:

```text
library unit tests                         114
bookflow-admin unit tests                    3
main binary unit tests                       0
integration suites                         166
total                                      283
passed                                     283
failed                                       0
ignored                                       0
filtered                                      0
```

Integration suite counts were: 1, 8, 32, 13, 1, 8, 3, 7, 21, 8, 14, 6,
4, 5, 5, 13, 7, and 10; these sum to 166. Repeated concurrency executions are test invocations,
not additional executable test functions.

Frontend commands and results:

```text
npm run quality:test       PASS — 4 files, 55 tests
npm run build              PASS — TypeScript and Vite production build
npm run quality:lint       PASS
npm run quality:format     PASS
npm run quality:security   PASS — 0 vulnerabilities
git diff --check           PASS
```

The M5 frontend was rebuilt and restarted only in Compose project
`bookflow-m5-uat`. Frontend, backend health, and Keycloak discovery returned
HTTP 200 after deployment.

The visual corrective acceptance was user-reported and supported by the user's
browser screenshot/reacceptance. No independent browser automation is claimed;
BF-M5-056 was not independently observed in a browser by this regression run.
