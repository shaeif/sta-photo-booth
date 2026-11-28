#!/usr/bin/env bash
# Packs everything a running STA server holds into one tar file: MongoDB (sessions),
# MinIO (visitors' files), Caddy's certificates, and the .env settings.
# Run in the repo root of the OLD server:
#   deploy/proxmox/export-data.sh [compose-project] [output-file]
#   deploy/proxmox/export-data.sh sta-dev            # this dev server
#
# The stack is stopped while the volumes are copied (a consistent MongoDB copy), then
# started again: plan a few minutes of downtime.
# The output contains .env, i.e. passwords and keys: keep it private, delete it after.
set -euo pipefail

PROJECT=${1:-sta}
OUT=${2:-sta-data-$(date +%Y%m%d-%H%M).tar}
VOLUMES=(mongo-data minio-data caddy-data caddy-config)

[ -f docker-compose.yml ] || { echo "run this in the STA repo root" >&2; exit 1; }
for v in "${VOLUMES[@]}"; do
  docker volume inspect "${PROJECT}_$v" >/dev/null || { echo "no volume ${PROJECT}_$v (wrong project name?)" >&2; exit 1; }
done

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

echo "==> Stopping $PROJECT"
docker compose -p "$PROJECT" stop
trap 'echo "==> Starting $PROJECT again"; docker compose -p "$PROJECT" start; rm -rf "$WORK"' EXIT

for v in "${VOLUMES[@]}"; do
  echo "==> $v"
  docker run --rm -v "${PROJECT}_$v:/v:ro" -v "$WORK:/b" alpine:3.20 tar -cf "/b/$v.tar" -C /v .
done
[ -f .env ] && cp .env "$WORK/env"

umask 077
tar -cf "$OUT" -C "$WORK" .
echo "==> Wrote $OUT ($(du -h "$OUT" | cut -f1))"
