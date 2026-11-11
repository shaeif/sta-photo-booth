# 03: Render request to TouchDesigner (+ fake TouchDesigner)

**What to build:** After the session is registered, the kiosk sends the **render request** `{uuid, fullName}` to TouchDesigner, same-origin via Caddy (`/td/render` forwarded to `TD_BASE_URL` + `/render`), so TouchDesigner needs no CORS. Registration always happens first; the render request is only sent if registration succeeded. If the render request fails, page 1 shows the error. Include a dev-only **fake TouchDesigner** service in Compose that accepts `POST /render`, replies 202, and after a short delay uploads a few sample files (an image, an MP4, and a non-previewable file) to the backend's upload endpoint — so the whole flow can be demoed without the real installation. Also write the hand-off note for the TouchDesigner developer.

**Blocked by:** 02 (Visitor registers a session)

**Status:** ready-for-agent

- [ ] After successful registration the kiosk calls `/td/render` with `{uuid, fullName}`; Caddy forwards it to TouchDesigner's `POST /render`
- [ ] No render request is sent when registration fails
- [ ] A failed render request (non-2xx or network error) shows the error on page 1 with the name preserved; the orphan `pending` session is left to expire
- [ ] Fake TouchDesigner runs in a dev-only Compose profile, replies 202, then uploads sample files for that UUID after a configurable delay
- [ ] A TouchDesigner developer note documents: `POST /render` contract (`{uuid, fullName}` → 202), the upload contract (single multipart request to the backend's VPN address), H.264 MP4 recommendation, and the 60-character name limit
- [ ] Seam B tests cover call ordering (backend strictly before render request), no render on registration failure, and error on render failure
