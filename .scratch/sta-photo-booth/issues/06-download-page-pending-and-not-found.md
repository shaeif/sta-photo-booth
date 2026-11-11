# 06: Download page — pending and not-found states

**What to build:** The download page handles links that aren't ready. An unknown or expired UUID shows "This link has expired or doesn't exist". A `pending` session shows "Your files are still being created…", re-checks every 5 s, and switches to the files view when they're ready. The public API never reveals a pending session's name or files, and returns an identical 404 for unknown sessions on both public routes.

**Blocked by:** 05 (Download page — ready state)

**Status:** ready-for-agent

- [ ] `GET /public/sessions/{uuid}` for `pending` → `{status: "pending"}` only (no name, no files)
- [ ] Unknown UUID → 404 with an identical body on both public routes; file route for a `pending` session → same 404
- [ ] Page 3 shows the expired/doesn't-exist message on 404
- [ ] Page 3 shows the still-being-created message on `pending`, re-fetches every 5 s, and renders files once `ready`
- [ ] Seam A tests: pending response shape, identical 404s
- [ ] Seam B tests (fake clock): 404 message, pending message, 5 s re-fetch, transition to ready view
