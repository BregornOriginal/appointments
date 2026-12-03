# Docker usage

Copy `.env.example` to `.env` and set non-secret local values as needed. Do not commit `.env`.

```sh
docker compose build
docker compose up --build
docker compose ps
docker compose down
```

The application services are `frontend`, `backend`, and `database`. PostgreSQL is reachable only on the internal Compose network and keeps data in `postgres_data`. `backend-quality` is a profile-gated tools service and is not part of the production runtime topology.
