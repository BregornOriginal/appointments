# BookFlow — Approved UI design reference

Approval: 2026-12-24. Baseline: `4f289e5ca1bb580934ed93725c4b9bb5a173e4ca`.

## Approved patient prototype

```text
BookFlow                         Mi perfil | Cerrar sesión
---------------------------------------------------------
Buscar turnos     Mis turnos
---------------------------------------------------------
Encontrá tu próximo turno
Buscá una clínica y consultá sus horarios disponibles.

Buscar clínicas
Nombre de la clínica [                              ]
Provincia [Todas           ] Localidad [Todas       ]
[ Buscar clínicas ] [ Limpiar ]

Clínicas disponibles                         1 resultado
+-------------------------------------------------------+
| BookFlow Demo Clinic                                  |
|                 [ Ver disponibilidad ]                |
+-------------------------------------------------------+
```

Visual reference: light gray background (#f1f5f9), white cards, blue primary actions (#17669c), dark blue headings (#183b56), muted secondary text (#64748b), subtle borders (#dce3eb), rounded corners. Example clinic and count are illustrative, not hardcoded data.

## Approved direction

Shared visual identity and reusable layout across patient, global administrator, clinic owner, secretary and professional workspaces. Navigation and operational visibility must follow actual capabilities, including multi-role users. Do not change backend authorization, API contracts or business rules. Preserve existing functionality and anonymous landing.

## Incremental implementation plan

- M9.2: shared header, profile/logout, patient navigation, capability-aware operational visibility.
- M9.3: clinic search, filters, results, sorting and pagination (subject to existing API capabilities).
- M9.4: reservation flow.
- M9.5: appointments view.
- M9.6: patient profile.
- M9.7: visual consistency, responsiveness, accessibility and reuse.

Use existing frontend, security, testing and review Skills. No new dependencies or general redesign without authorization. Each increment follows Hybrid SDD and requires independent review and human approval before publication.

This document records design approval, not implementation or test evidence. Detailed role-specific navigation remains to be specified. Repository publication requires separate authorization.

## M9.2 approved design decisions

Human approval has been granted for the M9.2 SPEC and these decisions:

- **D01 — In-memory navigation:** Use semantic buttons; no router or new URL contract. Preserve state between patient views.
- **D02 — Shared profile form:** Control the existing profile form from the shared header. No profile field redesign before M9.6.
- **D03 — Operational visibility:** Use actual verified capabilities and active memberships. Authorized users without a selected clinic retain clinic selection. Distinguish pending discovery, discovery errors, and confirmed absence of memberships. Preserve multi-role capabilities.
- **D04 — Responsive header:** Wrap and reflow header controls; no hamburger menu is required in M9.2.
- **D05 — Reservation state:** Preserve pending reservation state, duplicate-submission guards, and modal confirmation during navigation.

M9.2 implementation and human functional acceptance are complete for the cumulative candidate. The implemented behavior is the shared authenticated header, profile/logout access, in-memory patient navigation, capability-aware operational visibility, responsive wrapping/focus styling, and preserved existing workflows. Evidence is local source/test/build verification and recorded human acceptance; it is not CI evidence and does not claim exhaustive accessibility or browser-matrix verification.

M9.2-UAT-O03 records a deferred refinement: opening “Mi perfil” may leave the previously selected patient navigation button active and its content visible beneath the profile. Complete profile presentation separation and active navigation styling are deferred to M9.6. Unsaved profile draft preservation during navigation remains implemented and must be preserved in that future increment.
