# 08: Upload limits and failure cleanup

**What to build:** One runaway render can't fill the disk, and a failed upload can be retried cleanly. Uploads exceeding `MAX_SESSION_BYTES` (default 2 GB) or `MAX_SESSION_FILES` (default 50) are rejected with 413. Any failed upload — over limit, client disconnect, storage error — removes whatever it already stored and leaves the session `pending` so TouchDesigner can resend everything. File names are sanitised and de-duplicated within a session.

**Blocked by:** 04 (Upload → ready → QR code)

**Status:** done

- [x] Total size over `MAX_SESSION_BYTES` → 413, enforced while streaming (not after buffering)
- [x] File count over `MAX_SESSION_FILES` → 413
- [x] After any failed upload the session is still `pending` and no objects remain for it in MinIO
- [x] A retry after a failed upload succeeds and the session becomes `ready`
- [x] Unsafe file names (path separators, control characters) are sanitised; duplicate names within a session get unique names
- [x] Limits are configurable via environment variables
- [x] Seam A tests use small configured limits to cover both 413 cases, cleanup, retry, and name sanitising/de-duplication
