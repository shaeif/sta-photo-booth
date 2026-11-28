#!/usr/bin/env bash
# Installs Docker and builds the STA images in /opt/sta. Run as root inside the container
# (create-template.sh does this); also works on any Ubuntu 24.04 VM or server.
# Writes no .env and starts nothing: the server's own settings come later.
set -euo pipefail

DIR=${STA_DIR:-/opt/sta}
PROJECT=${STA_PROJECT:-sta}
export DEBIAN_FRONTEND=noninteractive

apt-get update -qq
apt-get upgrade -y -qq
apt-get install -y -qq docker.io docker-compose-v2 git ca-certificates curl
systemctl enable --now docker

cd "$DIR"
# Compose refuses to read the file without KIOSK_IP; this placeholder exists only for
# the build and is not saved anywhere.
export KIOSK_IP=127.0.0.1
docker compose -p "$PROJECT" pull -q mongodb minio
docker compose -p "$PROJECT" build -q caddy backend
docker pull -q alpine:3.20 # used by import-data.sh
docker builder prune -af >/dev/null

echo "Provisioned: images built for Compose project '$PROJECT' in $DIR"
