#!/usr/bin/env bash
# Builds a Proxmox LXC template with STA ready to start: Ubuntu 24.04, Docker, the repo in
# /root/workspace/sta-photo-booth and the images already built. Holds no secrets, data or certificates.
#
# Run on the Proxmox host as root:
#   curl -fsSLO https://raw.githubusercontent.com/shaeif/sta-photo-booth/sta-photo-booth/deploy/proxmox/create-template.sh
#   CTID=9000 STORAGE=local-lvm bash create-template.sh
#
# Settings (environment variables, all optional):
#   CTID              ID of the template container             (9000)
#   STORAGE           storage for the root disk                (local-lvm)
#   TEMPLATE_STORAGE  storage holding the Ubuntu OS template   (local)
#   BRIDGE            network bridge                           (vmbr0)
#   DISK_GB CORES MEMORY_MB                                    (32, 2, 4096)
#   REPO BRANCH       where to get STA          (GitHub repo, sta-photo-booth)
set -euo pipefail

CTID=${CTID:-9000}
STORAGE=${STORAGE:-local-lvm}
TEMPLATE_STORAGE=${TEMPLATE_STORAGE:-local}
BRIDGE=${BRIDGE:-vmbr0}
DISK_GB=${DISK_GB:-32}
CORES=${CORES:-2}
MEMORY_MB=${MEMORY_MB:-4096}
REPO=${REPO:-https://github.com/shaeif/sta-photo-booth.git}
BRANCH=${BRANCH:-sta-photo-booth}

die() { echo "error: $*" >&2; exit 1; }
command -v pct >/dev/null || die "run this on the Proxmox host (pct not found)"
pct status "$CTID" >/dev/null 2>&1 && die "CT $CTID already exists; pick another CTID"

echo "==> Ubuntu 24.04 OS template"
pveam update >/dev/null
OS_TEMPLATE=$(pveam available --section system | awk '/ubuntu-24\.04-standard/ {print $2}' | sort -V | tail -1)
[ -n "$OS_TEMPLATE" ] || die "no ubuntu-24.04-standard template offered by pveam"
pveam list "$TEMPLATE_STORAGE" | grep -q "$OS_TEMPLATE" || pveam download "$TEMPLATE_STORAGE" "$OS_TEMPLATE"

echo "==> Creating CT $CTID"
# nesting + keyctl: needed for Docker in an unprivileged container. The compose file
# already runs every service with AppArmor unconfined for this setup.
pct create "$CTID" "$TEMPLATE_STORAGE:vztmpl/$OS_TEMPLATE" \
  --hostname sta \
  --ostype ubuntu \
  --unprivileged 1 \
  --features nesting=1,keyctl=1 \
  --cores "$CORES" --memory "$MEMORY_MB" --swap 512 \
  --rootfs "$STORAGE:$DISK_GB" \
  --net0 "name=eth0,bridge=$BRIDGE,ip=dhcp" \
  --onboot 1 \
  --description "STA photo booth (template). Next steps: /root/workspace/sta-photo-booth/deploy/proxmox/README.md"
pct start "$CTID"

echo "==> Waiting for network"
for _ in $(seq 60); do
  pct exec "$CTID" -- getent hosts github.com >/dev/null 2>&1 && break
  sleep 2
done
pct exec "$CTID" -- getent hosts github.com >/dev/null || die "CT $CTID has no internet access"

echo "==> Provisioning (Docker, repo, image build: takes a few minutes)"
pct exec "$CTID" -- bash -c 'apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq git ca-certificates >/dev/null'
pct exec "$CTID" -- mkdir -p /root/workspace
pct exec "$CTID" -- git clone -q -b "$BRANCH" "$REPO" /root/workspace/sta-photo-booth
pct exec "$CTID" -- bash /root/workspace/sta-photo-booth/deploy/proxmox/provision.sh

echo "==> Sealing (so every clone gets its own identity)"
pct exec "$CTID" -- bash -c '
  set -e
  apt-get clean
  rm -rf /var/lib/apt/lists/* /tmp/* /root/.bash_history
  # New SSH host keys on first boot of each clone.
  rm -f /etc/ssh/ssh_host_*
  cat > /etc/systemd/system/ssh-hostkeys.service <<EOF
[Unit]
Description=Generate missing SSH host keys
Before=ssh.service
ConditionPathExists=!/etc/ssh/ssh_host_ed25519_key
[Service]
Type=oneshot
ExecStart=/usr/bin/ssh-keygen -A
[Install]
WantedBy=multi-user.target
EOF
  systemctl enable ssh-hostkeys.service >/dev/null 2>&1
  # No shared code-server password: each clone generates its own on first start.
  rm -rf /root/.config/code-server
  # Empty machine-id: systemd makes a new one on first boot.
  truncate -s 0 /etc/machine-id
  rm -f /var/lib/dbus/machine-id
'
pct stop "$CTID"
pct template "$CTID"

cat <<EOF

Done: CT $CTID is now a template.
New STA server from it (pick a free ID and an address):
  pct clone $CTID 120 --hostname sta --full 1
  pct set 120 --net0 name=eth0,bridge=$BRIDGE,ip=192.168.10.95/24,gw=192.168.10.1
  pct start 120
Then follow /root/workspace/sta-photo-booth/deploy/proxmox/README.md ("After cloning").
code-server: http://<new IP>:8443, password in /root/.config/code-server/config.yaml
  (pct exec 120 -- grep password /root/.config/code-server/config.yaml)
EOF
