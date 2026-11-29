# STA

Kiosk name entry, TouchDesigner render hand-off and QR download.
Spec: `.scratch/sta-photo-booth/spec.md`.

- `backend/` — Rust/Axum API (MongoDB for sessions, MinIO for files)
- `frontend/` — Ionic Angular web app (served by Caddy as static files)
- `Caddyfile`, `docker-compose.yml` — the whole stack
- `dev/fake-touchdesigner/` — dev-only stand-in for TouchDesigner (Compose profile `dev`)
- `docs/touchdesigner.md` — hand-off note for the TouchDesigner developer (render + upload contracts)
- `docs/touchdesigner-setup.md` — connecting a running stack to the real TouchDesigner machine (`.env` changes, tests, troubleshooting)
- `docs/go-live-checklist.md` — manual production checks (curl, HTTPS, iPad Guided Access / Home Screen, real-phone checks)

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

**Retention:** visitor data is deleted automatically `RETENTION_HOURS` (default 72) after
each upload. Every session stores an `expiresAt`: `createdAt + RETENTION_HOURS` on
registration (so a render that never arrives is cleaned up), reset to
`readyAt + RETENTION_HOURS` by TouchDesigner's upload. At every startup the backend ensures
the MinIO bucket exists, a MongoDB TTL index on `sessions.expiresAt` (`expiresAt_ttl`,
`expireAfterSeconds: 0`; the older `createdAt_ttl` index is dropped and older sessions get
an `expiresAt`), and a bucket lifecycle rule (`sta-retention`, whole bucket) expiring objects
that many hours after upload, rounded up to whole days (72 h = 3 days). This is idempotent.
A changed `RETENTION_HOURS` applies to sessions registered or uploaded after the restart.
Deletion is not instant (MongoDB's TTL monitor runs about once a minute, MinIO's scanner in
the background), so the public routes hide a session the moment its `expiresAt` passes.
The download page shows a small live "Deleted in 71h 59m 58s" countdown from `expiresAt`
and switches to the expired message when it reaches zero.

## Access rules and production

Caddy is the only internet-facing service and is deny-by-default: `/public/*`, `/s/*`
(page 3) and the app's static files are open to everyone; everything else — pages 1–2
(`/`, `/waiting/*`, any other path), `/api/*` (incl. `/api/kiosk/*`) and `/td/*` —
answers **403** unless the request comes from `KIOSK_IP`. Kiosk request bodies are capped
at 16 KB. The app's JavaScript stays public because page 3 shares the bundle with pages
1–2; the kiosk API and render routes are the real protection (details in
`docs/go-live-checklist.md`). The example `.env` sets `KIOSK_IP=private_ranges`
(**dev only**) so a laptop can use the kiosk; set a single IP there to try the filter.

Production: start from `.env.production.example` (no Compose profiles, so no fake
TouchDesigner; `CADDY_SITE_ADDRESS` unset, so Caddy serves `SITE_DOMAIN` with automatic
Let's Encrypt HTTPS on ports 80/443; backend published only on `BACKEND_PUBLISH_ADDR`,
the server's VPN address; MongoDB and MinIO publish no ports), replace the placeholders,
then follow `docs/go-live-checklist.md`.

Dev-only HTTPS without a domain: `CADDY_SITE_ADDRESS=localhost` makes Caddy serve HTTPS
from its internal CA (root cert at `/data/caddy/pki/authorities/local/root.crt` in the
caddy container).

## Tests

| Suite | Command | Needs |
|---|---|---|
| Seam A — backend HTTP API against real MongoDB + MinIO containers | `cd backend && cargo test` | Docker |
| Seam B — web app components with faked HTTP and clock | `cd frontend && npm test` | Node 22.22+ (`npm ci` first) |
| Fake TouchDesigner contract (dev tool) | `cd dev/fake-touchdesigner && npm test` | Node 22 (no deps) |
| Caddy access rules against a running stack (real requests) | `dev/verify-caddy.sh <base-url> outsider` (client is not `KIOSK_IP`) / `... kiosk` (client is `KIOSK_IP`); `CURL_OPTS` for extra curl flags | running stack, curl |
| Production Compose config (no containers started) | `dev/check-compose-prod.sh [env-file]` (default `.env.production.example`) | Docker Compose, jq |

## Local development without Docker for the app

```sh
docker compose up -d mongodb minio backend fake-touchdesigner   # backend 127.0.0.1:18000, fake TD 127.0.0.1:18980
cd frontend && npm start   # http://localhost:14400, proxies /api, /public and /td
```
