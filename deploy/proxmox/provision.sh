#!/usr/bin/env bash
# Installs Docker and code-server and builds the STA images for the repo this script is in
# (normally /root/workspace/sta-photo-booth). Run as root inside the container
# (create-template.sh does this); also works on any Ubuntu 24.04 VM or server.
# Writes no .env and starts nothing: the server's own settings come later.
set -euo pipefail

DIR=${STA_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}
# code-server opens the folder holding the repo, so other projects can sit next to it.
WORKSPACE=${WORKSPACE:-$(dirname "$DIR")}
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

# code-server: VS Code in the browser, opened on the workspace folder. Runs as root on this machine
# (not in Docker), so its terminal can git pull and run docker compose.
# CODE_SERVER=0 skips it; CODE_SERVER_PORT picks the port (8443).
if [ "${CODE_SERVER:-1}" = 1 ]; then
  CODE_SERVER_PORT=${CODE_SERVER_PORT:-8443}
  command -v code-server >/dev/null || curl -fsSL https://code-server.dev/install.sh | sh
  mkdir -p /etc/systemd/system/code-server@root.service.d
  cat > /etc/systemd/system/code-server@root.service.d/sta.conf <<EOF
[Service]
ExecStart=
ExecStart=/usr/bin/code-server --bind-addr 0.0.0.0:$CODE_SERVER_PORT $WORKSPACE
EOF
  systemctl daemon-reload
  systemctl enable --now code-server@root
  # On first start code-server writes a random password to its config file.
  for _ in $(seq 30); do [ -f /root/.config/code-server/config.yaml ] && break; sleep 1; done
  echo "code-server: http://<this server's IP>:$CODE_SERVER_PORT"
  echo "  password: $(awk '/^password:/ {print $2}' /root/.config/code-server/config.yaml)"
  echo "  (change it in /root/.config/code-server/config.yaml, then: systemctl restart code-server@root)"
fi

echo "Provisioned: images built for Compose project '$PROJECT' in $DIR"
