# Connecting STA to the real TouchDesigner

How to switch a running STA stack from the **fake TouchDesigner** (development) to the
**real TouchDesigner machine**, and how to test it on the LAN. This guide is for whoever
runs the server. The TouchDesigner developer's side — what their endpoint must accept and
how to upload — is in [`touchdesigner.md`](touchdesigner.md).

The examples use this dev server's values: server `192.168.10.94`, Compose project
`sta-dev` (`docker compose -p sta-dev …`). On another server use its address and the
project name you started the stack with (plain `docker compose` if you didn't pass `-p`).

## How the two sides talk

```
iPad ──POST /td/render──▶ Caddy ──POST /render──────────────▶ TouchDesigner
                                                                  │ renders
Backend ◀──POST /sessions/{uuid}/files (one multipart request)───┘
```

Traffic goes **both ways**, so two things must be configured:

1. **STA → TouchDesigner:** Caddy forwards the kiosk's render request to `TD_BASE_URL`.
2. **TouchDesigner → STA:** TouchDesigner uploads the files, either straight to the
   backend port (the production design) or, on the LAN, through Caddy's web port.

## Addresses on this server

| What | Address |
|---|---|
| Kiosk (iPad) and download pages, HTTP | `http://192.168.10.94:18080` |
| Kiosk and download pages, HTTPS (needed for **Save Image / Save Video** on phones) | `https://192.168.10.94:18443` |
| Visitor download page (the QR code) | `{kiosk origin}/s/{uuid}` |
| TouchDesigner upload, backend port | `http://192.168.10.94:18000/sessions/{uuid}/files` |
| TouchDesigner upload, through Caddy (if `CADDY_UPLOAD_IP` allows it) | `http://192.168.10.94:18080/sessions/{uuid}/files` |
| Backend health | `http://192.168.10.94:18000/api/health` |
| Request viewer (dev only) | `http://192.168.10.94:18900` |

The QR code uses the address the kiosk page was opened from: open the kiosk over HTTPS
if visitors should get Save Image / Save Video.

## What you need

| Item | Example | Where it goes |
|---|---|---|
| TouchDesigner's IP and port | `192.168.10.50:9980` | `TD_BASE_URL` |
| This server's address that TouchDesigner can reach (LAN now, VPN IP in production) | `192.168.10.94` | `BACKEND_PUBLISH_ADDR` |
| Backend port | `18000` (temporary) | `BACKEND_PUBLISH_PORT` |
| TouchDesigner's network, if it uploads through Caddy | `192.168.10.0/24 10.0.0.0/24` | `CADDY_UPLOAD_IP` |

## 1. Edit `.env`

In the repo root, change these lines in `.env` (create it from `.env.example` if it
doesn't exist):

```sh
# STA -> TouchDesigner: scheme://host:port only — no path, no trailing slash
TD_BASE_URL=http://192.168.10.50:9980

# No "dev" = don't start the fake TouchDesigner ("monitor" = request viewer)
COMPOSE_PROFILES=monitor

# TouchDesigner -> STA: publish the backend on an address TouchDesigner can reach.
# It must be an address of this server, or the backend won't start.
BACKEND_PUBLISH_ADDR=192.168.10.94
BACKEND_PUBLISH_PORT=18000

# Optional: also accept uploads on the web ports (18080/18443) from these networks
CADDY_UPLOAD_IP="192.168.10.0/24 10.0.0.0/24"
```

Leave everything else as it is.

## 2. Apply the change

```sh
cd /path/to/STA   # the repo root
docker compose -p sta-dev --profile dev stop fake-touchdesigner   # only if it was running
docker compose -p sta-dev up -d
```

This recreates Caddy and the backend with the new settings. Your data (MongoDB, MinIO)
is kept.

## 3. Tell the TouchDesigner developer

Send them [`touchdesigner.md`](touchdesigner.md) plus the upload address for this setup:

```
POST http://192.168.10.94:18000/sessions/{uuid}/files
```

(or port `18080` if `CADDY_UPLOAD_IP` covers their machine). That doc's examples use
port 8080; on this server use the port above. Key points for them:

- `POST /render` receives JSON `{ "uuid": "...", "fullName": "..." }` and must reply
  **`202` immediately**, then render in the background. The kiosk waits on page 1 until
  that reply arrives.
- The `{uuid}` in the upload URL is the one from `/render`. Any other ID gets `404`.
- Upload **all files in one** `multipart/form-data` request, each part with a filename.
  Any failure (5xx, dropped connection) means resend the whole set.
- Export videos as **H.264 MP4** so every phone can play and save them; `.mov` works on
  iPhones but often not on Android.

## 4. Test it without the iPad

Run on the server. Each step prints the HTTP status on the last line. The kiosk routes
only answer addresses in `KIOSK_IP`; from anywhere else they return `403`.

```sh
U=$(cat /proc/sys/kernel/random/uuid)

# Register a session (expect 201). Names: letters, spaces, hyphens, apostrophes only.
curl -s -w "\n%{http_code}\n" -H 'content-type: application/json' \
  -d "{\"uuid\":\"$U\",\"fullName\":\"Test Visitor\"}" \
  http://localhost:18080/api/kiosk/sessions

# Send the render request through Caddy to TouchDesigner (expect 202)
curl -s -w "\n%{http_code}\n" -H 'content-type: application/json' \
  -d "{\"uuid\":\"$U\",\"fullName\":\"Test Visitor\"}" \
  http://localhost:18080/td/render

# After TouchDesigner has uploaded, this shows "status":"ready" and the files
curl -s http://localhost:18080/public/sessions/$U; echo
```

Check that TouchDesigner can reach the backend by running this **from the TouchDesigner
machine**. Expect `200` and `{"status":"ok",…}`; `503` means the backend is up but MongoDB
or MinIO isn't; a timeout means the network blocks it:

```sh
curl -s -w "\n%{http_code}\n" http://192.168.10.94:18000/api/health
```

To watch requests and sessions live while testing, open the request viewer
(`http://192.168.10.94:18900`). It lists every request Caddy handles and each session's
status; uploads to the backend port show up as a session turning `ready`.

## HTTPS on the LAN (testing Save Image / Save Video)

Phones only offer Save Image / Save Video on HTTPS pages. Without a domain, Caddy can serve the LAN
IP with its own certificate:

```sh
CADDY_SITE_ADDRESS="https://192.168.10.94, http://192.168.10.94, :80"
CADDY_DEFAULT_SNI=192.168.10.94
CADDY_GLOBAL_OPTIONS="auto_https disable_redirects"   # keep plain HTTP working too
```

Then `docker compose -p sta-dev up -d caddy`. Test phones must trust Caddy's root
certificate, or they show a warning and don't offer Save Image / Save Video:

```sh
docker cp sta-dev-caddy-1:/data/caddy/pki/authorities/local/root.crt sta-caddy-root.crt
```

- **iPhone:** open the file, install the profile (Settings → General → VPN & Device
  Management), then enable full trust (Settings → General → About → Certificate Trust
  Settings).
- **Android:** Settings → Security → Encryption & credentials → Install a certificate →
  CA certificate.

This is for test phones only; visitors need a real domain (Let's Encrypt).

## Troubleshooting

| Symptom | Likely cause |
|---|---|
| Render request returns `502` | Caddy can't reach `TD_BASE_URL`: wrong IP/port, TouchDesigner not listening, or a firewall between them. |
| Kiosk stuck on page 1 after Continue | TouchDesigner isn't replying `202` promptly; it must answer before rendering. |
| Page 2 / download page spins forever | TouchDesigner never uploaded, or the upload failed. Check its logs, the request viewer, and `docker compose -p sta-dev logs backend`. |
| Upload gets `405` | Sent to the web port (18080/18443) from an address not in `CADDY_UPLOAD_IP`. Use the backend port, or add that network. |
| Upload gets `404` | Wrong UUID (not the one from `/render`), or the session was never registered or has expired (72 hours after its upload, or after registration if nothing was uploaded). |
| Upload gets `409` | Session already `ready` or cancelled by the operator. Log it; don't retry. |
| Upload gets `413` | More than `MAX_SESSION_FILES` files or `MAX_SESSION_BYTES` in total (defaults: 50 files, 2 GB). |
| Upload or health check times out from the TouchDesigner machine | `BACKEND_PUBLISH_ADDR` is still `127.0.0.1`, a firewall blocks the port, or the two networks aren't routed to each other. |
| `docker compose up` fails with `cannot assign requested address` | `BACKEND_PUBLISH_ADDR` isn't an address of this server (typo, or the VPN interface isn't up yet). |
| Kiosk API or `/td/render` returns `403` | The client isn't in `KIOSK_IP`. |
| Phone shows Download but no Save Image / Save Video | The page was opened over HTTP, or the phone doesn't trust the certificate. |

## Switching back to the fake TouchDesigner

```sh
TD_BASE_URL=http://fake-touchdesigner:9980
COMPOSE_PROFILES=dev,monitor
BACKEND_PUBLISH_ADDR=127.0.0.1
```

Then run `docker compose -p sta-dev up -d`.

## Before go-live

Publishing the backend on a network address lets **any device on that network** call it
directly, which bypasses Caddy's iPad-only filter. That's fine for testing; for
production, restrict the backend port to TouchDesigner's IP with the firewall rule in
[`go-live-checklist.md`](go-live-checklist.md), and use the server's VPN address in
`BACKEND_PUBLISH_ADDR`. Also leave `CADDY_UPLOAD_IP`, `CADDY_DEFAULT_SNI` and
`CADDY_GLOBAL_OPTIONS` unset, keep `COMPOSE_PROFILES` empty (no fake TouchDesigner, no
request viewer), and use a real domain so visitors get a trusted certificate.
