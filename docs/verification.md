# BookFlow — Verification record

Branch: `feat/bookflow-rust-foundation`

## Quality gate matrix

| Area | Control | Status | Evidence / limitation |
| --- | --- | --- | --- |
| Backend | `cargo fmt --check` | PASS | Ejecutado en contenedor Rust 1.85.1. |
| Backend | `cargo clippy --all-targets --all-features -- -D warnings` | PASS | Ejecutado en el entorno de calidad. |
| Backend | `cargo test --locked --all-targets` | PASS | Tests unitarios, HTTP y PostgreSQL ejecutados. |
| Backend | Cobertura LLVM | PASS | Ejecutada en contenedor de calidad. |
| Backend | `cargo audit` | BLOCKED | Parser incompatible con metadata CVSS 4.0 de RustSec; no se excluyeron advisories. |
| Backend | `cargo deny check` | NOT RUN | No existe resultado completo verificable. |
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
| CI | Workflow declarado | PASS | Rust 1.85.1, rustfmt, clippy y LLVM configurados. |
| CI | Ejecución remota | NOT RUN | No se ejecuta desde este registro local. |

## Limitaciones

- Rust y Cargo no están instalados localmente; los controles Rust se ejecutan en Docker.
- La migración `clinics.slug` no inventa valores: si existen clínicas sin slug, se detiene y requiere intervención aprobada.
- No se excluyen advisories de Cargo Audit.
- La autenticación usa JWT HS256 controlado para demostración; no se implementan login, OIDC ni JWKS.
