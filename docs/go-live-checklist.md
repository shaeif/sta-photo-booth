# Go-live checklist

Manual checks for the production server, the network rules and the kiosk iPad. Work
through it top to bottom on every new installation (and again after changing the
domain, the VPN, `KIOSK_IP` or the Caddyfile). Tick each box; anything that fails
blocks go-live.

Placeholders used below — replace them with the real values:

| Placeholder | Meaning |
|---|---|
| `sta.example.com` | `SITE_DOMAIN` |
| `203.0.113.5` | the server's public IP |
| `10.8.0.1` | the server's VPN IP (`BACKEND_PUBLISH_ADDR`) |
| `10.8.0.10` | the iPad's fixed VPN IP (`KIOSK_IP`) |
| `10.8.0.20` | TouchDesigner's VPN IP (`TD_BASE_URL`) |
| `$U` | the UUID of a real, `ready` session (make one with the kiosk first) |

## How the access rules work (and why)

Pages 1–3 are routes of **one** web app bundle, so Caddy cannot hide "pages 1–2"
without hiding page 3's code too. The Caddyfile is therefore deny-by-default:

| Path | Who | Why |
|---|---|---|
| `/public/*` | everyone | read-only download API |
| `/s/*` | everyone | page 3 (gets the app's `index.html`) |
| static files of the app (`/main-*.js`, `/chunk-*.js`, `/styles-*.css`, `/assets/*` …) | everyone | page 3 needs them; they hold no data |
| `/`, `/index.html`, `/waiting/*`, any other path | `KIOSK_IP` only, else 403 | pages 1–2 (the app routes unknown paths to page 1) |
| `/api/*` (incl. `/api/kiosk/*`, `/api/health`) | `KIOSK_IP` only, else 403 | kiosk API — **the real protection** |
| `/td/*` | `KIOSK_IP` only, else 403 | render requests to TouchDesigner |

Someone outside could still read the app's JavaScript (it is public for page 3) and
see what pages 1–2 look like, but every request they could make with it is refused.
Request bodies on `/api/*` and `/td/*` are capped at 16 KB (413 above that). Uploads
never pass through Caddy: TouchDesigner posts to the backend directly on the VPN.

Caddy matches `KIOSK_IP` against the address the request **arrives from**. If the iPad
reaches `sta.example.com` over the public internet (DNS resolves to the public IP and
the VPN doesn't route that IP), Caddy sees the venue's public IP, not `10.8.0.10`. Make
the iPad's traffic to the server go through the VPN (split DNS / a VPN route for the
server's public IP), then check the address Caddy actually logs (step 3).

## 1. Server configuration

- [ ] The domain's DNS A (and AAAA, if used) record points at `203.0.113.5`; ports 80
      and 443 (TCP, plus UDP 443 for HTTP/3) are open to the internet on the server.
- [ ] `cp .env.production.example .env` and replace **every** placeholder:
      `SITE_DOMAIN`, `KIOSK_IP`, `TD_BASE_URL`, `BACKEND_PUBLISH_ADDR`, `S3_SECRET_KEY`.
      `CADDY_SITE_ADDRESS` must not be set; `COMPOSE_PROFILES` must be empty.
- [ ] `dev/check-compose-prod.sh .env` prints `== 0 failed ==` (no fake TouchDesigner,
      only Caddy on public ports, backend only on the VPN address, MongoDB/MinIO with no
      host ports, Caddy site address = `SITE_DOMAIN`).
- [ ] `docker compose up -d --build`, then `docker compose ps`: services `caddy`,
      `backend`, `mongodb`, `minio` — **no** `fake-touchdesigner`. Only caddy shows
      `0.0.0.0:80`/`443`; backend shows `10.8.0.1:8080`; mongodb and minio show no
      `->` mappings.

## 2. HTTPS

- [ ] `docker compose logs caddy | grep -E 'certificate obtained|could not get'` shows
      `certificate obtained successfully` for `sta.example.com` (it can take a minute).
- [ ] From any machine:

  ```sh
  curl -sSI https://sta.example.com/s/$U            # 200, no certificate error
  echo | openssl s_client -connect sta.example.com:443 -servername sta.example.com 2>/dev/null \
    | openssl x509 -noout -issuer -dates           # issuer: Let's Encrypt, valid dates
  curl -sI http://sta.example.com/s/$U | grep -iE '^(HTTP|location)'   # 308 -> https://
  ```

  Renewal is automatic; the certificates live in the `caddy-data` volume (don't delete it).

## 3. Which address does Caddy see for the iPad?

- [ ] On the iPad, open `https://sta.example.com/` in Safari. Then on the server:

  ```sh
  docker compose logs --since 2m caddy | grep -o '"remote_ip":"[^"]*"' | sort | uniq -c
  ```

  The iPad's request must show `"remote_ip":"10.8.0.10"` (= `KIOSK_IP`). If it shows
  a public IP, fix the VPN routing (see above) — don't put a public IP in `KIOSK_IP`
  unless it is fixed and used by nothing but the iPad.

## 4. Rules, from outside (a machine on the internet, **not** on the VPN)

Automated: `dev/verify-caddy.sh https://sta.example.com outsider` must print
`== 0 failed ==`. The same checks by hand:

```sh
S=https://sta.example.com
# kiosk-only -> 403
curl -s -o /dev/null -w '%{http_code}\n' $S/                                    # 403
curl -s -o /dev/null -w '%{http_code}\n' $S/waiting/$U                          # 403
curl -s -o /dev/null -w '%{http_code}\n' $S/api/kiosk/sessions/$U               # 403
curl -s -o /dev/null -w '%{http_code}\n' -X POST -H 'Content-Type: application/json' \
  -d '{"uuid":"00000000-0000-4000-8000-000000000000","fullName":"Test"}' $S/api/kiosk/sessions   # 403
curl -s -o /dev/null -w '%{http_code}\n' -X POST $S/api/kiosk/sessions/$U/cancel  # 403
curl -s -o /dev/null -w '%{http_code}\n' -X POST -H 'Content-Type: application/json' \
  -d '{"uuid":"00000000-0000-4000-8000-000000000000","fullName":"Test"}' $S/td/render   # 403
# public -> works
curl -s -o /dev/null -w '%{http_code}\n' $S/s/$U                                # 200
curl -s $S/public/sessions/$U                                                   # 200 JSON with files
curl -s -o /dev/null -w '%{http_code}\n' -r 0-1 "$S/public/sessions/$U/files/<a file name>"   # 206
```

- [ ] All of the above as stated; open `$S/s/$U` in a desktop browser: the download
      page renders with previews.
- [ ] Nothing but Caddy is reachable from the internet (expect timeouts / "connection
      refused" on every one):

  ```sh
  for p in 8080 27017 9000 9001 9980; do nc -vz -w 3 203.0.113.5 $p; done
  ```

  Docker writes its own iptables rules, so a host firewall like `ufw` does **not**
  protect published ports — the protection is that only Caddy publishes on `0.0.0.0`.

## 5. Rules, from the iPad's IP (`KIOSK_IP`)

The iPad has no terminal; use one of:

- **a-Shell** (free iOS app with `curl`) on the iPad itself, or
- a laptop that temporarily *is* the kiosk: set `KIOSK_IP` to the laptop's VPN IP,
  `docker compose up -d caddy`, run the checks, then set it back to the iPad's IP and
  `docker compose up -d caddy` again (re-run step 4 afterwards).

Automated (from the laptop variant): `dev/verify-caddy.sh https://sta.example.com kiosk`
→ `== 0 failed ==` (it creates one throw-away session and sends one render request to
the real TouchDesigner — tell its operator). By hand:

```sh
S=https://sta.example.com
curl -s -o /dev/null -w '%{http_code}\n' $S/                                    # 200
curl -s -o /dev/null -w '%{http_code}\n' $S/api/kiosk/sessions/$U               # 200
head -c 70000 /dev/zero | tr '\0' a > /tmp/big
curl -s -o /dev/null -w '%{http_code}\n' -H 'Content-Type: application/json' \
  --data-binary @/tmp/big $S/api/kiosk/sessions                                 # 413
curl -s -o /dev/null -w '%{http_code}\n' $S/s/$U                                # 200
```

- [ ] All as stated.
- [ ] From the TouchDesigner machine, the backend answers on the VPN address:
      `curl -s http://10.8.0.1:8080/api/health` → `{"status":"ok",…}`.

**Known gap — the backend's VPN port bypasses Caddy.** The backend is published on
`BACKEND_PUBLISH_ADDR:BACKEND_PUBLISH_PORT` (`10.8.0.1:8080`) so TouchDesigner can
upload. Out of the box *any* VPN peer can reach that port and use every backend
route directly — including `/api/kiosk/*` (register, cancel) and the upload — without
going through Caddy's `KIOSK_IP` filter or its 16 KB body cap. Only TouchDesigner
needs that port (Caddy talks to the backend over the internal compose network, not
the VPN port), so restrict it to TouchDesigner's VPN IP:

- [ ] A firewall rule on the server allows `10.8.0.1:8080` only from `10.8.0.20`
      (TouchDesigner) and drops it for every other source. Docker-published ports skip
      the host's `INPUT` chain (ufw/firewalld `INPUT` rules don't apply), so put the
      rule in the `DOCKER-USER` chain, e.g.
      `iptables -I DOCKER-USER -p tcp -m conntrack --ctorigdst 10.8.0.1
      --ctorigdstport 8080 ! -s 10.8.0.20 -j DROP` (match on the *original*
      destination: Docker has already rewritten it to the container's address by
      then). Make it persistent across reboots — or enforce the same in the VPN
      server's peer ACLs.
- [ ] Check: from another VPN peer (e.g. the iPad, or a laptop on the VPN)
      `curl -s -m 5 -o /dev/null -w '%{http_code}\n' http://10.8.0.1:8080/api/health`
      times out (`000`), while the same command from the TouchDesigner machine prints
      `200`. The kiosk still works (it only uses Caddy).

## 6. Kiosk iPad setup

- [ ] The iPad has its fixed VPN IP (`10.8.0.10`), the VPN connects automatically
      (on-demand / always-on) and survives a reboot.
- [ ] Settings → Display & Brightness → **Auto-Lock: Never**. Turn off notifications
      (Focus / Do Not Disturb) so banners don't cover the kiosk.
- [ ] **Home Screen web app:** in Safari open `https://sta.example.com/`, tap Share →
      **Add to Home Screen** (on iOS 26 keep **Open as Web App** switched on), name it
      "STA", Add. Open it from the Home Screen icon: no Safari address bar or tabs,
      page 1 (name entry) shows.
- [ ] **Guided Access:** Settings → Accessibility → Guided Access → On; set a
      Passcode (and optionally Face ID / Touch ID); Display Auto-Lock: Never. Open the
      STA Home Screen app, **triple-click** the top (or Home) button → Guided Access →
      optionally disable hardware buttons / motion → **Start**. Check: swiping up / the
      Home button doesn't leave the app; triple-click + passcode ends the session.
      Give the passcode to the operators only.
- [ ] Operator cancel works in Guided Access: on the waiting screen, a 3-second press
      in the top-left corner opens "Cancel and restart?" (see README).
- [ ] Full flow on the iPad: enter a name → waiting screen → TouchDesigner renders
      and uploads → QR code appears → Done returns to an empty page 1.

## 7. Visitor phones (outstanding real-device checks from ticket 05)

Scan the QR code from step 6 with phones on **mobile data** (not the venue Wi-Fi/VPN).

- [ ] **iPhone Safari:** the page opens over HTTPS without warnings and greets the
      visitor by name.
- [ ] **iPhone Safari — inline video:** the MP4 card plays **inline** in the page
      (not forced full-screen), scrubbing/seeking works, sound plays after tapping
      play. (Needs HTTP range requests — `206` in step 4 — and an H.264 MP4 from
      TouchDesigner.)
- [ ] **iPhone Safari — Save Video / Save Image:** tapping **Save Video** opens the iOS
      share sheet; its **Save Video** action puts the video in the Photos app, where it
      plays. Same for the image (**Save Image**).
- [ ] **iPhone Safari — Download:** **Download** on the `.tar.gz` (or another non-media
      file) saves it to Files → Downloads.
- [ ] Android Chrome: video plays inline; **Save Video** / **Save Image** download the
      file (it appears in the gallery's Download album); Download saves other files.
- [ ] A made-up link `https://sta.example.com/s/00000000-0000-4000-8000-000000000000`
      shows "This link has expired or doesn't exist".

## 8. After go-live

- [ ] `docker compose logs caddy` shows no unexpected 403s from the iPad and no
      certificate errors after a day.
- [ ] Record the real `SITE_DOMAIN`, `KIOSK_IP`, VPN addresses and the Guided Access
      passcode holder in the operations notes.
