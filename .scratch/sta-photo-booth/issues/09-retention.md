# 09: 30-day retention

**What to build:** Visitor data is deleted automatically. At startup the backend ensures a MongoDB TTL index expires session records and a MinIO bucket lifecycle rule expires file objects after `RETENTION_DAYS` (default 30). Setup is idempotent: starting the backend repeatedly changes nothing, and changing `RETENTION_DAYS` updates the existing index/rule.

**Blocked by:** 04 (Upload → ready → QR code)

**Status:** done

- [x] Startup creates the bucket (if missing), the TTL index on session creation time, and the lifecycle expiry rule
- [x] Running startup twice leaves exactly one index and one rule
- [x] Changing `RETENTION_DAYS` and restarting updates both
- [x] Seam A tests verify the index and rule via MongoDB/MinIO admin queries (the one allowed peek, since expiry can't be fast-forwarded)
