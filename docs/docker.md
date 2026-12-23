# Docker usage

Copy `.env.example` to `.env` and set local values as needed. Do not commit `.env`.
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
