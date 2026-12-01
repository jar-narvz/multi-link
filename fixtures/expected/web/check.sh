#!/bin/sh
# Phase 27 answer-key check (Step 27.0). Usage, from the repo root: sh fixtures/expected/web/check.sh
# Starts `multi-link web` (the debug build of this checkout, never the installed binary) in fixture mode on a free
# port, checks the W3/W4 contract from docs/design.md "Phase 27 decisions" with curl, then stops the server.
# /api/menubar must match the menubar key after the same `jq -S` normalization fixtures/expected/menubar/check.sh
# uses; byte equality is tested in Rust. Keys are Claude's; do not edit them.
set -eu
export TZ=UTC
ROOT=fixtures/sessions-phase14 NOW=2026-11-10T22:20:00Z KEY=fixtures/expected/menubar/multi-repo.json
# ML_WEB_BIN overrides the binary (used once, in Step 27.0, to test this script against a stub server).
if [ -n "${ML_WEB_BIN:-}" ]; then BIN=$ML_WEB_BIN; else cargo build -q -p multi-link; BIN=target/debug/multi-link; fi
if ! "$BIN" web --help >/dev/null 2>&1; then echo "web subcommand missing"; exit 2; fi
TMP=$(mktemp -d); PID=
# shellcheck disable=SC2329 # called by the trap below
cleanup() { if [ -n "$PID" ]; then kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; fi; rm -rf "$TMP"; }
trap cleanup EXIT
"$BIN" web --port 0 --root "$ROOT" --now "$NOW" >"$TMP/out" 2>"$TMP/err" &
PID=$!
URL=
for _ in $(seq 1 300); do # up to 30 s for the flushed URL line
  URL=$(sed -n '1s#^multi-link web: \(http://127\.0\.0\.1:[0-9][0-9]*/\)$#\1#p' "$TMP/out")
  [ -n "$URL" ] && break
  kill -0 "$PID" 2>/dev/null || { echo "FAIL server exited early"; cat "$TMP/err"; exit 1; }
  sleep 0.1
done
[ -n "$URL" ] || { echo "FAIL no URL line within 30 s"; exit 1; }
PORT=${URL#http://127.0.0.1:}; PORT=${PORT%/}
C="curl -s --max-time 5"
code() { $C -o /dev/null -w '%{http_code}' "$@"; }
for _ in $(seq 1 300); do # up to 30 s for the first scan; 503 is allowed meanwhile
  [ "$(code "${URL}api/menubar")" = 200 ] && break; sleep 0.1
done
fail=0
want() { # name, expected, actual
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want $2, got $3"; fail=1; fi
}
want "GET / status" 200 "$(code "$URL")"
want "GET / type" "text/html; charset=utf-8" "$($C -o /dev/null -w '%{content_type}' "$URL")"
want "GET /api/menubar status" 200 "$(code "${URL}api/menubar")"
$C "${URL}api/menubar" >"$TMP/report"
jq -S . "$KEY" >"$TMP/key.n"; jq -S . "$TMP/report" >"$TMP/report.n" 2>&1 || true
if diff "$TMP/key.n" "$TMP/report.n" >"$TMP/diff"; then echo "ok   /api/menubar = multi-repo key"
else echo "FAIL /api/menubar differs from $KEY"; head -40 "$TMP/diff"; fail=1; fi
want "GET /nope" 404 "$(code "${URL}nope")"
want "POST /" 405 "$(code -X POST "$URL")"
want "Host evil.test" 421 "$(code -H 'Host: evil.test' "$URL")"
want "Host suffix trick" 421 "$(code -H "Host: 127.0.0.1:$PORT.evil.test" "$URL")"
want "Host localhost" 200 "$(code -H "Host: localhost:$PORT" "$URL")"
want "Origin foreign" 403 "$(code -H 'Origin: http://evil.test' "${URL}api/menubar")"
want "Origin own" 200 "$(code -H "Origin: http://127.0.0.1:$PORT" "${URL}api/menubar")"
$C -D "$TMP/h" -o /dev/null "$URL"
for h in 'cache-control: no-store' 'x-content-type-options: nosniff' 'referrer-policy: no-referrer' \
  "content-security-policy: default-src 'self'; frame-ancestors 'none'; object-src 'none'; base-uri 'none'"; do
  if tr -d '\r' <"$TMP/h" | grep -qiFx "$h"; then echo "ok   header $h"; else echo "FAIL header $h"; fail=1; fi
done
if tr -d '\r' <"$TMP/h" | grep -qi '^access-control-allow'; then echo "FAIL CORS header present"; fail=1; else echo "ok   no CORS headers"; fi
# SSE: the first event is the snapshot, a full report equal to the key.
curl -sN --max-time 3 "${URL}api/events" >"$TMP/sse" || true
sed -n 's/^data: //p' "$TMP/sse" | head -1 >"$TMP/first"
jq -S . "$TMP/first" >"$TMP/first.n" 2>/dev/null || true
if diff "$TMP/key.n" "$TMP/first.n" >/dev/null; then echo "ok   SSE snapshot = multi-repo key"
else echo "FAIL SSE first event is not the key report"; head -c 400 "$TMP/sse"; echo; fail=1; fi
exit $fail
