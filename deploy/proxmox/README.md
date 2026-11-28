# Moving STA to a new Proxmox container

These scripts cover only the STA stack, not anything else on the old server.

| Script | Runs on | What it does |
|---|---|---|
| `create-template.sh` | Proxmox host | Builds an LXC template: Ubuntu 24.04, Docker, repo in `/root/workspace/sta-photo-booth`, images built. No secrets or data. |
| `provision.sh` | inside the CT (called by the above) | Installs Docker and code-server, builds the images. Also works on a plain Ubuntu 24.04 VM. |
| `export-data.sh` | old server, repo root | Packs MongoDB, MinIO (visitors' files), Caddy certificates and `.env` into one tar. |
| `import-data.sh` | new CT, `/root/workspace/sta-photo-booth` | Restores that tar into the new stack's volumes. |

Template defaults: unprivileged, `nesting=1,keyctl=1` (needed for Docker), 2 cores,
4 GB RAM, 32 GB disk, DHCP on `vmbr0`, start on boot. Override them with the variables
listed at the top of `create-template.sh`. Raise `DISK_GB` if you keep many videos.

## 1. Build the template (once, on the Proxmox host)

```sh
curl -fsSLO https://raw.githubusercontent.com/shaeif/sta-photo-booth/sta-photo-booth/deploy/proxmox/create-template.sh
CTID=9000 STORAGE=local-lvm bash create-template.sh
```

## 2. Create the new server from it

```sh
pct clone 9000 120 --hostname sta --full 1
pct set 120 --net0 name=eth0,bridge=vmbr0,ip=192.168.10.95/24,gw=192.168.10.1
pct start 120
```

## 3. Export from the old server

On the old server, in the repo root. This is about a minute of downtime while the
volumes are copied:

```sh
deploy/proxmox/export-data.sh sta-dev          # project name used on the dev server
scp sta-data-*.tar root@192.168.10.95:/root/workspace/sta-photo-booth/
```

The tar contains `.env`, so it has passwords in it. Delete it from both machines afterwards.

## 4. Import and start on the new server

```sh
pct enter 120
cd /root/workspace/sta-photo-booth
deploy/proxmox/import-data.sh sta-data-*.tar
```

Before starting, update the settings in `.env` that name the old server:

- `BACKEND_PUBLISH_ADDR`: the new server's address (for example `192.168.10.95`). The
  backend won't start with the old one.
- `COMPOSE_PROFILES`: leave it empty in production (no fake TouchDesigner, no request
  viewer).
- `TD_BASE_URL`: the real TouchDesigner, `http://<td-ip>:<port>`.
- `KIOSK_IP`, `CADDY_TRUSTED_PROXIES`, `CADDY_UPLOAD_IP`: keep them if the network is
  unchanged.

```sh
docker compose -p sta up -d
docker compose -p sta ps
```

## 5. Point traffic at the new server

- **Cloudflare Tunnel:** change the public hostname's Service URL to the new address,
  for example `http://192.168.10.95:18080` (use whatever `CADDY_HTTP_PORT` is).
- **TouchDesigner:** change the upload address to
  `http://<new-ip>:<BACKEND_PUBLISH_PORT>/sessions/{uuid}/files`.
- Check `https://sta.labqubit.com/s/<an existing uuid>`: old sessions should still open.
- When it works, stop the old stack: `docker compose -p sta-dev down` (this keeps the
  old volumes).

## code-server (editing in the browser)

`provision.sh` also installs [code-server](https://github.com/coder/code-server), opened
on `/root/workspace` (the folder holding the repo). To skip it, use `CODE_SERVER=0`; to change the port, use `CODE_SERVER_PORT`.

- **URL:** `http://<server IP>:8443`
- **Password:** `grep password /root/.config/code-server/config.yaml`. Each server has its
  own. To change it, edit that file, then `systemctl restart code-server@root`.
- It runs as root on the server, not in Docker, so its terminal can run `git` and
  `docker compose`.

It has full root access, so keep it on the LAN: never route it through the Cloudflare tunnel.

## Updating the code later

```sh
cd /root/workspace/sta-photo-booth && git pull && docker compose -p sta up -d --build
```
