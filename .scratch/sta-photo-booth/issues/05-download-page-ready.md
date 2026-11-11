# 05: Download page — ready state

**What to build:** Scanning the QR code opens the **download page** (page 3, `/s/{uuid}`) on the visitor's phone over public HTTPS. It greets them ("Hi {fullName}, here are your files") and shows a card per file: inline image preview for displayable images, inline video player for MP4/WebM, and an icon with name and human-readable size for anything else. Each card has **Download** and **Save/Share** (Web Share API with the file; hidden when the browser can't share files). Behind it, public read-only routes are forwarded by Caddy to the backend.

**Blocked by:** 04 (Upload → ready → QR code)

**Status:** done

- [x] `GET /public/sessions/{uuid}` for a `ready` session → `{fullName, status: "ready", files: [{name, contentType, size}]}`
- [x] `GET /public/sessions/{uuid}/files/{name}` streams the object with correct content type and `Content-Length`, supports HTTP range requests, and adds `Content-Disposition: attachment` with `?download=1`
- [x] Caddy forwards `/public/*` and serves `/s/*` to everyone
- [x] Page 3 is mobile-first and shows the greeting and one card per file with the correct preview type
- [x] Download saves the file; Save/Share opens the share sheet where supported and is hidden otherwise
- [x] Videos play inline on iOS Safari (range requests verified) — range requests verified through Caddy → backend (206 for `bytes=0-1`, Content-Range, Content-Length, no gzip); **still needs a check on a real iPhone**
- [x] No "download all"/ZIP
- [x] Seam A tests: file list, byte-identical download, range request, `?download=1` header
- [x] Seam B tests: greeting, preview vs icon per content type, Save/Share visibility
