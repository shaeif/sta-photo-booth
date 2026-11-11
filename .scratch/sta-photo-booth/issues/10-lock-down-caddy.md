# 10: Lock down Caddy + go-live checklist

**What to build:** Only Caddy faces the internet, and only the iPad can use the kiosk. Caddy restricts pages 1–2, `/api/kiosk/*` and `/td/*` to `KIOSK_IP` (everyone else gets 403) while `/s/*`, static assets and `/public/*` stay open, and obtains HTTPS certificates automatically for `SITE_DOMAIN`. The backend listens only on the VPN address (for TouchDesigner's uploads); MongoDB and MinIO are internal to the Compose network. Done last so development from a laptop isn't blocked by the filter.

**Blocked by:** 03 (Render request to TouchDesigner), 05 (Download page — ready state), 07 (Operator cancel)

**Status:** done

- [x] Requests to pages 1–2, `/api/kiosk/*`, `/td/*` from any IP other than `KIOSK_IP` → 403 — deny-by-default Caddyfile (also `/api/*` and unknown paths); `dev/verify-caddy.sh <url> outsider`
- [x] `/s/*`, static assets and `/public/*` work from any IP — verified with curl and page 3 in a headless browser from a non-kiosk address
- [x] Kiosk API request bodies are size-limited at Caddy — 16 KB on `/api/*` and `/td/*` (413, also for chunked bodies)
- [x] Automatic Let's Encrypt HTTPS for `SITE_DOMAIN` (placeholder supported until a real domain exists) — site address = `SITE_DOMAIN` in `.env.production.example`; Caddy enables LE management + HTTP→HTTPS redirect (verified with the placeholder; real certificate is a go-live check). Dev-only `CADDY_SITE_ADDRESS=localhost` = internal-CA HTTPS
- [x] Only Caddy publishes public ports; backend binds to the VPN interface; MongoDB and MinIO publish no host ports — `dev/check-compose-prod.sh`
- [x] The fake TouchDesigner is excluded from the production profile — `COMPOSE_PROFILES=` in `.env.production.example`; checked by `dev/check-compose-prod.sh`
- [x] A written manual checklist with `curl` commands (from outside and from the iPad's IP) verifies every rule above, plus Guided Access and Home Screen setup steps for the iPad — `docs/go-live-checklist.md` (also the real-iPhone checks left from ticket 05)
