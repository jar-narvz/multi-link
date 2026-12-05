#!/bin/sh
# Pass only when CI (ci.yml) has succeeded for <commit> on a push to main; wait while a run is queued or running.
# The Release workflow uses this instead of re-running all of CI on a second macOS runner (Step 27.3b).
# Needs `gh` with a token that can read Actions (GH_TOKEN). Tunables: CI_GATE_INTERVAL seconds between asks
# (default 30), CI_GATE_TRIES asks before giving up (default 90, so 45 min), CI_GATE_EMPTY_TRIES asks that may
# find no run at all before that counts as a failure (default 4: a tag pushed with main can beat CI's creation).
set -eu

fail() {
    printf 'ci-gate: %s\n' "$*" >&2
    exit 1
}

[ "$#" -eq 2 ] || fail 'usage: tools/ci-gate.sh <owner/repo> <commit>'
repo=$1
commit=$2
interval=${CI_GATE_INTERVAL:-30}
tries=${CI_GATE_TRIES:-90}
empty_tries=${CI_GATE_EMPTY_TRIES:-4}
query="repos/$repo/actions/workflows/ci.yml/runs?head_sha=$commit&branch=main&event=push&per_page=50"
err=$(mktemp "${TMPDIR:-/tmp}/ci-gate-err.XXXXXX")
trap 'rm -f "$err"' 0
trap 'exit 1' HUP INT TERM

try=1
while :; do
    # One line per run: "<status> <conclusion>"; conclusion is empty until the run completes.
    if runs=$(gh api "$query" --jq '.workflow_runs[] | "\(.status) \(.conclusion // "")"' 2> "$err"); then
        if printf '%s\n' "$runs" | grep -qx 'completed success'; then
            printf 'ci-gate: CI passed for %s on main\n' "$commit"
            exit 0
        fi
        total=$(printf '%s\n' "$runs" | grep -c . || true)
        pending=$(printf '%s\n' "$runs" | grep -v '^completed ' | grep -c . || true)
        if [ "$total" -eq 0 ] && [ "$try" -lt "$empty_tries" ]; then
            printf 'ci-gate: no CI run for %s yet (ask %s of %s)\n' "$commit" "$try" "$tries"
        elif [ "$pending" -eq 0 ]; then
            fail "no successful CI run for $commit on main (runs: $(printf '%s' "$runs" | tr '\n' ',' | sed 's/,$//')). Re-run CI on main for this commit (gh run rerun <id>), then re-run this workflow."
        else
            printf 'ci-gate: %s CI run(s) still queued or running (ask %s of %s)\n' "$pending" "$try" "$tries"
        fi
    elif grep -q 'HTTP 4[0-9][0-9]' "$err"; then
        # Wrong permissions or a renamed workflow will not fix itself: stop now instead of after 45 min.
        fail "GitHub API refused the request: $(cat "$err")"
    else
        printf 'ci-gate: GitHub API call failed (ask %s of %s); trying again: %s\n' "$try" "$tries" "$(cat "$err")" >&2
    fi
    [ "$try" -lt "$tries" ] || fail "timed out waiting for CI on $commit after $tries asks"
    try=$((try + 1))
    sleep "$interval"
done
