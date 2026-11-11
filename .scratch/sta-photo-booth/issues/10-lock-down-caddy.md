# 10: Lock down Caddy + go-live checklist

**What to build:** Only Caddy faces the internet, and only the iPad can use the kiosk. Caddy restricts pages 1–2, `/api/kiosk/*` and `/td/*` to `KIOSK_IP` (everyone else gets 403) while `/s/*`, static assets and `/public/*` stay open, and obtains HTTPS certificates automatically for `SITE_DOMAIN`. The backend listens only on the VPN address (for TouchDesigner's uploads); MongoDB and MinIO are internal to the Compose network. Done last so development from a laptop isn't blocked by the filter.

**Blocked by:** 03 (Render request to TouchDesigner), 05 (Download page — ready state), 07 (Operator cancel)

**Status:** ready-for-agent

- [ ] Requests to pages 1–2, `/api/kiosk/*`, `/td/*` from any IP other than `KIOSK_IP` → 403
- [ ] `/s/*`, static assets and `/public/*` work from any IP
- [ ] Kiosk API request bodies are size-limited at Caddy
- [ ] Automatic Let's Encrypt HTTPS for `SITE_DOMAIN` (placeholder supported until a real domain exists)
- [ ] Only Caddy publishes public ports; backend binds to the VPN interface; MongoDB and MinIO publish no host ports
- [ ] The fake TouchDesigner is excluded from the production profile
- [ ] A written manual checklist with `curl` commands (from outside and from the iPad's IP) verifies every rule above, plus Guided Access and Home Screen setup steps for the iPad
