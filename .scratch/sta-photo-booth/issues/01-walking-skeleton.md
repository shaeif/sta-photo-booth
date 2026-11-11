# 01: Walking skeleton

**What to build:** A single `docker compose up` brings up the whole stack — Caddy, the Rust/Axum backend, MongoDB, MinIO, and the Ionic Angular web app — and visiting the site through Caddy shows a placeholder app screen that displays "backend OK", read live from a backend health endpoint. Both testing seams from the spec exist with one real passing test each, so every later ticket has a harness to extend. See spec: `.scratch/sta-photo-booth/spec.md`.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] `docker compose up` starts Caddy, backend, MongoDB, MinIO and serves the Ionic app via Caddy
- [ ] Backend exposes a health endpoint that confirms it can reach MongoDB and MinIO
- [ ] The app's placeholder screen shows the backend health result fetched through Caddy (same origin)
- [ ] Configuration comes from environment variables (`SITE_DOMAIN`, `TD_BASE_URL`, MongoDB/MinIO settings, etc.) with a documented example env file
- [ ] Seam A harness: a backend test starts the Axum app in-process against MongoDB and MinIO in throwaway containers and passes against the health endpoint
- [ ] Seam B harness: an Angular component test using `HttpTestingController` and `fakeAsync` passes against the placeholder screen
- [ ] A single documented command runs each test suite
