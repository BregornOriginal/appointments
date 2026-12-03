# Security Risk Acceptance Register

## BF-SEC-008

- Approval date: 2026-12-03
- Review deadline: 2027-01-02
- Status: Temporarily accepted
- Approved by: Human supervisor

| Risk ID | Dependency | Version | Advisory |
|---|---|---|---|
| RA-001 | libsqlite3-sys | 0.30.1 | RUSTSEC-2026-0459 |
| RA-002 | rsa | 0.9.10 | RUSTSEC-2023-0071 |

## Justification

Both dependencies are present in Cargo.lock but were not observed in the previously inspected release compilation.

BookFlow uses PostgreSQL exclusively. SQLite and MySQL support are not required.

Upgrading SQLx to 0.9.1 requires Rust 1.94.0, exceeding the current Rust 1.88.0 toolchain baseline.

## Conditions

- Keep all remaining security controls enabled.
- Review both exceptions within 30 days.
- Reassess upon changes to Cargo.lock, SQLx, or database-related features.
- Invalidate acceptance if either affected dependency becomes reachable in the production build.
- Remove exceptions when a proportionate remediation becomes available.

## Limitations

Cargo Audit exceptions apply to advisory identifiers, not exact dependency versions.

The review deadline is administrative and is not automatically enforced.

Risk acceptance does not constitute vulnerability remediation or definitive proof of non-exposure.
