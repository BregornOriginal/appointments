# BookFlow — Verification record

Branch: `feat/bookflow-rust-foundation`

## Quality gate matrix

| Area | Control | Status | Evidence / limitation |
| --- | --- | --- | --- |
| Backend | `cargo fmt --check` | PASS | Ejecutado en contenedor Rust 1.88.0. |
| Backend | `cargo clippy --all-targets --all-features -- -D warnings` | PASS | Ejecutado en el entorno de calidad. |
| Backend | `cargo test --locked --all-targets` | PASS | Tests unitarios, HTTP y PostgreSQL ejecutados. |
| Backend | Cobertura LLVM | PASS | Ejecutada en contenedor de calidad. |
| Backend | `cargo audit` | FAIL | `ring 0.16.20` fue eliminado; persisten `libsqlite3-sys 0.30.1`, `rsa 0.9.10` y el advisory de mantenimiento de `chrono`. |
| Backend | `cargo deny check advisories` | FAIL | Persiste el advisory de mantenimiento de `chrono`; no se excluyeron advisories. |
| Backend | `cargo deny check licenses` | FAIL | Persisten licencias no permitidas, incluido CDLA-Permissive-2.0; no se agregaron excepciones. |
| Backend | `cargo deny check bans` | PASS | Ejecutado con cargo-deny 0.22.2; duplicados reportados como warning según la política vigente. |
| Backend | `cargo deny check sources` | PASS | Ejecutado con cargo-deny 0.22.2. |
| Frontend | Prettier | PASS | Ejecutado sobre el árbol frontend. |
| Frontend | ESLint | PASS | Sin errores. |
| Frontend | TypeScript/Vite build | PASS | Build de producción completado. |
| Frontend | Jest | PASS | Tests ejecutados. |
| Frontend | Jest coverage | PASS | Ejecutado con Jest coverage. |
| Docker | Compose config | PASS | Configuración validada con variables JWT externas. |
| Docker | Frontend/backend images | PASS | Imágenes construidas y ejecutadas en proyecto aislado. |
| PostgreSQL | Migraciones y GiST | PASS | PostgreSQL 17 efímero; migraciones y exclusión verificadas. |
| PostgreSQL | Concurrencia real | PASS | Dos conexiones independientes: una reserva y un conflicto. |
| HTTP | Nginx `/api/` proxy | PASS | Recorrido host → Nginx → Axum → PostgreSQL verificado. |
| Browser | Navegación end-to-end | PASS | Catálogo, disponibilidad, reserva y Mis turnos verificados. |
| CI | Workflow declarado | PASS | Rust 1.88.0, rustfmt, clippy y LLVM configurados. |
| CI | Ejecución remota | NOT RUN | Requiere ejecución posterior del workflow actualizado. |

## Limitaciones

- Rust y Cargo no están instalados localmente; los controles Rust se ejecutan en Docker.
- La migración `clinics.slug` no inventa valores: si existen clínicas sin slug, se detiene y requiere intervención aprobada.
- No se excluyen advisories de Cargo Audit.
- La autenticación usa JWT HS256 controlado para demostración; no se implementan login, OIDC ni JWKS.
