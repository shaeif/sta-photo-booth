# 04: Upload → ready → QR code

**What to build:** TouchDesigner delivers all of a session's files in one **upload** (`POST /sessions/{uuid}/files`, `multipart/form-data` with `fullName` + file parts, any content type), streamed into MinIO without buffering whole files in memory. When the request completes, the session becomes `ready`. Meanwhile page 2 polls the session status every 2 s with no automatic timeout; on `ready` it shows a QR code for `https://{SITE_DOMAIN}/s/{uuid}` with the instruction "Scan with your phone camera to get your files", a Done button, and a 60 s auto-return to page 1.

**Blocked by:** 02 (Visitor registers a session)

**Status:** ready-for-agent

- [ ] Upload streams files into MinIO keyed by session UUID and records `{name, contentType, size}` per file
- [ ] Session transitions `pending` → `ready` only after the whole upload is stored; `readyAt` set
- [ ] Upload for an unknown session → 404; upload when session is not `pending` (e.g. second upload) → 409
- [ ] `GET /api/kiosk/sessions/{uuid}` → `{uuid, status}`; 404 if unknown
- [ ] Page 2 polls every 2 s indefinitely while `pending`
- [ ] On `ready`, page 2 shows the QR code encoding the correct URL plus instruction text and a Done button
- [ ] Done, or 60 s without interaction, returns to a cleared page 1
- [ ] With the fake TouchDesigner (if 03 is done), the full flow page 1 → QR works end to end
- [ ] Seam A tests: register → upload → `ready`, unknown 404, second upload 409, a large file uploads without excessive memory use
- [ ] Seam B tests (fake clock): 2 s polling, QR appears with correct URL, Done and 60 s reset
