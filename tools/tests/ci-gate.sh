#!/bin/sh
# Tests tools/ci-gate.sh with a fake `gh` on PATH (no network), plus the release.yml shape that keeps a tag to
# one macOS runner (Step 27.3b: run 46769391783 died waiting for a second and third macOS runner).
set -eu
repo=$(CDPATH='' cd -- "$(dirname "$0")/../.." && pwd)
gate="$repo/tools/ci-gate.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/multi-link-ci-gate-test.XXXXXX")
trap 'rm -rf "$work"' 0
trap 'exit 1' HUP INT TERM
mkdir "$work/bin"
# Each call answers with the next file (answer.1, answer.2, ...), repeating the last one; args go to calls.log.
# An answer is either ERROR<code> (gh's HTTP error) or a list of "status conclusion" lines, turned into raw API
# JSON and run through real `jq` with the filter the gate passed, so a broken --jq filter fails these tests.
cat > "$work/bin/gh" <<'FAKE'
#!/bin/sh
n=$(($(cat "$FAKE_GH/count" 2>/dev/null || echo 0) + 1))
echo "$n" > "$FAKE_GH/count"
printf '%s\n' "$*" >> "$FAKE_GH/calls.log"
answer="$FAKE_GH/answer.$n"
[ -f "$answer" ] || answer=$(ls "$FAKE_GH"/answer.* | sort -t. -k2 -n | tail -n 1)
code=$(sed -n 's/^ERROR//p' "$answer")
if [ -n "$code" ]; then printf 'gh: Error (HTTP %s)\n' "$code" >&2; exit 1; fi
filter=
while [ "$#" -gt 0 ]; do [ "$1" = --jq ] && filter=$2; shift; done
[ -n "$filter" ] || { echo 'fake gh: no --jq' >&2; exit 2; }
jq -R 'split(" ") | {status: .[0], conclusion: (if (.[1] // "") == "" then null else .[1] end)}' "$answer" \
    | jq -s '{workflow_runs: .}' | jq -r "$filter"
FAKE
chmod +x "$work/bin/gh"
export PATH="$work/bin:$PATH" CI_GATE_INTERVAL=0 CI_GATE_TRIES=4 CI_GATE_EMPTY_TRIES=2
sha=0123456789abcdef0123456789abcdef01234567

case_no=0
setup() {
    case_no=$((case_no + 1))
    export FAKE_GH="$work/case$case_no"
    mkdir "$FAKE_GH"
    i=0
    for answer in "$@"; do
        i=$((i + 1))
        printf '%b' "$answer" > "$FAKE_GH/answer.$i"
    done
}
calls() { cat "$FAKE_GH/count"; }
expect_ok() {
    if ! sh "$gate" owner/repo "$sha" > "$work/out" 2> "$work/err"; then
        cat "$work/err" >&2
        printf 'FAIL: %s\n' "$1" >&2
        exit 1
    fi
    printf 'PASS: %s\n' "$1"
}
expect_bad() {
    if sh "$gate" owner/repo "$sha" > "$work/out" 2> "$work/err"; then
        printf 'FAIL: accepted %s\n' "$1" >&2
        exit 1
    fi
    if ! grep -F "$2" "$work/err" > /dev/null; then
        cat "$work/err" >&2
        printf 'FAIL: missing diagnostic for %s\n' "$1" >&2
        exit 1
    fi
    printf 'PASS: %s\n' "$1"
}

setup 'completed success\n'
expect_ok 'a successful CI run passes at once'
[ "$(calls)" = 1 ] || { echo 'FAIL: asked more than once' >&2; exit 1; }
grep -F "head_sha=$sha" "$FAKE_GH/calls.log" > /dev/null || { echo 'FAIL: query lacks head_sha' >&2; exit 1; }
grep -F 'repos/owner/repo/actions/workflows/ci.yml/runs' "$FAKE_GH/calls.log" > /dev/null \
    || { echo 'FAIL: query is not for ci.yml' >&2; exit 1; }
grep -F 'branch=main' "$FAKE_GH/calls.log" > /dev/null || { echo 'FAIL: query lacks branch=main' >&2; exit 1; }
grep -F 'event=push' "$FAKE_GH/calls.log" > /dev/null || { echo 'FAIL: query lacks event=push' >&2; exit 1; }

setup 'completed cancelled\ncompleted success\n'
expect_ok 'a rerun success beats an older cancelled run'

setup 'queued \n' 'in_progress \n' 'completed success\n'
expect_ok 'waits through queued and running, then passes'
[ "$(calls)" = 3 ] || { echo 'FAIL: expected 3 polls' >&2; exit 1; }

setup 'ERROR502\n' 'completed success\n'
expect_ok 'a transient API error is retried'

setup 'completed failure\n'
expect_bad 'a failed CI run' 'no successful CI run'
[ "$(calls)" = 1 ] || { echo 'FAIL: kept polling after a final failure' >&2; exit 1; }

setup 'completed cancelled\n'
expect_bad 'a cancelled CI run' 'no successful CI run'

setup ''
expect_bad 'no CI run for the commit' 'no successful CI run'
[ "$(calls)" = 2 ] || { echo 'FAIL: expected CI_GATE_EMPTY_TRIES asks before failing on no run' >&2; exit 1; }

setup '' 'queued \n' 'completed success\n'
expect_ok 'a CI run created after the first ask is waited for'

setup 'ERROR404\n'
expect_bad 'a 404 from the API' 'refused'
[ "$(calls)" = 1 ] || { echo 'FAIL: retried a 4xx' >&2; exit 1; }

setup 'in_progress \n'
expect_bad 'CI still running when time runs out' 'timed out'
[ "$(calls)" = 4 ] || { echo 'FAIL: expected CI_GATE_TRIES polls' >&2; exit 1; }

setup 'ERROR502\n'
expect_bad 'the API failing every time' 'timed out'

if sh "$gate" owner/repo > /dev/null 2> "$work/err"; then echo 'FAIL: accepted missing sha' >&2; exit 1; fi
grep -F 'usage' "$work/err" > /dev/null || { echo 'FAIL: no usage message' >&2; exit 1; }
printf 'PASS: usage error without a commit\n'

# Workflow shape: one macOS job per release, and no second full CI run.
release="$repo/.github/workflows/release.yml"
macos=$(grep -c 'runs-on: macos' "$release" || true)
[ "$macos" = 1 ] || { printf 'FAIL: release.yml has %s macOS jobs, want 1\n' "$macos" >&2; exit 1; }
printf 'PASS: release.yml runs one macOS job\n'
if grep -F 'workflows/ci.yml' "$release" | grep -v 'ci-gate' | grep -F 'uses:' > /dev/null; then
    echo 'FAIL: release.yml re-runs ci.yml' >&2
    exit 1
fi
printf 'PASS: release.yml does not re-run ci.yml\n'
grep -F 'tools/ci-gate.sh' "$release" > /dev/null || { echo 'FAIL: release.yml lacks the CI gate' >&2; exit 1; }
printf 'PASS: release.yml gates on CI\n'
