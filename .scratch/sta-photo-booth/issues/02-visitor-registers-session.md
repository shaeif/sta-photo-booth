# 02: Visitor registers a session

**What to build:** On page 1 the visitor enters their full name and taps Continue. The kiosk generates a UUID v4 and registers a new **session** with the backend, which stores it as `pending`. On success the kiosk moves to page 2's loading screen; on failure it shows "Something went wrong, please try again" on page 1 with the name preserved. The full-name rule (trimmed, 1–60 chars, Unicode letters/marks, spaces, hyphens, apostrophes) is enforced by both the app and the backend.

**Blocked by:** 01 (Walking skeleton)

**Status:** ready-for-agent

- [ ] Page 1 is a full-screen kiosk layout with a single full-name field and a large Continue button
- [ ] Continue is disabled while the trimmed name is empty or invalid; a clear message explains too-long or disallowed input
- [ ] `POST /api/kiosk/sessions` with `{uuid, fullName}` creates a `pending` session → 201
- [ ] Backend rejects invalid names or UUIDs → 400, and a duplicate UUID → 409
- [ ] Non-Latin names (e.g. Arabic, Chinese) and names like "Anne-Marie O'Neil" are accepted end to end
- [ ] Registration failure shows the error on page 1 and keeps the entered name
- [ ] Success navigates to page 2, which shows a loading screen
- [ ] Seam A tests cover create, validation, and duplicate; Seam B tests cover validation, button state, success navigation and error display
