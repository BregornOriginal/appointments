# Local academic geographic provisioning CLI

Status: implemented in source; integrated R4 verification and R5 operational authorization remain pending. This procedure has not been executed against the demo environment.

Run `bookflow-georef` from the backend working directory in the approved disposable one-off CLI container attached to `bookflow` and `edge`. Publish the callback only at host `127.0.0.1:18082`; keep the resident backend on `bookflow` only. Supply the approved internal `DATABASE_URL`, `BOOKFLOW_AUTH_DISCOVERY_URL`, `BOOKFLOW_AUTH_ISSUER`, `BOOKFLOW_AUTH_AUDIENCE`, and `BOOKFLOW_AUTH_ALLOWED_JWKS_ORIGIN` through the authorized runtime configuration. `BOOKFLOW_AUTH_ALLOW_HTTP=true` applies only to the approved local HTTP identity topology. `BOOKFLOW_GEOREF_DIR` defaults to `data/georef` from the backend working directory. Do not put credentials in command arguments.

```text
bookflow-georef provision plan --target bookflow-demo --snapshot georef-v2.0-2026-12-16
bookflow-georef provision apply --target bookflow-demo --snapshot georef-v2.0-2026-12-16 --confirm-target bookflow-demo --confirm-snapshot georef-v2.0-2026-12-16
bookflow-georef provision reconcile --target bookflow-demo --snapshot georef-v2.0-2026-12-16 --attempt-id UUID
```

`plan` checks the independently approved three artifact digests, schema and record counts, then verifies the live local database target and reports its active snapshot and maximum admission sequence. It performs no authentication, capability issuance or writes. A successful plan does not authorize apply.

`apply` requires both exact confirmation values on that invocation. It verifies evidence and target, performs fresh browser OAuth with PKCE, resolves an existing local identity, captures a state witness, then issues and consumes one capability before T-007 admission. An `attempt_id` is printed only after issuance is confirmed; retain it privately. Confirmed admission and exact-active no-op are reported only after transaction confirmation. If issuance reports `issuance_unresolved`, no identifier is available and no consumption or dispatch occurs; stop for authorized ledger review. If consumption is uncertain, the known identifier is retained but dispatch stops; obtain authorized ledger-state review and do not assume B2 reconciliation applies because the attempt may remain issued. If dispatch is uncertain, retain the identifier and use a separately initiated authenticated `reconcile` invocation. Never redispatch or issue a replacement capability automatically. An allocated identifier never proves persistence.

`reconcile` performs fresh OAuth and active global administrator validation for its executor. The executor may differ from the original attempt actor. It reads the durable attempt and geographic state through B2 and never runs admission. D19 records the executor in reconciliation audit metadata while preserving original attempt actor attribution.

Exit statuses: `0` validated plan or confirmed outcome; `2` invalid arguments, evidence or target; `3` authentication or authorization rejection; `4` inconclusive recovery; `5` uncertain issuance, consumption, dispatch or reconciliation outcome; `6` technical failure. Output omits tokens, codes, PKCE verifiers and connection strings. A reported attempt identifier does not itself grant recovery authority.

The legacy `import` command remains disabled. R4 must execute the integrated flow and failure cases using disposable PostgreSQL and Keycloak; R5 must authorize any operational demo provisioning.
