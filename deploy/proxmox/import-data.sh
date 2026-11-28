#!/usr/bin/env bash
# Restores a tar file from export-data.sh into this server's STA volumes.
# Run in /root/workspace/sta-photo-booth of the NEW server, before the stack has been used:
#   deploy/proxmox/import-data.sh sta-data-YYYYmmdd-HHMM.tar [compose-project]
#
# The volumes are REPLACED with the backup's content. The backup's .env is installed only
# if /root/workspace/sta-photo-booth/.env doesn't exist yet (otherwise it is saved as .env.imported).
set -euo pipefail

IN=${1:?usage: import-data.sh <backup.tar> [compose-project]}
PROJECT=${2:-sta}
VOLUMES=(mongo-data minio-data caddy-data caddy-config)

[ -f docker-compose.yml ] || { echo "run this in the STA repo root" >&2; exit 1; }
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
tar -xf "$IN" -C "$WORK"

if [ -f "$WORK/env" ]; then
  if [ -f .env ]; then
    install -m 600 "$WORK/env" .env.imported
    echo "==> .env exists; backup's settings saved as .env.imported"
  else
    install -m 600 "$WORK/env" .env
    echo "==> Installed .env from the backup"
  fi
fi
[ -f .env ] || { echo "no .env: create it (see .env.production.example) and rerun" >&2; exit 1; }

echo "==> Stopping $PROJECT and creating its volumes"
docker compose -p "$PROJECT" stop 2>/dev/null || true
docker compose -p "$PROJECT" create >/dev/null

for v in "${VOLUMES[@]}"; do
  [ -f "$WORK/$v.tar" ] || { echo "skip $v (not in backup)"; continue; }
  echo "==> $v"
  docker run --rm -v "${PROJECT}_$v:/v" -v "$WORK:/b:ro" alpine:3.20 \
    sh -c 'find /v -mindepth 1 -delete && tar -xpf "/b/$0.tar" -C /v' "$v"
done

echo "==> Restored. Check .env (see README), then: docker compose -p $PROJECT up -d"
