# STA

Kiosk name entry, TouchDesigner render hand-off and QR download.
Spec: `.scratch/sta-photo-booth/spec.md`.

- `backend/` — Rust/Axum API (MongoDB for sessions, MinIO for files)
- `frontend/` — Ionic Angular web app (served by Caddy as static files)
- `Caddyfile`, `docker-compose.yml` — the whole stack
- `dev/fake-touchdesigner/` — dev-only stand-in for TouchDesigner (Compose profile `dev`)
- `docs/touchdesigner.md` — hand-off note for the TouchDesigner developer (render + upload contracts)

## Run the stack

```sh
cp .env.example .env      # then edit; every setting is documented there
docker compose up --build
```

Caddy serves the app and proxies `/api/*` and `/public/*` to the backend and `/td/*` to
TouchDesigner (`TD_BASE_URL`), all on one origin. With the example `.env` open <http://localhost:18080/> for the kiosk name-entry
screen (page 1). `GET /api/health` reports whether the backend can reach MongoDB and
MinIO.

The full-name rule (trimmed, 1–60 characters, Unicode letters/marks, spaces, hyphens,
apostrophes `'` or `’`) lives in two places that must stay in step:
`backend/src/full_name.rs` and `frontend/src/app/name-entry/full-name.ts`.

The example `.env` sets `COMPOSE_PROFILES=dev` and points `TD_BASE_URL` at the **fake
TouchDesigner**: after a render request it waits `FAKE_TD_DELAY_MS` (default 5 s) and then
uploads a PNG, an H.264 MP4 and a `.tar.gz` for that session to the backend, so the
whole flow can be demoed without the installation (`docker compose logs fake-touchdesigner`
shows each render and upload result).

Page 2 polls `GET /api/kiosk/sessions/{uuid}` every 2 s until the upload has made the
session `ready`, then shows a QR code for `{origin}/s/{uuid}`, where `{origin}` is the
origin the kiosk loaded the app from — `https://{SITE_DOMAIN}` in production, since Caddy
serves the kiosk and the download page from the same site. Done, or 60 s without
interaction, returns to page 1. The upload endpoint (`POST /sessions/{uuid}/files`,
see `docs/touchdesigner.md`) streams each file part into MinIO in 8 MiB parts, so file
size doesn't drive memory use.

### For operators: cancelling a stuck session

If the waiting screen ("Creating your media…") never moves on, **press and hold the
top-left corner of the screen for about 3 seconds** (an invisible area roughly 120 × 120 px;
keep your finger still until the dialog appears). A **"Cancel and restart?"** dialog
appears: **Cancel and restart** cancels the session and returns the kiosk to the empty
name screen; **Keep waiting** closes the dialog and the kiosk carries on waiting. A
shorter press does nothing, so visitors won't trigger it by accident. The corner only
exists on the waiting screen (once the QR code shows, use **Done**). If the dialog says it
couldn't cancel, check the network and tap again.

A cancelled session (`POST /api/kiosk/sessions/{uuid}/cancel`, `pending` → `cancelled`)
can never be downloaded: TouchDesigner isn't told, its late upload gets a 409 and
nothing is stored, and the public routes treat it like an unknown session.

The **download page** (page 3, `/s/{uuid}`, mobile-first, public) reads
`GET /public/sessions/{uuid}` and shows a card per file: inline `<img>` for displayable
images, an inline `<video playsinline>` for MP4/WebM, an icon with name and size otherwise.
Each card has **Download** (`/public/sessions/{uuid}/files/{name}?download=1`, which adds
`Content-Disposition: attachment`) and, where the browser can share files, **Save/Share**
(fetches the file and opens the share sheet; if the browser refuses because the tap is too
long ago, it asks for a second tap, which shares the already-fetched file). File responses
support single byte ranges (206 / 416), which iOS Safari needs for inline video.
While the session is `pending` the API answers only `{status: "pending"}` (no name, no
files) and the page shows "Your files are still being created…", re-checking every 5 s
until the files appear. Unknown, expired, malformed and cancelled UUIDs get one
identical 404 on both public routes (`hidden()` in `backend/src/public.rs`), and the page
shows "This link has expired or doesn't exist".

**Retention:** visitor data is deleted automatically after `RETENTION_DAYS` (default 30).
At every startup the backend ensures the MinIO bucket exists, a MongoDB TTL index on
`sessions.createdAt` (`createdAt_ttl`) and a bucket lifecycle rule (`sta-retention`, whole
bucket) expiring objects after that many days. This is idempotent; changing
`RETENTION_DAYS` and restarting the backend updates the existing index and rule in place.
Expiry is not instant: MongoDB's TTL monitor runs about once a minute and MinIO's scanner
applies lifecycle rules in the background.

Production: clear `COMPOSE_PROFILES`, set `TD_BASE_URL` to the real TouchDesigner, set `SITE_DOMAIN`, leave `CADDY_SITE_ADDRESS` unset (Caddy then gets a
Let's Encrypt certificate for the domain) and use `CADDY_HTTP_PORT=80`,
`CADDY_HTTPS_PORT=443`.

## Tests

| Suite | Command | Needs |
|---|---|---|
| Seam A — backend HTTP API against real MongoDB + MinIO containers | `cd backend && cargo test` | Docker |
| Seam B — web app components with faked HTTP and clock | `cd frontend && npm test` | Node 22.22+ (`npm ci` first) |
| Fake TouchDesigner contract (dev tool) | `cd dev/fake-touchdesigner && npm test` | Node 22 (no deps) |

## Local development without Docker for the app

```sh
docker compose up -d mongodb minio backend fake-touchdesigner   # backend 127.0.0.1:18000, fake TD 127.0.0.1:18980
cd frontend && npm start   # http://localhost:14400, proxies /api, /public and /td
```
