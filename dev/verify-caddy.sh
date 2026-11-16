#!/usr/bin/env bash
# Checks Caddy's access rules against a running stack with real HTTP requests.
#
#   dev/verify-caddy.sh <base-url> outsider   # this client is NOT KIOSK_IP: kiosk routes -> 403
#   dev/verify-caddy.sh <base-url> kiosk      # this client IS KIOSK_IP: kiosk routes work
#
# Set UPLOAD_VIA_CADDY=1 when CADDY_UPLOAD_IP includes this client.
# Extra curl options (e.g. `-k --resolve sta.example.com:443:127.0.0.1`) can be
# passed in CURL_OPTS. Exit status is the number of failed checks.
#
# The kiosk run creates one throw-away session and (if TD_BASE_URL points at the fake
# TouchDesigner) triggers one fake render for it.
set -u

base=${1:?usage: verify-caddy.sh <base-url> outsider|kiosk}
mode=${2:?usage: verify-caddy.sh <base-url> outsider|kiosk}
base=${base%/}
read -r -a extra <<<"${CURL_OPTS:-}"

failures=0
uuid=$(cat /proc/sys/kernel/random/uuid)

# status <method> <path> [curl args...] -> prints the HTTP status code
status() {
  local method=$1 path=$2
  shift 2
  curl -s -o /dev/null -w '%{http_code}' "${extra[@]}" -X "$method" "$@" "$base$path"
}

# expect <description> <expected status> <method> <path> [curl args...]
expect() {
  local what=$1 want=$2
  shift 2
  local got
  got=$(status "$@")
  if [[ "$got" == "$want" ]]; then
    printf 'ok    %-55s %s\n' "$what" "$got"
  else
    printf 'FAIL  %-55s got %s, want %s\n' "$what" "$got" "$want"
    failures=$((failures + 1))
  fi
}

# expect_body <description> <expected status> <regex> <path>: GET whose body matches regex
expect_body() {
  local what=$1 want=$2 re=$3 path=$4 body code
  body=$(curl -s -w '\n%{http_code}' "${extra[@]}" "$base$path")
  code=${body##*$'\n'}
  body=${body%$'\n'*}
  if [[ "$code" == "$want" && "$body" =~ $re ]]; then
    printf 'ok    %-55s %s\n' "$what" "$code"
  else
    printf 'FAIL  %-55s got %s (body match: %s)\n' "$what" "$code" "$([[ "$body" =~ $re ]] && echo yes || echo no)"
    failures=$((failures + 1))
  fi
}

json=(-H 'Content-Type: application/json')
session_body="{\"uuid\":\"$uuid\",\"fullName\":\"Caddy Check\"}"
# 64 KiB of JSON: far above the kiosk body limit, far below anything else.
big_body="{\"uuid\":\"$uuid\",\"fullName\":\"$(head -c 65536 /dev/zero | tr '\0' a)\"}"

echo "== open to everyone =="
expect_body "page 3 deep link /s/{uuid} serves the app" 200 '<app-root' "/s/$uuid"
asset=$(curl -s "${extra[@]}" "$base/s/$uuid" | grep -oE 'src="[^"]+\.js"' | head -n 1 | sed -E 's/src="([^"]+)"/\1/')
if [[ -n "$asset" ]]; then
  expect "static asset /${asset#/}" 200 GET "/${asset#/}"
else
  echo "FAIL  could not find a script asset in the app's HTML"
  failures=$((failures + 1))
fi
expect_body "public API reaches the backend (unknown -> 404 JSON)" 404 'unknown session' "/public/sessions/$uuid"

if [[ "$mode" == outsider ]]; then
  echo "== kiosk-only, from a non-kiosk address =="
  expect "page 1 /" 403 GET /
  expect "page 1 /index.html" 403 GET /index.html
  expect "page 2 /waiting/{uuid}" 403 GET "/waiting/$uuid"
  expect "unknown path (would fall back to page 1)" 403 GET /some/other/path
  expect "kiosk API POST /api/kiosk/sessions" 403 POST /api/kiosk/sessions "${json[@]}" -d "$session_body"
  expect "kiosk API GET /api/kiosk/sessions/{uuid}" 403 GET "/api/kiosk/sessions/$uuid"
  expect "kiosk API POST .../cancel" 403 POST "/api/kiosk/sessions/$uuid/cancel"
  expect "other API GET /api/health" 403 GET /api/health
  expect "render request POST /td/render" 403 POST /td/render "${json[@]}" -d "$session_body"
  expect "upload route is not exposed via Caddy" 403 POST "/sessions/$uuid/files"
elif [[ "$mode" == kiosk ]]; then
  echo "== kiosk-only, from KIOSK_IP =="
  expect_body "page 1 /" 200 '<app-root' /
  expect_body "page 2 /waiting/{uuid}" 200 '<app-root' "/waiting/$uuid"
  expect "kiosk API POST /api/kiosk/sessions" 201 POST /api/kiosk/sessions "${json[@]}" -d "$session_body"
  expect "kiosk API GET /api/kiosk/sessions/{uuid}" 200 GET "/api/kiosk/sessions/$uuid"
  expect "kiosk API body over the size limit -> 413" 413 POST /api/kiosk/sessions "${json[@]}" -d "$big_body"
  expect "kiosk API chunked body over the limit -> 413" 413 POST /api/kiosk/sessions "${json[@]}" -H 'Transfer-Encoding: chunked' -d "$big_body"
  expect "render request POST /td/render" 202 POST /td/render "${json[@]}" -d "$session_body"
  expect "render request body over the size limit -> 413" 413 POST /td/render "${json[@]}" -d "$big_body"
  expect "GET /api/health" 200 GET /api/health
  if [[ -n "${UPLOAD_VIA_CADDY:-}" ]]; then
    # CADDY_UPLOAD_IP includes this client: the backend answers (empty body -> 400).
    expect "upload route via Caddy reaches the backend" 400 POST "/sessions/$uuid/files"
  else
    expect "upload route is not exposed via Caddy (SPA, not backend)" 405 POST "/sessions/$uuid/files"
  fi
else
  echo "unknown mode: $mode (want outsider or kiosk)" >&2
  exit 64
fi

echo "== $failures failed =="
exit "$failures"
