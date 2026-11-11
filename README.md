# STA

Kiosk name entry, TouchDesigner render hand-off and QR download.
Spec: `.scratch/sta-photo-booth/spec.md`.

- `backend/` — Rust/Axum API (MongoDB for sessions, MinIO for files)
- `frontend/` — Ionic Angular web app (served by Caddy as static files)
- `Caddyfile`, `docker-compose.yml` — the whole stack

## Run the stack

```sh
cp .env.example .env      # then edit; every setting is documented there
docker compose up --build
```

Caddy serves the app and proxies `/api/*` and `/public/*` to the backend, all on one
origin. With the example `.env` open <http://localhost:18080/> for the kiosk name-entry
screen (page 1). `GET /api/health` reports whether the backend can reach MongoDB and
MinIO.

The full-name rule (trimmed, 1–60 characters, Unicode letters/marks, spaces, hyphens,
apostrophes `'` or `’`) lives in two places that must stay in step:
`backend/src/full_name.rs` and `frontend/src/app/name-entry/full-name.ts`.

Production: set `SITE_DOMAIN`, leave `CADDY_SITE_ADDRESS` unset (Caddy then gets a
Let's Encrypt certificate for the domain) and use `CADDY_HTTP_PORT=80`,
`CADDY_HTTPS_PORT=443`.

## Tests

| Suite | Command | Needs |
|---|---|---|
| Seam A — backend HTTP API against real MongoDB + MinIO containers | `cd backend && cargo test` | Docker |
| Seam B — web app components with faked HTTP and clock | `cd frontend && npm test` | Node 22.22+ (`npm ci` first) |

## Local development without Docker for the app

```sh
docker compose up -d mongodb minio backend   # backend on 127.0.0.1:18000
cd frontend && npm start                     # http://localhost:14400, proxies /api and /public
```
