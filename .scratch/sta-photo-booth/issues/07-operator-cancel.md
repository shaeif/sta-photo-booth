# 07: Operator cancel

**What to build:** The **operator** can recover a stuck session. A hidden ≈3 s long-press in a corner of page 2 opens a "Cancel and restart?" confirmation; confirming cancels the session (`cancelled`) and returns the kiosk to page 1. A short press does nothing. A cancelled session can never become downloadable: late uploads are rejected and the public routes treat it exactly like an unknown session. TouchDesigner is not notified.

**Blocked by:** 04 (Upload → ready → QR code), 06 (Download page — pending and not-found states)

**Status:** ready-for-agent

- [ ] `POST /api/kiosk/sessions/{uuid}/cancel` on a `pending` session → 200, status `cancelled`, `cancelledAt` set
- [ ] Cancel on a `ready` or `cancelled` session → 409; on unknown → 404
- [ ] Upload to a cancelled session → 409 and nothing is stored
- [ ] Public routes return the same 404 for cancelled as for unknown
- [ ] Long-press ≈3 s in the designated corner opens the confirmation; a shorter press does nothing; dismissing keeps waiting
- [ ] Confirming calls cancel and returns to a cleared page 1
- [ ] Seam A tests: cancel transitions and conflicts, upload-after-cancel, public 404 identity
- [ ] Seam B tests (fake clock): long-press threshold, confirm/dismiss behaviour
