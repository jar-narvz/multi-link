#!/usr/bin/env bash
# Phase 29 answer-key check (Step 29.0). Usage, from the repo root: bash fixtures/expected/phase29/check.sh
# Compares `sessions --json`, `overview --json` and `menubar --json` for fixtures/sessions-phase29 at a fixed --now
# with the keys in this folder, using `cargo run` (never the installed binary). Keys are Claude's; do not edit them.
# The keys are today's output plus the Phase 29 fields (`status`, `needs`, `detail`, `status_since`), the V3 words
# in `menubar` phrases and the report's `statuses` counts (docs/design.md → Phase 29 decisions).
# Exit 0: all match. Exit 1: a mismatch or a broken key. Exit 2: the code has no `status` field yet.
set -euo pipefail
export TZ=UTC
K=fixtures/expected/phase29
ROOT=fixtures/sessions-phase29
NOW=2026-12-12T20:10:00Z
ML=(cargo run -q -p multi-link --)
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT

# Sanity: the fixture and keys exist and parse, and every key session has a status.
for f in sessions overview menubar; do
  jq -e . "$K/$f.json" >/dev/null || { echo "FAIL key $f.json does not parse"; exit 1; }
done
[[ $(find "$ROOT/.claude/sessions" -name '*.json' | wc -l) -eq 8 ]] || { echo "FAIL fixture: want 8 records"; exit 1; }
[[ $(jq '[.sessions[] | select(.status == null)] | length' "$K/sessions.json") -eq 0 ]] \
  || { echo "FAIL key sessions.json: a session lacks status"; exit 1; }

"${ML[@]}" sessions --json --root "$ROOT" --now "$NOW" >"$TMP/sessions.json"
if [[ $(jq '[.sessions[] | has("status")] | all' "$TMP/sessions.json") != true ]]; then
  echo "status field missing"; exit 2
fi
fail=0
check() { # key name, command...
  local name=$1 rc; shift
  set +e; "${ML[@]}" "$@" --root "$ROOT" --now "$NOW" >"$TMP/out" 2>/dev/null; rc=$?; set -e
  if (( rc != 0 )); then echo "FAIL $name: exit $rc"; fail=1; return; fi
  if diff <(jq -S . "$K/$name.json") <(jq -S . "$TMP/out") >"$TMP/diff"; then echo "ok   $name"
  else echo "FAIL $name"; head -40 "$TMP/diff"; fail=1; fi
}
check sessions sessions --json
check overview overview --json
check menubar menubar --json
exit $fail
