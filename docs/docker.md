# Docker usage

Copying `.env.example` to `.env` is optional for the supported local defaults.
Use `.env` only when overriding local configuration values, and do not commit
`.env`.
The default Compose configuration uses local-only HTTP OIDC, development
credentials, and fictional Keycloak data; it is not a production deployment.

```sh
docker compose -p bookflow-demo up --build -d
docker compose -p bookflow-demo ps
docker compose -p bookflow-demo logs --tail 100 backend frontend database keycloak
docker compose -p bookflow-demo down
```

The frontend is available at `http://127.0.0.1:8081` and Keycloak at
`http://127.0.0.1:8180`. The application services are `frontend`, `backend`,
`keycloak`, and `database`; PostgreSQL is reachable only on the internal
Compose network. `backend-quality` is a profile-gated tools service and is not
part of the runtime topology.

The `bookflow-demo` project keeps PostgreSQL in a project-scoped Compose
volume. Existing installations using the former fixed historical volume name
are not automatically migrated; do not delete or modify those volumes as part
of startup. The command above stops containers without deleting the volume.

The default configuration does not automatically insert business fixtures.
The separate `scripts/keycloak-smoke.ps1` workflow provisions disposable demo
fixtures for its isolated smoke run.

## Opt-in evaluator demo

The normal runtime does not create business data. For a local evaluator demo,
start the runtime with a unique Compose project name, then explicitly run the
profile-gated provisioning service:

```sh
docker compose -p bookflow-demo up --build -d
COMPOSE_PROJECT_NAME=bookflow-demo BOOKFLOW_DEMO_TARGET=bookflow-demo \
  docker compose -p bookflow-demo --profile demo run --rm demo-provision
```

`demo-provision` waits for database readiness and completed backend bootstrap,
verifies the selected database name and user, and applies
`infra/fixtures/bookflow-demo.sql` in one transaction. It resolves the
bootstrapped operational identities by the configured OIDC issuer and stable
Keycloak subjects. Existing demo records are accepted only when their values,
roles, and professional linkage match the fixture; conflicting records fail.
The operation is repeatable and never deletes records or volumes.

The provisioning service requires both `COMPOSE_PROJECT_NAME` and
`BOOKFLOW_DEMO_TARGET` to equal `bookflow-demo` at provisioning time. The
documented `-p bookflow-demo` project name must also be used. This explicit
configuration boundary prevents an ordinary Compose project from invoking the
fixture accidentally; it does not provide cryptographic protection against an
operator who intentionally supplies the expected values or manually connects
to the database.

This is a local-only demonstration environment. Use a unique project name and
do not point the service at an existing application database. The service does
not publish a backend or database port. Verify health internally with:

```sh
docker compose -p bookflow-demo ps
docker compose -p bookflow-demo exec backend wget -qO- http://localhost:8080/health
docker compose -p bookflow-demo exec database pg_isready -U bookflow -d bookflow
```

The fixture creates a published clinic, professional, service, association,
Thursday weekly availability, clinic memberships, and professional-account
linkage. It does not create appointments or activate geographic snapshots.
Choose a future Thursday when testing availability and booking. The patient is
still provisioned through the normal authenticated application path.

Stop and restart safely without deleting the project volume:

```sh
docker compose -p bookflow-demo down
docker compose -p bookflow-demo up -d
```
