# BookFlow

BookFlow is an appointment management and clinic administration platform under active development. It combines a React/TypeScript client, a Rust/Axum API, PostgreSQL persistence, and Keycloak/OIDC authentication.

This README is an intermediate project and evaluator guide. It documents the current implementation and its evidence limits rather than claiming production readiness.

## Project Overview

BookFlow supports patient-facing booking, public clinic discovery, clinic operations, platform administration, and controlled geographic-directory preparation. Keycloak authenticates external users. BookFlow owns local identity mapping, memberships, authorization, clinic isolation, and auditability.

## Core Features

- Patient identity provisioning, profile management, and patient-scoped appointments.
- Public published-clinic, directory, and availability reads.
- Global clinic administration and publication lifecycle.
- Clinic memberships and role-aware operational workspaces.
- Professional, service, association, schedule, and professional-account linkage management.
- PostgreSQL temporal booking integrity using timezone-aware instants and `[start, end)` intervals.
- Geographic acquisition, preparation, validation, admission, lifecycle, provenance, and catalog boundaries in the backend.
- Local Docker Compose runtime with Keycloak/OIDC demonstration configuration.

The existence of a route, module, fixture, or test is repository evidence; it is not by itself proof of current operational acceptance.

## Quick Start

### Prerequisites

You need:

- Git.
- Docker Engine or Docker Desktop with Docker Compose.
- A browser.

Native Rust, Node.js, PostgreSQL, and Keycloak installations are not required for the Docker-based procedure.

### Clone the repository

```bash
git clone --branch feat/bookflow-rust-foundation https://github.com/BregornOriginal/appointments.git
cd appointments
```

On Windows PowerShell:

```powershell
git clone --branch feat/bookflow-rust-foundation https://github.com/BregornOriginal/appointments.git
Set-Location appointments
```

### Local configuration

The supported local defaults work without creating `.env`. `.env.example` is a template for optional local overrides; copy it only when you need to change configuration. Do not commit `.env`.

The default runtime uses fictional local credentials, HTTP OIDC, and development settings. It is not a production deployment.

### Start the runtime

Reserve the Compose project name `bookflow-demo` and its volume for this demo environment. Do not point the demo provisioning service at an existing application database.

```bash
docker compose -p bookflow-demo up --build -d
```

The default runtime publishes:

- Browser application: `http://localhost:8081`
- Keycloak browser endpoint: `http://localhost:8180`

Compose binds these services to IPv4 loopback (`127.0.0.1`) on the host. The
canonical browser URL remains `localhost`; the internal diagnostic commands
below use container-local addresses and do not depend on the browser URL.

The backend and PostgreSQL ports are internal to Compose.

### Provision the evaluator demo

Provisioning is explicit and opt-in. It creates the published clinic, professional, service, Thursday schedule, memberships, and professional-account linkage. It does not create appointments or activate geographic snapshots.

Bash/Linux/WSL2:

```bash
COMPOSE_PROJECT_NAME=bookflow-demo BOOKFLOW_DEMO_TARGET=bookflow-demo \
  docker compose -p bookflow-demo --profile demo run --rm demo-provision
```

Windows PowerShell:

```powershell
$env:COMPOSE_PROJECT_NAME = "bookflow-demo"
$env:BOOKFLOW_DEMO_TARGET = "bookflow-demo"
docker compose -p bookflow-demo --profile demo run --rm demo-provision
```

The provisioning service checks the project and target markers, database name and user, and completed administrative bootstrap before mutating data. The fixture is transactional, repeatable, and rejects inconsistent existing records. The target markers reduce accidental invocation; they are not an independent security boundary against an operator with database access.

### Verify health

```bash
docker compose -p bookflow-demo ps
docker compose -p bookflow-demo exec backend wget -qO- http://localhost:8080/health
docker compose -p bookflow-demo exec database pg_isready -U bookflow -d bookflow
```

Open `http://localhost:8081` in a browser. This README does not claim that the complete visual authentication and booking walkthrough has been validated in a fresh environment.

### Stop and restart safely

```bash
docker compose -p bookflow-demo down
docker compose -p bookflow-demo up -d
```

These commands stop and restart the project without deleting its PostgreSQL volume. Do not use `down -v`, Docker prune, or volume deletion as routine troubleshooting.

## Demo Accounts

The local Keycloak realm contains intentionally disposable accounts:

| Username | Password | Expected BookFlow use |
|---|---|---|
| `patient` | `local-only-password` | Patient workspace and booking |
| `global-admin` | `global-admin-local-only` | Platform administration |
| `clinic-owner` | `clinic-owner-local-only` | Clinic owner operations |
| `secretary` | `secretary-local-only` | Secretary clinic operations |
| `professional` | `professional-local-only` | Professional workspace |

These credentials are for the local imported realm only. They must never be used as production credentials.

Keycloak identities and BookFlow authorization are separate. The backend administrative bootstrap creates local mappings for the administrative and operational identities. The opt-in demo fixture then creates the demo clinic memberships and professional-account linkage. Authentication alone does not grant clinic capabilities.

## Using BookFlow

The demo fixture uses:

- Clinic slug: `bookflow-demo`
- Clinic name: `BookFlow Demo Clinic`
- Time zone: `UTC`
- Professional: `Dra. Ana Demo`
- Service: `Consulta general`
- Duration: 30 minutes
- Weekly availability: Thursday, `09:00–17:00` UTC

A representative walkthrough is:

1. Open the public clinic directory and inspect the published demo clinic.
2. Sign in as `patient` and use the normal application provisioning path.
3. Complete or inspect the patient profile workspace.
4. Select the demo clinic, professional, service, and a future Thursday.
5. Inspect availability and submit a booking for a valid future slot.
6. Sign in as `global-admin` to inspect platform administration.
7. Sign in as `clinic-owner`, `secretary`, or `professional` to inspect their clinic-scoped workspaces and capability boundaries.

Do not hard-code an appointment date. The recurring Thursday schedule is the stable fixture; select a future Thursday at evaluation time. Patient identity is derived by the backend from the authenticated request and is not a client booking field.

## System Architecture

```mermaid
flowchart LR
    Browser[Browser]
    Frontend[React TypeScript frontend<br/>Nginx host :8081 / internal :8080]
    Backend[Rust Axum backend<br/>internal :8080]
    Keycloak[Keycloak OIDC<br/>host :8180 / internal :8080]
    Services[Application services]
    Domain[Domain rules]
    Persistence[SQLx persistence<br/>ordered migrations]
    Database[(PostgreSQL<br/>Compose volume)]
    Demo[Opt-in demo-provision<br/>Compose demo profile]
    Fixture[Transactional demo fixture SQL]

    Browser -->|http://localhost:8081| Frontend
    Browser -->|http://localhost:8180| Keycloak
    Frontend -->|Nginx proxy /api/*| Backend
    Backend -->|OIDC discovery and JWKS| Keycloak
    Backend --> Services
    Services --> Domain
    Services --> Persistence
    Persistence --> Database
    Demo -->|internal PostgreSQL connection| Database
    Fixture --> Demo
```

The normal runtime is `frontend`, `backend`, `keycloak`, and `database`.
Nginx listens on internal port `8080` and proxies `/api/*` to the backend's
internal port `8080`. Host ports are `8081` for the frontend and `8180` for
Keycloak. `demo-provision` is profile-gated and one-shot; it is not part of
normal startup. PostgreSQL is internal to the Compose network. Keycloak
authenticates users, while BookFlow resolves local identities and enforces
authorization.

## Technology Stack

- Frontend: React 18, TypeScript, Vite, Tailwind CSS, Keycloak JavaScript client.
- Backend: Rust, Tokio, Axum, SQLx.
- Database: PostgreSQL 17 with reviewable SQL migrations and PostgreSQL-native temporal constraints.
- Identity: Keycloak 26.8.2 with OIDC Authorization Code Flow and PKCE.
- Runtime: Docker Compose.
- Frontend tests: Vitest and Testing Library/jsdom configuration.
- Backend tests: Rust unit, HTTP, persistence, authorization, migration, and concurrency tests.

## Security & Data Integrity

- Keycloak/OIDC is the external identity boundary.
- BookFlow owns local identity mappings, global authority, clinic memberships, authorization, and audit records.
- Authorization is deny-by-default and clinic-scoped.
- Appointment creation derives the patient from authenticated identity; clients must not submit `patient_id`.
- Appointment intervals use timezone-aware instants and `[start, end)` semantics.
- PostgreSQL exclusion constraints provide the final concurrent overlap guarantee.
- Conflicting availability is documented as HTTP `409` with `appointment_conflict`.
- Geographic preparation, provenance, admission, activation, and lifecycle are distinct operations.

The local HTTP and development credentials are intentionally unsuitable for production. The repository does not claim comprehensive security validation or production deployment readiness.

## Agentic Software Engineering

BookFlow originated as an academic software-engineering project. Its
engineering methodology is documented separately from the product capabilities
described above.

BookFlow follows a Hybrid Specification-Driven Development lifecycle:

1. Specification and approved scope.
2. Context analysis and authority selection.
3. Narrow implementation.
4. Proportionate verification.
5. Independent review.
6. Human approval.
7. Authorized GitHub checkpoint.

Repository governance is defined by [`AGENTS.md`](AGENTS.md). The repository contains eight specialized Agent Skills:

- Backend
- Database
- Frontend
- Security
- Testing
- Geography
- API Contracts
- Review

These Skills are reusable engineering procedures, not autonomous agents. They are selectively loaded according to responsibility; automatic activation and measured agent effectiveness are not claimed.

## Quality Engineering

GitHub Actions is the primary automated quality evidence source. The repository also provides local and Docker-based commands:

```bash
npm run quality:format
npm run quality:lint
npm run quality:security
npm run quality:test
npm run quality:coverage
```

Run these commands from the repository root. They require npm and Docker
Compose. The root scripts invoke frontend checks and the profile-gated Docker
`backend-quality` service with disposable PostgreSQL. There is no separate
`quality:all` script in the inspected package configuration; use
[`docs/quality.md`](docs/quality.md) for specialized procedures and the
documented aggregate sequence.

Evidence categories remain distinct:

- Source or migration inspection does not prove execution.
- Test existence does not prove a test passed.
- Local execution is not CI execution.
- CI execution is not functional acceptance.
- Functional acceptance is not UAT.
- Historical CI or UAT records are not current verification for every commit.

## Repository Structure

```text
backend/              Rust/Axum API, domain services, SQLx persistence, migrations, tests
frontend/             React/TypeScript application, API client, workspaces, tests
infra/fixtures/       Local business and evaluator demo fixtures
infra/keycloak/       Local Keycloak realm and isolated configuration
docs/                 Architecture, domain, API, quality, migration, UAT, and geography documents
scripts/              Specialized verification and smoke procedures
compose.yaml          Normal runtime and opt-in demo provisioning service
```

## Technical Documentation

- [Architecture](docs/architecture.md)
- [Domain rules](docs/domain-rules.md)
- [API contracts](docs/api-contracts.md)
- [OpenAPI specification](docs/openapi.yaml)
- [Docker usage](docs/docker.md)
- [Quality commands](docs/quality.md)
- [Geographic directory architecture](docs/geographic-directory-architecture.md)
- [Database migrations 0014–0019](docs/database-migrations-0014-0019.md)
- [PostgreSQL temporal integrity ADR](docs/adr/0001-postgresql-temporal-integrity.md)
- [M6 UAT guide](docs/m6-uat-guide.md)
- [Development summary](docs/development-summary.md)
- [Local Keycloak notes](infra/keycloak/README.md)

## Troubleshooting

### Ports are already in use

The default frontend and Keycloak ports are `8081` and `8180`. Check for an existing process or BookFlow environment before starting. Do not stop an existing operational environment or introduce undocumented port overrides for an evaluation run.

### The application starts with no clinic data

Normal Compose startup intentionally does not insert business fixtures. Run the explicit provisioning command with both required markers and the exact `bookflow-demo` project name.

### Login succeeds but API requests are unauthorized

Check that the local realm, issuer, audience, and frontend Keycloak URL use the default `bookflow-local` configuration. Keycloak authentication does not itself create clinic membership capabilities.

### Demo provisioning rejects the target

Confirm that both environment variables are set in the same shell that invokes the provisioning command:

```text
COMPOSE_PROJECT_NAME=bookflow-demo
BOOKFLOW_DEMO_TARGET=bookflow-demo
```

### Existing demo records are inconsistent

The fixture intentionally fails rather than silently changing existing roles or records. Preserve the data and investigate the conflict; do not delete the volume as routine troubleshooting.

### Geographic data is unavailable

The checked-in georef files support preparation and frontend catalog tests. Demo provisioning does not activate an authoritative geographic snapshot. Consult [geographic directory architecture](docs/geographic-directory-architecture.md) for the controlled lifecycle and evidence limitations.

## Development Status

BookFlow remains under active development. The current opt-in demo provisioning mechanism has been locally verified within its limited scope, including initial provisioning, repeat provisioning, target rejection, role-conflict rejection, health checks, and safe shutdown/restart.

The following remain explicitly limited or pending:

- Full visual authentication, profile, and booking walkthrough for this demo environment is not yet validated.
- Demo provisioning does not activate geographic snapshots.
- Comprehensive UAT remains pending.
- Production deployment and hardened secret management are not established.

These statements are evidence limitations, not a measured product-completion percentage or a final release assessment.

## Author & License

The MIT license attributes the original repository copyright to Julio
Gagliardi. BookFlow development authorship is not independently established by
the inspected repository evidence and is not asserted here.

BookFlow is distributed under the [MIT License](LICENSE).
