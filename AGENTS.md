# BookFlow agent guidance

- Keep all new repository content in English.
- Read `docs/domain-rules.md` before changing appointment, clinic, professional, service, or authorization code.
- Keep the first iteration limited to the documented scaffold and API contracts; do not add CRUD screens or authentication providers.
- Do not accept `patient_id` from an appointment creation request. Derive it from authenticated request identity.
- Run the relevant quality command before reporting a change as verified. Rust quality runs in Docker when no local Rust toolchain is available.
- Preserve the original `README.md` and `LICENSE`.
