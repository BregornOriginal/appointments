# M7 Geographic Snapshot Import Guide

This guide describes the M7.3 controlled import. It is operator-controlled, offline, transactional, idempotent, and never runs at application startup. It does not modify the M6 UAT database unless an operator explicitly points `DATABASE_URL` at it; that is prohibited for M7.3 verification.

## Artifacts

The accepted normalized snapshot is under `backend/data/georef/`:

- `provinces.json`
- `localities.json`
- `manifest.json`

The manifest records Georef attribution, CC BY 4.0, source URLs, raw and normalized SHA-256 values, snapshot ID, schema version, counts, and deterministic transformation rules. Raw downloads and temporary research files are excluded.

## Command

From the repository root, against a disposable PostgreSQL database with migrations applied:

```text
DATABASE_URL=<disposable-postgres-url> cargo run --manifest-path backend/Cargo.toml --bin bookflow-georef -- import
```

Optionally set `BOOKFLOW_GEOREF_DIR` to another reviewed snapshot directory. The command verifies the manifest, normalized checksums, counts, unique IDs, and locality-to-province references before opening a transaction. It then takes a transaction-scoped PostgreSQL advisory lock, imports provinces/localities, and commits atomically.

Repeating the same import is idempotent. Retired-record lifecycle handling and explicit snapshot conflict policy are preserved as implementation gates for the next import enhancement; no automatic remapping or deletion is performed.

The importer records accepted normalized checksums in `georef_snapshots` and rejects a reused snapshot ID with different checksums. The profile repository is read-only in M7.3; profile writes require the guarded M7.5 clinic-lock and audit transaction. Full retirement/reassignment behavior remains a verification gate documented in `docs/m7-findings.md`.

## Safety

Do not run this command against the M6 UAT database or historical environments. Do not place network acquisition in the importer. Do not edit historical migrations or add a runtime Georef dependency.
