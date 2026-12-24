# BookFlow agent guidance

- Keep all new repository content in English.
- Read `docs/domain-rules.md` before changing appointment, clinic, professional, service, or authorization code.
- Read the relevant architecture, API contract, quality, and security documentation before changing behavior in those areas.
- Do not accept `patient_id` from an appointment creation request. Derive it from authenticated request identity.
- Preserve Keycloak/OIDC authentication as an external identity boundary and local authorization, memberships, and clinic isolation as BookFlow responsibilities.
- Preserve deny-by-default authorization, auditability, PostgreSQL temporal integrity, and geographic data provenance/lifecycle rules.
- Keep changes narrowly scoped. Do not describe planned, historical, or unverified behavior as implemented.
- Never invent API contracts or fabricate test, CI, UAT, or production evidence. Report limitations explicitly.
- Update affected documentation when an approved contract or architectural behavior changes; maintain requirement-to-implementation-to-test traceability.
- Request authorization before changing infrastructure, runtime configuration, dependencies, migrations, or files outside the requested scope.
- Run the relevant quality command before reporting a change as verified. Rust quality runs in Docker when no local Rust toolchain is available.
- Preserve the original `README.md` and `LICENSE`.
