Status: ready-for-agent

# Spec: STA — kiosk name entry, TouchDesigner render hand-off, QR download

## Problem Statement

A venue runs an installation built in TouchDesigner (by a separate developer) that produces personalised media — one or more images and videos — for each visitor. Today there is no way for a visitor to identify themselves to the installation, nor to take the produced media home. The venue needs a kiosk where a visitor enters their name, the installation renders their media, and the visitor walks away with it on their own phone — without the venue's private infrastructure (TouchDesigner, storage, backend) being exposed to the internet.

## Solution

A shared iPad kiosk shows a name-entry screen. When the visitor submits their full name, the kiosk creates a new **session** (identified by a random UUID), registers it with our backend, and asks TouchDesigner to render for that session. The kiosk then shows a waiting screen until TouchDesigner has uploaded the session's files to the backend; at that point it shows a QR code. The visitor scans it with their own phone and lands on a public **download page** that greets them by name and lets them preview, download, or save each file. Files and session records expire automatically after 30 days.

The iPad, TouchDesigner and the backend share a VPN. A Caddy reverse proxy is the only internet-facing component: it serves the web app over HTTPS, restricts the kiosk screens and kiosk API to the iPad's VPN IP, and exposes only the read-only download routes publicly.

## Glossary (terms used throughout)

- **Visitor** — the person at the venue who enters their name and later downloads their files.
- **Operator** — venue staff supervising the kiosk.
- **Kiosk** — the shared iPad running pages 1 and 2 in Safari (Home Screen web app, Guided Access).
- **Session** — one visitor's run: `uuid`, `fullName`, `status`, files, timestamps.
- **Session status** — `pending` (registered, awaiting files) → `ready` (files uploaded) or `cancelled` (operator cancelled). No other transitions.
- **Render request** — the kiosk's call asking TouchDesigner to produce media for a session.
- **Upload** — TouchDesigner's single request delivering all of a session's files to the backend.
- **Download page** — page 3, opened on the visitor's phone via the QR code.

## User Stories

### Visitor — name entry (page 1)

1. As a visitor, I want a clear full-screen prompt asking for my full name, so that I know exactly what to do at the kiosk.
2. As a visitor, I want to type my name with the iPad's normal on-screen keyboard, so that entry feels familiar.
3. As a visitor, I want a large Continue button, so that I can submit easily on a touchscreen.
4. As a visitor, I want my name to be accepted in my own language's letters (including non-Latin scripts), so that I can enter it correctly.
5. As a visitor, I want hyphens, apostrophes and spaces allowed in my name, so that names like "Anne-Marie O'Neil" work.
6. As a visitor, I want leading/trailing spaces ignored, so that an accidental space doesn't cause an error.
7. As a visitor, I want the Continue button to be unusable while my name is empty or invalid, so that I can't submit a mistake.
8. As a visitor, I want a clear message when my name is too long (over 60 characters) or contains disallowed characters, so that I can fix it.
9. As a visitor, I want a friendly "Something went wrong, please try again" message if the system can't start my session, so that I'm not left on a frozen screen.
10. As a visitor, I want my entered name kept in the field after such an error, so that I can simply retry.

### Visitor — waiting (page 2)

11. As a visitor, I want a loading screen right after submitting, so that I know my media is being made.
12. As a visitor, I want the loading screen to keep waiting however long the render takes, so that a slow render doesn't fail me.
13. As a visitor, I want a QR code to appear automatically as soon as my files are ready, so that I don't need to do anything.
14. As a visitor, I want a short instruction next to the QR code ("Scan with your phone camera to get your files"), so that I know what to do with it.
15. As a visitor, I want a Done button on the QR screen, so that I can free the kiosk for the next person.
16. As a visitor, I want the QR screen to clear itself after 60 seconds, so that the next person never sees my code.

### Visitor — download page (page 3)

17. As a visitor, I want scanning the QR code with my phone camera to open my download page over HTTPS, so that it works on mobile data without any app.
18. As a visitor, I want the page to greet me by name ("Hi Sara, here are your files"), so that I know they're mine.
19. As a visitor, I want image files shown as previews, so that I can see what I'm getting.
20. As a visitor, I want video files shown in an inline player, so that I can watch before saving.
21. As a visitor, I want files my phone can't preview shown as an icon with name and size, so that I still know they exist.
22. As a visitor, I want a Download button on every file, so that I can save any of them.
23. As a visitor, I want a Save/Share button on each file that opens my phone's share sheet, so that I can "Save to Photos" directly.
24. As a visitor, I want the page to be designed for a phone screen first, so that it's comfortable to use.
25. As a visitor, I want my link to keep working for 30 days, so that I can come back later.
26. As a visitor, I want a clear "This link has expired or doesn't exist" message for an old or invalid link, so that I'm not confused by a blank page.
27. As a visitor who opens the link before files are ready, I want a "Your files are still being created…" message that updates itself, so that the files appear without me reloading.
28. As a visitor, I want large videos to download without the page timing out, so that I get my whole file.

### Operator

29. As an operator, I want a hidden long-press (≈3 s) in a corner of the waiting screen to bring up a "Cancel and restart?" confirmation, so that I can recover a stuck session without visitors triggering it by accident.
30. As an operator, I want confirming cancel to return the kiosk to page 1, so that the queue keeps moving.
31. As an operator, I want a cancelled session's late-arriving files to be rejected, so that orphaned media never becomes downloadable.
32. As an operator, I want the kiosk locked to the web app with Guided Access, so that visitors can't leave it.
33. As an operator, I want the kiosk screens unreachable from any device other than the iPad, so that nobody on the internet can start sessions.

### TouchDesigner developer

34. As the TouchDesigner developer, I want a documented render request contract (`POST /render` with `{uuid, fullName}`, reply 202), so that I can build the endpoint independently.
35. As the TouchDesigner developer, I want the render request to arrive same-origin via Caddy, so that I don't need to configure CORS.
36. As the TouchDesigner developer, I want a single multipart upload endpoint taking the full name and all files, so that delivering results is one call.
37. As the TouchDesigner developer, I want any file type to be accepted, so that I'm not constrained in what I produce.
38. As the TouchDesigner developer, I want clear error responses (unknown session, cancelled session, too large, too many files), so that I can log and diagnose failures.
39. As the TouchDesigner developer, I want guidance that videos should be H.264 MP4, so that visitors can play them on phones.

### Venue / system owner

40. As the system owner, I want the backend, MongoDB, MinIO and TouchDesigner never exposed to the internet, so that the attack surface is just Caddy.
41. As the system owner, I want only read-only download routes public, so that the internet can't create, modify or cancel sessions.
42. As the system owner, I want unknown, expired and cancelled sessions to look identical publicly, so that the public routes don't reveal which UUIDs exist.
43. As the system owner, I want session records and files deleted automatically after 30 days, so that storage doesn't grow forever and visitor data isn't retained.
44. As the system owner, I want each session capped at 2 GB total and 50 files (configurable), so that one runaway render can't fill the disk.
45. As the system owner, I want uploads and downloads streamed rather than buffered in memory, so that large videos don't exhaust the server.
46. As the system owner, I want the whole stack started with one Docker Compose file, so that deployment is a single command.
47. As the system owner, I want HTTPS certificates obtained automatically, so that I don't manage certificates by hand.
48. As the system owner, I want the domain, iPad IP, TouchDesigner address, and limits set by configuration, so that moving venues needs no code change.

## Implementation Decisions

### Components

- **Web app (Ionic Angular)** — one build containing three routes: name entry (page 1), waiting/QR (page 2), download page (page 3, path `/s/{uuid}`). Served as static files by Caddy. Pages 1–2 are designed for an iPad in landscape/portrait kiosk use; page 3 is mobile-first.
- **Backend (Rust, Axum on Tokio)** — owns sessions and files. Uses the official MongoDB Rust driver for session records and the AWS S3 SDK against MinIO for file bytes. Streams uploads into MinIO and streams downloads out of it; never buffers whole files in memory.
- **MongoDB** — session records. A TTL index on the creation timestamp expires records after 30 days.
- **MinIO** — file objects, keyed by session UUID. A bucket lifecycle rule expires objects after 30 days. The backend ensures the bucket, lifecycle rule and TTL index exist at startup (idempotent).
- **Caddy** — the only internet-facing service; automatic Let's Encrypt HTTPS for the configured domain.
- **TouchDesigner** — external, built by another developer against the contract below.
- **Deployment** — one Docker Compose file running Caddy, backend, MongoDB, MinIO on one server that is on the VPN. Only Caddy publishes ports 80/443 publicly; the backend is reachable on the VPN interface (for TouchDesigner's upload); MongoDB and MinIO are internal to the Compose network.

### Session model

- Fields: `uuid` (v4, generated by the kiosk), `fullName`, `status` (`pending` | `ready` | `cancelled`), `files` (list of `{name, contentType, size}`), `createdAt`, `readyAt?`, `cancelledAt?`.
- Transitions: create → `pending`; `pending` → `ready` (successful upload); `pending` → `cancelled` (operator). `ready` and `cancelled` are terminal.

### Full-name validation (shared rule, enforced by both the web app and the backend)

- Trimmed; length 1–60 characters; allowed: Unicode letters (any script), combining marks, spaces, hyphen, apostrophe. Anything else rejected.

### Kiosk flow

1. Page 1 submit → kiosk generates UUID v4.
2. Kiosk calls the backend to register the session (`pending`). On failure: show error on page 1, stop.
3. Only after step 2 succeeds, kiosk sends the render request to TouchDesigner. On failure: show error on page 1 (the orphan `pending` session simply expires).
4. Navigate to page 2; poll session status every 2 s with no automatic timeout.
5. On `ready`: show QR code encoding `https://{SITE_DOMAIN}/s/{uuid}`, plus a Done button; auto-return to page 1 after 60 s.
6. Hidden ≈3 s long-press in a corner of page 2 → confirmation → backend cancel → page 1. TouchDesigner is not notified of cancels.

### API contracts

All kiosk calls go to the same HTTPS origin as the web app (avoids mixed-content blocking and CORS); Caddy forwards them over the VPN. No shared-secret authentication on any route — private routes are protected by the VPN and Caddy's IP filter only.

**Kiosk API (via Caddy, iPad IP only, forwarded to backend)**
- `POST /api/kiosk/sessions` — body `{uuid, fullName}` → 201 with session; 400 on invalid name/UUID; 409 if UUID already exists.
- `GET /api/kiosk/sessions/{uuid}` → 200 `{uuid, status}`; 404 if unknown.
- `POST /api/kiosk/sessions/{uuid}/cancel` → 200 if it was `pending` (now `cancelled`); 409 if already `ready`/`cancelled`; 404 if unknown.

**Render request (via Caddy, iPad IP only, forwarded to TouchDesigner)** — proposed contract for the TouchDesigner developer:
- `POST /td/render` → TouchDesigner `POST /render`, JSON `{uuid, fullName}` → 202 immediately; rendering happens asynchronously.

**Upload (TouchDesigner → backend directly over VPN, not via Caddy)**
- `POST /sessions/{uuid}/files` — `multipart/form-data` with a `fullName` field and one or more file parts; any content type accepted.
- Session becomes `ready` only after the whole request has been stored. Responses: 200 on success; 404 unknown session; 409 if not `pending` (cancelled or already uploaded); 413 if total size > `MAX_SESSION_BYTES` (default 2 GB) or file count > `MAX_SESSION_FILES` (default 50). On any failure, partially stored objects are removed and the session stays `pending`, so TouchDesigner can retry the whole upload.
- File names are sanitised and de-duplicated within a session.

**Public download API (via Caddy, open to everyone, forwarded to backend, read-only)**
- `GET /public/sessions/{uuid}` → 200 `{fullName, status: "ready", files: [{name, contentType, size}]}` when `ready`; 200 `{status: "pending"}` when `pending` (no name, no files); 404 for unknown, expired or `cancelled` — identical body in all three cases.
- `GET /public/sessions/{uuid}/files/{name}` → streams the object with its content type, `Content-Length`, and support for range requests (needed for inline video playback on iOS). `?download=1` adds `Content-Disposition: attachment`. 404 under the same rules as above.

### Caddy routing

- `/api/kiosk/*`, `/td/*`, and pages 1–2 → allowed only from `KIOSK_IP` (the iPad's VPN address); everything else gets 403.
- `/public/*` → reverse-proxied to backend, open to all.
- `/s/*` and static assets → web app, open to all (page 3 must load publicly).
- Request body size for `/api/kiosk/*` kept small; uploads never pass through Caddy.

### Download page behaviour

- Fetch `/public/sessions/{uuid}`: `ready` → greeting + per-file cards; `pending` → "still being created" and re-fetch every 5 s; 404 → "This link has expired or doesn't exist".
- Preview images (`image/*` the browser can display) and videos (MP4/WebM) inline; other types render as an icon with name and human-readable size.
- Each file: **Download** (`?download=1`) and **Save/Share** (Web Share API with the file; button hidden when the browser can't share files). No "download all"/ZIP.

### Configuration (environment variables)

`SITE_DOMAIN`, `KIOSK_IP`, `TD_BASE_URL`, `MAX_SESSION_BYTES`, `MAX_SESSION_FILES`, `RETENTION_DAYS` (default 30), MongoDB and MinIO connection settings, backend VPN bind address.

## Testing Decisions

- **What makes a good test:** exercise behaviour only through the public interface a real caller uses — HTTP for the backend, rendered pages plus network traffic for the web app. Never assert on internal functions, database documents or object keys directly; assert on API responses and what the user sees.
- **Seam A — backend HTTP API (primary).** Tests start the Axum app in-process against real MongoDB and MinIO in throwaway containers (testcontainers) and call it exactly as the kiosk, TouchDesigner and the download page do. No fake storage layer, so no extra storage interface is introduced for testing. Cover:
  - register → upload → `ready`; public file list and byte-identical streamed downloads (including range requests and `?download=1`);
  - name validation (Unicode accepted, disallowed characters and >60 rejected, trimming), duplicate UUID 409;
  - cancel from `pending`; cancel of `ready` → 409; upload after cancel → 409; second upload → 409;
  - 413 when exceeding size or file-count limits (use small configured limits in tests), with the session left `pending` and no leftover files;
  - public 404 identical for unknown and cancelled; `pending` public response contains no name or files;
  - startup creates the TTL index and bucket lifecycle rule (verified via MongoDB/MinIO admin queries — the one allowed peek, since expiry itself can't be fast-forwarded).
- **Seam B — web app at its HTTP boundary.** Angular component tests render each page with network responses faked by `HttpTestingController` and timers driven by a fake clock (`fakeAsync`). Cover:
  - page 1 validation and button state; backend call strictly before the render request; error shown and name preserved if either fails; no render request if registration fails;
  - page 2 polling every 2 s, QR appears with the correct URL on `ready`, Done and 60 s auto-reset, long-press + confirm triggers cancel and returns to page 1, short press does nothing;
  - page 3 `ready` (greeting, previews vs icons, Download/Save buttons, Save hidden when sharing unsupported), `pending` re-fetch every 5 s, 404 message.
- **Not automated — manual Caddy checklist** (curl from a non-kiosk machine and from the iPad's IP): kiosk pages and `/api/kiosk/*`, `/td/*` return 403 from outside; `/public/*` and `/s/*` work from outside; HTTPS certificate valid; backend, MongoDB, MinIO ports unreachable from the internet.
- **Prior art:** none — the repository is empty; these tests establish the patterns.

## Out of Scope

- Building the TouchDesigner side (only its contract is defined here).
- Notifying TouchDesigner of cancellations.
- Automatic timeout on the waiting screen (operator cancels manually).
- Authentication / shared-secret tokens on private routes (VPN + IP filter only).
- Visitor accounts, login, email/SMS delivery of links.
- "Download all" / ZIP.
- Operator dashboard, statistics, or listing sessions.
- Native iPad app (Capacitor/App Store).
- Multiple kiosks or multiple venues on one deployment (single `KIOSK_IP`).
- Video transcoding — files are served exactly as uploaded.
- Restricting upload file types.

## Further Notes

- Message for the TouchDesigner developer: implement `POST /render` accepting `{uuid, fullName}` and replying 202; upload results in one multipart request to `POST /sessions/{uuid}/files` on the backend's VPN address; export visitor videos as H.264 MP4 (HAP/ProRes won't play on phones); if the name is drawn into the video, the 60-character maximum applies.
- The kiosk's iPad must have a fixed VPN IP for Caddy's filter.
- A domain name must point at the server's public IP before Caddy can obtain certificates; until then `SITE_DOMAIN` is a placeholder.
- If sessions ever routinely exceed ~2 GB, revisit the single-request upload (per-file uploads + a completion call) and consider presigned MinIO URLs for downloads.
