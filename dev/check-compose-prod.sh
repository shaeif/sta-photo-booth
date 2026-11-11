#!/usr/bin/env bash
# Checks the resolved production Compose configuration (no containers are started):
#
#   dev/check-compose-prod.sh [env-file]     # default: .env.production.example
#
# - the fake TouchDesigner is not part of it
# - only Caddy publishes public ports (80 and 443)
# - the backend is published only on BACKEND_PUBLISH_ADDR (the VPN address)
# - MongoDB and MinIO publish no host ports
# - Caddy's site address is SITE_DOMAIN (automatic HTTPS), KIOSK_IP is set
# Exit status is the number of failed checks.
set -u
cd "$(dirname "$0")/.."

env_file=${1:-.env.production.example}
# Ignore compose-related variables from the calling shell; the env file decides.
unset COMPOSE_PROFILES CADDY_SITE_ADDRESS
cfg=$(docker compose --env-file "$env_file" -p sta-prod-check config --format json) || exit 1
val() { grep -E "^$1=" "$env_file" | tail -n 1 | cut -d= -f2-; }

failures=0
check() {
  local what=$1 got=$2 want=$3
  if [[ "$got" == "$want" ]]; then
    printf 'ok    %-60s %s\n' "$what" "$got"
  else
    printf 'FAIL  %-60s got %s, want %s\n' "$what" "$got" "$want"
    failures=$((failures + 1))
  fi
}
q() { jq -r "$1" <<<"$cfg"; }

check "services" "$(q '.services | keys | sort | join(",")')" "backend,caddy,minio,mongodb"
check "mongodb publishes no ports" "$(q '.services.mongodb.ports // [] | length')" 0
check "minio publishes no ports" "$(q '.services.minio.ports // [] | length')" 0
check "caddy publishes" \
  "$(q '[.services.caddy.ports[] | "\(.host_ip // "*"):\(.published)->\(.target)/\(.protocol)"] | sort | join(" ")')" \
  "*:443->443/tcp *:443->443/udp *:80->80/tcp"
vpn=$(val BACKEND_PUBLISH_ADDR)
check "backend published only on BACKEND_PUBLISH_ADDR ($vpn)" \
  "$(q '[.services.backend.ports[] | .host_ip // "*"] | unique | join(" ")')" "$vpn"
case "$vpn" in
  "" | 0.0.0.0 | "::" | "*") check "BACKEND_PUBLISH_ADDR is a specific address" "$vpn" "<a VPN IP>" ;;
esac
check "caddy site address is SITE_DOMAIN (automatic HTTPS)" \
  "$(q '.services.caddy.environment.SITE_ADDRESS')" "$(val SITE_DOMAIN)"
check "KIOSK_IP is passed to caddy" "$(q '.services.caddy.environment.KIOSK_IP')" "$(val KIOSK_IP)"

echo "== $failures failed =="
exit "$failures"
