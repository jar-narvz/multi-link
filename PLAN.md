# PLAN.md — multi-link

Source of truth for what gets built, in order. Only Claude edits this file.
Full design and rationale: `docs/design.md`.

## Goal
One terminal screen showing every Claude Code and Codex session across my repos: which ones need me,
which Claude session handed work to which Codex session, and where each repo stands in its PLAN.md.

**Release 1** = core + `multi-link` CLI + TUI home screen + repo timeline.
Everything after Release 1 is an ordered, uncommitted backlog.

## Non-goals (Release 1)
Controlling sessions · harnesses other than Claude Code and Codex · cost tracking and history search ·
remote viewing · editing PLAN.md / PROGRESS.md · Codex → Claude links · desktop app · Claude Code mod.

## Steps

### Step 0.1 — Repo scaffold
- Files: `AGENTS.md`, `CLAUDE.md`, `PLAN.md`, `PROGRESS.md`, `README.md`, `.gitignore`,
  `docs/design.md`, `fixtures/README.md`
- Verify: `git status --short --untracked-files=all` lists exactly those 8 files, and `git check-ignore fixtures/raw/x.jsonl`
  prints `fixtures/raw/x.jsonl`.

### Step 0.2a — Generate known hand-offs (Claude)
- In `~/multi-link-sandbox/repo-a` and `repo-b` (small git repos, outside this repo), Claude runs
  `claude -p` sessions that hand work to Codex in each form: `codex exec`, `codex exec resume`,
  the Codex plugin, a background launch; two parallel sessions in repo-a (one in a worktree);
  two hand-offs seconds apart in one checkout; one manual `codex exec` with no Claude parent;
  one Claude session that only mentions `codex` without launching it.
- Claude records the ground truth (which Claude session / tool call launched which Codex id, and when)
  in `fixtures/raw/ground-truth.md`. Ground truth comes from the launches, not from parsing.
- Files: none committed (`~/multi-link-sandbox/`, ignored `fixtures/raw/`).
- Verify: `fixtures/raw/ground-truth.md` lists every case above, or says why one couldn't be made.

### Step 0.2 — Phase 0 spike: hand-offs and state signals (questions a, b)
- Use the sandbox sessions from 0.2a plus organic ones from the owner's repos.
- Copy real sessions into `fixtures/raw/` (git-ignored): 3 Claude → Codex hand-offs across 2 repos,
  including two parallel Claude sessions in one repo (one in a worktree), one `codex resume`,
  one background launch, one manual Codex run in the same folder, one stale session, and one
  ambiguous case: two hand-offs seconds apart in the same checkout. Cases not found in existing
  data are created on purpose; list any that couldn't be made.
- Record in `docs/history/phase0.md`:
  - (a) for each invocation form (exec, resume, plugin, background): where the child Codex id is
    observable, with field names. Go / no-go for exact links.
  - (b) which fields give busy / waiting / idle / finished for each harness, and a proposed freshness limit.
- Files: `docs/history/phase0.md` only (plus ignored `fixtures/raw/`).
- Verify: `docs/history/phase0.md` has sections (a) and (b), each ending in `Decision: go` or `Decision: no-go`,
  with field names only (no conversation content).

### Step 0.3 — Phase 0 spike: dependencies (questions c, d) — can run in parallel with 0.2
- (c) Is zoetrope's core usable as a library crate (public API for parsing and graph model)?
- (d) Does agtrace already link a Claude session to the Codex run it launched? Test it on the 0.2a
  sandbox sessions only (copied into a throwaway `HOME`), checked against `fixtures/raw/ground-truth.md`.
  Read its source first; don't run it if it writes into `~/.claude` / `~/.codex` or makes network calls.
- Third-party sources are cloned / built outside this repo (`~/multi-link-sandbox/deps/`).
- Files: `docs/history/phase0-deps.md` (separate from 0.2's `docs/history/phase0.md` so both can run at once;
  merged in Step 0.6).
- Verify: sections (c) and (d) exist, each ending in `Decision: go` / `Decision: no-go`, with the
  version (commit) tested and the command used.

### Step 0.4 — Scrubbed fixtures (Codex)
- Scrub the raw sessions into `fixtures/sessions/` (rules in `fixtures/README.md`), laid out like
  `~/.claude` and `~/.codex` so `--root fixtures/sessions` works. Add a malformed-line case.
  Add sample PLAN.md / PROGRESS.md files covering both step-id and both Verify styles.
- Files: `fixtures/sessions/**`, `fixtures/README.md` (layout section)
- Verify: `rg -l "/Users/|\bsk-|api_key" fixtures --glob '!raw/**' --glob '!README.md'` prints nothing; the case list in
  `fixtures/README.md` matches `fixtures/raw/ground-truth.md` case for case.

### Step 0.5 — Output schema and expected outputs (Claude)
- Claude writes `docs/output-schema.md` (fields of `sessions`, `links`, `steps` JSON) and hand-writes
  `fixtures/expected/{sessions,links,steps}.json` from the ground truth and the scrubbed files,
  including negative and ambiguous cases. Claude writes the answer key so the implementer (Codex)
  never writes the answers its code is tested against.
- Files: `docs/output-schema.md`, `fixtures/expected/*.json`
- Verify: `jq . fixtures/expected/*.json > /dev/null` succeeds; every link in `links.json` traces to a
  line in `ground-truth.md`; Codex reviews the schema and the expected files.

### Step 0.6 — Revise design from Phase 0
- Claude merges `docs/history/phase0-deps.md` into `docs/history/phase0.md`, updates `docs/design.md` and this plan with the go / no-go results, gets a Codex critique,
  then splits Phase 1 into steps.
- Verify: Review log below has a Phase 0 entry; Phase 1 has numbered steps with Verify commands.

### Phase 1 — Core + CLI (MVP)
Parsers, repo mapper, state machine, step parser, linker; `multi-link sessions | links | steps`.
Split in Step 0.6. The binding contract is `docs/output-schema.md`; the answer key is `fixtures/expected/`
(Claude-written; Codex never edits either). Decisions P1–P12: `docs/design.md` → "Phase 0 results and decisions".
- Supported PLAN / PROGRESS convention (the owner's real format, seen in route-impact and this repo):
  - PLAN.md step heading: `### Step <id> — <title>`, where `<id>` is `N` or `N.M`, optionally followed by
    one lowercase letter (`0.2a`; decision P11).
  - Verify line inside the step: `- Verify:` or `- **Verify:**`.
  - PROGRESS.md entry heading: `### YYYY-MM-DD — Step <id>: <title>`, optionally `— <agent>`.
  - Anything else → steps `unknown`. Fixtures must include both id styles and both Verify styles.
- Layout: a Cargo workspace, `crates/*` (members by glob), one crate per concern:
  `model` (output types, timestamps, JSONL reader), `claude`, `codex`, `plan` (parsers), `core`
  (repo mapper, process probe, state, linker, reports), `cli` (binary `multi-link`). Packages are named
  `multi-link-<dir>`; the CLI package is `multi-link`. Why: a format change touches one crate (swappable
  parsers), and parallel step sessions share one checkout, so a crate boundary keeps one step's
  half-written code from breaking another step's `cargo test -p`.
- Rules for every Phase 1 step: tests read fixtures via `env!("CARGO_MANIFEST_DIR")/../../fixtures/...`;
  JSON is compared as parsed `serde_json::Value`, never as bytes. Only Step 1.1 and steps that say so may
  change a `Cargo.toml` or `Cargo.lock`; needing another crate elsewhere is a stop-and-say.
- "Parallel with" = no shared code files, no dependency, and neither compiles the other's crate. Steps
  that share a crate never run in parallel. `PROGRESS.md` and the git index are still shared, so in
  parallel steps: Codex does not edit `PROGRESS.md` but ends its run with the entry text; the step's
  Claude session re-reads `PROGRESS.md` and prepends the entry just before committing, and commits with
  `git add <paths>` then `git commit -m "…" -- <paths>` so another session's staged files never ride along.
- Verify (whole phase): `cargo test --workspace` passes; each command in `docs/output-schema.md` →
  "Phase 1 Verify commands" equals its expected file; negative fixtures produce no link; the ambiguous
  variant produces `ambiguous`. Step 1.9 runs exactly this.

### Step 1.1 — Workspace, output model, JSONL reader
- Files: `Cargo.toml` (workspace, `members = ["crates/*"]`), `Cargo.lock`,
  `crates/model/{Cargo.toml,src/lib.rs,src/time.rs,src/jsonl.rs,tests/model.rs}`; skeletons (Cargo.toml +
  empty `src/lib.rs`, or `src/main.rs` for cli) for `crates/{claude,codex,plan,core,cli}`, declaring every
  external crate Phase 1 needs (serde, serde_json, a date-time crate, clap; tempfile as a dev-dependency)
  and each crate's dependency on `model` only. `core` must not depend on `claude`/`codex`/`plan` yet.
- Model: serde types for every object in `docs/output-schema.md` (Session, Segment, Skipped, Link,
  Candidate, StepsReport, RepoSteps, Step, Entry, Verify) with every field always serialised (`null`/`[]`,
  never omitted); a `Timestamp` that prints RFC 3339 UTC with exactly 3 fractional digits.
- JSONL reader: yields `(line_no, serde_json::Value)` or a `Skipped` with `invalid_json` / `empty_line`;
  an unterminated last line is buffered, not reported. `unknown_type` is left to each parser.
- CLI skeleton: `multi-link` with subcommands `sessions`, `links`, `steps` and the flags in the schema;
  each prints "not implemented" and exits 2 for now.
- Verify: `cargo test --workspace` → `test result: ok` for every crate, with tests in `tests/model.rs`:
  (1) a Session with all-null optional fields serialises with all 13 keys; (2) epoch ms `1793315559714`
  → `"2026-10-29T23:12:39.714Z"`; (3) reading the malformed Claude fixture
  (`.claude/projects/-home-dev-repo-e/…0e.jsonl`) gives skipped line 3 `invalid_json` and line 4
  `empty_line` and still yields line 5 and later lines; (4) a temp file whose last line has no newline
  yields no skipped entry for it. And `cargo run -q -p multi-link -- --help` lists `sessions`, `links`, `steps`.

### Step 1.2 — Claude transcripts and session records
- Depends on: 1.1. Parallel with: 1.3, 1.4, 1.5
- Files: `crates/claude/src/**`, `crates/claude/tests/fixtures.rs`
- Discovers `<root>/.claude/projects/*/*.jsonl` (main transcripts) and `<id>/subagents/agent-*.jsonl`;
  parses `<root>/.claude/sessions/*.json`. Per transcript: `id`, `transcript`, `cwd`, `branch`,
  `started_at`, `last_activity`, `subagents` by the schema's Session rules; unknown top-level `type` →
  `unknown_type` skipped (known list in the schema). Per record: `pid`, `procStart`, `sessionId`, `cwd`,
  `status`, `statusUpdatedAt`, `startedAt`, `updatedAt`.
- Verify: `cargo test -p multi-link-claude` → `test result: ok`, including a test that, for each of the 13
  Claude sessions in `fixtures/expected/sessions.json` with a non-null `transcript`, the fields `id`,
  `transcript`, `cwd`, `branch`, `started_at`, `last_activity`, `subagents` are equal; 5 records parsed
  (1 `busy`, 4 `idle`); the Claude entries of `skipped` equal the expected file's (repo-e lines 3, 4, 5).

### Step 1.3 — Codex rollouts
- Depends on: 1.1. Parallel with: 1.2, 1.4, 1.5
- Files: `crates/codex/src/**`, `crates/codex/tests/fixtures.rs`
- Discovers `<root>/.codex/sessions/**/rollout-*.jsonl`. Per file: `id` (first `session_meta.payload.id`),
  `transcript`, `cwd`, `branch`, `started_at`, `last_activity`, and turns (`task_started` /
  `task_complete` paired by `turn_id`); unknown top-level `type` → `unknown_type`.
- Verify: `cargo test -p multi-link-codex` → `test result: ok`, including: for each of the 9 Codex sessions
  in `fixtures/expected/sessions.json`, the same 6 fields are equal; rollout `01a189e2-…` (exec + resume)
  has 2 turns, both complete; the Codex `skipped` entry (synthetic file line 2, `invalid_json`) matches.

### Step 1.4 — PLAN.md / PROGRESS.md parser and steps report
- Depends on: 1.1. Parallel with: 1.2, 1.3, 1.5
- Files: `crates/plan/src/**`, `crates/plan/tests/fixtures.rs`
- Implements `docs/output-schema.md` → `steps` for a list of repo folders (relative paths resolve
  against the root).
- Verify: `cargo test -p multi-link-plan` → `test result: ok`, including: the report for
  `fixtures/sessions` with repos `repos/repo-a`, `repos/repo-b` equals `fixtures/expected/steps.json`;
  unit tests for id `0.2a`, `0.10` ≠ `0.1`, results `pass` / `ok` / `fail` / other → `unknown`, a folder
  without PLAN.md → `missing`, a PLAN.md without step headings → `unsupported` (temp dirs).

### Step 1.5 — Repo mapper and process probe
- Depends on: 1.1. Parallel with: 1.2, 1.3, 1.4
- Files: `crates/core/src/{lib.rs,repo.rs,probe.rs}`, `crates/core/tests/repo_probe.rs`
- Repo mapper: real mode resolves `cwd` → git root of the main checkout (`git rev-parse
  --show-toplevel` / `--git-common-dir`, local only) while keeping the checkout; fixture mode returns
  `cwd`. Probe: a trait with a real `ps -p <pid> -o lstart=` implementation (alive iff the output equals
  `procStart`) and a fake for tests. Three outcomes: `Alive`; `Gone` (`ps` ran and printed nothing for the
  pid, or a different start time = pid reused); `Unavailable` (`ps` missing, failed to run, permission
  error). Fixture mode always gives `Unavailable`.
- Verify: `cargo test -p multi-link-core` → `test result: ok`, including: a temp git repo plus `git
  worktree add`, with sessions in a nested subfolder of each → both map to the main repo root with
  distinct checkouts; fixture mode returns `cwd`; real probe: the test's own pid with its `lstart` →
  `Alive`; same pid with a wrong start string → `Gone`; a spawned child that has exited and been reaped
  → `Gone`; probe pointed at a non-existent `ps` binary → `Unavailable`.

### Step 1.6 — Claude hand-off calls and invocation recogniser
- Depends on: 1.2. Parallel with: 1.3, 1.4, 1.5 (no shared crate)
- Files: `crates/claude/src/**`, `crates/claude/tests/{fixtures.rs,invocation.rs}`
- Extracts Bash `tool_use` calls from `assistant` records only (main and subagent transcripts; ignore
  `api-request-blob` copies) with `id`, `at`, `checkout`, `subagent`, `command`, `run_in_background`,
  and the matching `tool_result` text (`message.content` and `toolUseResult.stdout`). Recognises launches
  by the schema's grammar (`exec` / `resume` / `plugin`).
- Verify: `cargo test -p multi-link-claude` → `test result: ok`, including table tests: `codex exec "x"` →
  exec; `codex exec resume <uuid>` and `codex resume <uuid>` → resume with the id; `cd d && codex exec
  "a; b"` → one exec; `node /p/codex-companion.mjs task …` → plugin; `… task-resume-candidate`,
  `codex --version`, `ls ~/.codex/sessions`, `FOO=1 codex exec` → none. Fixture test: exactly 13 recognised
  launches, and their `(parent, invocation, form, background, at, checkout, subagent)` equal those of
  the 13 links in `fixtures/expected/links.json`; the mention session has none.

### Step 1.7 — Session state and sessions report
- Depends on: 1.2, 1.3, 1.5. Not parallel with 1.6 (core will compile the claude crate).
- Files: `crates/core/Cargo.toml`, `Cargo.lock` (add `claude`, `codex` deps),
  `crates/core/src/{lib.rs,state.rs,sessions.rs}`, `crates/core/tests/sessions.rs`
- State rules in schema order (process exit first; 300 s freshness for `busy` only), segments, record-only
  sessions, `--since` window, ordering, merged `skipped`.
- Verify: `cargo test -p multi-link-core` → `test result: ok`, including: the sessions report for
  `fixtures/sessions`, now `2026-10-29T23:15:00Z`, since all, fixture mode, equals
  `fixtures/expected/sessions.json`; unit tests: busy record at `statusUpdatedAt` + 301 s → `stale`;
  idle record 3 h old → `idle`; fake probe "gone" and "different start" → `finished`/`process_exit`;
  open Codex turn ≤ 300 s → `busy`/`open_turn`, older → `stale`; an earlier unmatched turn followed by a
  completed last turn → `unknown`/`turns_complete`; probe `Unavailable` → record trusted, never
  `finished`; `--since 2h` drops old transcript sessions but keeps record-only ones. Merge test (temp
  root): a record whose `sessionId` equals a transcript's id gives one session with the transcript's
  fields, `record` set and the record's state, and it stays listed when the transcript is outside `--since`.

### Step 1.8 — Linker and links report
- Depends on: 1.6, 1.7
- Files: `crates/core/src/{lib.rs,link.rs,links.rs}`, `crates/core/tests/links.rs`
- Exact evidence in schema order (`resume_arg`, `stdout`, `thread_ready`, `task_output` with the
  fixture-mode lookup `<root>/task-output/<file name>`), then the 60 s same-checkout heuristic,
  `unparented`, `--since` visibility.
- Verify: `cargo test -p multi-link-core` → `test result: ok`, including: links report for
  `fixtures/sessions` equals `fixtures/expected/links.json`; the "Ambiguous variant" test from the schema
  (temp copy with the two `session id:` lines replaced) equals `fixtures/expected/links-amb-hidden.json`;
  a temp copy without `task-output/be01y5dv6.output` turns the bg link (parent `07c80c2e…`) into
  `heuristic`, child `01a189e3-f419-79a1-b801-38f3fecd7480`, `evidence: null`, candidates
  `[{id: that child, gap_ms: 474}]`, `unparented` unchanged; a command `cd x && codex exec …` and one with
  `codex exec -C x …`, without exact evidence, give `unlinked` with `candidates: []` even when a Codex run
  started in the record's cwd; a resume link to a child doesn't remove that child from an earlier exec's
  heuristic candidates. `--since` (temp roots, `--since 1h`): old parent + recent child → link listed;
  recent parent + old child → listed; an old exact link still excludes its child from a recent call's
  candidates; `unparented` lists only listed sessions.

### Step 1.9 — CLI commands
- Depends on: 1.4, 1.7, 1.8
- Files: `crates/cli/src/**`, `crates/cli/tests/cli.rs`, `crates/cli/Cargo.toml`, `Cargo.lock`
  (add `core`, `plan` deps)
- `sessions`, `links`, `steps` with the schema's flags; `--json` prints the reports; without `--json`, a
  plain table (one line per session / link / step). `--root` turns on fixture mode.
- Verify: `cargo test --workspace` → all `ok`; and each of these prints `same`:
  ```
  diff <(cargo run -q -p multi-link -- sessions --root fixtures/sessions --now 2026-10-29T23:15:00Z --since all --json | jq -S .) <(jq -S . fixtures/expected/sessions.json) && echo same
  diff <(cargo run -q -p multi-link -- links --root fixtures/sessions --now 2026-10-29T23:15:00Z --since all --json | jq -S .) <(jq -S . fixtures/expected/links.json) && echo same
  diff <(cargo run -q -p multi-link -- steps --root fixtures/sessions --repo repos/repo-a --repo repos/repo-b --json | jq -S .) <(jq -S . fixtures/expected/steps.json) && echo same
  ```
  Real-data smoke (read-only, output not saved): `cargo run -q -p multi-link -- sessions --json >
  /tmp/ml-smoke.json && jq '(.sessions|length), (.skipped|length)' /tmp/ml-smoke.json && rm
  /tmp/ml-smoke.json` exits 0 and prints two numbers; paste only the numbers.

### Step 1.10 — Probe compares start times in UTC (bug found by the 1.9 real-data smoke test)
- Cause: `~/.claude/sessions/<pid>.json` `procStart` is UTC; `ps -o lstart=` prints local time, so every
  live session's start time mismatches and is reported `finished` (19/19 Claude sessions on real data).
- Fix: run `ps` with `TZ=UTC` in its environment; add a unit test that feeds a UTC `procStart` and a
  matching UTC `lstart` line, and one where only the local-time rendering would match (must not be alive).
- Files: `crates/core/src/probe.rs`, `crates/core/tests/repo_probe.rs`
- Verify: `cargo test --workspace` → all `ok`; and on real data
  `cargo run -q -p multi-link -- sessions --json | jq '[.sessions[]|select(.harness=="claude")|.state]|group_by(.)|map({(.[0]):length})|add'`
  shows at least one Claude session that is not `finished` while a desktop session is open.

### Phase 2 — Hook
An optional Claude Code hook records hand-offs and "needs me" moments as they happen. Decisions H1–H10:
`docs/design.md` → "Phase 2 decisions". Hook facts below come from the Claude Code hooks docs
(code.claude.com/docs/en/hooks, read 2026-10-29, Claude Code 2.1.303); they are assumptions until Step 2.1
confirms them on real payloads, like Phase 0 did for transcripts.
- **Safety rules (every step):**
  - multi-link never writes to `~/.claude/` or `~/.codex/`, settings included. `multi-link hook install`
    **prints** the settings snippet and the file to paste it into; `hook uninstall` prints what to remove.
    Neither writes anything anywhere.
  - The hook writes only below `$MULTI_LINK_HOME` (default `~/.multi-link`), in `hook/<session_id>.jsonl`;
    a `session_id` that is not UUID-shaped is dropped, so a payload can't steer the path. Containment: the
    state dir must be absolute, and after resolving it the hook refuses (writes nothing) if it is inside
    `~/.claude` or `~/.codex`; `hook/` and the record file are opened without following symlinks
    (`symlink_metadata` check + `O_NOFOLLOW`), so a planted link can't redirect the append (Codex P1 #1).
  - Every hook entry is `"async": true`: Claude doesn't wait for it, and any decision it printed would be
    ignored, so the hook can't approve, deny or block anything (docs: decision fields have no effect on
    async hooks). It also prints nothing, always exits 0, and stops itself within 30 s (async hooks get no
    enforced timeout): a watchdog thread started first calls `process::exit(0)` at the deadline, which also
    covers stalled stdin or a blocked write; a no-op panic hook plus `catch_unwind` keep panics silent.
  - Records hold ids, times and enum values only: no command text, prompt, or tool output.
- **Events** (H2, H3): `PostToolUse` matcher `Bash` (hand-offs; `tool_use_id` ties the record to the
  transcript's `tool_use.id`); `PermissionRequest` and `Notification` matcher
  `permission_prompt|elicitation_dialog` ("needs me"). `idle_prompt` is not "needs me": an idle session
  is already `idle` from its session record. Codex waiting stays unsupported.
- **Step tags** (H6): the first `Step <id>` (case-insensitive `step`, `<id>` in the P11 grammar) in a
  recognised launch segment's text is that hand-off's step. Read from the Bash command actually run,
  because the Codex plugin's subagent rewrites the prompt it was given; a rewrite that drops the tag gives
  `step: null`, never a guess. Convention for hand-off prompts (already in CLAUDE.md): start with
  "Read AGENTS.md, then do Step <id> in PLAN.md." Parsed from transcripts, so it works without the hook
  and on history.
- Supported test environment: `~/multi-link-sandbox/repo-a` with the hook in that repo's own
  `.claude/settings.local.json` (project scope; if 2.1 finds `-p` ignores that file, `.claude/settings.json`
  in the same sandbox repo). Claude runs it unattended. Enabling the hook for the owner's real repos stays
  the owner's paste of `hook install` output.
- Parallel rules from Phase 1 apply (Codex returns the PROGRESS entry text; the step session prepends it
  and commits with `git commit -- <paths>`). Only steps that say so change a `Cargo.toml` / `Cargo.lock`.
- Verify (whole phase, Step 2.8 runs it): for one real background hand-off and one foreground hand-off,
  the child id the hook records equals the id read independently from `~/.codex/sessions` (the only new
  rollout since a marker file); a hand-off without an observable id (output sent to `/dev/null`) stays
  `heuristic` (or `unlinked`), never `exact`; a sandbox session held at a permission prompt shows
  `waiting` / `hook` in `multi-link sessions --json`, and no longer does after the prompt is answered.

### Step 2.1 — Hook payload spike (Claude)
- Depends on: Phase 1. Parallel with: 2.2
- In the sandbox, a throwaway capture hook (`async: true`, `… || true`) in
  `repo-a/.claude/settings.local.json` for `PostToolUse` (Bash), `PermissionRequest`, `Notification` (all
  types), `PostToolUseFailure`, `Stop`. It stores an allowlist, not whole payloads (Codex P1 #2): a `jq`
  filter keeps ids, times, paths and enum fields verbatim (`session_id`, `transcript_path`, `cwd`,
  `hook_event_name`, `tool_name`, `tool_use_id`, `agent_id`, `notification_type`,
  `tool_input.run_in_background`, any `/…\.output` path and `session id:` / `Thread ready (` uuid found in
  `tool_response`) and replaces every other value with its JSON type and length, plus the hook's own
  receive time; output to `~/.multi-link/spike/<event>.jsonl`. Claude runs `claude -p` hand-offs with
  `--allowedTools` for codex: foreground `codex exec`, background `codex exec`, `codex exec resume <uuid>`,
  the Codex plugin, and `codex exec … > /dev/null 2>&1`; then one non-allowed command to trigger a
  permission request (`-p` denies it); then tries an interactive `claude` session driven by `/usr/bin/expect`
  (tmux is not installed) held at a permission prompt and then answered.
- Raw payloads go to `fixtures/raw/hook/` (git-ignored); the capture hook is removed afterwards.
- Answer in `docs/history/phase2-hook.md`, field names only, each question ending `Decision: go` / `no-go`:
  (e) do `settings.local.json` hooks run in `-p`? (f) does `session_id` equal the transcript stem and
  `tool_use_id` the transcript's `tool_use.id`, including for the plugin's subagent call (`agent_id`)?
  (g) what is `tool_response` for a background call, and where is the task output path (or how is it
  derived)? how many ms after the hook fires does the `session id:` line appear in that file?
  (h) which of `PermissionRequest` / `Notification` fire for a permission prompt (interactive and `-p`),
  with which `notification_type`? (i) between the prompt appearing and being answered, does Claude write
  any transcript line or session-record update (if so, `last_activity` can't clear `waiting`; name the
  clearing signal instead)? (j) can an `expect`-driven interactive session be held at a prompt unattended
  (needed for 2.8's waiting Verify)? (k) does an async hook still polling survive until it writes, in `-p`
  (docs: unfinished async hooks are killed at teardown) and interactively? Test with a capture hook that
  sleeps 10 s before writing, on a background hand-off; if killed in `-p`, 2.5 records the hand-off first
  (child `null`) and appends a second record when the id appears (Codex P2 #8).
- Files: `docs/history/phase2-hook.md` only (plus ignored `fixtures/raw/hook/`).
- Verify: `docs/history/phase2-hook.md` has sections (e)–(k), each ending in `Decision: go` or `Decision: no-go`;
  `jq -r '.. | strings' ~/.multi-link/spike/*.jsonl | rg -v '^(<[a-z]+:[0-9]+>|[0-9a-f-]{36}|toolu_\w+|/.+|[A-Za-z_]+|[0-9T:.Z-]+)$'`
  prints nothing (only allowlisted value shapes were stored);
  `ls ~/multi-link-sandbox/repo-a/.claude/settings.local.json` fails (capture hook removed);
  `git status --short` shows only `docs/history/phase2-hook.md` (and PROGRESS.md).
- Stop and ask if (f) is no-go (no way to tie a hook record to a transcript call) or if hooks can run only
  from `~/.claude/` settings.

### Step 2.2 — Output contract: step tags, hook evidence, waiting (Claude)
- Depends on: Phase 1. Parallel with: 2.1 (nothing here depends on hook payloads; the `waiting` row,
  which does, is in 2.4)
- `docs/output-schema.md`: Link gains `step` (string|null, H6 tag of the launch segment); `evidence` gains
  `"hook"`, checked after the four transcript sources (H5); `state_evidence` gains `hook` (row defined in
  2.4); Segments stay one per session with `step: null` (H7: per-hand-off segments deferred);
  `step_source` `hook` removed from the contract.
- Answer key first: after this commit `links.json` has `step` and the Phase 1 tests are red until 2.3
  lands (as in Phase 0.5 → 1.x). 2.3 starts right after; only docs steps may run in between.
  A "Tagged variant": a temp copy in which the exec case's `tool_use.input.command` has
  `Read AGENTS.md, then do Step 1.2 in PLAN.md. ` inserted at the start of its prompt argument (the
  `tool_use` only; results and other records unchanged).
- Expected files: every link in `links.json` and `links-amb-hidden.json` gains `"step": null` (fixture
  prompts are placeholders); new `fixtures/expected/links-tagged.json` (exec link `step: "1.2"`, all
  else equal to `links.json`).
- Files: `docs/output-schema.md`, `fixtures/expected/{links,links-amb-hidden,links-tagged}.json`
- Verify: `jq . fixtures/expected/*.json > /dev/null` succeeds;
  `jq '[.links[]|has("step")]|all' fixtures/expected/links*.json` prints `true` ×3;
  `diff <(jq -S 'del(.links[].step)' fixtures/expected/links.json) <(jq -S 'del(.links[].step)' fixtures/expected/links-tagged.json) && echo same`
  prints `same`; `cargo test --workspace --no-fail-fast` fails only in model
  `every_expected_report_round_trips` and cli `phase_one_json_matches_answer_keys` (expected red until 2.3;
  core stays green because serde drops the unknown `step` key); Codex reviews the schema diff (read-only).

### Step 2.3 — Step tags in links, model changes, hook crate skeleton (Codex)
- Depends on: 2.2. Parallel with: 2.4 (2.4 puts its expected files in `fixtures/expected/hook/`, which the
  model round-trip test's non-recursive scan skips, so 2.4 can't turn 2.3's Verify red)
- Model: `Link.step: Option<String>`; `LinkEvidence::Hook`; `StateEvidence::Hook`; drop `StepSource::Hook`.
- Tag parser: `multi_link_plan::step_tag(text) -> Option<String>` reusing the plan crate's id grammar (one
  grammar, one place); `multi_link_claude::Invocation` gains `step` from the launch segment;
  `multi-link-claude` depends on `multi-link-plan`. Linker copies it into `Link.step`.
- Skeleton `crates/hook/{Cargo.toml,src/lib.rs}` (package `multi-link-hook`, deps model, claude, serde,
  serde_json, time; tempfile dev) so Steps 2.5 and 2.6 never edit a manifest in parallel.
- Model test: `every_expected_report_round_trips` learns `links-tagged.json`.
- Files: `crates/model/src/lib.rs`, `crates/model/tests/model.rs`, `crates/plan/src/**`,
  `crates/plan/tests/fixtures.rs`, `crates/claude/{Cargo.toml,src/invocation.rs}`,
  `crates/claude/tests/invocation.rs`, `crates/core/src/link.rs`, `crates/core/tests/links.rs`,
  `crates/hook/{Cargo.toml,src/lib.rs}`, `Cargo.lock`
- Verify: `cargo test --workspace` → all `ok`, including: `step_tag` table tests (`do Step 1.2 in` → `1.2`;
  `step 4` → `4`; `Step 0.2a` → `0.2a`; `Step 0.10` → `0.10`; `Steps 1` / `step1.2` / `Step 1.2.3` → none;
  two tags → the first); the links report equals `links.json`; the Tagged variant test equals
  `links-tagged.json`; and the three Phase 1 CLI diffs (Step 1.9 Verify) still print `same`.

### Step 2.4 — Hook record contract and fixtures (Claude)
- Depends on: 2.1, 2.2. Parallel with: 2.3 (no code, and its expected files live in a subfolder, see 2.3)
- `docs/output-schema.md` → "Hook records": file layout (`<state>/hook/<session_id>.jsonl`, where
  `<state>` = `$MULTI_LINK_HOME`, else `$HOME/.multi-link`; fixture mode `<root>/.multi-link`), one JSON
  object per line, fields (draft, fixed by 2.1's findings): `v: 1`, `kind` (`handoff` | `waiting`),
  `at` (hook clock, RFC 3339 UTC ms), `session_id`, `agent_id`, `event` (source hook event),
  `tool_use_id`, `cwd`, `child`, `child_evidence` (`stdout` | `thread_ready` | `task_output` | null),
  `notification_type`. Reader rules: unknown `v` / `kind` → `skipped` `unknown_type`; bad line →
  `invalid_json`; hook files are listed in `skipped` like transcripts. State: the `waiting` / `hook` row
  (H8), after `finished` and before `busy`, with the clearing signal chosen in 2.1 (i) (if (i) needs extra
  clearing events, the snippet in 2.7 adds them; if (h) is no-go, `waiting` stays unemitted and this is
  recorded, not worked around). Visibility: a session whose latest hook record is an uncleared `waiting`
  is always listed, like a record session, so an overnight wait survives the 2 h window (Codex P2 #7).
- Synthetic hook fixtures in `fixtures/hook/` (not real payloads, referencing existing fixture ids):
  a `handoff` for the bg invocation (child = its known child, `task_output`); a `handoff` with `child: null`
  for one organic repo-c invocation (stays `unlinked`: null gives no evidence); a `handoff` whose child
  conflicts with a transcript-exact link; a `waiting` record for a transcript-only session older than 2 h
  after its `last_activity`; a `waiting` record before another session's `last_activity` (cleared); one
  malformed line and one `v: 2` line. "Hook variant": a temp copy of
  `fixtures/sessions` with `fixtures/hook/` copied to `.multi-link/hook/` and `task-output/be01y5dv6.output`
  removed. Expected `fixtures/expected/hook/{sessions,sessions-2h,links}.json` (`sessions-2h` = default
  window at the fixture `--now`); existing expected files unchanged.
- Files: `docs/output-schema.md`, `fixtures/hook/**`, `fixtures/expected/hook/*.json`,
  `fixtures/README.md` (hook fixture section)
- Verify: `jq . fixtures/expected/*.json fixtures/expected/hook/*.json > /dev/null` succeeds; in
  `hook/links.json` the bg link is `exact` / `hook` with the same child as in `links.json`, the repo-c
  null-child link is `unlinked`, the conflict link keeps its transcript evidence; `hook/sessions.json` and
  `hook/sessions-2h.json` each have exactly one `waiting` / `hook` session (the old one) plus the H11 `waiting` / `session_record` row; `git diff --stat` touches
  no existing expected file; Codex reviews (read-only).
- H11 (added after 2.1): also add a scrubbed live session record with `status: "waiting"` + `waitingFor`
  (from `fixtures/raw/hook/` snapshots) and its expected `sessions` row: `waiting` / `session_record`.

### Step 2.5 — Hook recorder library (Codex)
- Depends on: 2.3, 2.4. Parallel with: 2.6 (hook compiles model + claude, core compiles neither hook nor
  is compiled by it; neither edits a shared crate)
- `multi_link_hook::record(payload: &[u8], env: &HookEnv) -> Option<HookRecord>` and `write(&HookRecord,
  state_dir)`: `PostToolUse` + `Bash` + `multi_link_claude::recognise` → `handoff` (child from
  `tool_response` stdout `session id:` / `Thread ready (`, else for a background call by polling the task
  output file per 2.1 (g) every 250 ms up to 25 s, reading ≤ 64 KiB; two records if 2.1 (k) says so); `PermissionRequest` /
  `Notification` (`permission_prompt`, `elicitation_dialog`) → `waiting`; anything else → `None`, nothing
  written. One `write()` per record with `O_APPEND`, line < 4 KiB. Clock and sleep injected for tests.
  Its own `session id:` line parser (H9: keeps the hook crate off core so 2.5 ∥ 2.6).
- Files: `crates/hook/src/**`, `crates/hook/tests/hook.rs`
- Verify: `cargo test -p multi-link-hook` → `test result: ok`, including: each payload shape from 2.1
  (synthetic copies with field names from `docs/history/phase2-hook.md`, no real content) → the record expected by
  the schema; non-codex Bash, `codex --version`, unknown event, invalid JSON, empty stdin, 10 MiB stdin →
  `None`; `session_id` `../x` → nothing written; a background payload whose output file gains the
  `session id:` line after 3 fake seconds → that child; never gains it → `child: null` after the 30 s cap
  (fake clock); writing into a temp `HOME` with `.claude/` and `.codex/` dirs leaves both byte-identical
  (recursive listing + hashes before/after) and creates only `.multi-link/hook/<uuid>.jsonl`; state dir
  `<HOME>/.claude/x`, `<HOME>/.codex`, a relative path, `hook/` as a symlink to another temp dir, and the
  record file as a symlink → nothing written anywhere (target dirs unchanged); an unwritable state dir →
  `Err` returned, no panic; 8 threads appending 100 records each → 800 valid lines.

### Step 2.6 — Core reads hook records: hook evidence and waiting (Codex)
- Depends on: 2.3, 2.4. Parallel with: 2.5
- Reader for `<state>/hook/*.jsonl` per the schema (fail-soft, `skipped`); linker adds `hook` evidence
  after the transcript sources, matched on (`session_id` = parent, `tool_use_id` = invocation); a hook
  child that disagrees with transcript evidence is ignored and counted in a new `hook_conflicts`
  diagnostic; `child: null` gives no evidence. State: the `waiting` / `hook` row. `Options` gains the
  state dir (fixture mode: `<root>/.multi-link`).
- Files: `crates/core/src/{lib.rs,hook.rs,link.rs,links.rs,sessions.rs,state.rs}`,
  `crates/core/tests/{hook.rs,links.rs,sessions.rs}`, `crates/cli/src/main.rs` (only to fill the new
  `Options` field so the workspace builds)
- Verify: `cargo test -p multi-link-core` → `test result: ok`, including: Hook variant links equal
  `hook/links.json`, sessions (`--since all`) equal `hook/sessions.json`, sessions with the default 2 h
  window equal `hook/sessions-2h.json`; the plain fixture reports still equal
  `links.json` / `sessions.json` (no `.multi-link/` there); unit tests: waiting then a later transcript line
  → not waiting; waiting + process gone → `finished`; waiting on a Codex session id → ignored.
- H11 (added after 2.1): state reads `waiting` first from a live session record (`status: "waiting"`,
  evidence `session_record`), then from the hook (`hook`); test: record waiting + process alive → `waiting`;
  record waiting + process gone → `finished`.

### Step 2.7 — CLI `hook record | install | uninstall` (Codex)
- Depends on: 2.5, 2.6
- `multi-link hook record` starts the 30 s watchdog and the silent panic hook first, then reads stdin
  (≤ 1 MiB, rest discarded), calls the hook library, prints nothing, exits 0 on every path. A debug-build
  only env var (`MULTI_LINK_HOOK_TEST`, `panic` / `deadline_ms=<n>`) lets tests inject a panic and shorten
  the deadline; release builds ignore it. `hook install [--scope user|local]` prints the JSON snippet (the
  events above, `async: true`, `timeout` 60, the absolute path of the running binary) and the file to
  paste it into (`~/.claude/settings.json` or `<repo>/.claude/settings.local.json`); `hook uninstall`
  prints the same entries to remove and the state folder the owner may delete. Neither opens any file
  for writing. `sessions` / `links` print `hook_conflicts` on stderr like the other diagnostics.
- Files: `crates/cli/{Cargo.toml,src/**,tests/cli.rs}`, `Cargo.lock`
- Verify: `cargo test --workspace` → all `ok`, including: `hook install` / `uninstall` output parses as
  JSON with the four entries and `async: true`; run with a temp `HOME`, the temp dir is unchanged after
  both; `hook record` with each 2.5 payload → exit 0, empty stdout and stderr, expected file; malformed
  stdin and an unwritable state dir → exit 0, empty stdout and stderr; injected panic → exit 0, empty
  stderr; stdin held open and never written, deadline 500 ms → exits 0 within 2 s, empty output.
  Speed (release build):
  `time (for i in $(seq 50); do target/release/multi-link hook record < <non-codex Bash payload>; done)`
  under 1 s total (paste the `real` line). The three Phase 1 CLI diffs still print `same`.

### Step 2.8 — Real hand-off and waiting check in the sandbox (Claude)
- Depends on: 2.7
- Paste `hook install --scope local` output into `~/multi-link-sandbox/repo-a/.claude/settings.local.json`
  (binary: absolute `target/release/multi-link`, `MULTI_LINK_HOME` set to a scratch dir in the command).
  `touch` a marker, run three `claude -p` hand-offs (foreground exec, background exec, exec to
  `/dev/null`), each tagged `Step 9.1`; then the `expect`-driven permission prompt if 2.1 (j) is go.
  After the hook has recorded the background child, delete that call's task output file (a sandbox temp
  file the sandbox run created), so only the hook can make that link exact (Codex P2 #9).
- Results in `docs/history/phase2-hook.md` → "Phase 2 Verify" (ids compared, not pasted in full).
- Files: `docs/history/phase2-hook.md`
- Verify: `find ~/.codex/sessions -newer <marker> -name 'rollout-*.jsonl'` gives the new rollouts; for the
  foreground and background hand-offs, `session_meta.payload.id` of the matching rollout equals the hook
  record's `child` (printed `equal` per pair); `multi-link links --json` shows the foreground one `exact` /
  `stdout` and the background one `exact` / `hook`, both with `step: "9.1"`; the `/dev/null` hand-off is
  `heuristic` or `unlinked` with `evidence: null`; with the expect session at the prompt,
  `multi-link sessions --json` shows that session `waiting` / `hook`, and after the answer it doesn't.
  Phase 2 closes only when all of this passes. If 2.1 (j) was no-go, the waiting part is a stop-and-ask:
  the owner runs it once interactively and the phase stays open until then.
- Remove the sandbox hook afterwards (`ls …/settings.local.json` fails).

### Phase 3 — TUI home + timeline + open (Release 1)
`multi-link tui`: the home screen (mockup screen 6) and the repo timeline (screen 2), needs-you sorting,
the bell, and FR18 open (resume / app link). Decisions T1–T11: `docs/design.md` → "Phase 3 decisions"
(written in Step 3.2; summary here so the steps read on their own).
- **Measured before planning (2026-10-30, warm, release build, real `~`: 165 Claude + 174 Codex JSONL,
  378 MB + 74 MB):** `sessions --json` 16.4–16.9 s real (10.4 s user, 4.5 s sys); with `--root ~` (no
  `ps`, no git) 6.0 s. So ~10 s is one `git rev-parse` per session (run before the history window filters
  them out) plus one `ps` per record, and ~6 s is re-parsing every file. The 2 s target needs both fixed.
- **T1 Speed first, offsets only if needed.** A `Scanner` in core keeps each file's parsed result keyed by
  (path, length, mtime, inode) and re-parses only files whose key changed; git lookups are memoised per
  `cwd` and run only for listed sessions; one `ps` call covers every record pid. Why: between two refreshes
  only a few files change, and the largest is 44 MB, so whole-file re-parse of changed files is cheap
  enough to try; byte-offset tailing needs every parser rewritten as a resumable fold. If 3.1's warm
  refresh misses 2 s, offset tailing becomes its own step before 3.7. This revises the NFR "Incremental
  reads" wording (3.2 updates design.md).
- **T2 `overview` lives in core, not the TUI.** Grouping by repo, needs-you sort, Codex-under-parent
  nesting, the "claude ×N" merge threshold, FR17 concurrency warnings and the latest hand-off are computed
  by `core::overview` into an `OverviewReport` (types in `model`), printed by `multi-link overview --json`
  and answer-keyed like the other reports. Why: "front ends contain no logic"; the desktop app reuses it;
  a JSON answer key is reviewable where a screen snapshot is not.
- **T3 TUI stack:** `ratatui` + `crossterm`, new crate `crates/tui` (lib) depending on `model` only.
  Why: the standard Rust TUI pair, `ratatui::backend::TestBackend` gives text snapshots without a
  terminal, crossterm needs no ncurses. Depending on `model` only lets TUI steps run in parallel with core
  steps (Phase 1 parallel rule).
- **T4 Snapshots are reviewed goldens, not hand-written keys.** Render functions are pure
  (`&OverviewReport`, `&LinksReport`, size → `Buffer`); tests compare the buffer text with
  `fixtures/expected/tui/*.txt`. Codex generates the golden once (`UPDATE_SNAPSHOTS=1`), Claude reviews it
  line by line against `overview.json` before commit; any later diff fails the test. Why: hand-typing a
  100×30 screen is error-prone; the semantic truth is the overview answer key.
- **T5 Needs-you order:** repos with a `waiting` session first, then `busy`, then the rest; inside a
  tier, latest activity first; ties by repo path. Sessions inside a repo: waiting, busy, stale, idle,
  unknown, finished. Why: the screen's job is "which one needs me"; activity order inside a tier keeps
  the hottest repo on top.
- **T6 Bell:** one `\a` when a session id enters `waiting` between two refreshes (not on the first
  refresh, not every refresh while it waits). Terminal bell only; macOS notifications are desktop backlog
  (FR14/FR15). Why: a bell per refresh trains me to ignore it.
- **T7 Open (FR18) is a pure decision in core:** `open::action(&Session, fork) -> OpenAction`
  (`Resume{program, args, cwd}` | `AppLink{url}` | `Unavailable{reason}`); the TUI only executes it.
  Rules: `Resume` only with positive exit evidence, i.e. Claude `finished` (record + process gone) →
  `claude --resume <id>` (`--fork-session` with `f`) in its `cwd`. Claude running (`busy`, `idle`,
  `waiting`, `stale`) → `AppLink` if the record has `hostSessionId`, else `Unavailable`. Everything else
  (Claude `unknown`, every Codex session) → `Unavailable` carrying the command as text
  (`claude --resume <id>` / `codex resume <id>`) for me to run myself, because `unknown` can be a live
  process (a completed Codex turn, a `-p` session without a record). A probe that cannot run makes no
  session `finished`, so nothing resumes; records then follow their status (3.2 review #2). `codex://` links stay out (untested).
  The action is recomputed from a fresh pass for that one full id right before it runs, never taken from
  the last drawn report. Why: "never resume a running session" must hold without a liveness signal and be
  testable without a terminal; Session gains `host_session_id` (from the record) for the app link.
- **T8 Session gains `checkout`** (git toplevel of `cwd`; fixture mode = `cwd`), for worktree labels
  (Codex 0.6 #1). Added to `sessions --json` too, so the schema stays one Session type.
- **T9 Refresh:** every 2 s on a background thread that owns the `Scanner`; the UI thread never blocks on
  disk. Before running an external program the TUI disables raw mode, leaves the alternate screen, pauses
  its input reader, waits for the child, then restores all three on success, spawn failure and panic. A failing pass keeps the last good report and shows the error in the footer; hook dir read errors
  become diagnostics instead of failing the report (Phase 2 nit). Why: a dashboard that dies on one bad
  file is worse than a stale one.
- **T10 Deferred:** background hand-offs whose hook child is `null` (clean-env `-p`, no `scratchpad_dir`)
  stay exact through the task output file (Exact evidence 4) while it exists and fall back to heuristic
  after (P2), unchanged. Teaching the hook to read the "Output is being written to" path → backlog. Why:
  it changes link evidence, not the TUI; the fallback is already honest.
- **T11 Overview layout (Codex P2 #7):** a Codex session sits under the parent of its latest hand-off
  (by `at`), listed once, with every hand-off kept in its `handoffs` list; children are ordered by that
  hand-off time; a parent's place follows its own state, and a repo's tier is the best tier of any of its
  sessions. A merged `claude ×N` row is not actionable: `enter` expands it first, so `o` / `f` always target
  one full session id. Codex sessions with no parent are top-level rows.
- Parallel rules from Phase 1 apply. Only steps that say so change a `Cargo.toml` / `Cargo.lock`. Parallel
  steps run crate-local checks (`cargo test -p …`, `cargo clippy -p …`) and return their PROGRESS entry text;
  the coordinator runs the workspace gate once both are in and writes both entries (Codex P2 #9).
- Verify (whole phase, Step 3.8 runs it): `cargo test --workspace` passes, including the home and
  timeline snapshot tests on fixtures and the open-action tests (no running fixture session ever gets
  `Resume`); the `overview` answer key matches; warm home refresh on real `~` ≤ 2000 ms (pasted
  timings); `multi-link tui` runs against real `~` in a pty and quits cleanly with `q`.

### Step 3.1 — Refresh speed: scanner cache, memoised git, one `ps` (Codex)
- Depends on: Phase 2. Parallel with: none (3.2 edits answer keys this step's tests read).
- `core::Scanner` (new) owns per-file caches for Claude transcripts + subagents, session records, Codex
  rollouts, hook files and task output files, keyed by (path, len, mtime, inode); `Scanner::sessions` /
  `links` take the same `Options` and return the same outputs as `sessions_report` / `links_report`, which
  become thin wrappers over a fresh `Scanner` (CLI unchanged). Expose per-file parse functions from the
  `claude` / `codex` crates as needed (no behaviour change). Repo mapping: memoised per `cwd`, applied
  after the history window. Hook dir read errors become diagnostics, not a failed report (T9).
  `ProcessProbe` gains a batch method; `RealProcessProbe` runs one
  `ps -o pid=,lstart= -p <pid,pid,…>` (same UTC and fail-soft rules as 1.10; per-pid fallback is not
  allowed to spawn more than one process per pass). Example `crates/core/examples/refresh_timing.rs`:
  real `~`, N passes on one `Scanner`, each pass doing the full refresh that exists so far (sessions +
  links; 3.3 adds overview), prints `pass <i>: <ms> ms, <n> sessions, <k> files re-parsed, <b> bytes
  re-parsed`. Passes 2+ run while live sessions are writing, so `k ≥ 1` shows changed files are measured.
- Files: `crates/core/src/**`, `crates/core/examples/refresh_timing.rs`, `crates/claude/src/lib.rs`,
  `crates/codex/src/lib.rs`, their tests.
- Verify: `cargo test --workspace` → all `ok`, the Phase 1 and hook CLI diffs still `same`; new unit
  tests: an appended / truncated / replaced (new inode) file is re-parsed, an unchanged one is not (parse
  counter); a fake batch probe is called once per pass. Then
  `cargo run --release -p multi-link-core --example refresh_timing -- 3` on real `~` → paste all three
  lines; pass 2 and 3 ≤ 2000 ms with `k ≥ 1`. A miss is not a fail of this step if pass 1 improved: log
  it and Claude plans offset tailing (T1) as a step that 3.7 then depends on.

### Step 3.2 — Output contract: checkout, host id, overview, open rules (Claude)
- Depends on: 3.1. Parallel with: none.
- `docs/design.md`: "Phase 3 decisions" (T1–T11), NFR "Incremental reads" revised per T1, FR18 table
  aligned with T7. `docs/output-schema.md`: Session `checkout`, `host_session_id`; new `overview` section
  (repo groups, tiers, nesting, `claude ×N` threshold 4, FR17 warnings = 2+ `busy` sessions with the same
  `cwd`, latest hand-off, per repo the latest logged step + its Verify and the step tags of active
  hand-offs, layout per T11); fixture-mode plan lookup (a session `repo` like `/home/dev/repo-a` reads
  `<root>/repos/<basename>/PLAN.md`, while `repo` in the output keeps the recorded string; Codex P2 #5);
  new "Open" section (T7 table, including the `Unavailable` command text). Answer keys: `sessions.json` and `hook/sessions*.json` gain
  the two fields; new `overview.json` and `hook/overview.json` (the hook variant has a waiting session,
  so needs-you sort is tested; the existing child linked from two parents (exec + resume) tests T11's
  placement; at least one repo shows a real latest step + Verify). Fixture additions only if a case is missing (concurrency warning,
  worktree-shaped `cwd`), scrubbed per `fixtures/README.md`. Leaves `cargo test` red until 3.3 (as 2.2 did).
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/expected/**`, `fixtures/sessions/**` (only
  additions), `fixtures/README.md`
- Verify: `python3 -m json.tool` parses every new/changed expected file; a short script checks every
  Session in the changed keys has `checkout` and `host_session_id` keys and each `overview` key's session
  ids equal its own sessions key's ids, each once (`overview.json` ↔ `sessions.json`, hook ↔ hook); adversarial Claude review of the contract (Codex-off mode) logged in the Review log.

### Step 3.3 — Core: new Session fields, overview report, CLI `overview` (Codex)
- Depends on: 3.2. Parallel with: none.
- Model: `Session.checkout`, `Session.host_session_id`, `OverviewReport` types. Core: fill the fields,
  `overview` per the schema (built from one `Scanner` pass + steps report), `Scanner::overview`. CLI:
  `multi-link overview [--root] [--now] [--since] [--json]` (text mode: one line per repo).
- `claude::SessionRecord` keeps `hostSessionId` (today `read_session_record` drops it; Codex P2 #3);
  tests for an absent id and an id different from the transcript id. `refresh_timing` adds overview.
- Files: `crates/model/src/**`, `crates/claude/src/lib.rs` + its tests, `crates/core/src/**`,
  `crates/core/examples/refresh_timing.rs`, `crates/plan/src/**` (only if the steps report needs a
  getter), `crates/cli/src/main.rs`, `crates/cli/tests/cli.rs`, tests.
- Verify: `cargo test --workspace` → all `ok`; `multi-link overview --root fixtures/sessions --now
  2026-10-29T23:15:00Z --since all --json` equals `fixtures/expected/overview.json` (parsed), the hook
  variant equals `hook/overview.json`; the sessions / links / steps diffs print `same`.

### Step 3.4 — Core open actions + CLI `open --dry-run` (Codex)
- Depends on: 3.3. Parallel with: 3.5, 3.6.
- `core::open::action` per output-schema "Open". CLI `multi-link open <id-prefix> [--fork] [--dry-run]`
  with `--root/--now`: prints the action as JSON; without `--dry-run` it executes it (spawn with inherited
  stdio in `cwd`, or `open <url>`); `Unavailable` → reason on stderr, exit 3. Ambiguous prefix → exit 2.
- Files: `crates/core/src/open.rs`, `crates/core/src/lib.rs`, `crates/cli/src/main.rs`,
  `crates/cli/tests/cli.rs`
- Verify (crate-local while 3.5 runs): `cargo test -p multi-link-core -p multi-link` → all `ok`,
  including a table test over every fixture session × {open, fork} asserting `Resume` appears only for
  `finished`; core unit tests with `FakeProcessProbe` for: record + transcript + `Gone` → `Resume`; record-only + `Gone` →
  `Unavailable` `no_transcript`; two records for one id, one `Gone` and one `Alive` → not `Resume`; record + `Alive`
  with/without `hostSessionId` → `AppLink` / `Unavailable`; probe `Unavailable` (record follows its status, never `Resume`), transcript-only Claude,
  completed-turn Codex → `Unavailable` with command text; an id older than the `--since` window is still
  found; no match → exit 4; and `--dry-run` CLI output for an app-linked
  running Claude, a transcript-only Claude and a Codex session (fixture mode can't produce `finished`).

### Step 3.5 — TUI crate: home screen render (Codex)
- Depends on: 3.3. Parallel with: 3.4.
- New crate `crates/tui` (`multi-link-tui`, lib, deps: model, ratatui, crossterm); workspace deps added.
  `render_home(&OverviewReport, selection, area, buf)`: per repo header (◆ when waiting, counts), steps
  line, one mini lane per session (harness, id prefix, state, checkout label when ≠ repo, step tag, age
  from `now`), Codex lanes indented under the parent, `claude ×N` for 4 or more quiet rows, FR17 warning, latest hand-off,
  footer with keys. Snapshot test at 100×30 from `overview.json` and `hook/overview.json` (T4).
- Files: `Cargo.toml`, `Cargo.lock`, `crates/tui/**`, `fixtures/expected/tui/home*.txt`
- Verify (crate-local while 3.4 runs): `cargo test -p multi-link-tui` → `ok`, including renders at 40×10
  and 20×5 that don't panic; goldens reviewed by Claude against the overview keys (Review line names each
  checked row); `cargo clippy -p multi-link-tui -- -D warnings` clean.

### Step 3.6 — TUI: repo timeline render (Codex)
- Depends on: 3.5. Parallel with: 3.4.
- `render_timeline(&OverviewReport, &LinksReport, repo, window, area, buf)`: time axis over the window
  (default 2 h ending at `now`), one row per session (Codex rows indented under their parent per T11), a
  **session span** `started_at`..`last_activity` labelled as such (it includes idle gaps; busy intervals are
  not in the model, so no busy swimlanes; Codex P2 #10), hand-off markers at `at`: exact `●`, heuristic `○`, ambiguous `?`
  with candidate count, unlinked Codex rows top-level; legend line.
- Files: `crates/tui/src/**`, `crates/tui/tests/**`, `fixtures/expected/tui/timeline*.txt`
- Verify: `cargo test -p multi-link-tui` → `ok` with a timeline snapshot for the ambiguous repo and the
  exact-link repo, plus tests for a span clipped by the window, a link outside the window (not drawn) and a
  zero-length span; goldens reviewed as in 3.5.

### Step 3.6a — `ps` runs in the C locale (Claude implementer)
- Depends on: 3.4. Parallel with: 3.6 (core only; the tui crate depends on model only).
- Found in the 3.4 review (P1): `RealProcessProbe` sets only `TZ=UTC`, but `ps -o lstart=` prints month and day
  names in the user's locale (`LC_ALL=de_DE.UTF-8` → `Fr 30 Okt …`), while `procStart` is English. Under a
  non-English locale a live session's start time never matches → `Gone` → `finished` → `open` offers `Resume`
  on a running session. Fix: run both `ps` calls (single and batch) with `LC_ALL=C` (and drop any inherited
  `LANG` / `LC_*` that could override it). Why `C`: it is the locale `procStart`'s format matches, and it is
  always present.
- Files: `crates/core/src/probe.rs`, `crates/core/tests/repo_probe.rs`
- Verify: `cargo test -p multi-link-core` → all `ok`, including a test that runs the real probe on the test
  process's own pid with `LC_ALL=de_DE.UTF-8` and `LANG=de_DE.UTF-8` set in the environment and still gets
  `Alive` against its English start time (skipped with a printed note if `ps` is unavailable in the sandbox), and a
  unit test that the built `Command` carries `LC_ALL=C` and `TZ=UTC`; `cargo clippy -p multi-link-core -- -D warnings` clean.

### Step 3.7 — `multi-link tui`: loop, refresh, keys, bell, open (Codex)
- Depends on: 3.4, 3.5, 3.6, 3.6a. Parallel with: none.
- CLI subcommand `tui [--root] [--now] [--since]` (cli depends on tui). Refresh thread per T9; pure
  `App` state machine (`update(event) -> Vec<Effect>`) for keys: `↑/↓` select, `enter`/`t` timeline,
  `esc` back, `o` open, `f` fork, `q` quit; bell per T6 as an `Effect`; open recomputes the action from a
  fresh pass for the selected full id (T7), then suspends and restores the terminal per T9 (a guard type
  whose `Drop` restores); `Unavailable` shows its reason and command text in the footer. Raw mode is
  restored on panic and on every exit.
- Files: `crates/cli/{Cargo.toml,src/**,tests/**}`, `crates/tui/src/**`, `Cargo.lock`
- Verify: `cargo test --workspace` → all `ok`, including `App` tests: bell once on idle→waiting, not on the
  first report or on waiting→waiting; `o` on a running fixture session yields no `Resume` effect; `o` on a
  session that was `finished` in the drawn report but is running in the fresh pass yields no `Resume`; a
  failed refresh keeps the last report and never feeds `o`; `cargo clippy --workspace -- -D warnings` clean.

### Step 3.8 — Real check, README, Release 1 close (Claude)
- Depends on: 3.7.
- On real `~`: `refresh_timing -- 3` (now including overview) → pass 2–3 ≤ 2000 ms; run `multi-link tui`
  under `script`/`expect` in a pty for ~5 s, capture the screen text (repo names only, no conversation
  content), `q` exits 0 and the terminal is restored (`stty -a` unchanged); in the pty, `o` on a session
  whose action runs a stub program (`PATH` with a fake `claude` that prints and exits, or is missing) comes
  back to a working TUI in both cases; resize the pty once. In the sandbox, end an interactive `claude`
  session and record what its record does on exit (kept → `open --dry-run` prints `Resume`; deleted →
  `unknown` / `Unavailable`, logged honestly as a Release 1 limitation). README: what Release 1 does, how to run it, limitations
  (undocumented formats, Codex waiting unsupported, app link undocumented), numbers only from these
  outputs.
- Files: `README.md`, `docs/history/phase3-check.md`
- Verify: the timings and checks above pasted in `docs/history/phase3-check.md`; whole-phase Verify passes.

### Phase 4 — Home screen cleanup (Release 1.1)
Need: from the home screen I can tell in a few seconds which repo needs me and what is running, the way
mockup screen 6 promises. The real screen buries that (owner, 2026-10-30, after Release 1).
- **Measured (2026-10-30, real `~`, release build, `links --since 24h` / `sessions --since 24h`):**
  multi-link has 69 Codex sessions and 1 is linked; its 43 Codex calls are 42 `unlinked` with 0 candidates
  and 1 `heuristic`, although a Codex rollout in the same cwd starts 1–5 s after most of them. Cause: our own
  command passes `-C "$PWD"`, and `recognise` treats any `-C` as a directory move, so `link::resolve` skips
  the heuristic. All 143 Codex sessions are `unknown` (`turns_complete`). Unparented Codex rows never merge,
  so route-impact shows ~30 one-line Codex rows; idle repos render in full; the header has no counts.
- **U1 `-C` that names the current directory is not a move.** `-C` / `--cd` whose value is `.`, or `$PWD` /
  `${PWD}` written unquoted or inside double quotes, leaves `dir_moved` false. Single-quoted or
  backslash-escaped `$PWD` is literal text and still counts as moved, as does any other value. The
  tokeniser keeps, per word, whether a `$` was expandable. Why: the grammar does no expansion, but these
  forms always mean the shell's cwd, which is the call's checkout. A literal absolute path equal to the cwd
  is out of scope (the recogniser never sees the cwd).
- **U2 `codex ×N`.** Quiet top-level Codex rows (unparented; same quiet states and threshold of 4 as
  `claude ×N`) merge into one MergedRow; MergedRow gains `harness`. Never merges `waiting` / `busy` /
  `stale`, and never mixes harnesses. Why: same rule as Claude rows; a finished unlinked run is history.
- **U3 Quiet repos collapse.** A group whose tier is `other` and that has no `stale` session renders as one
  line (repo, counts, latest step and Verify) until `enter` expands it. TUI state only; the overview report
  is unchanged. Why: mockup screen 6 shrinks idle repos; `stale` can be unfinished work, so it stays visible.
- **U4 Header summary.** The top line counts waiting, busy and stale sessions, FR17 warnings, repos and
  sessions from the overview, and hand-offs as the listed links in `Refresh.links` (the overview keeps only
  each group's latest). Why: answers "does anything need me" before scrolling.
- **U5 Mini time bars.** Each session lane gets its session span (`started_at`..`last_activity`, idle
  gaps included, so a bar means "existed", not "running") on one axis, `TimeWindow::default_for(report)`,
  drawn in a fixed bar column shared by every lane (none below 60 columns). Merged rows get no bar (their
  members' spans may be disjoint). Why: the mockup's main visual; state glyphs still say what is running.
- Non-goals: Codex waiting detection; changing the default `--since 2h`; timeline changes; colour themes.
- Verify (whole phase, 4.6 runs it): `cargo test --workspace` and clippy clean; on real `~`, the
  multi-link link counts re-run and pasted next to the measured ones (no predicted numbers); pty captures
  of the home screen; the owner looks at the real screen and confirms the need is met (a stop-and-ask).

### Step 4.1 — Linker: `-C .` / `-C "$PWD"` is not a directory move (Codex)
- Depends on: Phase 3. Parallel with: 4.2 (claude crate only; the coordinator commits each and runs the
  workspace gate once both are in).
- `crates/claude/src/invocation.rs`: per U1, the `-C` / `-Cvalue` / `--cd value` / `--cd=value` forms take
  their value; the tokeniser records per word whether `$` was expandable. A preceding `cd` segment still
  moves.
- Files: `crates/claude/src/invocation.rs`, `crates/claude/tests/invocation.rs`
- Verify (crate-local while 4.2 runs): `cargo test -p multi-link-claude` → all `ok`, with table cases:
  `codex exec -C "$PWD" …`, `-C $PWD`, `-C .`, `-C${PWD}`, `--cd=$PWD`, `--cd .` → not moved;
  `-C '$PWD'`, `-C \$PWD`, `-C /tmp/x`, `-C "$HOME/x"`, `-C "$PWD/x"`, `cd x && codex exec -C .` → moved;
  `-C` after `--` ignored; `cargo clippy -p multi-link-claude -- -D warnings` clean. Coordinator gate:
  `cargo test --workspace` → all `ok` with no fixture answer key changed (if one changes, stop and report).
  Claude then re-runs `links --since 24h --json` on real `~` and pastes the multi-link unlinked /
  heuristic / ambiguous counts next to the measured 42 / 1 / 0.

### Step 4.2 — Contract: `codex ×N`, collapsed repos, header (Claude)
- Depends on: Phase 3. Parallel with: 4.1.
- Write U1–U5 into `docs/design.md` ("Phase 4 decisions"). `docs/output-schema.md`: MergedRow gains
  `harness`; the merge rule covers quiet unparented Codex rows. New isolated fixture root
  `fixtures/sessions-phase4/` (existing `fixtures/sessions` untouched, so parser counts and CLI tests keep
  their numbers): one repo with 4 quiet unparented Codex rows (merge), one with 3 (no merge) and a busy
  Codex row between quiet ones, one with both Claude and Codex quiet rows (two merged rows), one idle repo
  and one stale-only repo (not collapsed). Hand-written key `fixtures/expected/phase4/overview.json`.
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase4/**`,
  `fixtures/expected/phase4/**`
- Verify: the new key is valid JSON and every row in it traces to a fixture file (Review line lists them);
  `cargo test --workspace` → all `ok` (nothing reads the new files yet).

### Step 4.3 — Core: `codex ×N` merge (Codex)
- Depends on: 4.1, 4.2.
- `core::overview` merges quiet unparented Codex rows per the 4.2 contract; MergedRow `harness` in model,
  added to the existing overview keys' merged rows (`"harness": "claude"`). The App identifies a merged
  row by (repo, harness), so a refresh keeps `codex ×N` selected rather than jumping to `claude ×N`.
- Files: `crates/core/src/overview.rs`, `crates/core/tests/**`, `crates/model/src/**`,
  `crates/model/tests/**`, `crates/tui/src/{home,app}.rs`, `fixtures/expected/overview.json`,
  `fixtures/expected/hook/overview.json`, `fixtures/expected/tui/home*.txt` (only if the label changes)
- Verify: `cargo test --workspace` → all `ok`; a core test that `overview` on `fixtures/sessions-phase4`
  matches `fixtures/expected/phase4/overview.json`; unit tests for 3 vs 4 quiet Codex rows, a busy Codex
  row between quiet ones, and two merged rows in one group; an App test that a refresh keeps `codex ×N`
  selected; `cargo clippy --workspace -- -D warnings` clean.

### Step 4.4 — TUI: header summary and collapsed quiet repos (Codex)
- Depends on: 4.3.
- `render_home`: U4 header line; U3 one-line quiet groups. `App`: per-repo expanded set; `enter` on a
  collapsed repo expands it, `esc` collapses; selection never lands on hidden rows; expansion survives
  refresh by repo path.
- Files: `crates/tui/src/**`, `crates/tui/tests/**`, `fixtures/expected/tui/home*.txt`;
  `crates/cli/src/tui.rs` test module only (planner, 2026-10-30: a CLI test opens a session in a repo
  that U3 now collapses, so it must press `enter` on the repo line first; no non-test CLI change)
- Verify: `cargo test --workspace` → all `ok`, a new home golden rendered from the phase4 key, all goldens
  reviewed by Claude against the overview keys (Review line names each checked row); App tests for
  expand/collapse, selection skipping collapsed rows, a stale-only group staying expanded and expansion
  surviving a refresh; clippy clean.

### Step 4.5 — TUI: mini time bars on home lanes (Codex)
- Depends on: 4.4.
- Per U5: fixed bar column, shared axis labels on the header line, no bar on merged rows, none below 60
  columns.
- Files: `crates/tui/src/home.rs`, `crates/tui/tests/**`, `fixtures/expected/tui/home*.txt`
- Verify: `cargo test -p multi-link-tui` → `ok`, goldens reviewed as in 4.4, tests for a span clipped by the
  window, a zero-length span, a merged row (no bar), bars starting in the same column across lanes with
  different label lengths, and a width under 60; clippy clean.

### Step 4.6 — Real check and README (Claude)
- Depends on: 4.5.
- On real `~`: link counts re-run; pty captures (repo names only) of `tui` with the default window and with
  `--since all`, each run back to back with a release build of `9b1b374` (scratch copy, not this checkout)
  at the same pinned `--now`, so before / after differ only by what changed between the two runs. Then stop
  and ask the owner to look at the real screen and confirm the need. README: update what the home screen
  shows; numbers only from these outputs.
- Files: `README.md`, `docs/history/phase4-check.md`
- Verify: outputs pasted in `docs/history/phase4-check.md`; whole-phase Verify passes; the owner's answer recorded.

### Phase 5 — Home redesign to the approved target (Release 1.2)
Need (unchanged from Phase 4): from the home screen I can tell in a few seconds which repo needs me and what
is running. Owner, 2026-10-30, after Phase 4: the screen is shorter but "still very hard to easily read and
understand, nothing like the mockup"; Phase 4 closes as not meeting the need and Phase 5 replaces its layout.
The owner approved **board 7** on the mockup canvas (claude.ai artifact R5Bh9iX6bsn3jSu8F8D58C, "7 · Home
target: real data, 30 Oct 16:19"), drawn only from real `overview` + `links` output, and asked to
**prioritise UX/UI, readability and colour**. Board 7 is the acceptance picture for this phase.
- **Why Phase 4 missed:** it was built rule by rule (merge, collapse, header) with colour listed as a
  non-goal and no picture to check against. Rows were named by id prefixes, most rows were old `unknown`
  sessions, bars were a thin dotted track, links used internal words (`heuristic exec`).
- **V0 JSON stays stable; presentation lives in the TUI.** Core JSON gains only additive fields (V1 `made`,
  V8 `hook`); every existing value and row order is unchanged. Windowing, ordering, the cap and combined
  lanes are a home view model in the TUI (`crates/tui/src/view.rs`), built from the overview + links.
- **V1 Rows are named by step.** New SessionRow field `made`: steps of the links this row made (links whose
  `parent` is its id), newest first (`handoffs` lists only links into a Codex row). A Claude row's label is
  its latest made step; a Codex row's is its placing link's step. No step: `claude · no hand-off`,
  `codex · no parent found`; the busy main row reads `claude main · busy now`. Id prefixes leave the home
  screen (the timeline and `o` keep ids).
- **V2 One lane per step, only when it is true.** A Claude row with exactly one Codex child whose placing
  step equals the parent's latest made step (or one of them is null) is drawn as one lane: the Claude span as
  a thin line, the Codex span as a solid block, each mapped on its own times (a child may start or end
  outside the parent's span; overlap draws Codex on top). Otherwise parent and children stay separate rows.
  On a combined lane, `o` opens the Claude session and `enter` splits it into its two rows.
- **V3 Rows: actionable always, the rest windowed.** Per repo: waiting, busy and stale rows always show,
  whatever their age and outside any cap (rank by the row's own state and its children's). Then quiet rows
  by `started_at` ascending (the step chain reads top to bottom), only those with activity in the window,
  at most 8; the rest are one line `N earlier sessions · enter shows all`. The TUI stops drawing
  `claude ×N` / `codex ×N` (core still emits MergedRow; the view flattens it).
- **V4 Colour is a requirement, with tested contrast.** One theme: explicit fg/bg pairs for Claude orange,
  Codex blue, needs-you yellow, warning red, secondary grey, track, card border, selected row; bright for
  busy/waiting, dim for idle/done/unknown. Truecolor when `COLORTERM` is `truecolor`/`24bit`, else 256-colour
  indexes; every text pair ≥ 4.5:1 contrast on the card background (test computes it for both palettes).
  `NO_COLOR`: no colour, the track becomes `·`, spans keep `━` / `█`, and every state keeps its glyph and
  word. Cards have rounded borders; busy repo border orange, waiting yellow.
- **V5 Bars like the mockup.** Fixed bar column right of the label column; dark track cells; Claude `━`
  orange, Codex `█` blue; clipped ends `◂` / `▸`; a zero-length span is one cell. Axis labels above the
  first card in local time, last one `now`.
- **V6 Plain words.** exact → `confirmed`, heuristic → `matched by time`, ambiguous → `N possible runs`,
  unlinked → `no run found`. Last line per expanded repo: `last: claude handed step X to codex at HH:MM
  (matched by time)`.
- **V7 Local time.** Offset read once per refresh for the report's `now` (`time` crate `local-offset`);
  fallback UTC with the axis saying `UTC`. Fractional offsets work. When the window crosses midnight the
  first axis label carries the date (`Oct 29 23:20`). JSON timestamps stay UTC. Limitation: a window across
  a DST change uses the offset at `now`.
- **V8 Header.** `All repos · last 2h`, `● N busy`, `○ N idle · N done or unknown`, repos, hand-offs; at the
  right `◆ N need you` in yellow whenever any row is waiting (records report waiting without a hook). With
  zero waiting and no hook records seen, it says `◆ needs-you partial: no hook records seen` instead of
  `0 need you`. Overview gains `hook`: `{"records": N, "latest": ts | null}` (observed evidence, never
  "installed"); an unreadable hook dir stays a diagnostic.
- **V9 Idle repos, truthful.** One bordered line: name (fixed width), the plan wording the screen already
  uses (latest step id + title, `no PLAN.md`, `PLAN.md not in the step format`), then counts by harness and
  real state (`1 claude idle · 5 codex done or unknown`) and `last HH:MM`; no path. Stale or FR17 repos never
  collapse; the FR17 warning stays a red row. `enter` expands.
- **V10 Widths.** ≥ 100 columns: board 7 layout, 46-column labels. 80–99: 30-column labels, the last line
  shortened to `last: step X → codex · matched by time`. 60–79: 24-column labels, header drops the hand-off
  count. < 60: no bars, text rows only. Labels end with `…` on a word boundary; field priority: state glyph,
  step, harness, link words. Lists taller than the screen scroll with the selection.
- Non-goals: Codex waiting detection; installing the hook for the owner (it stays print-only); the
  timeline screen (later phase); themes beyond the one palette.
- Verify (whole phase, 5.5 runs it): `cargo test --workspace` and clippy clean; existing JSON keys differ
  only by the added fields; the styled golden for the board-7 fixture matches the hand-drawn target from
  5.1 cell for cell (characters, fg, bg, modifiers); an HTML render of the real home screen, screenshotted,
  next to board 7 in `docs/history/phase5-check.md`; the owner looks at the real screen and confirms (stop-and-ask).

### Step 5.1 — Contract and target screen (Claude)
- Depends on: Phase 4 code (383537e).
- Write V0–V10 into `docs/design.md` ("Phase 5 decisions") and `docs/output-schema.md` (SessionRow `made`,
  overview `hook`, both additive). New isolated fixture root `fixtures/sessions-phase5/` shaped like board 7:
  one busy Claude row, four step chains with one Codex child each (one `confirmed`, the rest `matched by
  time`, one child ending after its parent), two Claude rows with no hand-off, one Codex row with no parent,
  one quiet session before the window, one waiting session from yesterday (must show), two idle repos (one
  with a PLAN.md, one Codex-only). Hand-written `fixtures/expected/phase5/overview.json` and the target
  screen as a styled golden: `fixtures/expected/tui/home-phase5.txt` (text grid) plus
  `home-phase5.styles.txt` (one line per run: row, columns, fg, bg, every modifier), 120×40, fixed offset
  UTC−7, truecolor palette, nothing selected.
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase5/**`,
  `fixtures/expected/phase5/**`, `fixtures/expected/tui/home-phase5*.txt`
- Verify: keys are valid JSON and every row traces to a fixture file (Review line lists them); the target
  golden is checked by eye against board 7 (Review line names each region: header, axis, card, step lanes,
  idle lines, footer, and what differs from board 7 because of the added waiting row); palette contrast
  ratios listed; `cargo test --workspace` → all `ok` (nothing reads the new files yet).

### Step 5.2 — Core: `made` and `hook` (Codex)
- Depends on: 5.1.
- Overview fills SessionRow `made` and report `hook` per the 5.1 contract; nothing else in the JSON changes.
- Files: `crates/core/src/{overview,hook,scanner}.rs`, `crates/core/tests/**`, `crates/model/src/**`,
  `crates/model/tests/**`, `fixtures/expected/overview.json`, `fixtures/expected/hook/overview.json`,
  `fixtures/expected/phase4/overview.json` (only the added fields)
- Verify: `cargo test --workspace` → all `ok`, phase5 overview equals its key; a test that the existing keys
  equal their committed versions once `made` / `hook` are removed; unit tests for `made` with zero / one /
  several links, `hook` with no dir, an empty dir, old records only, and an unreadable dir (diagnostic);
  `cargo clippy --workspace -- -D warnings` clean.

### Step 5.3 — TUI theme and styled goldens (Codex)
- Depends on: 5.2.
- `crates/tui/src/theme.rs` per V4 (pure function of the env values passed in). Test helper that dumps a
  ratatui buffer in the 5.1 styled-golden format (fg, bg, every modifier); existing home and timeline goldens
  gain `.styles.txt` files generated once and reviewed.
- Files: `crates/tui/src/**`, `crates/tui/tests/**`, `fixtures/expected/tui/*.styles.txt`,
  `crates/cli/src/tui.rs` (reads the environment once)
- Verify: `cargo test --workspace` → all `ok`; theme tests for truecolor, 256 and `NO_COLOR`; contrast test
  ≥ 4.5:1 for every text pair in both palettes; a `NO_COLOR` render keeps every glyph and word and a visible
  track; clippy clean.

### Step 5.4 — TUI home to board 7 (Codex)
- Depends on: 5.3.
- `crates/tui/src/view.rs` (home view model: V2, V3, V10) and `render_home` per V1–V10; local offset per V7.
  App: `enter` expands an idle repo, splits a combined lane, or shows hidden rows; `o` opens the selected
  row's session (Claude on a combined lane); selection survives refresh.
- Files: `Cargo.toml` (`time` `local-offset`), `Cargo.lock`, `crates/tui/src/**`, `crates/tui/tests/**`,
  `fixtures/expected/tui/home*.txt`, `crates/cli/src/tui.rs`, `crates/cli/tests/**` (only tests that read
  home text)
- Verify: `cargo test --workspace` → all `ok`; the phase5 render equals `home-phase5.txt` and
  `home-phase5.styles.txt` from 5.1 exactly (5.1's golden is not edited here; a mismatch Codex blames on the
  golden is reported, not fixed); view tests: yesterday's waiting row shown, 9 quiet rows → 8 + hidden line,
  a child ending after its parent, differing steps → two rows, a midnight-crossing window, offsets −7 / 0 /
  +5:30; renders at 120 / 100 / 80 / 60 / 40 columns and 10 rows follow V10 with no cut words; App tests for
  the three `enter` cases and `o` on a combined lane; clippy clean.

### Step 5.5 — Visual check on real data and README (Claude)
- Depends on: 5.4.
- `crates/tui/examples/home_html.rs`: renders the home buffer with colours to HTML (fixture or real `~`).
  Screenshot the real-`~` render and the phase5 fixture render in the browser pane, place them next to a
  board 7 screenshot in `docs/history/phase5-check.md` (repo names only, no conversation content); note every
  difference from board 7. README home-screen section and screenshot updated from these outputs. Record the
  owner's Phase 4 verdict in `docs/history/phase4-check.md`. Then stop and ask the owner to run `multi-link tui`
  and confirm.
- Files: `crates/tui/examples/home_html.rs`, `docs/history/phase5-check.md`, `docs/history/phase4-check.md`, `README.md`,
  `docs/img/**`
- Verify: whole-phase Verify; screenshots in `docs/history/phase5-check.md`; the owner's answer recorded.

### Phase 6 — Home in words, repo swimlanes (Release 1.3)
Need: from the home screen I can tell in a few seconds which repo needs me and what is running; from a repo
I can see which Codex run came from which Claude session, when each was active, and how sure the link is.
Owner, 2026-11-01, after running Phase 5 on the real screen: the bars on home and the timeline screen are
"really hard to read … random blocks and timestamps on top". Phase 5 closes as not meeting the need for its
bars. The owner approved two targets on the mockup canvas (claude.ai artifact R5Bh9iX6bsn3jSu8F8D58C), both
drawn on the 120×40 cell grid from real data at 1 Nov 22:25 PST: **board 7c** (home: no timeline, one sentence
per session) and **board 8c** (repo view: board 2's swimlanes on real data). Boards 7b, 8 and 8b were
rejected. These two boards are the acceptance pictures; they show real prompts, so they are never committed
as images (W10).
- **Why Phase 5's bars failed:** a bar ran from a session's start to its last activity, so a session open for
  two days filled the window; real work comes in 3–5 minute bursts, which a 2-hour axis turns into specks;
  6 of the rows on the owner's screen were Codex Desktop imports, not runs.
- **W0 JSON stays stable; presentation stays in the TUI.** Every existing key keeps its value, including
  `last_activity`, `state`, window membership, groups, row order and merges; imported sessions stay in every
  report. Additive only: Session and SessionRow gain `activity` (`[{from, to}]`, W1), `asked` (string or
  null, W3), `imported` (bool, W2) and `state_since` (timestamp or null, W5). Hiding imports, counting them
  and every screen rule below live in the TUI view models.
- **W1 Recorded activity = bursts.** Sources: every timestamped record of the session's own file and of its
  subagent files (Claude), minus records inside imported turns (W2) and minus the Codex `session_meta`
  header (Step 6.1: in an import it carries the copy time, so it would draw a fake one-cell burst), minus
  Claude records whose `sessionId` differs from the session's (inherited history, as W3); an `imported` rollout
  has no activity (Step 6.1 review). Timestamps are sorted and deduplicated;
  consecutive ones at most 5 min apart form one burst `[first, last]`; a single record is `[t, t]` and draws
  as one cell; bursts are clipped to the report window (none after `now`). Measured 2026-11-01 on the 12 newest
  real Claude transcripts: 2 of 117 closed turns have an inner gap over 5 min (the rule splits them); a
  turn-based rule was rejected because one real turn left waiting stayed open for 52 h. Screens call it
  "active", never "worked" or "busy time". Limitation (README): a tool call silent for over 5 min shows as a gap.
- **W2 Codex Desktop imports.** Observed 2026-11-01: 140 of 260 local rollouts have only `task_started` turn
  ids starting `external-import` (all originator `Codex Desktop`); they are Claude chats copied into Codex
  Desktop, stamped at copy time. Rule, in file order: an imported turn opens at a `task_started` whose
  `turn_id` starts `external-import` and closes at its matching `task_complete` (inclusive), the next
  `task_started`, or end of file; every record from open to close is excluded from `activity` and `asked`.
  A rollout is `imported` when it has at least one `task_started` and all of them are imported. State and
  `last_activity` are unchanged (W0). Undocumented format: an assumption, tested on fixtures shaped like the
  real files, including an unmatched complete, an import interrupted by a real turn, and real work appended
  to a cached all-import rollout.
- **W3 `asked`.** The session's first prompt. Claude: the first `user` record whose `sessionId` equals the
  session id (inherited history is skipped), not a tool result, with string content or a first `text` block;
  leading whitespace trimmed; skipped if blank or if it then starts with `<` (command and system wrappers).
  Codex: the first `user_message` event outside an imported turn. Whitespace collapsed, cut at 120 characters
  on a char boundary with `…`. Screen label order: latest made step (`step 4.3`) › `asked` in quotes ›
  `claude · no prompt`. Ids stay in `o`, the selected line and JSON. JSON now exports prompt text (README).
- **W4 Home is words (board 7c).** No bars, no axis. Header as Phase 5 V8 but `● N working now`. A repo with a
  waiting, busy or stale session is a card: title (name, plan wording, `N working now` / `N waiting`), one
  line per actionable session (glyph, harness, label, status phrase, branch at the right), a count line for
  the rest (`6 older sessions, none active in the last 2h · enter shows all`), and the last hand-off in
  words. A repo with other activity in the window is one bordered sentence (`idle · last active 1 min ago ·
  claude handed work to codex at 22:23, codex done`). Repos the overview lists with no activity in the window
  share one `quiet` line (`repo-a (only Codex Desktop imports)` when that is why). Imported rows are hidden;
  the footer says `N Codex Desktop imports hidden`, then `times <zone>`.
- **W5 Status phrases and times.** `state_since`: waiting/stale → the record's `statusUpdatedAt` or the winning
  hook record's `at` (the same evidence `state` used); Codex `unknown`/`turns_complete` → the last non-imported
  `task_complete`; otherwise null. Phrases: `working now · for N min` (from the current burst's start;
  `working now` alone when there is no burst), `waiting on you · since HH:MM`, `stale since HH:MM`,
  `idle · last active N min ago` (last burst end, else `last_activity`), Codex `done HH:MM` (defined as "last
  turn complete"; no process-exit evidence, design.md says so). Relative under 60 min, `HH:MM` today,
  `Oct 30` before. Hand-offs: `handed step 4.3 to codex` / `handed work to codex`; outcome `codex done` /
  `codex running` / `no codex run found` / `N possible runs`. No generated `?` placeholder anywhere (user
  prompts may contain `?`). `o` and `f` keep Phase 3's safety rules.
- **W6 Repo view is swimlanes (board 8c); it replaces the timeline screen.** `enter` (and `t`) on a home repo
  opens it. Rows: top-level non-imported sessions with activity in the window, newest first, each Codex child
  nested under its parent (`└▸`, child background). Two text rows per lane: label + bar row, then a dim sub
  line (branch · status, or for a child the link in words: `matched by time · 12 s after the call`). Bars are
  W1 bursts as `█` (Claude orange, Codex blue); `✓` after a Codex run that is `done`, `◆` on a waiting
  session. No rows: one line `no recorded activity in the last 2h`.
- **W7 The axis fits the work.** Default (fitted) range: first burst in the window to `now`; the range never
  leaves the report window (`--since` widens it). Idle stretches over 15 min with no burst on any row fold:
  at most 3 folds (the longest), each a 5-column `≈` band with its length (`43m`) in the axis row; `z`
  unfolds. Ticks from the ladder 1, 2, 5, 10, 15, 30 min, 1, 2, 6, 12 h, 1 d: the smallest leaving ≥ 8 columns
  between labels; faint `│` grid lines. `+`/`-`/`←`/`→` switch to an explicit range (folds off, the last label
  shows its time, `now` only when in range); `0` returns to fitted.
- **W8 Link lines and the selected line.** At the hand-off column, a vertical line from the parent's bar row
  to the child's: `│` confirmed, `╎` matched by time; an ambiguous child stays top-level with `N possible
  runs`. `i` shows imported rows (dim, marked `import`). Bottom `selected` line: harness, 8-character id,
  started, `active about N min in K stretches`, its hand-off; `o` opens, `f` forks.
- **W9 Colour and widths.** Phase 5 theme and contrast tests unchanged; NO_COLOR keeps every glyph and word.
  Repo view below 80 columns drops the bar column and shows the rows as a list (same labels and sub lines).
  Home below 80 columns drops the branch, then shortens labels with `…` on a word boundary.
- **W10 Privacy.** Fixtures use synthetic prompts only. Real renders, board screenshots and JSON with real
  prompts stay in scratch storage, never committed or pasted into PROGRESS.md. Each step's Review checks every
  committed file for real prompts, ids longer than 8 characters, secrets and personal paths.
- Non-goals: hook-free needs-you detection; the step graph (board 3, backlog); live grid; changing `--since`.
- Verify (whole phase, 6.5 runs it): `cargo test --workspace` and `cargo clippy --workspace --all-targets --
  -D warnings` clean; existing JSON keys equal their committed versions once the four added fields are
  removed; the phase6 fixture renders equal the hand-drawn styled goldens from 6.1 cell for cell (home and
  repo view); fixture renders in `docs/history/phase6-check.md` with boards 7c/8c described (not pictured); real
  renders shown to the owner from scratch; the owner looks at the real screen and confirms (stop-and-ask).

### Step 6.1 — Contract and target screens (Claude)
- Depends on: Phase 5 code (1739a67).
- Write W0–W10 into `docs/design.md` ("Phase 6 decisions"; FR10 reworded to the swimlane repo view) and
  `docs/output-schema.md` (the four added fields, the prompt-export note). New isolated fixture root
  `fixtures/sessions-phase6/` with synthetic prompts, shaped like boards 7c/8c: two busy repos (one with a
  PLAN.md), one idle repo with a Claude parent (two bursts, one subagent file) and a matched Codex child that
  is done, a second Claude session with one burst, an idle gap over 15 min, one all-import rollout, one mixed
  rollout, a repo with only an import, a repo listed with no activity in the window, one confirmed link, one
  waiting session from yesterday, a prompt containing `?`. Hand-written `fixtures/expected/phase6/{sessions,
  overview}.json` and styled goldens `fixtures/expected/tui/home-phase6.*` and `repo-phase6.*` (120×40, UTC−8,
  truecolor, repo view on the idle repo with its parent selected). A shape test checks both goldens are
  120×40 and their styles files cover every cell, and that both keys parse as JSON.
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase6/**`,
  `fixtures/expected/phase6/**`, `fixtures/expected/tui/home-phase6*.txt`,
  `fixtures/expected/tui/repo-phase6*.txt`, `crates/tui/tests/phase6_shape.rs`
- Verify: `cargo test --workspace` → all `ok` including the shape test; the Review line traces every key value
  to a fixture line, checks both goldens against boards 7c and 8c region by region (and names what differs
  and why), and confirms W10 for every new file.

### Step 6.2 — Core: imports, activity, asked, state_since (Codex)
- Depends on: 6.1.
- Codex parser: W2 turn state machine and `imported`; both parsers collect timestamps for W1 and the W3
  prompt; Claude subagent timestamps join the parent's; scanner cache stores them; sessions and overview fill
  the four fields; `state_since` per W5 from the evidence `state` already uses. No existing value changes.
- Files: `crates/codex/src/**`, `crates/codex/tests/**`, `crates/claude/src/**`, `crates/claude/tests/**`,
  `crates/model/src/**`, `crates/model/tests/**`, `crates/core/src/{scanner,sessions,overview,state,open}.rs`,
  `crates/core/tests/**`, `fixtures/expected/**/*.json` (only the added fields)
- Verify: `cargo test --workspace` → all `ok`; phase6 sessions and overview equal their keys; a test that every
  existing key equals its committed version once the four fields are removed; unit tests: gaps of 299 / 300 /
  301 s, a one-record burst, out-of-order and duplicate timestamps, subagent-only activity, clipping at the
  window edges; all-import / mixed / no-import rollouts, an unmatched complete, an import interrupted by a
  real turn, real work appended to a cached all-import rollout (second scanner pass), an all-import rollout with a record
  outside every turn (still `[]`), inherited Claude records inside the window (not activity); `asked` skipping
  inherited, tool-result, blank and `<…>` records, a text-block prompt, multibyte truncation at 120;
  `state_since` for waiting by record, waiting by hook, stale, Codex turns_complete, and null; clippy clean.

### Step 6.3 — TUI home to board 7c (Codex)
- Depends on: 6.2.
- Home view model and render per W3–W5, W9: remove bars and the axis; cards, sentences, quiet line, hidden
  imports, footer. `enter` on a repo opens the repo view (until 6.4, the current timeline). The Phase 5 home
  goldens and their immutability test retire here (named in the PROGRESS entry); behaviour tests for
  selection, scrolling and refresh are kept or rewritten, not dropped.
- Files: `crates/tui/src/{view,home,app}.rs`, `crates/tui/tests/**`, `fixtures/expected/tui/home*.txt`
  (except the 6.1 goldens), `crates/cli/tests/**` (only tests that read home text)
- Verify: `cargo test --workspace` → all `ok`; the phase6 render equals `home-phase6.txt` and its styles from
  6.1 exactly (a mismatch blamed on the golden is reported, not fixed); view tests for every W5 phrase,
  relative/clock/date times, a repo with only imports, yesterday's waiting session shown, selection surviving
  a refresh that hides or reveals rows; renders at 120 / 100 / 80 / 60 columns with no cut words; no generated
  `?` placeholder in any render; clippy clean.

### Step 6.4 — TUI repo view to board 8c (Codex)
- Depends on: 6.3.
- Replace `crates/tui/src/timeline.rs` with the W6–W8 swimlane view; App wiring for `enter`/`t`/`esc`/`o`/
  `f`/`z`/`i`/zoom/pan/reset. Old timeline goldens retire with the screen.
- Files: `crates/tui/src/**`, `crates/tui/tests/**`, `fixtures/expected/tui/timeline*.txt`,
  `fixtures/expected/tui/repo*.txt` (except the 6.1 goldens), `crates/cli/src/tui.rs`, `crates/cli/tests/**`
  (only tests that read timeline text)
- Verify: `cargo test --workspace` → all `ok`; the phase6 repo render equals `repo-phase6.txt` and its styles
  from 6.1 exactly; tests: fold on/off, gaps of 14 vs 16 min, more than 3 gaps, tick choice at 40 and 90 bar
  columns and at a 7-day window, explicit range after pan and back with `0`, an empty window, `│` vs `╎`, an
  ambiguous child top-level, a bar clipped at the window start, `i` on/off, selection and `o` after `i`,
  nesting and refresh, below 80 columns the list form; clippy clean.

### Step 6.5 — Visual check and README (Claude)
- Depends on: 6.4.
- Extend `crates/tui/examples/home_html.rs` to render the repo view too. Real home and real repo-view renders
  are screenshotted for the owner in scratch only (W10). `docs/history/phase6-check.md`: the phase6 fixture renders as
  images, boards 7c/8c described with a link to the private canvas, real-data differences in words and
  counts. Record the owner's Phase 5 verdict in `docs/history/phase5-check.md`. README: home and repo-view sections,
  fixture screenshots, the W1 limitation, prompt text in JSON. Then stop and ask the owner to run
  `multi-link tui` and confirm.
- Files: `crates/tui/examples/home_html.rs`, `docs/history/phase6-check.md`, `docs/history/phase5-check.md`, `README.md`,
  `docs/img/**`
- Verify: whole-phase Verify; W10 check over every committed file; the owner's answer recorded.

### Step 6.6 — Linker: launches in subshells and after heredocs; prompt labels (Codex)
- Depends on: 6.5. Owner, 2026-11-02, on the real route-impact repo view: "make it look like 2, the
  connections between the timelines to show the hand-offs". The view already draws board 2's connection
  (`╎` / `│` from the parent's bar to the nested child) whenever a link exists; here the link was missing.
  The Claude session launched Codex with `(codex exec --sandbox workspace-write "$(cat brief.txt)" <
  /dev/null > /dev/null 2>&1 &)` in a Bash call that first wrote the brief with a quoted heredoc. The
  recogniser reads `(codex` as one word, and the heredoc body (free text with apostrophes) breaks its quote
  tracking, so no invocation is found and the Codex run shows top-level as `codex · no prompt`. Counted
  2026-11-02 over all real Claude transcripts: 221 Bash calls mention `codex exec` / `codex-companion`
  (this includes checks such as `pgrep`), 55 have a heredoc before the launch, 11 launch inside `( … )`,
  17 use a `nohup` / `env` / `timeout` prefix; `links --since all` finds 124 launches.
- **X1 Heredocs.** Outside quotes, `<<WORD`, `<<'WORD'`, `<<"WORD"` and `<<-WORD` start a heredoc: its body
  (the lines after the current line, up to a line that is exactly WORD, leading tabs allowed for `<<-`) is
  skipped by the tokeniser; an unterminated heredoc ends at the end of the command.
- **X2 Grouping.** Outside quotes, `(` and `)` separate segments, and `{` / `}` as whole words are dropped,
  so `(codex exec … &)`, `( cd x && codex exec … )` and `{ codex exec …; }` are recognised. A `cd` inside a
  group still sets `dir_moved` (conservative). `$(…)` command substitution stays one word (its text is not
  a launch).
- **X3 Wrappers.** Leading `nohup`, `env` (with any `NAME=value` words and no other options), and
  `timeout` / `gtimeout` with one duration argument are skipped before matching `codex exec` /
  `codex resume` / the companion. Other prefixes stay unsupported (as Phase 1 decided).
- **X4 Codex `asked`.** Newer `codex exec` rollouts carry no `user_message` event; the prompt is a
  `response_item` `message` with role `user` whose first `input_text` does not start with
  `# AGENTS.md instructions` or `<` (environment and instruction wrappers). W3 falls back to the first such
  item outside an imported turn when no `user_message` exists. Claude: a first prompt wrapped in a single
  known command tag is not unwrapped (unchanged); report how many real Claude sessions still show
  `no prompt` and why, without changing the rule.
- Files: `crates/claude/src/invocation.rs`, `crates/claude/tests/**`, `crates/codex/src/lib.rs`,
  `crates/codex/tests/**`, `crates/core/tests/**`, `fixtures/sessions-phase6/**` (one added launch shape
  only if a fixture test needs it), `fixtures/expected/**/*.json` (only values the new launches or prompts
  change), `docs/design.md` (X1–X4 under "Phase 6 decisions"), `docs/output-schema.md` (the `asked` rule and the
  Step 6.2 note on older Codex fixtures; added in review)
- Verify: `cargo test --workspace` → all `ok` and clippy clean; unit tests for each X1–X3 shape (incl. the
  exact route-impact command with a synthetic brief containing `'` and `"`, an unterminated heredoc, `$(…)`
  not a launch, `cd` in a group sets `dir_moved`), X4 with an AGENTS.md item then the prompt; the 6.1
  goldens unchanged; before/after real counts (in PROGRESS, counts only, no prompts): `links --since all`
  launches by match kind, and Codex sessions in `sessions --since 2h` with `asked` null.

### Step 6.7 — Repo view: `✓ done` label after a finished Codex run (Codex)
- Depends on: 6.6. Owner, 2026-11-02, after checking the real repo view: "add the label wording done like
  in the design; other than that it looks good". Board 2 writes `✓ done` (green) right after a finished Codex
  bar; 6.4 draws only `✓`.
- After a `done` Codex bar, draw `✓ done` in the done colour, one blank cell after the bar's end
  (`█ ✓ done`) when the 6 cells fit inside the bar area without covering another bar, a link line or the fold
  band; otherwise `✓` alone right after the bar, as today. Same in the list form below 80 columns? No: the
  list form already says `done HH:MM` in the sub line. NO_COLOR keeps the text.
- Files: `crates/tui/src/timeline.rs`, `crates/tui/tests/timeline.rs`, `fixtures/expected/tui/repo*.txt`
  (only cells this rule changes; the 6.1 `repo-phase6` pair must stay unchanged because its Codex bar ends at
  the right edge), `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` and clippy clean; tests: room → `✓ done`, no room at the edge →
  `✓`, a following bar or link line within 6 cells → `✓`; `repo-phase6.txt` and its styles unchanged;
  the real route-impact view shows `✓ done` after the 16:02 Codex run (scratch screenshot only).

### Phase 7 — Polish the Phase 6 screens (Release 1.4)
Need: the screens the owner approved in Phase 6 say true, readable things on real data. Owner, 2026-11-02:
"Polish leftovers first" (the four open points from `docs/history/phase6-check.md` that 6.6/6.7 did not fix). No new
screens; one additive JSON key (`last_asked`, Step 7.5); W0–W10 stay in force except where a P rule below replaces one.
- **P1 Claude prompt after a system reminder (replaces W3's Claude rule in part).** Counted 2026-11-02 over
  181 real main transcripts: 43 have `asked` null; in 32 of them every candidate record starts with one
  `<system-reminder>…</system-reminder>` block followed by real text (sessions started by another session);
  the other 11 are other wrappers (`local-command-caveat`, `bash-input`, `scheduled-task`), a reminder with no
  text after it, or no eligible record. Rule: after trimming, while the text starts with exactly `<system-reminder>`
  (no attributes; `<system-reminder-extra>` does not match), drop everything up to and including the first
  `</system-reminder>` after it (no nesting is parsed), then leading whitespace; then apply W3 unchanged
  (blank or starting with `<` → skip this record, try the next). No other tag is stripped; a reminder with no
  closing tag is skipped as today. Codex is unchanged.
- **P2 Home names its window (fixes the fixed `last 2h`).** Home's three window phrases (header `All repos ·
  last 2h`, the card count line, `active about N min in the last 2h`) use the same period words as the repo
  view title (`period(window)`: `2h`, else the fold-length form such as `16h`), from the window the TUI already
  computes for the report (`--since`; `--since all` → first burst to now). `HomeOptions` gains the window;
  its default stays 2h, so every existing home golden is unchanged.
- **P3 Times in the last 24 h keep the clock (replaces W5's date rule).** A clock time less than 24 h before
  `now` is `HH:MM` even when its local date is the day before (a time later than now's clock can only be
  yesterday); 24 h or older → `Mon D` as before. `N min ago` is unchanged. Applies wherever `view::clock`
  is used (status phrases, `last hand-off`, `started`, the selected line). The phase6 fixture's only date
  (`since Nov 1`) is 29.7 h old, so the 6.1 goldens stay unchanged.
- **P4 Axis labels never hide each other.** On the repo view's axis row, labels are placed in this order and a
  later one is drawn only where it covers nothing already placed: (1) fold lengths; (2) the end label, in its
  first form that fits: `HH:MM now` (or `HH:MM` when the range ends before now), then `now` (or nothing);
  (3) an interior `HH:MM now` in an explicit range, then `now`, then nothing; (4) ticks. Shortening to `now`
  removes the current clock from the screen in fitted mode (the header shows the activity range, not now);
  accepted, because `now` is the current time by definition and the old screen hid the fold length instead.
  No tick prints a label equal to the end label's or the `now` label's clock (`14:07  14:07 now` → `14:07
  now`).
- Non-goals: the 11 remaining Claude `no prompt` sessions (other wrappers stay skipped); hook install for
  needs-you; anything in the Backlog.
- Verify (whole phase, 7.4 runs it): `cargo test --workspace` and `cargo clippy --workspace --all-targets --
  -D warnings` clean; `git diff --exit-code 26af6f2 -- fixtures/expected/tui/home-phase6.txt
  fixtures/expected/tui/home-phase6.styles.txt fixtures/expected/tui/repo-phase6.txt
  fixtures/expected/tui/repo-phase6.styles.txt` → exit 0 (pinned to the pre-phase commit; every step runs it);
  real count (counts only): `target/release/multi-link sessions --since all --json | jq -c
  '[.sessions[]|select(.harness=="claude")] | [length, (map(select(.asked==null))|length)]'` — baseline
  2026-11-02 at 26af6f2: `[181,43]`; live transcripts grow, so later runs explain any change in the first
  number; the owner looks at the real screen and confirms (stop-and-ask).

### Step 7.1 — Core: Claude prompt after a system reminder (Codex)
- Depends on: nothing. Rule P1.
- Files: `crates/claude/src/lib.rs`, `crates/claude/tests/**`, `docs/design.md` (P1–P4 under a new
  "Phase 7 decisions" section), `docs/output-schema.md` (the `asked` rule), `fixtures/expected/**/*.json` (only
  `asked` values P1 changes), `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok`, clippy clean; unit tests: reminder then text → that text;
  two reminders then text → the text; reminder only → next record's prompt; reminder then
  `<local-command-caveat>` → skipped; unterminated reminder → skipped; `<system-reminder-extra>…` → skipped
  (not stripped); plain prompt unchanged; the pinned 6.1-golden `git diff` → exit 0; the phase's real count
  (PROGRESS, counts only): `[181,43]` → `[N,11]` with N ≥ 181, or explain each difference.

### Step 7.2 — TUI: home names its window; clock for the last 24 h (Codex)
- Depends on: 7.1. Rules P2, P3.
- Files: `crates/tui/src/home.rs`, `crates/tui/src/view.rs`, `crates/tui/src/app.rs`,
  `crates/tui/src/timeline.rs` (only to share `period`), `crates/tui/tests/**`, `crates/tui/examples/home_html.rs`
  (pass the window), `fixtures/expected/tui/*.txt` (only cells P3 changes; never the four 6.1 `*-phase6*`
  files), `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok`, clippy clean; tests: home at 16h says `last 16h` in all three
  phrases, default stays `last 2h`; App-level: the window passed to home follows `--since 16h`, `--since all`
  and survives a refresh; `home_html --since 16h` (no `--repo`) renders `last 16h`; `clock` at now−23h59m on
  the previous local date → `HH:MM`, at now−24h → `Mon D`, across a UTC offset; the pinned 6.1-golden
  `git diff` → exit 0.

### Step 7.3 — Repo view: axis labels never hide each other (Codex)
- Depends on: 7.2. Rule P4.
- Files: `crates/tui/src/timeline.rs`, `crates/tui/tests/timeline.rs`, `fixtures/expected/tui/repo*.txt`
  (only cells P4 changes; `repo-phase6` must stay unchanged), `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok`, clippy clean; tests: a fold just left of `now` shows its
  length and the end label `now`; a fold with no room even for `now` keeps its length and drops the end
  label; a tick at the end label's minute is not printed (fitted and explicit); explicit range with `now`
  inside: an interior `HH:MM now` next to a fold or tick obeys the order; explicit range ending before now:
  plain `HH:MM` end label, no `now`; the pinned 6.1-golden `git diff` → exit 0.

### Step 7.4 — Real check and owner confirm (Claude)
- Depends on: 7.3. Run the whole-phase Verify. Real renders (home at 2h and 16h, a repo view with a fold if
  real data has one, else the fixture) shown to the owner from scratch only (W10). `docs/history/phase7-check.md`:
  counts before/after, what each P rule changed on screen, in words. README: the P1 prompt rule and P3 times.
  Then stop and ask the owner to run `multi-link tui` and confirm.
- Files: `docs/history/phase7-check.md`, `README.md`, `PROGRESS.md`
- Verify: whole-phase Verify; W10 check over every committed file; the owner's answer recorded.

### Step 7.5 — Label quotes the latest prompt, not the first (Codex)
- Depends on: 7.4. Owner, 2026-11-03, while checking Phase 7: "make it so that the quote for the session is
  the most recent message not the first message of that session". Phase 7 stays open until the owner
  confirms after this step.
- **P5 `last_asked`.** Additive JSON key on Session and SessionRow (W0: `asked` keeps its value and meaning):
  the session's latest prompt, string or null, same normalization as W3. Claude: the last `user` record that
  W3 + P1 accept, also skipping records with `isMeta: true` (harness-injected text) or `isCompactSummary:
  true`, and text starting `[Request interrupted by user` (counted 2026-11-03 on real data: if these were
  not skipped, 24 sessions would end on an `isMeta` record and 6 on an interruption). Codex: the last `user_message`
  outside an imported turn; if there is none, the last X4-eligible `response_item` user message. Screen label
  order (W3) uses `last_asked` where it used `asked`: latest made step › `last_asked` › `asked` › `… · no
  prompt`. The selected line and `o` are unchanged. The cache re-parses a changed file, so the label follows
  new prompts on the next refresh.
- Files: `crates/model/src/lib.rs`, `crates/model/tests/**` (added 2026-11-03: Codex stopped because the
  model test builds a `Session` and counts its JSON keys), `crates/claude/src/lib.rs`, `crates/claude/tests/**`,
  `crates/codex/src/lib.rs`, `crates/codex/tests/**`, `crates/core/src/sessions.rs`,
  `crates/core/src/overview.rs`, `crates/core/src/open.rs` (constructors only), `crates/core/tests/**`,
  `crates/tui/src/view.rs`, `crates/tui/tests/**`, `fixtures/expected/**/*.json` (only the added key),
  `docs/design.md` (P5), `docs/output-schema.md`, `README.md` (label sentence), `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok`, clippy clean; tests: two Claude prompts → `last_asked` is the
  second, `asked` the first; a trailing `isMeta`, compact-summary, interruption, tool result or
  `<system-reminder>`-only record does not replace it; a second Codex `user_message` (resume) → it; Codex with
  only response items → the last eligible one; imported turns ignored; the label shows `last_asked`; every
  committed JSON equals its 081cdcc version once `last_asked` is removed (Python check); the pinned 6.1-golden
  `git diff` → exit 0 (every phase6 fixture session has one prompt); real counts (counts only): Claude and
  Codex sessions in `sessions --since all`, those with `last_asked` null (must equal `asked` null except
  for explained cases), and those where `last_asked` ≠ `asked`.

### Phase 8 — Step graph (Release 1.5) — closed 2026-11-08 (owner confirmed)
Need (design need 4): for one PLAN.md step I can follow who did what, in what order, how many fix rounds it took
and how it ended, across Claude and Codex, without opening transcripts. The owner approved **board 9** on the
mockup canvas (claude.ai artifact R5Bh9iX6bsn3jSu8F8D58C) on 2026-11-06: board 3's step graph drawn on the
120×40 cell grid from real multi-link step 6.7. It is the acceptance picture; it shows real prompts, so it is
described, never committed as an image (W10). The planning session called this Phase 7; that number went to the
polish phase. Owner, 2026-11-06, kept Claude's defaults: the view answers
the need above; it lives on `s` from the repo view (G9); replay is not in this phase.
Measured 2026-11-06 on real data (`links`/`sessions --since all`, at e5f6c78):
- 176 hand-offs: 108 unlinked, 54 matched by time, 13 exact, 1 ambiguous. 76 carry a step tag, in 48 repo+step
  pairs (39 of multi-link's 57 PLAN.md steps). Hand-offs per step: 1 (24 steps), 2 (22), 3 (1), 5 (1). Claude
  parents per step: 1 (46 steps), 2 (1), 5 (1). 33 of the 48 have an unlinked or ambiguous hand-off.
- **Codex rollouts disappear.** 159 on disk now; Step 7.5 counted 295 Codex sessions on 2026-11-03. Unlinked
  hand-offs rose 32 → 108, nearly all dated before 2026-10-31, which points to the lost rollouts. Cause not
  investigated; multi-link never writes there. An old step's graph can therefore be missing its
  Codex runs, and must say so.
- 0 of 362 session segments have a step: `link.step`, from the hand-off prompt, is the only step evidence.
- 55 of 57 reported Verify results parse as `unknown` (free text such as `exit 0; actual result lines:`).
- Non-imported Codex rollouts: 985 `custom_tool_call` named `exec`, 5 `function_call` named `js`, 1 other. The
  `exec` input is JavaScript calling `tools.exec_command({cmd:…})` / `tools.apply_patch(…)` / `tools.write_stdin`;
  866 of 991 outputs hold an `exit_code`. 64 of 65 `task_complete` have `last_agent_message`. All undocumented.
- 49 of 57 steps have a commit subject containing `(Step <id>)`.
- **G0 New report; nothing existing moves.** A new `core::graph` report and CLI `multi-link graph --repo R --step
  ID --json`. No Session, SessionRow, link or overview key changes; every committed JSON key stays equal. The TUI
  draws the report and holds no linking or cutting logic (T2). Why a report and not TUI code: it is answer-keyed
  like every other view, and the desktop app can reuse it.
- **G1 Which sessions belong to a step.** Exactly the hand-offs with `link.step == id` in that repo, their parent
  Claude sessions and their children. Steps are never guessed from time or files. A step with no tagged hand-off has
  no graph: `no hand-offs tagged step 3.5 (a Claude-only step, or its prompt did not name it)`. An untagged hand-off
  inside a chain is not drawn and does not split it; the panel of the Claude part holding it says `N untagged
  hand-offs here`.
- **G2 Chains and Claude parts.** Per parent, the step's hand-offs in time order form chains; a hand-off tagged with
  another step between two of them splits the chain (A → B → A is two chains of A). Chains are ordered by first
  hand-off, across parents. Inside a chain, **a Codex run's interval belongs to Codex and no Claude part covers it**:
  Claude parts are the time left. `plan` = chain start → first hand-off. Between parts = a run's end → the next
  hand-off, kept only when no tagged run of the chain is still going, so a hand-off during a run makes two Codex parts
  neighbours. Last part = the last run's end → chain end. An unlinked or unavailable run has no interval, so Claude's
  part runs through it. Chain start = start of the parent's W1 burst holding the first hand-off, not before the end
  of the previous differently tagged run in that session. Chain end = end of the parent's last burst that overlaps
  the time after the last hand-off, not after the next differently tagged hand-off; if that burst ended before the
  last return, there is no last part. Report windows are `--since all`, so bursts are unclipped. Why cut at
  hand-offs: they are the only events both harnesses record.
- **G3 Naming parts by position.** A Claude part before the chain's first hand-off is `plan`, whatever it holds; first
  Codex `implement`, later Codex `fix round N`; a Claude part with a later hand-off is `review`; a last Claude part is
  `verify + commit` if it holds a `git commit` call, else `review`. A positional name is a reading, not evidence (a
  second run could be new work); README says so.
- **G4 Codex parts come from turns.** A hand-off's window runs to the next hand-off of the same child (else
  unbounded). `codex_turns(path)` gives each turn's start, end, prompt and `last_agent_message`; a run is the
  turns that start in its window, so two resumes inside one W1 burst stay two parts, and a later resume tagged to
  another step stays out. `from`/`to`, `asked`, `said`, status and activity come from those turns (activity =
  bursts intersected with them), never from the whole session. `✓ done HH:MM` (W5 meaning: last turn complete),
  `working now` on an open turn. **Link confidence and run availability are separate fields.** Unlinked: dim `no
  codex run found`, no return arrow, `(the rollout may be gone)` in the panel. Ambiguous: dim `N possible runs`, no
  id, `o` off. Linked but the child has no session, or its file vanishes before reading: the edge keeps its `│` or
  `╎`, the part is dim `run unavailable`, `o` off.
- **G5 Calls.** New `calls` readers in the `claude` and `codex` crates, read on demand for the step's own sessions
  only: never in Session or the scanner's parse (the largest real transcript is 15 MB; a report needs 2–3). Each
  call: `at`, `kind` (`read` / `edit` / `run` / `handoff`), `label` or null, `ok` (true / false / null). Claude: a
  session's owned calls are those in its main file and subagent files, by the same ownership rule as W1 (records with
  another `sessionId` are inherited and skipped), deduplicated by tool id, results joined by tool id; a subagent's
  calls count for the parent. `Read`/`Grep`/`Glob` read; `Edit`/`Write`/`NotebookEdit` edit (file basename); `Bash`
  by its first command word after `export`/`cd`/`VAR=` prefixes: `cat sed grep rg head tail ls awk wc find` and `git
  diff|status|log|show` read, else run; other tools run; `mcp__ccd_*` not counted (app bookkeeping). `ok` from
  `is_error`. Codex: one `custom_tool_call`/`function_call` record = one call, outside imported turns;
  `tools.apply_patch` edit (basename of its first `*** Update|Add File:`), first `cmd:"…"` classified as Bash,
  `write_stdin` run; unreadable input run with null label; `ok` from the first `exit_code` in the output, else null.
  Unknown shapes fail soft (skipped and counted). **Shell commands that write files count as runs**: telling from
  text would be a guess, so real boxes show fewer `edit` lines than board 9 (it counted `python3 … write` and `cat >>`
  as edits).
- **G6 What a box shows.** Line 1: `N reads · N edits · N runs`, zero parts left out, hand-offs not counted. Then at
  most 3 notable calls, newest last, each a **fixed label chosen by category, with no text copied from the command**:
  `▸ codex exec · step 6.7` (`· continue 6.7` when the hand-off is not the chain's first), `$ git diff`, `$ git
  commit`, `$ cargo test|clippy|fmt|build`, `$ pytest`, `$ npm test`, and `edit <basename>` (repeats merged). So
  board 9's `$ cargo test --workspace` reads `$ cargo test`. No other command text reaches the report. `✓`/`✗` mean
  the call exited 0 / non-zero, not "tests passed" (a pipe to `grep` hides a failure); legend and README say so.
  Claude calls during a run add one grey line, `N reads while codex ran`. `asked` and `said` are prompt text: real
  reports stay in scratch (W10).
- **G7 Header.** Repo › step id, PLAN.md title; right `✓ committed <hash> · HH:MM`, from `git log` with the exact
  `(Step <id>)` in the subject, newest first, nothing when absent (fixture mode runs no git; a core test uses a
  temp repo). Line 2: date, range, length, `N claude session(s) · N codex runs · N fix rounds`; right `Verify
  <command> (reported)`, the PLAN.md text cut to fit. Never a pass or fail mark: 55 of 57 results are `unknown`, and reported is not observed.
- **G8 Screen (board 9).** Claude lane rows 4–12, edges 13–15, Codex lane rows 16–24, 30-wide boxes, x = 1 + 22 ×
  slot; next slot is +1 when the harness differs, +2 when the same (no overlap). Up to 5 slots show; more parts
  scroll with the selection, row 3 saying `‹ N earlier` / `N later ›`. Edges: `╎` matched by time, `│` confirmed,
  with words and clock; return edges grey `│ ▲ back to claude`. Selected part: background `#1B2130` and a panel
  (rows 27–31): harness, part, 8-char id, range, `active about N min in K stretches` (core gives `active_ms` and
  `stretches` per part); `asked` (Codex: the run's
  `asked`; Claude parts have no such line, the session's prompts do not map to parts); `from` (hand-off words, as W8); `said`
  (Codex `last_agent_message`, normalized like W3; absent for Claude); `o`/`f`. Rows 33–34: the strip `where the
  time went`, each part min label + 2 cells, the rest by its share of the summed part lengths (parts that overlap
  each count in full, so the strip is shares, not a clock); ends `HH:MM`. Row 36 legend, 38–39
  keys. Colours are Phase 5's theme plus the 8c selection; NO_COLOR keeps every glyph and word.
- **G9 Where it lives.** `s` on a repo-view lane opens that lane's latest tagged step (a lane with none: footer
  `no step on this session`). `←→` moves along parts; `[` `]` previous/next step with tagged hand-offs in the repo,
  in PLAN.md order; `o`/`f` keep FR18's rules for the selected part; `esc` returns to the repo view with its
  selection; a refresh rebuilds the report and keeps the selected part by session and position. Why a key and not a
  new home entry: you reach a step from the session you are looking at, and home stays the 7c answer.
- **G10 Narrow and short.** Below 120 columns: the same parts as a list, two rows each (`claude · plan`, then sub line
  and counts), edges as indented lines; `←→` becomes `↑↓`. Below 40 rows: drop the strip, then the legend, then the
  panel down to its first line. Same order for fixture and real data.
- **G11 Speed.** The derived report is rebuilt on every refresh, so stale state, new rollouts, hook records, commits
  and PLAN.md edits show as everywhere else (design.md, Incremental reads). Parsed calls and turns may be cached by
  file key, as the scanner does. The whole refresh with the graph open must stay inside the 2 s threshold on the
  largest real step (8.5 measures).
- Non-goals: replay and the scrubber (board 3: needs event-level history, and the strip answers where time went);
  inferring steps for untagged hand-offs; fixing `verify` parsing or `unknown` results; explaining or recovering
  missing rollouts; per-call detail view; Codex subagents; changes to home or the repo view except the `s` key and
  footer; the live grid.
- Verify (whole phase, 8.6 runs it): `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D
  warnings` clean; `git diff --exit-code --diff-filter=MD e5f6c78 -- fixtures/expected/` → exit 0 (nothing existing
  moved; every step runs it, 8.1's added files aside); the phase8 render equals the 8.1 golden cell for cell; real
  step 6.7 render compared with board 9 region by region, differences named; the owner looks at the real screen and
  confirms (stop-and-ask).

### Step 8.1 — Contract and target screen (Claude)
- Depends on: Phase 7 close (e5f6c78).
- G0–G11 into `docs/design.md` ("Phase 8 decisions"; FR11 reworded, need 4 mapped) and `docs/output-schema.md` (the
  graph report: `now`, `repo`, `step`, `commit`, `parts[]` with `chain`, `kind`, `harness`, `session`, `from`, `to`,
  `status`, `run_available`, `active_ms`, `stretches`, `asked`, `said`, `counts`, `notable`, `waiting_reads`,
  `untagged_handoffs`, `edge_in`, plus `empty`). Fixture root `fixtures/sessions-phase8/`, fixed `--now
  2026-11-06T18:00:00Z`, synthetic prompts, new Codex `exec` record shape, one repo with a PLAN.md of real-format
  ids: 1.1 shaped like board 9 (plan → implement → review → fix → verify + commit, one confirmed and one matched
  link); 1.2 an unlinked and an ambiguous hand-off; 1.3 seven parts (scroll); 1.4 two parents; 1.5 a hand-off during
  a running run; 1.6 and 1.7 interleaved as A → B → A; 1.8 A → untagged → A; 1.9 two resumes in one burst, the later
  one tagged 1.10; 1.11 an exact child with no rollout; 1.12 a subagent hand-off plus a fork with copied calls;
  1.13 no tagged hand-off. Hand-written `fixtures/expected/phase8/graph-<id>.json`; styled golden
  `fixtures/expected/tui/step-phase8.txt` + `.styles.txt` (120×40, UTC−8, truecolor, 1.1, implement selected). A
  shape test as `phase6_shape.rs`.
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase8/**`, `fixtures/expected/phase8/**`,
  `fixtures/expected/tui/step-phase8*.txt`, `crates/tui/tests/phase8_shape.rs`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` including the shape test; the Review line traces every key value to a
  fixture line, checks the golden against board 9 region by region (names each difference and why, including G5's
  edit counts), and confirms W10 for every new file.

### Step 8.2 — Calls from both transcripts (Codex)
- Depends on: 8.1.
- Claude and Codex `calls` readers per G5, `codex_turns` per G4, the classifier shared in `crates/model`; `Call`
  and `Turn` types. Nothing in Session or the scanner's parse.
- Files: `crates/model/src/lib.rs`, `crates/model/tests/**`, `crates/claude/src/lib.rs`, `crates/claude/tests/**`,
  `crates/codex/src/lib.rs`, `crates/codex/tests/**`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok`, clippy clean; tests: each Claude tool, each Bash prefix, `git diff` vs
  `git commit`, `is_error`; Codex `exec_command`, `apply_patch`, `write_stdin`, two calls in one record (one call),
  `function_call` `js`, output without `exit_code` (`ok` null), unreadable input, an unknown record (counted, no
  crash); imported turns give no calls and no turns; subagent calls owned by the parent, a fork's copied calls skipped,
  a tool id seen twice counted once; turns with no `task_complete`; pinned `git diff` above → exit 0; real counts in PROGRESS (counts only): calls
  by kind over all non-imported rollouts, share with `ok` null, records skipped.

### Step 8.3 — Core: graph report, CLI `graph` (Superpowers trial)
- Depends on: 8.2.
- Workflow: owner's Superpowers trial, rules in CLAUDE.md; Codex reviews instead of implementing. Files and Verify
  are unchanged. Steps 8.2 and 8.3 record the trial's measures in PROGRESS.md.
- Report types in `crates/model` (the TUI does not depend on core); computation in `crates/core/src/graph.rs` per
  G1–G4, G6, G7; `multi-link graph --repo R --step ID [--json]`; `git log` lookup behind the existing
  no-git-in-fixture rule.
- Files: `crates/model/src/lib.rs`, `crates/model/tests/**`, `crates/core/src/{graph,lib}.rs`, `crates/core/Cargo.toml`
  (only if needed), `crates/core/tests/**`, `crates/cli/src/main.rs`, `crates/cli/tests/**`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok`, clippy clean; an integration test runs the CLI for every id in
  `fixtures/expected/phase8/` and compares it with its key; tests: every G2 boundary (burst start, chain split, no
  Claude part during a silent run, parent silent at the return, overlapping background runs), G3 names incl. no commit
  and a chain with no plan part, G4 two resumes in one burst, a child file removed before reading; sentinel path and
  token strings in fixture commands never appear in JSON; a temp git repo for G7 (exact `(Step 6.7)`, not `(Step
  6.70)`); pinned `git diff` → exit 0.

### Step 8.4 — TUI: step graph render to board 9 (Codex)
- Depends on: 8.3.
- `crates/tui/src/graph.rs`, a pure render of the report per G8, G10. No App wiring.
- Files: `crates/tui/src/{graph,lib,theme}.rs`, `crates/tui/tests/**`, `crates/tui/examples/home_html.rs` (`--graph
  REPORT.json`), `fixtures/expected/tui/step*.txt` (except the 8.1 golden), `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok`, clippy clean; the phase8 render equals `step-phase8.txt` and its styles
  from 8.1 exactly (a mismatch blamed on the golden is reported, not fixed); tests: slot rule with same-harness
  neighbours, 7 parts scrolled at each end, unlinked and ambiguous parts, `│` vs `╎`, strip with a 1-second part, list
  form at 119 / 100 / 80 / 60 columns with no cut words, 39 and 30 rows, NO_COLOR, empty step sentence; the four
  6.1 goldens unchanged.

**Phase 8 amendment (owner's real use, 2026-11-07).** The owner watched Step 8.4 run in `multi-link tui` and could not
tell which row was which. Seen on real data (counts only, W10): three app-started sessions shared one label (their first
prompt is the app's `Background (from the session that started this one): …` preamble); the working 8.4 session showed
`stale since 22:33` (its record said `busy` with `statusUpdatedAt` unchanged for 10+ min during one long `codex exec`,
and `activity_state` turns any busy record older than 300 s into `stale` without the probe); `codex exec resume --help`
was linked as a hand-off; the header said `step 8.3` while 8.4 ran in a worktree. Steps 8.4a, 8.4b and 8.4c go between 8.4
and 8.5. **They amend G0:** Session and SessionRow gain two additive keys (`title`, 8.4b; `started_by`, 8.4c), and
existing values may change only where U3/U4 say so (and the overview tree only where `started_by` is non-null); every
other committed JSON value stays equal. **They amend the whole-phase Verify:** the pinned `git diff --exit-code
--diff-filter=MD e5f6c78 -- fixtures/expected/` holds through 8.4; from 8.4a on, each step instead shows that its
changes to existing keys are only the lines its own rules name (8.4b: `title`; 8.4c: `started_by`). They also amend the phase's "no repo/home
changes" line for exactly the rows U2/U5 change.

### Step 8.4a — Busy is busy; help is not a hand-off (Codex)
- Depends on: 8.4 (merged).
- U3 **Busy is busy.** A Claude record with `status: busy` and a probed-`Alive` process is `busy` whatever the record's
  age. `stale` stays for busy records older than 300 s whose process is `Unavailable`; `Gone` stays `finished`. No new
  duration text (`state_since` and W5 unchanged).
- U4 **Help is not a hand-off.** A recognised `codex exec …` / `codex [exec] resume …` segment is not an invocation
  when `--help` or `-h` is an unquoted, unescaped word after `exec`/`resume` and before the first non-option word.
  Option values (`-c v`, `-o p`, `-C d`, `-s m`, `--add-dir d`) are skipped as values; after `--` nothing is an option.
  Other segments of the same command are still checked. (`codex --version` is already not recognised.)
- Files: `crates/core/src/state.rs`, `crates/claude/src/invocation.rs`, `crates/core/tests/**`,
  `crates/claude/tests/**`, `docs/output-schema.md` (U3, U4), `PROGRESS.md`.
- Verify: `cargo test --workspace` → all `ok`; `cargo clippy --workspace --all-targets -- -D warnings` clean; tests:
  U3 through `FakeProcessProbe` (busy + Alive at 20 min → busy; busy + Unavailable at 6 min → stale; busy + Alive at
  1 min → busy; Gone → finished); U4 `codex exec --help`, `codex exec resume --help`, `codex exec -C d --help` not
  linked; `codex exec "use --help"`, `codex exec -o --help.txt "x"` (value) and `codex exec -- --help` linked;
  `codex exec --help; codex exec "Step 1.2 …"` links the second. `git diff --exit-code fixtures/expected` (no committed
  key changes). Real data, counts only: one scratch snapshot of `links --since all --json` and `sessions --json` taken
  before, compared with the new build on the same `--now`; every difference listed and classified (help-only
  invocation dropped, child reassigned, busy↔stale) in PROGRESS.

### Step 8.4b — Rows named by title and place; header names the latest hand-off (Codex)
- Depends on: 8.4a.
- U1 **Title.** Claude transcripts carry `{"type":"custom-title","customTitle":…}` (undocumented; seen in 47 of the 60
  most recent real transcripts, 2026-11-07). Session and SessionRow (children and merged members too) gain additive
  `title`: the last own record (main file, `sessionId` equal to the session's) with a non-blank string, trimmed, control
  characters removed; else null. Inherited, subagent and malformed records are ignored. Codex: null.
- U2 **Label order.** `title` › step (by the existing placing-parent rule, `view.rs`) › `last_asked` › `asked` › the
  harness's no-prompt text. Each prompt candidate is rejected on its own when it starts with the app's
  `Background (from the session that started this one):` preamble, so a rejected `last_asked` falls through to `asked`.
  The JSON prompts are unchanged. Supersedes P5's order (P5 kept otherwise).
- U5 **Header names the latest hand-off.** When the repo's latest tagged hand-off names a step other than the latest
  logged PROGRESS.md step, the header adds `· latest hand-off step <id>`. It never says "done" or "running". Data path:
  the overview already holds the latest hand-off (`overview.rs`); no PLAN.md title is added.
- U6 **Where it runs.** The place word on a row comes from the session's checkout, not the transcript's `gitBranch`:
  Claude Code keeps the branch it started on (8.4: 220 of 220 records say `main` while 181 have `cwd` in
  `.claude/worktrees/step-8.4`; undocumented). Main checkout → the branch, read through the memoised git (3.1), else
  `gitBranch`; a linked worktree → `worktree <folder name>`. Codex rows the same, by their checkout. Folds in the
  backlog's `@basename` item; the home screen's branch cell uses the same word. No JSON key changes (`branch` stays as
  recorded).
- Files: `crates/claude/src/lib.rs`, `crates/model/src/lib.rs`, `crates/model/tests/**`,
  `crates/core/src/{sessions,overview,open,repo}.rs`, `crates/core/tests/**`, `crates/tui/src/{view,timeline,home}.rs`,
  `crates/tui/tests/**`, `fixtures/**` (synthetic titles only, W10), `fixtures/expected/**` (only `title` added and the
  rows named below), `docs/output-schema.md`, `docs/design.md` (label order), `README.md` (label wording), `PROGRESS.md`.
- Verify: `cargo test --workspace` → all `ok`; clippy as in 8.4a; tests: U1 last title wins, blank/non-string/
  inherited/subagent ignored, title change seen after a scanner refresh; U2 order, preamble rejected per candidate,
  placing-parent rule kept for a Codex child with two parents; U6 main checkout shows the branch, a worktree session whose `gitBranch` says `main` shows `worktree <folder>`; U5 header with a newer-step hand-off, same step, no
  tagged hand-off. JSON: every committed key equal except the added `title` (`git diff <8.4a commit> --
  fixtures/expected ':!fixtures/expected/tui' | grep '^[-+] ' | grep -v '"title"'` prints nothing; 2026-11-08, same fix as 8.4c's point 8; the
  `tui` text goldens are excluded because the goldens rule below covers them, amended 2026-11-08 when the hook
  fixture's titled session changed `home-hook*.txt`). Goldens: the 8.1 golden unchanged; the four 6.1 goldens and the
  other home goldens change only in rows whose fixture session gains a title or a header line, each listed in PROGRESS. W10 check over every committed file,
  titles included. Real run in scratch only, counts only: rows labelled by title, by step, by prompt.

### Step 8.4c — Sessions started by a session nest under it in the repo view (Codex)
- Depends on: 8.4b. Owner asked 2026-11-07: sessions a coordinator session started (8.3, 8.4, design, spike) should
  hang off it the way Codex runs hang off their Claude parent. Extends need 2 to Claude → Claude.
- **Evidence (real data, 2026-11-08, counts only; undocumented app behaviour, an assumption until the fixture and the
  real count below confirm it):** the desktop app keeps one record per app session at
  `<home>/Library/Application Support/Claude/claude-code-sessions/<a>/<b>/local_<id>.json` (macOS). Seen: 135 records;
  130 carry `cliSessionId`, all 130 equal a transcript file name under `~/.claude/projects/*/`; 63 carry
  `spawnedFrom {sessionId: local_<parent>, taskId, name, title, sideSession, …}`, every parent has a record with a
  `cliSessionId`. 4 of the 63 have `spawnedFrom.userFork: true` and those 4 include all 3 with `btw: true`, so **59 are
  eligible**; 2 of the 59 have a parent that is itself an eligible child; 1 child has a different `cwd` from its parent
  (not the same as a different repo). The record survives the session's exit (unlike `~/.claude/sessions/<pid>.json`).
  The child's `local_<id>` never appears in its own transcript, so the earlier draft's evidence (the parent's
  tool_result plus the live record's `hostSessionId`) worked only while the child ran.
- S1 **Started-by link.** A new reader in the `claude` crate lists `<root>/Library/Application Support/Claude/
  claude-code-sessions/*/*/local_*.json` (the same relative path in fixture mode, so a fixture root carries its own).
  A record's identity is its string `cliSessionId`. C is started by P when C's record has `cliSessionId` = C's transcript
  id, `spawnedFrom.sessionId` names a record whose `cliSessionId` = P's transcript id, both are listed Claude sessions,
  P ≠ C, and `spawnedFrom.userFork` / `spawnedFrom.btw` are not `true` (a user fork and a side question are the user's
  acts, not a session's). **Conflicts:** two records with one `cliSessionId` that name different parents, or two
  records sharing one `sessionId`, give no link for the affected child. **Cycles:** an edge that closes a cycle is
  dropped for every session on that cycle; those sessions stay top level. Always `exact`: no time or brief matching
  (all 59 real eligible children resolve by record; a guess layer would add risk and no coverage). **Diagnostics:** an
  absent directory or a missing parent record is normal (no link, no diagnostic); a malformed file or a wrong field type
  is a bad record (existing diagnostic); a directory that exists but cannot be read is unreadable (existing diagnostic).
  Never an error exit. Read on every refresh, cached by file key like the other reads.
- S2 **Contract.** Session and SessionRow gain additive `started_by` (P's transcript id, or null). **Amends G0 (as
  8.4b):** existing fixture roots have no app records, so their output equals 8.4b's except the added `started_by:
  null`; the overview's `rows`/`children` structure, merge and ordering change only where `started_by` is non-null
  (the new fixture root). A started-by link is not a `Link`: it is never in `links`, `handoffs`, `unparented` or any
  Codex hand-off count, and G1 graphs ignore it.
- S3 **Nesting in the repo view.** A Claude row whose `started_by` names a listed session in the **same repo group**
  (by mapped repo, not `cwd`) is drawn under it as a child, to any depth (coordinator › step session › its Codex run;
  coordinator › started › started), indented 2 columns per level. Cross-repo or parent not listed: the child stays top
  level. Every session appears exactly once. Ordering among a parent's children: Codex children keep T11's key (placing
  hand-off time); a started child's key is its `started_at`; ties by id. A parent's state and row order come from its own
  state; only T11's quiet-merge eligibility looks at descendants recursively (a parent is quiet only when every
  descendant is). The started child's connector is a separate ancestry mark, not a hand-off edge: solid `│` anchored at
  the child's `started_at`, and the child's sub line reads `started by this session · HH:MM`. Waiting-bell detection,
  selection, `o`/`f`, counts and quiet merge walk descendants recursively; a refresh that reparents a row keeps the
  selection by session id. **Home is unchanged** (its attention cards stay flat by urgency; ancestry in home is a non-goal).
- Non-goals: home layout; reading the app record's `title` (8.4b's U1 reads the transcript's `custom-title`); linking
  forks or `btw` sessions; `local_<id>` jump or open changes; Windows/Linux app paths; step-graph changes (8.5's G9
  amendment); a graph `started by` header (would need a new report key; not planned).
- **Answer keys first:** the step session (Claude) writes the fixture root and its expected keys in the worktree before
  the Codex hand-off; Codex does not edit them (a mismatch blamed on a key is reported, not fixed).
- Files: `crates/claude/src/{lib,app_record}.rs`, `crates/claude/tests/**`, `crates/model/src/lib.rs`,
  `crates/model/tests/**`, `crates/core/src/{scanner,sessions,overview,open}.rs`, `crates/core/tests/**`,
  `crates/tui/src/{timeline,view,app}.rs`, `crates/tui/tests/**`, `crates/cli/src/main.rs` (overview text count only; added in review 2026-11-08), `crates/cli/tests/**`, `fixtures/sessions-started/**`
  (new root, synthetic, W10), `fixtures/expected/started/**` (new keys), `fixtures/expected/**` (only the added
  `started_by: null`), `docs/output-schema.md`, `docs/design.md` (S1–S3, need 2 mapping), `PROGRESS.md`.
- Verify: `cargo test --workspace` → all `ok`; `cargo clippy --workspace --all-targets -- -D warnings` clean. Fixture
  root `sessions-started` (fixed `--now`, `--since all`): coordinator K started A (A has one exact Codex child) and B; A
  started A2 (depth 3); a user fork F of K; a `btw` session; X whose parent record is missing; Y whose parent is in
  another repo; Z with the same `cwd` as K but a different mapped repo; a duplicate `cliSessionId` naming two parents;
  a two-record cycle; a self-link; a malformed record; a wrong-typed `spawnedFrom`; a record without `cliSessionId`.
  Tests: K › A › (A's Codex child, A2) and K › B; F, btw, X, Y, Z, the conflict, the cycle and the self-link stay top
  level; the malformed and wrong-typed records give bad-record diagnostics; an absent app dir gives none; `links`
  JSON identical with and without the app dir; K's hand-off count unchanged; K is not quiet-merged while A2 is busy; a
  waiting A2 rings the bell; select and open A2; one scanner across record added, changed and deleted, and unchanged
  files reused from the cache; removing the app dir puts every row back at top level; `multi-link graph` for a phase8
  step equals its key (G1 ignores `started_by`). Existing keys: `git diff <8.4b commit> -- fixtures/expected
  ':!fixtures/expected/started' | grep '^[-+] ' | grep -v started_by` prints nothing. Goldens: the 8.1 golden, the four
  6.1 goldens and every home golden unchanged. W10 scan over every new file, app records included. Real run in scratch,
  counts only: sessions with `started_by`, nested vs top level (and why), compared with 63 / 59 / 4 / 2 above (numbers
  move as sessions are added; record the new ones).

### Step 8.5 — TUI: `s`, moving along a step, refresh (Codex)
- Depends on: 8.4c.
- App wiring and CLI loop per G9, G11.
- **G9 amendment (owner, 2026-11-07, with 8.4c):** `s` on a lane with its own tagged hand-off opens its latest step
  (unchanged). A lane with none whose **direct** started children (8.4c) have G1 graphs lists those steps (`started:
  step 8.3, step 8.4`, by child `started_at`, one entry per repo+step) and opens the chosen one; children without a
  graph are not listed; with none at all the footer stays `no step on this session`. Graph membership stays G1.
- **G11 fix (Claude, 2026-11-08, during the step):** measured on real data before any change, a warm `Scanner::graph`
  for step 8.4 (51 parts) took 4.7–4.9 s, almost all in `multi_link_claude::scan(root)` (4.5 s, a full uncached parse of
  234 transcripts; `calls` for the parent took 45 ms). So the graph reuses the scanner's cached Claude transcripts
  (same file-key cache as the overview) instead of a fresh scan; the report is unchanged (the 13 phase8 keys).
- Files: `crates/tui/src/{app,timeline}.rs`, `crates/tui/src/graph.rs` (the open rule shared with the keys, visibility
  only), `crates/tui/tests/**`, `crates/cli/src/tui.rs`, `crates/cli/tests/**`, `crates/core/src/{graph,scanner}.rs`
  and `crates/core/tests/**` (G11 fix only), `fixtures/expected/tui/repo*.txt` (only the footer's `s` key; the 6.1
  pair is unchanged if the key fits, else stop and say so), `PLAN.md`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok`, clippy clean; app tests: `s` with and without a step, `←→` at both ends,
  `[` `]` over steps with no graph, `esc` restores repo selection, `o`/`f` on a done, running, unlinked and ambiguous
  part, a refresh adding a part keeps the selection, a refresh error keeps the screen, an unchanged transcript
  crossing the stale threshold changes the status, resize across 120 columns; `s` on a coordinator lane in
  `sessions-started` lists only its direct children's graphed steps, own tagged hand-off wins, none → footer; the whole refresh on the largest real
  step measured against G11 (milliseconds in PROGRESS); sentinel strings absent from renders.

### Step 8.6 — Real check, README, owner confirm (Claude)
- Depends on: 8.5.
- Real renders of steps 6.7 (board 9's own), 6.6 (unlinked part) and one with a lost rollout, in scratch only (W10).
  `docs/history/phase8-check.md`: fixture render as an image, board 9 described, differences in words and counts. README:
  step graph section, G3 and G6 limits, missing rollouts. Then stop and ask the owner to run `multi-link tui`, press
  `s`, and confirm the need.
- Files: `docs/history/phase8-check.md`, `README.md`, `docs/img/**`, `PROGRESS.md`
- Verify: whole-phase Verify; W10 check over every committed file; the owner's answer recorded.

### Step 8.7 — TUI: 12-hour clock on screen (Codex)
- Depends on: 8.6. Owner asked 2026-11-08: "change all the times to 12hr clock am/pm".
- C1 **Format.** Every clock time the TUI draws is 12-hour, no leading zero, lowercase suffix, no space: `9:05pm`,
  `12:00am` (midnight), `12:00pm` (noon), with seconds `8:05:43am`. Ranges keep the dash between full times
  (`9:23pm–10:24pm`). Why compact: axis ticks, graph boxes and header ranges are width-limited; `9:05 PM` would
  cost 3 more cells per label than today and drop more axis ticks. One shared helper in `view.rs` used by
  `view::clock`, `timeline.rs` (`RepoScene::clock`, so axis ticks and headers) and `graph.rs` (`clock`, with and
  without seconds). Date labels (`Nov 1`, `Oct 29 23:20` → `Oct 29 11:20pm`) keep their date part and rules.
- Amends: design.md V5, V7, W5 and README's `HH:MM` wording become the 12-hour form. The pinned 6.1 goldens
  (`*-phase6*`, pinned at 26af6f2 since 6.1) may change in clock cells only, and so may every other TUI golden;
  later steps pin them at this step's commit.
- Non-goals: JSON (timestamps stay RFC 3339 UTC); the CLI text output (`graph` text prints UTC `HH:MM:SS`, a UTC
  time with a 12-hour suffix would mislead); a 24-hour option or setting; re-shooting `docs/img/**` (README notes the
  images predate 8.7); relative times (`13 min ago`) and durations (`42m`, `6 min`).
- Files: `crates/tui/src/{view,timeline,graph,home}.rs`, `crates/tui/src/app.rs` (its in-file tests' clock
  expectations only; amended 2026-11-08 when Codex hit them), `crates/tui/tests/**`, `crates/tui/examples/home_html.rs`
  (only if it formats times), `fixtures/expected/tui/**` (clock cells and any axis tick layout the wider labels
  force), `docs/design.md` (V5, V7, W5, the 12-hour rule), `README.md`, `PROGRESS.md`.
- Verify: `cargo test --workspace` → all `ok`; `cargo clippy --workspace --all-targets -- -D warnings` clean. Unit
  tests: 00:00 → `12:00am`, 00:30 → `12:30am`, 09:05 → `9:05am`, 12:00 → `12:00pm`, 13:07 → `1:07pm`, 23:59 →
  `11:59pm`, with seconds 08:05:43 → `8:05:43am`, across a non-UTC offset; the `Mon D` cut-over at 24 h unchanged.
  No 24-hour time left on screen:
  `grep -hoE '[0-9]{1,2}:[0-9]{2}(:[0-9]{2})?([ap]m)?' fixtures/expected/tui/*.txt | grep -vE '[ap]m$'` prints
  nothing. Only time-bearing lines changed in goldens:
  `git diff ddd91f8 -- fixtures/expected/tui | grep '^[-+] ' | grep -vE '[0-9]{1,2}:[0-9]{2}'` prints nothing (a line
  whose ticks moved still carries a time). JSON and CLI untouched:
  `git diff --exit-code ddd91f8 -- fixtures/expected ':!fixtures/expected/tui' crates/cli crates/core crates/model`
  → exit 0. Axis labels never hide each other (7.3's tests still pass with the wider labels).

### Phase 9 — Truthful states and links (Release 1.6) — closed 2026-11-09 (owner confirmed)
Need (design needs 1 and 2): the screens already exist, but much of what they say is "unknown". A session that
ended should say so and be reopenable; a hand-off whose Codex run is still on disk should find it. Owner chose
these fixes over the live grid on 2026-11-08. No new screen.
Measured 2026-11-08 on real data (`links` / `sessions --since all`, at 6a2c306):
- 206 hand-offs: 118 unlinked, 59 matched by time, 28 exact (`resume_arg` 16, `stdout` 10, `thread_ready` 2),
  1 ambiguous.
- 227 Claude sessions `unknown` / `no_signal`, 10 with a live record. 212 Codex `unknown` / `turns_complete`.
- `~/.codex/sessions` holds 202 `rollout-*.jsonl.zst` (folders 2026-10-16 to 10-30) beside 212 plain `.jsonl`.
  Each is a standard zstd frame (magic `28 b5 2f fd`) holding the same JSONL (`session_meta` first). multi-link
  reads only `.jsonl`, so "Codex rollouts disappear" (Phase 8) is mostly this. Who compresses them (Codex
  0.164.0 itself, presumably) was not checked; nothing in `~/.codex/config.toml` mentions it.
- From `.claude/handoff/backlog-findings.md` (2026-11-07, sandbox on Claude Code 2.1.319 plus real data):
  - Every clean exit (`/exit`, Ctrl-C, SIGTERM, SIGHUP) deletes `~/.claude/sessions/<pid>.json` and writes a
    `cost-state` record to the transcript after the last turn. SIGKILL keeps the record, which is today's
    `process_exit`. On real data the rule marked 204 of 205 pre-existing `unknown` sessions as exited, and 0 of
    10 live transcripts had a `cost-state`. `SessionEnd` (a documented hook event) fired for every clean mode.
  - Of 37 hook-era hand-offs, 36 have `child: null`. 32 redirect Codex's stdout to a file (`> f 2>&1`), so the
    `session id:` line never reaches the hook. 4 pipe through `tail`/`head` (not recoverable).
- Every field above is undocumented except the `SessionEnd` event. All counts move as sessions are added.

Decisions (amend design.md in 9.0):
- **R0 Contract.** Additive only. `state_evidence` gains `transcript_exit` and `session_end`; link `evidence`
  gains `redirect_file` and `resume_turn` (R7; allowed on a heuristic link, unlike every other value); Session gains nothing else. Every committed JSON value stays equal except where a fixture
  added in 9.0 says otherwise. Answer keys are Claude's: 9.0 writes every new key and every existing key a phase
  rule changes (with the list of changed values in PROGRESS), and later steps never edit keys; a key that looks
  wrong is a stop for Claude to fix. Each step's Verify compares parsed JSON (`diff <(jq -S . key) <(… --json | jq
  -S .)`) using `cargo run -q -p multi-link --` with 9.0's fixed `--now`, never the installed binary.
- **R1 Compressed rollouts.** `rollout-*.jsonl.zst` is read like `.jsonl` (same parser after decompressing),
  with the pure-Rust `ruzstd` crate (no C build step, no new tool to install). One opener in the codex crate
  serves every reader: discovery in both the codex crate and the core scanner, `scan`, and `read_details` (graph
  calls and turns). The same id in both forms → read the plain one. Decompressed size is capped at 64 MiB for
  `.zst` only (plain reads unchanged); a file over the cap or that fails to decode is counted where Codex failures
  are counted today (`unreadable`), never an error exit. Cached by file key like other reads.
- **R2 Clean exit from the transcript.** No live session record and the last `cost-state` comes after the last
  `assistant` record and after the last user turn (not meta, not a local command echo) → `finished` /
  `transcript_exit`. A turn after it → today's rule. A live record always wins (it says the process lives).
  Why trust an undocumented marker: it is positive evidence (P1), it was right on 10/10 live and on all four clean
  sandbox modes, and if it changes, sessions fall back to `unknown`, never to a wrong `finished`.
- **R3 Reopening an exited session.** `finished` from `transcript_exit` or `session_end` opens like
  `process_exit` today, but by where it ran (the transcript's last `entrypoint`): `cli` or `sdk-cli` →
  `claude --resume <id>` in the cwd; `claude-desktop` → the app link `claude://code/continue?session=local_<id>`
  when exactly one app record (8.4c reader) maps the transcript id to a `local_<id>`; no mapping, two mappings,
  or a missing or other entrypoint → `unavailable` with the command shown. Why: resuming a desktop session in a
  terminal makes two writers if the app reopens it. The entrypoint and the mapping reach `open` through an
  internal core resolver, not new Session keys (R0).
- **R4 Hand-off child from the redirect file.** When the launch segment of a recognised `codex exec` redirects
  stdout (`>`, `>>`, `1>`, `&>`, `&>>`, `>|`, with or without `2>&1`) to a literal path, that file is read like
  the task output file today (64 KiB, the hook's 25 s poll; the core reads it while it exists). A relative path
  resolves against the payload or record `cwd`, and only when no `cd` (or subshell) comes before the launch
  segment in that command; exactly one stdout redirect on the segment, else none is read. Safe reads: open
  non-blocking, `fstat` the opened file and require a regular file (a FIFO, device or directory → no read), then
  check that the opened file's canonical path is under that `cwd` or the system temp dir (`$TMPDIR`, `/tmp`,
  `/private/tmp`); read at most 64 KiB. Any other path, a `$VAR` or a quoted expansion → no read. Exact only when
  the file holds exactly one `session id:` line (`redirect_file`; with `>>` an older run's id may be there too,
  so two or more → no exact); otherwise today's rules. Order:
  stdout → thread_ready → task_output → redirect_file. Fixture mode reads it root-relative, as P9 does.
  Amends design decision 2 (Exact) to list this source.
- **R5 `SessionEnd` hook record.** The hook gains `SessionEnd` → one record `{"kind":"ended","reason":…}`.
  Order of state evidence for a Claude session: live record → `process_exit` → `session_end` → `transcript_exit`
  → today's rules. An `ended` record counts only when no transcript turn and no later hook record comes after its
  `at` (a resumed session clears it, including when the async record lands late). Reason `clear` ends the old id
  only. The snippet change needs the owner to re-merge it into
  `~/.claude/settings.json` (stop-and-ask at 9.6).
- **R7 A `codex exec resume --last` fix round is a turn of an existing run.** Owner's screenshot of step 8.7
  (2026-11-08): both fix rounds showed `no codex run found` while `implement` looked like one 9-minute run.
  Real rollout `01a1bd11` (counts only): one `session_meta`, then three `task_started` → `task_complete` turns;
  the two resume hand-offs (21:32:27, 21:34:45 UTC) each match a `task_started` 0–2 s later in that file; no new
  rollout was written. Rule: `invocation.rs` classifies `codex exec resume --last` as a resume (today it is
  `Exec`), kept apart from `resume <id>` (which keeps `resume_arg`). Its match searches existing runs in the same
  checkout for a non-imported turn that is not that run's first non-imported turn, starting 0–10 s after the
  hand-off (both readers use the same non-imported turn list). It ignores the exact-launch claims and never
  falls back to the 60 s creation match; `dir_moved` suppression stays. One child (candidates deduplicated by
  id) → `heuristic`, evidence `resume_turn`, `gap_ms` = turn start − hand-off; none → unlinked; two or more →
  ambiguous. An observed id (stdout, R4 redirect log) still wins and makes it exact. Why `heuristic`: decision 2
  keeps `exact` for an observed child id. Why 10 s: a conservative, uncalibrated choice; the two known resumes
  started 0–2 s after their hand-offs; 9.7 counts more. The graph needs no new rule: `core::graph` already gives
  a Codex part the turns between its hand-off and the next hand-off to the same child (G4), so linking the
  resumes alone should split step 8.7 into implement, fix 1 and fix 2. R0 amended: `resume_turn` is the one
  `evidence` value allowed on a non-exact link.
- **R6 A Codex lane's step looks all-time.** A Codex lane whose Claude parent is outside the TUI window takes its
  step from the worker's all-time hand-offs (per Codex id), so it no longer says `no step on this session`. The
  rules of `own_step` stay: the parent must belong to the lane's repo group, and the latest tagged hand-off wins.

Non-goals: the lost key on resize (wait for upstream crossterm-rs/crossterm#1154; rare, and a vendored fork costs
more than it fixes); T10 as first written (read the task path from the transcript: about 0 of 37 gain); pipes to `tail`/`head`; the live
grid and pane jump; deciding who compresses rollouts; Windows/Linux paths.

Whole-phase Verify: `cargo test --workspace` → all `ok`; `cargo clippy --workspace --all-targets -- -D warnings`
clean; `git diff --stat 6a2c306 -- fixtures/expected` lists only `phase9/` and the existing keys 9.0 listed in
PROGRESS, and `cargo test` compares every key; W10 scan over committed files.

### Step 9.0 — Rules, fixtures and answer keys (Claude)
- Depends on: 8.7. R0–R6 into `docs/design.md` (and decision 2's Exact sources), the new enum values into
  `docs/output-schema.md`. Synthetic fixtures (W10) and Claude-written answer keys for every later step, before
  any code: a `.zst` rollout (and one with the same id in plain form, one corrupt); a clean-exit `cli` transcript,
  a clean-exit desktop transcript with an app record and one without, a transcript with a turn after its
  `cost-state`, a SIGKILL session with its record; a redirected hand-off with its log holding the id, one whose
  log has no id, one redirected outside cwd and temp, one to `$VAR`; a `SessionEnd` hook record (exit and
  `clear`, and exit → resume → turn); a Codex lane whose parent is outside a 2 h window, one with a newer cross-repo
  parent. Fixed `--now` and file names recorded in PROGRESS. Existing fixtures that already hold a `cost-state`
  after the last turn get their keys updated here, each changed value listed in PROGRESS.
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase9/**`, `fixtures/expected/**` (new
  `phase9/` keys and only the listed existing values), `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` except tests that compare changed existing keys, which are listed
  by name in PROGRESS and must pass by 9.2; every new fixture file is synthetic (W10 scan); each later step's Verify
  names a key that exists.

### Step 9.1 — Read compressed Codex rollouts (Codex)
- Depends on: 9.0. R1.
- Files: workspace `Cargo.toml`, `Cargo.lock`, `crates/codex/Cargo.toml`, `crates/codex/src/**`,
  `crates/codex/tests/**`, `crates/core/src/{scanner,graph}.rs` (discovery and `read_details` callers only),
  `crates/core/tests/**`, `PROGRESS.md`
- Verify: tests and clippy clean; `multi-link sessions --root fixtures/sessions-phase9 --now <9.0 now> --since all
  --json` equals its 9.0 key for the `.zst`, duplicate and corrupt cases (corrupt counted, exit 0); `graph --json`
  on a step whose Codex run is only in `.zst` equals its key (calls and turns read); every other committed key
  unchanged. Real run in scratch, counts only: Codex sessions and unlinked hand-offs before/after
  (118 unlinked at 6a2c306).

### Step 9.2 — Clean exit from the transcript; reopen by where it ran (Codex)
- Depends on: 9.1. R2, R3.
- Files: `crates/claude/src/{lib,app_record}.rs`, `crates/claude/tests/**`, `crates/model/src/lib.rs`,
  `crates/core/src/{state,open,scanner,sessions}.rs`, `crates/core/tests/**`, `crates/cli/src/main.rs` (only to
  pass the resolver to `open`), `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests and clippy clean; `sessions --json` on the 9.0 root: clean cli and desktop → `finished
  transcript_exit`, turn after `cost-state` → `unknown no_signal`, live record → its record state (fixture mode
  trusts records); SIGKILL → `finished process_exit` in a core test with `FakeProcessProbe::Gone`;
  `open --dry-run`: cli and sdk-cli → `resume`, desktop with one app record → app link, desktop with none or two →
  `unavailable` with the command; all equal their 9.0 keys. Real run, counts only: Claude `unknown` before/after
  (227 at 6a2c306), split by entrypoint and by open action.

### Step 9.3 — Hand-off child from the redirect file (Codex)
- Depends on: 9.2. R4.
- Files: `crates/claude/src/invocation.rs`, `crates/claude/tests/**`, `crates/model/src/lib.rs`
  (`LinkEvidence::RedirectFile`), `crates/hook/src/lib.rs`, `crates/hook/tests/**`,
  `crates/core/src/{link,hook}.rs` (the hook reader accepts `redirect_file`), `crates/core/tests/**`, `PROGRESS.md`
- Verify: tests and clippy clean; `links --json` on the 9.0 root: redirected with id → `exact redirect_file`; no
  id, two ids (`>>`), outside cwd/temp, `$VAR`, after a `cd`, two redirects → never exact; with the log removed →
  never exact unless a persisted hook record says `redirect_file`; hook and core tests for a FIFO (returns at once,
  no read), a symlink escaping to `$HOME`, and an oversized log; hook unit tests for each redirect form; equal to
  their 9.0 keys. Real run, counts only: exact links before/after (28 at 6a2c306; old logs are
  mostly gone, so expect a small gain now and the hook to help from here on).

### Step 9.4 — `SessionEnd` hook record (Codex)
- Depends on: 9.3. R5.
- Files: `crates/hook/src/lib.rs`, `crates/hook/tests/**`, `crates/cli/src/hook.rs`, `crates/cli/tests/**`,
  `crates/core/src/{hook,state,sessions}.rs`, `crates/core/tests/**`, `crates/claude/src/lib.rs` and
  `crates/claude/tests/**` (only to expose the main transcript's last *turn* timestamp; added 2026-11-08, see
  Review log), `PROGRESS.md`
- Verify: tests and clippy clean; the 9.0 `SessionEnd` fixtures → `finished session_end` (exit) and the `clear`
  case as its key says; exit → resume → turn → not `session_end`; precedence tests (live record, `process_exit`,
  `session_end`, `transcript_exit`, and against hook `waiting` evidence); the printed
  snippet includes `SessionEnd` with the same `async`/`timeout` shape. Sandbox PTY `/exit` in
  `~/multi-link-sandbox/repo-a` with the new snippet in its `settings.local.json` → one `ended` line with reason
  `prompt_input_exit`.

### Step 9.5 — Codex lane's step from all-time hand-offs (Codex)
- Depends on: 9.4. R6.
- Files: `crates/core/src/{scanner,overview}.rs` (only if the worker's data comes from there), `crates/tui/src/app.rs`,
  `crates/cli/src/tui.rs`, `crates/tui/tests/**`, `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests and clippy clean; a worker-to-App test (not a prefilled map) on the 9.0 fixture: `s` on the Codex
  lane whose parent is outside the 2 h window opens its tagged step; with an older same-repo parent and a newer
  cross-repo one, the same-repo step opens; a Codex lane with no tagged incoming hand-off still says `no step on
  this session`; goldens unchanged.

### Step 9.6 — Fix rounds from `codex exec resume --last` (Codex)
- Depends on: 9.5. R7. Owner added this to Phase 9 on 2026-11-08 after the step 8.7 screenshot. Claude writes
  this step's fixtures and answer keys first (9.0 predates R7): a run with three turns and two `resume --last`
  hand-offs (each turn 1 s after its hand-off), one whose turn starts 15 s late (unlinked), two runs in the same
  cwd both starting a turn in the window (ambiguous), and the graph report for that step.
- The selected panel: on step 8.7 the `plan` part's panel said `from handed fix to codex at 1:34:45pm`. Its rule
  (`crates/tui/src/graph.rs:804`) picks the latest hand-off whose parent part is the selected one, so the missing
  review parts made later fixes point back to `plan`; linking should fix it. Keep that rule and its fallback for
  hand-offs made during Codex work; add exact panel assertions: `plan` reports the implement hand-off and each
  review reports its own fix.
- Files: `crates/codex/src/lib.rs` (non-imported turn list shared by both readers), `crates/codex/tests/**`,
  `crates/claude/src/invocation.rs`, `crates/claude/tests/**`, `crates/model/src/lib.rs`
  (`LinkEvidence::ResumeTurn`), `crates/core/src/link.rs`, `crates/core/tests/**`, `crates/cli/tests/**`
  (Phase 9 key runner), `crates/tui/tests/**` (panel assertions), `fixtures/sessions-phase9/**` and
  `fixtures/expected/phase9/**` (Claude, before code), `fixtures/expected/**` (existing keys whose hand-offs
  become `resume_turn`, each listed by Claude), `docs/design.md` (R7, decision 2), `docs/output-schema.md`
  (evidence on heuristic links), `PROGRESS.md`
- Verify: tests and clippy clean. Recognition tests: `--last` with wrappers and options, help excluded, `--last`
  inside prompt text is not a flag, `resume <id>` still `resume_arg`, a `cd` before it. Link tests: gaps −1 ms,
  0, 10 000 and 10 001 ms; another checkout; two concurrent candidates; imported-only, imported-then-first-real
  and later-real turns; an observed id wins. The named Phase 9 key tests in `crates/cli/tests/` compare `links`
  and `graph` on the 9.0 root with the keys (two resume hand-offs → `heuristic resume_turn` to one run, late →
  `unlinked`, two runs → `ambiguous`; graph: implement, fix 1, fix 2 with a Claude review part between) and fail
  with resume matching turned off (shown once in PROGRESS). Real run, counts only: unlinked hand-offs
  before/after, and step 8.7's parts (expected: both fix rounds linked, implement about 2 min).

### Step 9.6a — A Claude session's folder ignores moves outside it (Codex)
- Owner asked 2026-11-08 (screenshot): a session that ran one shell `cd` into its shared notes folder (outside the
  repo, not a git repo) left multi-link on home, lost its parent nesting and showed as its own repo named after the
  folder, branch `HEAD`. Cause: `crates/claude/src/lib.rs` keeps the newest record's `cwd` and `gitBranch`. Claude
  Code lets a shell `cd` persist inside any of the session's working directories and stamps later records with it
  (undocumented; seen once, session c205b4c0). The newest `cwd` must still win for worktrees: 8.4's sessions have
  `cwd` in `<repo>/.claude/worktrees/step-8.4` and U6 shows them as `worktree step-8.4`.
- **R8 Session folder.** The first record of the session's own with a `cwd` sets the session's home folder H. Own =
  `sessionId` absent or equal to the id the parser already uses for activity (`activity_id`); a resumed session's
  file opens with records inherited from the earlier session (fixture `85a715ba…`: inherited records in repo-f, its
  own in repo-c, key says repo-c). Before H is set, every record updates `cwd` and `gitBranch` as today, so a file
  of inherited records only is unchanged. After H is set, a record's `cwd`
  counts only when it is H or inside H, compared by whole path components (`/r/repo-other` is not inside
  `/r/repo`), no filesystem access. `Transcript.cwd` is the newest counted `cwd`. `gitBranch` is taken only from
  records whose `cwd` counts or that have no `cwd`. Nothing else changes: per-call checkouts (`invocation.rs`) keep
  their own record's `cwd`, and no JSON key changes.
- Files: `crates/claude/src/lib.rs` (the rule and its unit tests), `crates/claude/tests/**`, `PROGRESS.md`
- Verify: `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` clean; every existing
  answer key unchanged. New tests: H then a folder outside H then H's worktree → the worktree, branch from the
  worktree record; H then outside only → H with H's branch; a sibling with H as a string prefix → ignored; a record
  without `cwd` between them keeps today's branch update; the first `cwd` appearing after records without one is H.
  Real run (release build, scratch only): `multi-link overview --json --since 2h` lists no repo under
  `side-session-notes`, and session `c205b4c0` has `checkout` under `/Users/jarednarvaez/multi-link`.

### Step 9.7 — Real check, README, owner confirm (Claude)
- Depends on: 9.6. Real counts before/after for every step (counts only, W10). Re-shoot `docs/img/**` for the
  12-hour clock and the new states. README: what `finished` now means and its evidence, the `.zst` reading, the
  redirect rule and its path limit, and that all of it rests on undocumented formats. Then stop and ask the owner
  to re-merge the hook snippet that `multi-link hook install --scope user` prints into `~/.claude/settings.json`,
  reinstall, and confirm the need.
- Files: `docs/history/phase9-check.md`, `README.md`, `docs/img/**`, `PROGRESS.md`
- Verify: whole-phase Verify; W10 scan over every committed file; the owner's answer recorded.

### Phase 10 — Hook setup in one command (Release 1.7) — closed 2026-11-10 (owner confirmed)
Need (owner, 2026-11-09: "make it as simple and easy as possible"): someone setting up multi-link should not have to
hand-merge JSON into `~/.claude/settings.json`, and should be able to tell whether their hooks are current. Today
`hook install` prints a snippet and says "merge it"; the owner did that by hand for 9.4's `SessionEnd`.
Measured 2026-11-09 on the owner's real settings (read-only, keys and hook fields only): five multi-link entries,
one per snippet event, all `async: true`, `timeout: 60`, right matchers; four run
`…/multi-link/target/release/multi-link`, `SessionEnd` runs `~/.cargo/bin/multi-link`. So a hand merge already left
two binaries in use; if `target/` is cleaned, four hooks fail silently.

Decisions:
- **H0 Read-only stays absolute.** multi-link never writes a settings file (no `--write`). `hook check` reads and
  reports; `hook check --merged` prints the whole merged settings to stdout. The printed command does the write with
  POSIX shell tools only (`mktemp`, `cp`, `chmod`, `mv`), plus multi-link itself. Why not `jq` or `python3`: neither
  is guaranteed on a fresh Mac, and the user should not need a second tool.
- **H1 One snippet definition.** The snippet (events, matchers, entry fields) moves from `crates/cli/src/hook.rs`
  into the hook crate as one function of the binary path; `install`, `uninstall` and `check` all call it, so they
  cannot drift.
- **H2 What counts as a multi-link entry.** A hook object with `"type": "command"` whose `command` is a binary
  followed by exactly ` hook record`, where the binary (single-quoted as install prints it, or bare) has the file
  name `multi-link`. Anything else is the user's and is never changed or reported.
- **H3 Findings, per snippet event.** For each multi-link entry: *generated shape* = its keys are a subset of
  `type`, `command`, `async`, `timeout`, and its group's `matcher` is the snippet's (for an event whose snippet group
  has no matcher, absent, `""` and `"*"` are equal; `Bash` and `permission_prompt|elicitation_dialog` must match
  exactly). Event findings: `ok` (exactly one entry, generated shape, equal to the snippet entry: this binary's
  path, `async: true`, `timeout: 60`); `missing` (none); `outdated` (one, generated shape, with each difference:
  other binary path with both shown, `async`, `timeout`); `duplicate` (two or more, all generated shape);
  `customized` (any entry with another key, e.g. `if`, `shell`, `args`, or another matcher). Multi-link entries under
  an event the snippet lacks → `unknown event`. A top-level `disableAllHooks: true` is reported. Why "this binary"
  is the reference: the hook should run the binary the user just checked with, and both paths are shown.
- **H4 Merge.** `missing`, `outdated` and `duplicate` events are fixed: remove those multi-link entries, drop a
  group left with no hooks, append the snippet's group at the end of the event's list. `customized` and
  `unknown event` entries are never changed: the check names them and says to edit them by hand (Codex critique 3:
  a user's `if` or narrower matcher is intent, not staleness). Nothing else changes: other top-level keys, other
  events, the user's entries and their order. Key order is kept by enabling serde_json's `preserve_order`
  (workspace feature; answer keys compare parsed JSON, which ignores order). Output is 2-space pretty JSON with a
  trailing newline, so whitespace may change. Values may not: a file with a duplicate object key, or a number whose
  text serde_json would not write back the same (beyond i64/u64, or a float that does not round-trip), is refused
  (exit 2), checked on the source text before any merge.
- **H5 The file and its errors.** `--settings <path>` names the file directly (overrides `--scope`). Otherwise
  `--scope user` reads `$CLAUDE_CONFIG_DIR/settings.json` when that variable is set, else `~/.claude/settings.json`;
  `--scope local` as `install` does today. The path is made absolute; a symlink is followed to its target R (all
  reads and the write use R; the link stays). Output always names the file read. Absent file → every event
  `missing`, and the command creates it. Exit 2, the reason printed, no command: a dangling symlink, a directory,
  FIFO or other non-regular file, an unreadable file, a path holding a newline, invalid JSON, an empty file, a top
  level that is not an object, `hooks` / an event / a group / a group's `hooks` of the wrong type, H4's refusals.
  `--merged` runs the same checks, so a bad file never reaches the write.
- **H6 The printed command** (paths absolute and quoted with the existing POSIX single-quote function; `R` the
  resolved file, `E` this binary, `M` R's current octal mode, `TS` UTC `YYYYmmddTHHMMSSZ`). Existing file:
  `tmp=$(mktemp 'R.multi-link-XXXXXX') && cp -p 'R' "$(mktemp 'R.multi-link-backup-TS-XXXXXX')" && 'E' hook check
  --settings 'R' --merged > "$tmp" && chmod M "$tmp" && mv "$tmp" 'R' || { rm -f "$tmp"; false; }`.
  Absent file: `mkdir -p 'D' && tmp=$(mktemp 'D/settings.json.multi-link-XXXXXX') && 'E' hook check --settings 'R'
  --merged > "$tmp" && [ ! -e 'R' ] && mv "$tmp" 'R' || { rm -f "$tmp"; false; }`.
  Why this shape: `mktemp` makes unique, private (0600) files, so two runs or an existing file cannot collide or be
  followed; `mv` in the same directory is atomic, so the live file is either old or new, never half-written
  (critique 1); `chmod M` keeps the mode; writing to R keeps a symlink a symlink; any failure removes the temp file
  and returns non-zero. `--merged` re-reads R when the command runs, so earlier edits are kept. Remaining limit,
  documented: an edit to R in the milliseconds between that read and the `mv` is lost (single-user local file; no
  lock exists that Claude Code also honours).
- **H7 Output and exit.** `hook check`: plain text on stdout, the file name, one line per event, then (if any fix
  applies) one line of explanation and the command on its own line; `customized` lines say what to edit by hand.
  Exit 0 when every event is `ok` ("multi-link hooks in <file> are current"; it does not prove another settings
  level or a managed policy lets them run), 1 when anything is not `ok`, 2 on error. `hook check --merged`: only the
  merged JSON on stdout, exit 0 on success (also when nothing changes), 2 on error, diagnostics on stderr
  (critique 6). `install` adds one stderr line pointing to `hook check`.

Non-goals: a `--write` flag or any write by multi-link; `--json` output for `check`; removing hooks (`uninstall`
keeps printing what to remove); keeping the file's whitespace; merging customized entries; reading other settings
levels or managed policy; `--scope project`; locking against concurrent writers; Windows; checking that the binary
path exists (reported only as a path difference).

Whole-phase Verify: `cargo test --workspace` → all `ok`; `cargo clippy --workspace --all-targets -- -D warnings`
clean; every committed answer key unchanged; W10 scan over committed files.

### Step 10.1 — `hook check` and `--merged` (Codex)
- Depends on: 9.7. H0–H7.
- Files: workspace `Cargo.toml` (serde_json `preserve_order`), `Cargo.lock`, `crates/hook/src/**` (snippet and the
  pure check/merge/refusal logic on text and `serde_json::Value`, no I/O), `crates/hook/tests/**`,
  `crates/cli/src/hook.rs`, `crates/cli/tests/hook_check.rs`, `PROGRESS.md`
- Verify: tests and clippy clean; every existing answer key unchanged. Hook-crate unit tests: `{}`; the current
  snippet (`ok`); the pre-9.4 snippet (no `SessionEnd` → `missing`); another binary path (`outdated`, both paths);
  `async: false`; `matcher: "*"` on `SessionEnd` (`ok`); matcher `Bash|Edit` on `PostToolUse` (`customized`, kept);
  an `if` key (`customized`, kept); two entries in one event (`duplicate`, merged to one); the user's own entries in
  the same event and group (kept, in order); a multi-link entry under `Stop` (`unknown event`, kept); `echo
  multi-link hook record` (not ours); `disableAllHooks: true` reported; a duplicate key and `1e400` and
  `18446744073709551616` (refused); each wrong-type case of H5. `crates/cli/tests/hook_check.rs`, temp dirs only
  (never `$HOME`, `CLAUDE_CONFIG_DIR` set to a temp dir for the scope test): check exit 0/1/2; `--merged` stdout parses
  as JSON alone and exits 0 on a no-op; run the printed command with `sh -c` → backup byte-identical to the
  original, re-check exits 0, non-hook values and top-level key order unchanged, mode 0644 and 0600 kept, a symlinked
  file stays a symlink and its target is updated, an absent file is created; a path with a space, an apostrophe,
  `$(…)`, a backtick and a leading `-` works; with a stub binary as `E` that exits 2 → the original's bytes
  unchanged, no temp file left, the command exits non-zero; dangling symlink, directory, FIFO, unreadable file and
  invalid JSON → exit 2, no command, file untouched.
  Real run (release build, read-only): `multi-link hook check` on the owner's settings, events and findings only,
  pasted in PROGRESS (expected: `outdated` for the entries whose binary differs from the one running it). Do not run
  the printed command on real settings.

### Step 10.2 — README setup, real merge, owner confirm (Claude)
- Depends on: 10.1. README "Install" uses `hook check` and its printed command instead of "merge the JSON"; the
  limitations section gets H4's whitespace note, H6's millisecond race and H7's "one file" meaning. Stop and ask the
  owner to run the command `hook check` prints from their installed binary (`~/.cargo/bin/multi-link`), then
  start and `/exit` one Claude session.
- Files: `README.md`, `docs/design.md` (H0–H7 as "Phase 10 decisions"), `PROGRESS.md`
- Verify: whole-phase Verify; after the owner's run, `multi-link hook check` exits 0 on real settings and a backup
  file sits beside them; the session started after the merge shows `finished` / `session_end` in `multi-link
  sessions --json` (proof the merged hooks actually run, critique 10); the owner's answer recorded.

### Phase 11 — Where is now? (Release 1.8) — closed 2026-11-10 (owner confirmed)
Need (owner, 2026-11-08): "make it clear where the agents / current task are", in the repo swimlanes and the step
graph. Today the repo view marks the present only with a `now` axis label (and a trailing fold can hide even that,
board 11e), and the step graph marks a running Codex part only with the words `working now` inside its box. Board 11
(canvas R5Bh9iX6bsn3jSu8F8D58C, boards 11a–11i) was approved by the owner on 2026-11-10.
Comparables (board 11 notes): calendar/Gantt "today" lines (one coloured line over every row, head marker on the
axis); CI graphs (the running job marked on its node, finished jobs recede); htop/k9s (one colour per state, never
reused).

Decisions:
- **N0 One colour for now.** Theme gains `now`: truecolor `#E58AE5`, indexed 176. It is used only for "now", in both
  views, never for anything else. NO_COLOR keeps the glyphs (`┃`, `▼`, `●`), which already differ from grid `│` and
  part `●` by shape or position.
- **N1 Repo view now line.** When bars are drawn and `axis.start ≤ now ≤ axis.end` (fitted mode ends the axis at
  `min(now, window.end)`, so a window that ends before now has no line), a presentation-only resolver picks the
  column: `now == axis.end` → the last axis cell (`cells − 1`), even when a trailing fold leaves the end segment zero
  width; now inside a fold → that fold's last cell (`x + 4`); otherwise `axis.col(now)`. Bar and link mapping are not
  changed. That column gets `▼` on the axis rule row and `┃` in `now` on every row below it (from the grid row right under
  the rule, as board 11b, to the last lane row on screen; never the legend, detail or footer rows).
- **N2 Paint order decides what sits on top.** Today: grid → links → lanes/bars → completion labels. The line is
  painted after links and before lanes, so grid `│`, link `│`/`╎` and fold `≈` in that column give way to `┃`, while
  bars, `✓`, `◆`, `✓ done` labels and lane text paint over it (a bar that reaches the present visibly plugs into the
  line; text is never cut by it). Row backgrounds (selected, child, lane tint) are kept under `┃`.
- **N3 Label priority.** The now label is placed first, before fold labels, the end clock and ticks, so nothing
  hides it (11e: today the trailing fold label wins and `now` disappears). It is `<clock> now` when that fits, else
  `now`, starting at the now column and shifted left to end inside the axis when it would overflow. When now is the
  axis end it replaces the end-clock label (as today's `<clock> now`). Labels that would overlap it are dropped, as
  overlaps are today. Existing tests that expect `now` to vanish near the end are updated, each named in PROGRESS.
- **N4 No now on screen → today's view.** Panned or windowed so now is outside the axis, or bars not drawn (below 80
  columns or an empty axis): nothing changes. Home is out of scope.
- **L1 Which parts are live** (a pure core function over the existing `GraphReport` plus the refresh's sessions,
  returning part indices; no JSON key changes). A **Codex part** is live when its status is `Working` and it is the
  last part of its Codex session in the step (a run window superseded by a later resume of the same child is never
  live, even with an uncompleted turn). A **Claude part** is live when all hold: it is the last part of its Claude
  session in the step (ties by part index); its session's state is `Busy`; its `to` is within 5 min of `now` (the
  same threshold as Codex `Stale`), so an old step is never live because its session is busy on a newer one; and no
  later part in its chain is a live Codex part (while Codex runs, Claude's planning part keeps collecting reads,
  but the work is Codex's: board 11d dims plan). Evaluated per session, so two parents in one step can each have a
  live part. No commit condition: work resumed after a commit can be live (critique 2), and the 5-min rule already
  ends old steps.
- **L2 Live box.** A live part's box border is heavy (`┏━┓ ┃ ┗━┛`) in its harness colour, bold, and its top border
  carries a `● now` badge in `now` (11d: `┏━━…━ ● now ━┓`). Its content is unchanged (Codex keeps `working now ·
  <length>`).
- **L3 Finished parts recede.** When at least one part is live, every other part's border and `●` use the harness's
  dim colour (`claude_dim`, `codex_dim`; non-text marks, 3:1 is enough). The harness word and all text keep today's
  colours (critique 9: dim colours on `graph_selected` are 3.06:1 and 3.61:1, under the 4.5:1 text rule). Boxes that
  are grey today (unlinked, ambiguous, unavailable) stay grey. Arrows unchanged. No live part → the graph renders
  exactly as today.
- **L4 Live part off screen** (11g). Visibility comes from the renderer's own slot calculation (five slots; a
  same-harness neighbour advances two). When a live part is not drawn, the parts row shows `● now · N later ›` at the
  right edge (or `‹ N earlier · ● now` at the left; both when live parts are on both sides), `● now` in `now`, N =
  parts (not slots) hidden on that side. Selection and keys unchanged.
- **L5 Narrow list form** (below 120 columns, 11i). The live item's title line ends with `● now` in `now`; its width is
  reserved before the title is cut, so it is never clipped. L3 dims the others' `●`. A live item scrolled out of the
  list shows `● now ↑` / `● now ↓` at the right of the first / last visible list row. Two live parts (11f): each gets
  the L2 / L5 marks.
- **L7 Data flow.** The TUI crate has no core dependency and `Refresh` carries overview rows, not sessions. The CLI
  worker, which already holds the all-time sessions when it builds the graph, calls L1 and sends the live indices
  with that graph in `Refresh` (`graph_live`). A stale or rejected graph report drops its live set with it. NO_COLOR:
  live stays visible by the heavy border and `● now`, selection by its existing marker.
- **L6 Liveness is evidence-bound.** Live never comes from a guess: Codex `Working` is the existing status rule
  (last turn not completed, a record within 5 min); Claude `Busy` is the existing session state. Stale and unknown
  are never live.

Non-goals: a legend entry (the 120-col legend has no room; the axis says now); live tips on bars; sorting active
lanes first; a now header line; opening the graph on the live part; the home screen; new JSON keys.

Whole-phase Verify: `cargo test --workspace` → all `ok`; `cargo clippy --workspace --all-targets -- -D warnings`
clean; JSON answer keys unchanged (`cargo test` compares them, and `fixtures/expected/phase9/check.sh 6` passes 47/47);
`fixtures/expected/tui/` snapshots change only where the step names them, and Claude reviews each change by rendered
cells (style-run splitting makes text diffs look wider); W10 scan over committed files.

### Step 11.1 — Repo view now line (Codex)
- Depends on: 10.2. N0–N4.
- Files: `crates/tui/src/{theme,timeline}.rs`, `crates/tui/tests/{theme,timeline}.rs`,
  `fixtures/expected/tui/repo-phase6.{txt,styles.txt}` (only the now column and the axis label row), new
  `fixtures/expected/tui/repo-now.{txt,styles.txt}`, `PROGRESS.md`
- Verify: tests and clippy clean; JSON keys unchanged; new timeline tests on fixture data at a fixed `--now`: fitted
  view → `┃` in `now` on every lane row of the last axis column, `▼` on the rule, label `now`; a bar reaching now keeps
  its glyph and colour in that cell; a link `╎` at that column becomes `┃`; a selected row keeps its background under
  `┃`; a trailing fold → `now` label still shown (11e); unfitted window with now inside → line at `axis.col(now)`;
  window entirely in the past → no `┃` anywhere; 79 columns → no line; NO_COLOR → `┃` and `▼` present, no colour;
  indexed mode → index 176; a `✓ done` label crossing the now column stays whole; now inside a fold → `┃` on the
  fold's last cell; trailing fold with a zero-width end segment → last cell; a near-end interior now → label shifted
  left, still whole; a short screen with lanes scrolled → line on visible lane rows only; `now` passes the theme
  contrast test. `repo-now` is a new snapshot of a fixture lane that reaches now; the `repo-phase6` change touches
  only N1–N3 cells (listed in PROGRESS).

### Step 11.2 — Step graph live box (Codex)
- Depends on: 11.1. L1–L6.
- Files: `crates/core/src/graph.rs` (the pure live-parts function and its unit tests), `crates/core/tests/**`,
  `crates/cli/src/tui.rs` (worker calls L1, fills `Refresh::graph_live`), `crates/cli/tests/**`,
  `crates/tui/src/{graph,app}.rs` (`GraphOptions` gains the live set), `crates/tui/tests/**` (graph tests,
  plus every exhaustive `Refresh` initializer, e.g. `started.rs`; amended 2026-11-10),
  `crates/tui/examples/home_html.rs` (a live variant for screenshots), new
  `fixtures/expected/tui/step-live.{txt,styles.txt}`, `PROGRESS.md`. `step-phase8` (graph-1.1, all parts done) must
  stay unchanged.
- Verify: tests and clippy clean; JSON keys unchanged (`graph --json` identical on every committed key). Core tests:
  Codex `Working` and last of its child → live; `Done`/`Stale`/unavailable → not; an uncompleted fresh turn in an
  old window followed by a resume of the same child → only the newest part can be live; Claude last part of its
  session + `Busy` + `to` within 5 min → live; same with `to` older than 5 min (an old step, parent busy elsewhere),
  with a live Codex part later in its chain, or with session not `Busy` → not; two parents in one step each live;
  A→B→A chains; work resumed after a commit → live. Worker tests: `Refresh::graph_live` follows a step switch and is
  dropped with a rejected stale report. TUI tests (120×40
  and 80×40): one live Codex part → heavy border in codex colour, `● now` badge in `now`, other parts' border/`●`/
  harness word in dim colours and their text unchanged; no live part → buffer identical to today's render of the same
  report; two live parts → both marked; live part beyond the last visible slot → `● now · N later ›` with N counted in
  parts across a same-harness slot gap, `‹ N earlier · ● now` before the first, both at once; 80 columns → list form
  `● now` on the live item with a long title (badge kept), `● now ↓` when scrolled away; 119 ↔ 120 columns resize;
  selection on a live part keeps both marks; NO_COLOR → live and selected each identifiable; grey (unlinked) boxes
  stay grey under L3. `step-live` is a new snapshot with one live Codex part.

### Step 11.3 — Real check, README images, owner confirm (Claude)
- Depends on: 11.2. Real renders (scratch only, W10) of the multi-link repo view and of a step graph through a full
  sandbox transition in `~/multi-link-sandbox/`: Claude plans (Claude part live) → `codex exec` runs (Codex live, plan
  dims) → Claude reviews (review live) → fix round via `resume` (fix live, old run not live) → idle (no live part,
  graph as today). Compared side by side with boards 11b, 11d, 11e. Re-shoot the repo and step images in `docs/img/` from fixtures. README: one line that
  magenta means now. Then stop and ask the owner to look at the real TUI and confirm the need.
- Files: `README.md`, `docs/design.md` (N0–N4, L1–L7 as "Phase 11 decisions"), `docs/img/**`,
  `docs/history/phase11-check.md` (the real check record, as phases 6/8/9; amended 2026-11-10), `PROGRESS.md`
- Verify: whole-phase Verify; the comparisons recorded in PROGRESS (what matches the board, what differs and why);
  the owner's answer recorded.

### Phase 12 — Settle ambiguous links with evidence (Release 1.9)
Closed 2026-11-10 (owner confirmed after Step 12.2).
Need (design need 1: see which Codex run came from which Claude session, and how sure that is): 9 real hand-offs
are `ambiguous` because two or more Codex runs in the same checkout started within the 60 s creation window. The
TUI says "2 possible runs" and links nothing, though in most of them the answer is plain from the data. Owner chose
this over the other backlog items on 2026-11-10. Phase 9's check explained the 9 (`docs/history/phase9-check.md`).
Measured 2026-11-10 on real data (`links` / `sessions --since all`, release build at 04b4233; counts only):
- 234 hand-offs: 124 heuristic, 53 exact, 48 unlinked, 9 ambiguous.
- **Calibration on ground truth.** 29 exact launch links (child id observed, not `resume`): the true child is among
  the 60 s candidates in 28; its gap is 0.45–3.18 s in 27 and 6.2 s in one. 4 of the 29 had other candidates
  (17.0–56.8 s); the nearest was the true child in 4 of 4. Small sample, stated as such.
- **Masked check** (hide each of the 29 observed ids, run K1–K3): 28 right, 0 wrong, 1 unlinked (the run outside the
  window). Only 4 of the 29 had rivals, so this says little near the K2 margins: they are provisional.
- **The 9.** Each has a nearest run at 0.49–1.76 s. In 7, every further candidate starts closer to a different
  hand-off (it is that hand-off's nearest run). In 1, the other runs start ≥ 23.8 s after. In 1 (0.91 s vs 7.88 s,
  the 7.88 s run claimed by nobody) the answer is not plain.

Decisions:
- **K0 Contract (a stated revision, not purely additive).** Link `evidence` gains `"nearest_run"`, allowed only on
  a `heuristic` link (like `resume_turn`). `exact` keeps its meaning: an observed child id; nothing here makes a
  link exact. `candidates` now means the runs left after K1 (survivors), sorted by gap: `heuristic` without
  evidence has 1, `heuristic` / `nearest_run` has 1 or more with `child` = `candidates[0]`, `ambiguous` has 2 or
  more, `unlinked` has none. Runs K1 removed are not listed (the schema doc says so); `docs/output-schema.md`
  records the revision.
- **K1 A run that is another hand-off's own nearest goes there.** Competitors are exactly the hand-offs that use
  the 60 s creation window today: not `exact`, not `dir_moved`, no `resume_id`, and not an id-less `resume --last`
  (R7 compares later turns, not creation, so its gaps cannot compete). Exact launches keep reserving their observed
  child (`claimed`, unchanged). Run r is removed from hand-off h when, for some other competitor h', r is h''s
  own choice (K2/K3 applied to h''s original list alone) and gap(h', r) < gap(h, r). Equal gaps, or h' choosing
  nothing or another run, → r stays. *(Amended in 12.0: was "h''s unique nearest"; see Review log.)*
  One pass over the original candidate lists, so hand-off order cannot matter. **An assumption, stated:** Codex
  creates a run within seconds of its launch (27 of 28 ground-truth gaps ≤ 3.2 s). It can be wrong: A launches in
  the background at 0 s and its run appears at 11 s, while B launched at 10 s failed to start one; K1 then gives
  A's run to B. Today both A and B would claim that run (two `heuristic` links to one child), so K1 removes a
  duplicate attribution rather than adding a new risk; the link still says `matched by time`, never confirmed.
- **K2 A clear nearest (provisional margins).** If two or more runs remain after K1, the nearest is chosen when its
  gap is ≤ 5 s and every other remaining run's gap is ≥ 10 s (inclusive, in ms). K1–K3 apply to launch hand-offs
  only; an id-less `resume --last` keeps R7 exactly (12.0 clarification). Why these: 27 of 28 true gaps are
  ≤ 3.2 s, and the 4 ground-truth rivals started ≥ 17 s after; the margins are chosen wider than that, not fitted to
  the 9. Known failure: a manual run at +1 s and a slow true child at +12 s picks the manual run. 12.2 re-runs the
  masked check; any wrong answer there stops the phase.
- **K3 Result.** After K1/K2: one chosen run → `heuristic`, `child` = it; `evidence: "nearest_run"` when the
  original list had more than one run (else `null`, as today). None left → `unlinked`. Otherwise `ambiguous`, as
  today. Every child change flows on as today's heuristic links do: overview reparents the run under its parent,
  and the step graph uses it for run windows, prompts and return edges. Words in the TUI: `matched by time ·
  nearest run` where the sub line says `matched by time` today. The graph `Edge` (handoff) gains `nearest_run:
  true`, omitted when false, so no existing key changes. *(Amended in 12.0: the edge's candidate count is the
  survivor count, so "nearest of N runs" could not be derived from it.)*
- **K4 Changes to today's answers are listed, not hidden.** Expected transitions on today's data (descriptive; the
  data grows, so these are not acceptance targets): 53 exact → unchanged; 48 unlinked → unchanged; 6 heuristic
  `resume_turn` → unchanged; 118 heuristic launch → 117 unchanged, 1 `unlinked` (its only run is a closer hand-off's
  nearest); 9 ambiguous → 8 `heuristic` / `nearest_run` (7 by K1, 1 by K2), 1 ambiguous. Totals 234 → exact 53,
  heuristic 131, unlinked 49, ambiguous 1. Step 12.0 lists every committed key value that changes.

Non-goals: making any of these `exact`; changing the 60 s window or R7's 10 s; the `cd`-then-`resume --last` case;
using session text or prompts to match; iterating K1 to a fixed point.

Whole-phase Verify: `cargo test --workspace` → all `ok`; `cargo clippy --workspace --all-targets -- -D warnings`
clean; every committed answer key equal except the values Step 12.0 lists; W10 scan over committed files.

### Step 12.0 — Rules, fixtures and answer keys (Claude)
- Depends on: 11.3. K0–K4 into `docs/design.md` ("Phase 12 decisions") and `nearest_run` into
  `docs/output-schema.md`. Synthetic fixtures (W10) in `fixtures/sessions-phase12/`, fixed `--now`, and
  Claude-written keys in `fixtures/expected/phase12/` with a `check.sh`, before any code: (a) two hand-offs 40 s apart
  in one checkout, each with a run 1 s after it (each gets its own run by K1); (b) one hand-off with runs at 1 s and
  30 s, nobody else (K2 → nearest); (c) runs at 1 s and 7 s (stays ambiguous); (d) runs at 6 s and 30 s (stays
  ambiguous: nearest over 5 s); (e) a hand-off whose only run started closer to another hand-off (→ `unlinked`);
  (f1) two hand-offs at the same instant, one run 1 s after (kept by both: both `heuristic` to the same child, as
  today); (f2) the same with two runs at 1 s and 30 s (both pick the 1 s run by K2); (g) an exact launch beside a
  heuristic one (claimed run never a candidate); (h) an id-less `resume --last` and an option-first explicit-id
  resume beside launches (both unchanged); (i) a competitor that stays ambiguous itself (its rival runs are not its
  unique nearest, so nothing is removed elsewhere); (j) K2 boundaries at 4999/5000/5001 ms and 9999/10000/10001 ms;
  (k) a `dir_moved` hand-off (no candidates, never a competitor). Keys: `links.json`, plus `overview.json` (a run
  reparented by K1) and one `graph-*.json` (its run window and return edge), all with one fixed `--now`; a
  `crates/cli/tests/phase12.rs` compares them in `cargo test`. Existing keys that change are listed value by value.
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase12/**`, `fixtures/expected/phase12/**`,
  `crates/cli/tests/phase12.rs`, `fixtures/expected/**` (only the listed values), `crates/core/tests/keys-before-phase6.json`
  (the same listed value; amended in 12.0), `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` except `phase12` tests and tests comparing changed keys, listed by
  name in PROGRESS (all pass by 12.1); `fixtures/expected/phase12/check.sh` runs (`cargo run`, fixed `--now`, `jq -S`
  comparison) and fails only on the new cases; W10 scan: `git grep -n -E '/Users/|jarednarvaez' -- fixtures docs`
  finds nothing new.

### Step 12.1 — K1–K3 in the link resolver (Codex)
- Depends on: 12.0. K0–K3.
- Files: `crates/model/src/lib.rs` (`LinkEvidence::NearestRun`), `crates/core/src/link.rs` and its unit tests,
  `crates/core/src/graph.rs` (`Edge` `nearest_run`, amended in 12.0), `crates/core/tests/**`, `crates/model/tests/**`
  (Edge constructors; amended in 12.1),
  `crates/tui/src/{view,timeline,graph}.rs` (the `nearest run` words only),
  `crates/tui/tests/**`, `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests and clippy clean (`phase12` tests compare every Phase 12 key); `fixtures/expected/phase12/check.sh`
  all `ok`; `fixtures/expected/phase9/check.sh 6` 47/47; `git diff 04b4233 -- fixtures/expected` shows only 12.0's
  keys; unit tests: K1 (strictly smaller gap and the other's own choice only, ties kept, result independent of hand-off
  order, other checkouts ignored), K2 (boundaries as written), K3 (evidence only with more than one original
  candidate), exact and R7 links unchanged; the longer words survive the lane's truncation at 120 and 80 columns.
  Real run in scratch, counts only: transitions against K4's table.

### Step 12.2 — Real check, README, owner confirm (Claude)
- Depends on: 12.1. Real counts before/after by K1/K2, each of the 9 described by gaps only (W10), and the one
  heuristic → unlinked case. Re-run the masked check on every exact launch link with the built resolver (scratch
  harness); any wrong answer stops the phase for the owner. README: the "Ambiguous links" limitation rewritten (what still stays ambiguous and why).
  Then stop and ask the owner to look at the repo view's links and confirm the need.
- Files: `docs/history/phase12-check.md`, `README.md`, `PROGRESS.md`
- Verify: whole-phase Verify; real counts match K4 or each difference is explained; the owner's answer recorded.

### Phase 13 — Known folders and a key that is never lost (Release 1.10)
Closed 2026-11-10 (owner confirmed after Step 13.3).
Need (design need 1: see which Codex run came from which Claude session; and the TUI must answer every key). Three
backlog items, chosen together by the owner on 2026-11-10. Measured 2026-11-10 on real data (release build at
8d2cc22; scratch, counts only; tool calls read from `assistant` records only, since `api-request-blob` copies can
differ):
- **`cd` before the launch.** 35 hand-offs run `cd <dir>` before `codex exec` and are `unlinked` by the `dir_moved`
  rule: 33 `exec`, 2 `resume --last`. In 31 the target is a literal path (no `$`, no `~`); each of the 29 literal
  `exec` ones has exactly one Codex run whose `cwd` is the resolved target, starting 0–60 s after the hand-off.
  Targets: 9 the session's own folder, 2 inside it, 22 elsewhere (before excluding the 4 non-literal).
- **Option-first explicit id.** `codex exec resume -c k=v <id> "…"` is read as a plain `exec` (found in 12.0, fixture
  case h); the id grammar requires the id right after `resume`.
- **Lost key on resize.** `tools/resize-key-check.py` (new, synthetic fixture) blocks the TUI in a write, resizes,
  and sends `q` with one more resize: 5 of 5 rounds FAIL at 8d2cc22 (the key waits for a second key). Cause
  (Phase 3): crossterm 0.28.1's mio source returns `Resize` when SIGWINCH and tty readiness arrive in one wake and
  drops the edge-triggered tty readiness. Its `use-dev-tty` source polls with `poll(2)` (level-triggered) and reads
  the tty before the resize pipe. A throwaway build with that feature passed 5 of 5 (reverted; not committed).

Decisions:
- **C1 A literal `cd` names the launch folder.** A `cd` segment before the launch, in the same command, moves the
  known folder when all of these hold, else the folder is unknown (`dir_moved`, as today):
  - its one argument is literal: after quote removal only `A–Z a–z 0–9 . _ / + @ % : , = -` and spaces, not
    starting with `-`, and absolute or starting `./` / `../` (or exactly `.` / `..`). Plain names (`cd sub`) stay
    unknown because `CDPATH` can redirect them; `$`, `~`, backticks, globs and braces are not literal.
  - it is a bare `cd` (no wrapper such as `env`/`nohup`/`timeout` before it, which would run it in a child).
  - the operator before it is the start, `;`, a newline, `&&` or `(`; the operator after it is `&&`, `;` or a
    newline (`||`, `|`, `&` → unknown).
  - between it and the launch there is no builtin that can change the shell's folder (`cd` that is not itself C1,
    `pushd`, `popd`, `eval`, `source`, `.`, `exec`, `builtin`, `command`), and no `)` closing a group that was open
    at the `cd`. Groups opened and closed after it (`( … )`, `$( … )`) do not matter.
  Absolute → that path; relative → joined to the folder so far (start: the record's `cwd`); lexical normalisation
  only (`.`, `..`, repeated and trailing `/`); no file-system access, no symlinks. A launch `-C` / `--cd` other than
  `.` / `$PWD` still moves (U1). Why: external commands and `$( … )` run in child processes and cannot change the
  shell's folder; only the listed builtins can. **Assumption, stated:** after `;` the `cd` is assumed to have
  succeeded; if it failed, the run is in the old folder and the resolved folder usually has no run (→ `unlinked`).
  Measured: these rules keep all 31 literal real cases (29 `exec` with exactly one run, 2 `resume --last`).
- **C2 Matching uses the launch folder.** `Invocation` gains the resolved folder; link `checkout` keeps the session's
  folder (where Claude was), and Link gains `launch_dir` (string, only when C1 resolved a folder different from
  `checkout`; omitted otherwise, so no existing key changes). Creation candidates (60 s), K1's competitor grouping
  (today keyed by `checkout`, `link.rs` K1 map) and R7's later-turn search all use `launch_dir` when present. Exact evidence and the `claimed`
  rule are unchanged. Redirect rules are unchanged (a relative redirect after a `cd` still gives no evidence).
- **C3 Option-first explicit id.** After `resume` (in `codex exec [opts] resume` and `codex resume`), read options
  before the first positional word: a value option from the existing table takes the next word; `--name=value`
  takes none; a known flag (`--last`, `--json`, `--skip-git-repo-check`, `--full-auto`,
  `--dangerously-bypass-approvals-and-sandbox`, `--ephemeral`, `--all`, `--oss`) takes none. `--last` anywhere among
  them → id-less (R7, unchanged). Any unknown option, `--`, `-` or a redirect before the first positional → no id
  (today's `exec`), because the option might take the uuid as its value. Otherwise a uuid-shaped first positional is
  the resume id (`resume_arg`, exact). The existing `resume <uuid> …` form is unchanged (out of scope).
- **D1 Read keys with crossterm's `use-dev-tty` source.** Workspace `crossterm = { version = "0.28.1", features =
  ["use-dev-tty"] }` (adds the `filedescriptor` crate). No TUI code change. Why: the upstream fix is not released
  for 0.28; a vendored fork costs maintenance; the feature is crossterm's own and fixes the case in the check.

Non-goals: expanding `~` or variables; `pushd`; following symlinks; trusting relative redirects after `cd`; changing
K1–K3 or R7's window; upgrading ratatui or crossterm's major version.

Whole-phase Verify: `cargo test --workspace` → all `ok`; clippy `-D warnings` and `fmt --check` clean; committed keys
equal except 13.0's list; `python3 -I tools/resize-key-check.py target/release/multi-link 5` → 5 of 5 `pass`; W10 scan.

### Step 13.0 — Rules, fixtures, keys and the resize check (Claude)
- Depends on: 12.2. C1–C3 and D1 into `docs/design.md` ("Phase 13 decisions") and `docs/output-schema.md` (Link
  `launch_dir`, Heuristic, Invocation forms). Synthetic fixtures (W10) in `fixtures/sessions-phase13/`, fixed `--now`,
  keys in `fixtures/expected/phase13/` (`links.json`, `check.sh`) and `crates/cli/tests/phase13.rs`, before code:
  (a) `cd /abs && codex exec` to another folder with one run there (→ `heuristic`, `launch_dir`); (b) `cd ./sub && …`
  (resolved under the record's cwd); (c) `cd ../x/./y/ && …` (normalised); (d) two `cd` segments chained, and
  `cd /x; export A=1; codex exec`; (e) `cd $HOME/x`, `cd ~/x`, `cd -`, `cd sub`, `pushd /x` (unknown, `unlinked` as
  today); (f) `(cd /x); codex exec` (closed group → unknown) beside `(cd /x && codex exec …)` and
  `cd /x && S=$(date +%s) && codex exec` (resolved); (f2) `cd /x || codex exec`, `cd /x | codex exec`,
  `cd /x & codex exec`, `false || cd /x && codex exec`, `cd /x && eval true && codex exec`, `env cd /x && codex
  exec`, `cd /repo/{a,b} && …` (all unknown), each with a tempting run in the named folder; (g) `cd /x && codex exec
  -C /y` (moves, unknown) and `cd /x && codex exec -C "$PWD"` (resolved); (h) `cd /x && codex exec resume --last`
  with a later turn in x's run (→ `heuristic` / `resume_turn`, `launch_dir`); (i) two hand-offs from different
  session folders whose launch folders are the same, unequal gaps, in both invocation orders (K1 groups by launch
  folder); (j) option-first `codex exec resume -c k=v <id>`, `codex exec -s x resume --json <id> "p"`, `codex resume
  --oss <id>` (→ `exact` / `resume_arg`); `codex exec resume -c k=v --last <id>` (R7); `codex exec resume --unknown
  <id>` and `codex exec resume -- <id>` (stay `exec`). Phase 12 case (h)'s
  option-first resume becomes `exact` / `resume_arg`: listed. `tools/resize-key-check.py` committed (5/5 FAIL today).
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase13/**`, `fixtures/expected/phase13/**`,
  `crates/cli/tests/phase13.rs`, `fixtures/expected/phase12/links.json` (the listed value), `tools/resize-key-check.py`,
  `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` except the `phase13` tests and `phase12_links_match_answer_key` (listed);
  `fixtures/expected/phase13/check.sh` fails only on the new cases; the resize check 5 of 5 FAIL at 8d2cc22 (recorded);
  W10 scan of the new files finds nothing.

### Step 13.1 — Launch folder and option-first id in the resolver (Codex)
- Depends on: 13.0. C1–C3.
- Files: `crates/claude/src/invocation.rs` and `crates/claude/tests/**`, `crates/model/src/lib.rs` (Link
  `launch_dir`), `crates/model/tests/**`, `crates/core/src/link.rs` (with its unit tests,
  which build `Invocation`), `crates/core/src/overview.rs` (test helper building `Link`), `crates/core/tests/**`, `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests, clippy, fmt clean; `fixtures/expected/phase13/check.sh` and `phase12/check.sh` all `ok`
  (`phase13` includes every C1 negative form with a tempting run);
  `fixtures/expected/phase9/check.sh 6` 47/47; `git diff 8d2cc22 -- fixtures/expected` = 13.0's keys only; unit tests
  for C1 (each literal form, each unknown form, closed group, normalisation) and C3 (option-first id, `--last` wins,
  non-uuid stays `exec`); existing recognition tests changed only where C1 resolves a folder, each named in PROGRESS.

### Step 13.2 — Keys read with `use-dev-tty` (Codex)
- Depends on: 13.0 (the check). D1.
- Files: `Cargo.toml`, `Cargo.lock`, `PROGRESS.md`
- Verify: tests, clippy, fmt clean; every TUI snapshot unchanged; `cargo build --release -p multi-link` then
  `python3 -I tools/resize-key-check.py target/release/multi-link 5` → 5 of 5 `pass`.

### Step 13.3 — Real check, README, owner confirm (Claude)
- Depends on: 13.1, 13.2. Real counts before/after (the 35 `cd` hand-offs by outcome, option-first resumes found), a
  masked check of `cd` links where an id was observed (if any), the resize check on the release build and a real TUI
  smoke run (PTY harness, scratch). README: remove the lost-key limitation, describe `cd` handling and its limits.
- Files: `docs/history/phase13-check.md`, `README.md`, `PROGRESS.md`
- Verify: whole-phase Verify; real counts explained; the owner's answer recorded.

### Phase 14 — Live grid: what is each agent doing now? (Release 1.11)
Closed 2026-11-11 (owner confirmed after Step 14.4; the cold first pass misses the 2 s NFR, disclosed in
`docs/history/phase14-check.md`).
Need (owner, 2026-11-10): "see what each agent is doing right now (its last few actions, its state, how long it has
been at it) without switching terminal tabs." Design needs 1, 2 and 5; FR12, screen 5. Home answers "which repo needs
me"; the repo view and step graph answer "what happened". Neither shows, for every live session at once, what it is
doing. Board 14 (canvas R5Bh9iX6bsn3jSu8F8D58C, boards 14a–14b) was approved by the owner on 2026-11-10. 14a is real
data (8 Nov 2:19pm, read by a scratch script, not multi-link's code); 14b is made up, to show waiting and stale cards.
Owner choices (2026-11-10): its own screen; cards only for working, waiting or stale sessions. How it opens was left
to Claude: `l` plus `tui --live` (the other options, a size-based default or a remembered screen, hide a rule or need
saved state). Builds on the 2026-11-08 proposal (`.claude/handoff/proposal-live-grid-and-pane-jump.md`, L0–L9),
revised by board 14: rows pair a Claude card with its live Codex card, and each card shows its last 3 notable calls.
Comparables (board 14 notes): agtrace (hand-off feed), c9watch (needs-you first), Herdr's sidebar (one state per agent),
k9s (enter drills in, esc back, refresh in place); htop's flaw (cursor jumps on re-sort) avoided.

Decisions:
- **L0 A report, then a screen.** New `multi_link_core::live` builds a `LiveReport` (model crate) from the same
  sessions, links and overview pass the TUI already runs, plus G5 calls for card sessions only. `multi-link live
  [--root] [--now] [--since] [--json]` prints it; plain text is a list (one line per card, then the feed). No existing
  JSON key changes. The TUI only draws the report (as T2 for home). Why: answer-keyed like every other view, and the
  desktop app (FR15) can reuse it.
- **L1 Which cards.** Every non-imported session, top-level or child, whose state is `waiting`, `busy` or `stale`
  (home's `working now` is `busy`, both harnesses), taken from the same sessions pass the TUI runs, so its window rules
  apply (a stale Codex run last active before the window is history, not a card; stated). All other sessions with
  activity in the window are counted on one
  line: `N idle sessions (repo · repo) · home shows them` (distinct repo names, sorted, cut with `…` to the width).
  No cards and nothing idle: `nothing working right now` plus, if any, `· last hand-off T`.
- **L2 Groups, rows and moving.** A Codex card's parent is the Claude session of its latest incoming non-ambiguous
  link by `at` (ties: the later one in the links report); no `started_by` fallback (core sets it for Claude only); the
  parent may be in another repo. A group is a Claude card plus the live Codex cards whose parent it is (by link `at`,
  ties by full id), or a lone card (a Codex card whose parent is not a card or is unknown; a Claude card with no live
  child). Groups are ordered by their head: waiting first (oldest wait start), then busy (oldest last-burst start),
  then stale (oldest stale start), ties by full id; wait/stale start = `state_since`, else `last_activity` (Codex busy
  and stale never have `state_since`). The flattened card order is group order, head then children. Wide layout: the
  head on the left (x 1, 56 wide), its first child on the right (x 61, 58 wide) joined by `──▸` on the card's 5th row;
  each further child takes the next row, right side, left blank, joined by `└──▸` from x 57; a lone Codex card sits on
  the left. **The selection is kept by full session id** across refreshes; if that session leaves, it goes to the same
  flattened index (clamped to the last). `↑↓` move to the previous / next group's head; `←→` move along the flattened
  order within the group. Narrow layout (L7): `↑↓` and `←→` both move along the flattened order.
- **L3 Card (10 rows).** Border in the harness colour; title in the top border: state glyph (`●` busy, `◆` waiting,
  `○` stale), harness word bold, `· <repo>`, `· step <id>` when the session has a latest tagged hand-off step
  (Claude: its own latest tagged hand-off; Codex: the `codex_steps` rule, moved to core in 14.1). Inner rows:
  (1) `“last_asked”` (P1/P5), both harnesses (G3 part kinds need chain position the grid does not compute); (2) W5
  phrase: `working now · for N min` from the last burst's start (`for over <period>` when that burst starts at the
  window start, i.e. was clipped; `working now` with no burst), `waiting on you · since T (N min)`, `stale · no activity
  since T (N min)` with L2's wait/stale start; (3) G6 counts for the whole session
  (`N reads · N edits · N runs`, zeros left out, hand-offs not counted); (4) `┄` rule; (5–7) the last 3 notable calls,
  from a shared summary extracted from `graph::tally` that keeps each label's latest `at` and `ok` (graph JSON
  unchanged); every recognised hand-off is notable as `▸ codex exec`, plus ` · step X` when tagged (no chain words);
  newest last, each `T  label` with G6 marks; empty rows when fewer; (8) the link line: Claude with a live child →
  `waiting on codex <id8> · N min` (since that link's `at`); else its latest hand-off in the window, with L4's outcome
  → `codex <id8> done T` / `N possible runs` / `no run found` / `codex <id8>` (outcome unknown); else blank. Codex → `└ from claude <id8> · confirmed link|matched by time`, or `not linked to any claude session`.
  Bottom border: `<place> · <id8>` (place as the repo view: `main`, `<name> worktree`). Text is cut at the card's inner
  width with `…`. Why: answers the need in one glance; fixed labels cannot leak commands (G6).
- **L4 Feed.** `HAND-OFFS newest first · all repos`, then up to 4 rows: hand-offs whose `at` is in the window, newest
  first, all repos, ambiguous included. Row: `T  <repo, 14 wide>  claude handed step X to codex` (`work` when
  untagged; `resumed codex for` instead of `handed … to codex` for a resume form), W8 confidence words at x 75
  (`confirmed link`, `matched by time`, `N possible runs`), outcome at x 93 from the child's turns (G4): `codex running`
  when the child is busy and this is its latest incoming link; `codex done T` when a turn starting at or after `at`
  completed (T = that completion; the first such turn); blank otherwise (unlinked, ambiguous, no rollout, or a later
  link superseded it while no turn completed). No hand-offs:
  `no hand-offs in the last <period>`.
- **L5 Header and footer.** Row 0: `multi-link › live  what every agent is doing now`, right: `◆ N waiting · ● N
  working now · ○ N stale   T` (a zero count drawn grey, glyph kept). Bottom: `selected` line (harness, id8, repo and
  place, started, `active about N min in K stretches`), `asked` line, legend (`● working ◆ waiting on you ○ stale │
  confirmed link ╎ matched by time ✓ exit 0 ✗ exit non-zero`), keys row and `times UTC-8`, as board 14a.
- **L6 Keys.** `l` opens the grid from home and the repo view (their footers gain `l live`); `multi-link tui --live`
  starts on it. `esc` returns to the screen that opened it (`--live`: home). `enter` opens the selected card's repo
  view; `s` its step graph (the card's step, G9 rules); `o`/`f` as FR18; `q` quits. Refresh every pass, in place.
- **L7 Sizes.** Width ≥ 120: board 14a. Width < 120: one column; a Codex card sits under its parent, indented 4,
  joined by `└▸`; cards take the full width minus the indent. Narrower still: the same one-column form, text cut
  with `…` (no other screen has a too-small message today, so none is added). Rows: the feed drops to 2 rows below 40
  rows and to none below 32; cards that do not fit leave one line `↓ N more` and the view scrolls to keep the
  selection visible; when not even one card fits, the selected card is drawn clipped at the bottom edge and the
  `↓ N more` line wins the last row. All cutting is by display width (wide and combining characters), never bytes.
- **L8 Colour.** Existing theme roles only: harness colours for borders and words, `needs_you` for `◆` and the
  waiting border, the dim harness colour for stale borders, `busy_card` / `codex_box` / `waiting_card` backgrounds,
  heavy border plus `selected` background for the selection, `done`/`warning` for `✓`/`✗`. NO_COLOR keeps every glyph
  and word. No new colour.
- **L9 Speed.** The live report is built only while the grid is open (`Refresh` gains `live: Option<LiveReport>`, as
  `graph`). Calls are read only for card sessions and cached in the CLI worker per session, keyed by its dependency
  set: (path, length, mtime, inode) of the main transcript and of every subagent file the scanner lists for it (as
  T1), so an added, removed, grown or replaced file re-reads that session and nothing else; clock-only state changes
  re-read nothing. The whole refresh with the grid open stays within the 2 s NFR on real `~` (measured in 14.4).
- **L10 Privacy.** Fixtures synthetic (W10); real renders stay in scratch; README images from fixtures only.

Non-goals: a terminal preview or sending keys (control is a design non-goal); state-change history in the feed (needs
saved state); idle sessions as cards; a per-repo grid; the tmux / Herdr pane jump (backlog); changing home, the repo
view or the step graph beyond the `l` key and its footer word; a new colour.

Whole-phase Verify: `cargo test --workspace` → all `ok`; clippy `-D warnings` and `fmt --check` clean; committed keys
equal except 14.0's list (home/repo footers); `multi-link live --root fixtures/sessions-phase14 --now <t> --json`
equals `fixtures/expected/phase14/live.json`; the fixture render equals the 14.0 goldens cell for cell (120×40, 100×40,
120×30, 60×20); `fixtures/expected/phase9/check.sh 6`, `phase12/check.sh`, `phase13/check.sh`, `phase14/check.sh` all
`ok`; W10 scan.

### Step 14.0 — Rules, fixtures, keys and goldens (Claude)
- Depends on: 13.3. L0–L10 into `docs/design.md` ("Phase 14 decisions", screen 5 row moves from Backlog) and
  `docs/output-schema.md` (`live` report). Synthetic fixture root `fixtures/sessions-phase14/` with a fixed `--now`,
  shaped like boards 14a + 14b: two Claude sessions each with a live, linked Codex child (one confirmed, one matched by
  time), one waiting Claude with a finished child, one stale Codex with no parent, one Claude with two live children,
  two idle sessions in two repos, one imported Codex (hidden), one ambiguous hand-off in the feed, and calls that
  exercise G6 merge and marks (a repeat label, `✗`, a label-less run). Keys: `fixtures/expected/phase14/live.json`,
  `check.sh`, and hand-drawn goldens `fixtures/expected/tui/live-phase14{,-100,-short}.{txt,styles.txt}` checked
  region by region against board 14a, plus `live-phase14-tiny` (60×20). Extra cases (critique): a Codex child with
  two incoming links (latest wins) and two at the same `at`; a parent in another repo; a Claude card with three live
  children; a busy burst that crosses the window start (`for over 2h`); a resumed child whose earlier hand-off must not
  say `running`; a hand-off with no rollout; a label repeated with a changed `ok`; a wide-character prompt.
  Home and repo footer goldens are not touched here (14.3 changes them with the code).
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase14/**`, `fixtures/expected/phase14/**`,
  `fixtures/expected/tui/live-phase14*`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` (nothing reads the new files yet); `fixtures/expected/phase14/check.sh`
  fails only because `multi-link live` does not exist yet; W10 scan of the new files finds nothing.

### Step 14.1 — `core::live` and `multi-link live` (Codex)
- Depends on: 14.0. L0–L5 data (cards, groups, order, feed, counts, idle line); calls via the existing G5 readers;
  the G6 summary extracted from `graph::tally` with each label's latest `at` (graph JSON unchanged); the
  `codex_steps` / `started_steps` rules moved from `crates/cli/src/tui.rs` into core with their tests and tie rules,
  the CLI calling the core versions.
- Files: `crates/model/src/lib.rs` (LiveReport), `crates/model/tests/**`, `crates/core/src/live.rs` (new),
  `crates/core/src/lib.rs`, `crates/core/src/graph.rs` (the shared summary), `crates/core/tests/**`,
  `crates/cli/src/main.rs`, `crates/cli/src/tui.rs` (use the moved step maps only), `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests, clippy, fmt clean; `fixtures/expected/phase14/check.sh` → `live.json` equal;
  `fixtures/expected/phase9/check.sh 6` 47/47, `phase12/check.sh` and `phase13/check.sh` all `ok`; `multi-link graph`
  output for the phase 8 fixture unchanged; unit tests for L1 (each state, imported hidden, stale outside the window),
  L2 (parent precedence and ties, cross-repo parent, three children, lone cards, order keys incl. Codex fallbacks),
  L3 phrases and link lines, L4 outcomes (resumed child, no rollout); `git diff 67cdabd -- fixtures/expected`
  = 14.0's keys only.

### Step 14.2 — TUI render to board 14 (Codex)
- Depends on: 14.1. L3–L5, L7, L8 drawing; pure render from `LiveReport` plus a selection and scroll.
- Files: `crates/tui/src/live.rs` (new), `crates/tui/src/lib.rs`, `crates/tui/src/theme.rs` (only if a role needs a
  helper; no new colour), `crates/tui/tests/**`, `crates/tui/examples/home_html.rs` (live variant for README images),
  `PROGRESS.md`
- Verify: tests, clippy, fmt clean; the fixture render equals `live-phase14.txt`/`.styles.txt` cell for cell at
  120×40, `-100` at 100×40, `-short` at 120×30, `-tiny` at 60×20; a wide-character prompt is cut by display width;
  NO_COLOR render keeps every glyph; every existing snapshot unchanged (home/repo footers change only in 14.3).

### Step 14.3 — Wiring: `l`, `--live`, keys, refresh, call cache (Codex)
- Depends on: 14.2. L6, L9.
- Files: `crates/tui/src/app.rs`, `crates/cli/src/tui.rs`, `crates/cli/src/main.rs` (`--live`), `crates/tui/src/home.rs`
  and `crates/tui/src/timeline.rs` (footer word only), the home/repo goldens under `fixtures/expected/tui/` whose footer
  gains `l live` (each listed in PROGRESS), `crates/tui/tests/**`, `crates/cli/tests/**`, `crates/core/src/live.rs` and
  `crates/core/src/scanner.rs` (the call cache, amendment below), `crates/core/tests/**`, `PROGRESS.md`
- Amendment (2026-11-10, Codex stopped on scope): the CLI has no reader crates and `Scanner::claude_transcripts` is
  core-private, so the L9 call cache lives in the `Scanner` the CLI worker owns (one per worker, as every other
  cache): `Scanner::live` keeps per-session calls (and Codex turns) keyed by the L9 dependency set and re-reads only
  sessions whose set changed; a test-only counter of reads proves it. No new public reader API, no Cargo change.
- Verify: tests, clippy, fmt clean; app tests: `l` from home and repo view, `esc` back to each, `--live` start and
  `esc` → home, `enter`/`s`/`o` on a card, `↑↓←→` across a two-child row; the selection kept by id across a refresh
  that adds a card above it, and moved to the same flattened index when its session leaves (either column); moving
  in the narrow layout and after a resize; the call cache re-reads a session when its main file or a subagent file
  grows, is added, removed or replaced (inode), and nothing on a clock-only refresh (tests); the changed home/repo
  goldens differ from 67cdabd only in the footer row (diff shown in PROGRESS).

### Step 14.4 — Real check, README, owner confirm (Claude)
- Depends on: 14.3. On real `~` (release build): refresh time with the grid open, cold (first pass) and warm (median
  of 10 passes), and one pass after a card's transcript grows; each ≤ 2 s;
  card counts by state and a PTY smoke run (open with `l`, move, `esc`, `--live`, resize, `q`), scratch only.
  README: the live grid section, its keys, an image from the fixture render, limits (fixed labels hide plain
  reads; Codex part kinds only for tagged hand-offs). `docs/history/phase14-check.md` with counts only.
- Files: `docs/history/phase14-check.md`, `README.md`, `docs/img/**`, `PROGRESS.md`
- Verify: whole-phase Verify; real counts and timing recorded; the owner's answer recorded.

### Phase 15 — A fast first load with a school of fish (Release 1.12)
Need (owner, 2026-11-11): "when I open multi-link it should be ready fast, and while it loads it should be fun to
look at." Design NFR "Speed": every refresh ≤ 2 s. Today the cold first pass takes 8.8–9.4 s (`docs/history/phase14-check.md`;
re-measured 2026-11-11: `multi-link overview --json` real 8.79 s, user 7.10 s, sys 0.77 s) while reading every file
with `cat` takes 0.38 s, so the wait is CPU, not disk. A 7 s `sample` of that run: 87 % in `Scanner::read_claude`,
most of it `multi_link_claude::parse_file`, about 12 % inside `read_claude` itself (cache-value clones). The machine
has 14 cores and parsing runs on one. The screen during the wait is one footer line, `loading sessions… · q quit`.
Board 15 (claude.ai artifact 7i51gqe1AbVGFurwnkfjqM, source `docs/boards/board15-loading.html`) went through three
rounds; the owner picked **E · School** on 2026-11-11 ("lets just go for E, school for now"): round 1 was judged too
colourful, so it uses only Claude orange and Codex blue on the dark ground. Comparables (board notes): the owner's
reference post of ASCII sea animals (dense glyph clusters, sparse trails), demoscene plasma (too loud, rejected in
round 1), `cargo`'s plain progress line (honest counts, no art).
The tmux / Herdr jump was dropped from this phase (owner, 2026-11-11): neither is installed here and the owner's
sessions run in the Claude and Codex desktop apps, so it would have no real user and no real-data check; it stays in
the backlog as an optional feature that never asks a user to install anything.

Decisions:
- **F1 Parse in parallel, same results.** At the start of `Scanner::read` (both harnesses at once), list every
  Claude transcript and subagent file, every Claude desktop-app record (15.1 amendment) and every Codex rollout with
  its stamp, take the cache misses, and parse them on
  `std::thread::available_parallelism()` scoped threads (`std::thread::scope`, no new crate). Each result is stored
  with the stamp taken **before** its parse. The existing serial loops then run as today through `Cache::read`, which
  already re-parses when the stamp no longer matches (a file appended or replaced in between) — so ordering, sorting,
  skips and error handling are unchanged. A parse that fails in the parallel pass is not cached and its partial
  diagnostics are dropped; the serial loop re-parses it and is the only place any diagnostic is reported, so each
  appears exactly once and a failed parse never revives an old value (the cache entry is removed first, as today).
  A file deleted between listing and parsing is skipped by the parallel pass and handled by the serial loop as today.
  Why: the hot spot is parallel per file; keeping the serial loop as the only place that assembles results means no
  output can change order, which the committed answer keys (fixed clock and probe) prove.
- **F2 Clones only if they still cost.** After F1, 15.1 measures the serial remainder of a cold pass (and the warm
  pass). If cache-hit clones in `read_claude` / `read_codex` still take over 0.3 s cold or over 50 ms warm, the cache
  holds values behind `Arc` and assembly clones only the fields it moves out (transcript, invocations, skips), borrowing
  the rest; otherwise nothing changes. Only inside `crates/core/src/scanner.rs`; no public type changes. Why: the
  12 % clone share was measured single-threaded; whether it matters after F1 is a measurement, not a guess.
- **F3 Budgets and the fallback.** On real `~`, release build, median of 3 fresh processes: (a) cold `multi-link
  overview --json` ≤ 2.0 s wall; (b) the TUI worker's first report — `refresh_with_live` as the worker runs it,
  including the all-time pass, once without and once with `--live` — ≤ 2.0 s; (c) first home frame
  = max(first report, 1.0 s) + 0.25 s fade ≤ 2.25 s; (d) warm refresh median of 10 passes ≤ 2 s and no more than 20 %
  above 14.4's 191–212 ms. A scratch harness (as `docs/history/phase14-check.md`) measures (b)–(d); the 15.0 baseline records
  (a) and (b) before any change. If 15.1 misses (a) or (b), Claude stops and plans a disk cache step (15.1a) instead
  of pushing on; a disk cache is not built otherwise (invalidation and format-version risk for no gain).
- **F4 Honest progress.** A thread-safe progress handle (atomics) created by the CLI worker and given to its
  `Scanner` with a setter that survives the root reset in `Scanner::read`; the worker sends a clone to the UI thread
  before its first pass. One generation covers the first load: `files_total` is published once, after F1 has listed
  both harnesses (so it never grows), `files_done` counts parsed misses and only rises, and the phase goes
  `listing → reading → linking → done` (done when the worker sends its first report, after the all-time pass). Zero
  misses goes straight to `linking`. Later passes never touch it. The counter on screen is these numbers, never a
  timer.
- **F5 The loading screen (board 15 E).** Timeline from start s: it shows until both the first report has arrived
  and s + 1.0 s, then fades (F8), then home. A first refresh **error** or a disconnected worker ends it at once (no
  fade) and shows the existing error footer. Any key except `q` skips it, consumed once: to the existing
  `loading sessions…` state if no report yet, else straight to home. `q` and Ctrl-C quit as everywhere (the CLI's
  existing terminal guard). No new timer: the CLI loop already draws every iteration with a 50 ms input poll, and a
  frame is drawn from the current clock. Layout at width W, height H (76×22 is the board): art rows `0..=H-8`, title
  `m u l t i · l i n k` on row H-7, a 30-cell bar (`━` done, `─` to do) on row H-5, the counter on row H-3
  (`reading transcripts  N / T`, `linking sessions…`, then `ready ✓  opening home`), `any key skips · q quits` on row
  H-2, all centred by display width. The art is board 15 E's `drawC(t)` (called directly — the board draws it at
  `t + 1`, so the board's paused frame is `drawC(4.0)`), with centre (W/2, 0.48 × art rows) and the board's x radii scaled
  by W/76 and y radii by (art rows)/15:
  96 fish in two schools (fish i: school i mod 2, phase i·2.399, radius 0.55 + ((7i) mod 10)/22, speed
  0.9 + ((3i) mod 7)/20); school 0 (Claude orange) circles an ellipse, school 1 (Codex blue) swims a figure-eight
  through it in the other direction; head `>`/`<` (`›`/`‹` when far), tail `=`/`-`, a `·` when near; brightness from
  depth; where fish of both schools meet one cell, a pale `*`; 46 drifting specks `.`/`·` in the dim harness
  colours. The art is a pure function of (time, width, height, theme) so frames are testable.
- **F6 Colour, quantised.** Existing theme roles only, so the board's continuous shades become steps: a fish with
  depth > 0.66 uses its school's role bold, 0.33–0.66 the role, < 0.33 the `_dim` role; tails one step dimmer; specks
  `_dim`; the meet `*` the normal text colour bold; title letters `m u l t i` `claude`, `l i n k` `codex`, `·` text;
  bar done cells: first half `claude`, second half `codex`, to-do cells `border`; counter text, hint dim text. No new
  colour. 256-colour terminals use the roles' existing 256 values; `NO_COLOR` keeps every glyph and drops every colour
  and the dim/bold modifiers.
- **F7 Sizes.** Checked in this order: below 30 × 6 (width < 30 or height < 6): the counter line only, cut with `…`.
  Width ≥ 60 and height ≥ 16: as F5. Otherwise (width 30–59 or height 6–15): no art and no title, the counter
  and hint lines centred. 0 rows or 0 columns: nothing drawn, no
  panic. Every size works at a non-zero origin. Counts are drawn in full (`0 / 0`, six-digit counts) and cut by
  display width, never bytes.
- **F8 Fade.** 250 ms by deadline (not a frame count): the art switches to `_dim` roles, then to dim text, then home.
  None under `NO_COLOR`, after a skip, or after an error. Why: the board's hand-over without a slow transition.

Non-goals: the tmux / Herdr pane jump (backlog); a disk cache unless F3 fails; the Echo (dolphins), Bloom or Manta
art (kept on the board for later); animation after the first load; sound; a new colour; changing any report or JSON.

Whole-phase Verify: `cargo test --workspace` → all `ok`; clippy `-D warnings` and `fmt --check` clean; every
committed key unchanged (`git diff <15.0 commit> -- fixtures/expected` shows 15.0's loading goldens only);
`fixtures/expected/phase9/check.sh 6`, `phase12/check.sh`, `phase13/check.sh`, `phase14/check.sh` all `ok`;
real cold overview ≤ 2.0 s (F3); loading goldens equal cell for cell; W10 scan.

### Step 15.0 — Rules, loading goldens, timing baseline (Claude)
- Depends on: 14.4. F1–F8 into `docs/design.md` ("Phase 15 decisions"; the NFR row records the baseline). Commit the
  approved board source `docs/boards/board15-loading.html`. A scratch timing script (release build, 3 fresh
  processes of `multi-link overview --json` on real `~`, wall/user/sys) recorded as the baseline in PROGRESS.
  Goldens for the loading screen at `drawC(4.0)` with counter `reading transcripts  612 / 871`, hand-checked
  against the board's paused frame: `fixtures/expected/tui/loading-{120x40,76x22,60x16,59x16,50x12,29x6,28x5}.{txt,styles.txt}`
  (truecolor), `loading-76x22-256.styles.txt`, `loading-76x22-nocolor.{txt,styles.txt}`, `loading-76x22-ready`,
  `loading-76x22-linking`, `loading-76x22-zero` (`0 / 0`, phase reading) and `loading-76x22-fade1`.
- Files: `docs/design.md`, `docs/boards/board15-loading.html`, `fixtures/expected/tui/loading-*`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` (nothing reads the goldens yet); baseline (a) and (b) recorded
  (3 runs each); the 76×22 golden's art rows equal the board's `drawC(4.0)` glyphs (Claude's side-by-side screenshot
  in scratch, described in PROGRESS; the board's simulated counter is replaced by the fixture counter).

### Step 15.1 — Parallel cold parse, `Arc` cache values, progress handle (Codex)
- Depends on: 15.0. F1, F2, F4 (core side only).
- Files: `crates/core/src/scanner.rs`, `crates/core/src/lib.rs` (re-export the progress handle only),
  `crates/core/tests/**`, `PROGRESS.md`
- Verify: tests, clippy, fmt clean; all four `check.sh` scripts `ok` and every `fixtures/expected` key unchanged
  (the pre-change oracle, fixed clock and probe); new tests: 1 thread vs many give byte-identical `overview`,
  `sessions` and `links` JSON, diagnostics and parse stats (thread count set through a `#[doc(hidden)]`
  `Scanner::with_parse_threads(n)` the integration tests can reach, and a test that completes parses in reverse
  order); a malformed record and an unreadable file each reported exactly once, same text as before; a file appended,
  replaced or deleted between listing and the serial loop gives the same result as a serial pass of the new bytes;
  progress snapshots are monotonic through the whole worker first load, `files_total` never changes, zero misses goes
  straight to `linking`; the handle survives the first root reset; a warm pass parses nothing. F2's measurement
  recorded and its branch taken. Real `~` timing (F3 (a), (b) with and without `--live`, (d)), recorded next to the
  baseline. (a) or (b) over 2.0 s → stop (F3).

### Step 15.2 — TUI loading screen render (Codex)
- Depends on: 15.1. F5–F7 drawing as a pure render from (time, progress snapshot, size, theme).
- Files: `crates/tui/src/loading.rs` (new), `crates/tui/src/lib.rs`, `crates/tui/tests/**`, `crates/tui/examples/home_html.rs`
  (a loading variant for the README image), `PROGRESS.md`
- Verify: tests, clippy, fmt clean; renders equal every 15.0 golden cell for cell (truecolor, 256, NO_COLOR);
  a property test over 200 frames at 76×22 finds only the allowed glyphs and only F6's roles; NO_COLOR frames have the
  same glyphs as truecolor and no colour or modifier; bounded-buffer tests at 0×0, 1×1, 29/30 columns, 5/6 rows,
  59/60 × 15/16, a non-zero origin and a six-digit counter draw inside the area without panic; every existing
  snapshot unchanged.

### Step 15.3 — Wiring: show, skip, fade, progress (Codex)
- Depends on: 15.2. F4 (UI side), F5 timing and keys, F8.
- Files: `crates/tui/src/app.rs`, `crates/cli/src/tui.rs`, `crates/tui/tests/**`, `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests, clippy, fmt clean; app tests with an injected clock: report at 0.3 s → loading until 1.0 s, fade
  1.0–1.25 s, home at 1.25 s; report at 1.6 s → fade 1.6–1.85 s; a key at 0.2 s (consumed, not passed to home) →
  `loading sessions…` until the report, then home with no fade; a key after the report → home at once; a refresh
  error at 0.5 s → error footer at once; worker disconnected → same; NO_COLOR → no fade; progress shown is the
  handle's snapshot. CLI: the existing terminal guard tests still pass, and a test that `q` during loading returns
  without joining a blocked worker. Existing app tests unchanged.

### Step 15.4 — Real check, README, owner confirm (Claude)
- Depends on: 15.3. Release build on real `~`: F3 (a)–(d) (3 fresh runs; warm median of 10); a PTY smoke run
  (loading shows, the counter rises, skip, resize across 60×16 and 30×6, `q` and Ctrl-C during loading and during the
  fade restore the terminal; `--live` start).
  README: the loading screen with an image from the fixture render, the new cold time. `docs/history/phase15-check.md`.
- Files: `docs/history/phase15-check.md`, `README.md`, `docs/img/**`, `PROGRESS.md`
- Verify: whole-phase Verify; timings recorded; the owner's answer recorded.

### Phase 16 — A multi-link pane inside Claude Code (Release 1.13)
Need (owner, 2026-11-11): "while I work in Claude Code I want to see what's running in this repo, and the Codex runs
this session handed off, without switching to the TUI." Design FR16 (backlog: a Claude Code mod) and the bridge
decision "mod runs `multi-link` and reads JSON" (design § Solution design). Board 16 (claude.ai artifact
2ksgLic1phpGMUD9yojosg, source `docs/boards/board16-mod-pane.html`) offered A · Tree, B · Tree + step strip and
C · Repo view; the owner first picked a side pane over a strip above the prompt, then **C · Repo view** on 2026-11-11.
Comparables (board and design § comparables): repo-sessions (a mod with swimlanes; busy/idle only, Codex rows not tied
to the Claude session that started them), the TUI's own live grid (Phase 14; C is its one-repo cousin), Claude Code's
built-in tasks pane (one list, state as a glyph). What none does: nest a Codex run under the Claude session that
started it, with `exact` vs `likely` said out loud.
Measured 2026-11-11 (release `a97bd1a`, real `~`): a fresh `multi-link` process is a cold pass (1.16 s wall, all
cores), while a warm in-process refresh is 130–194 ms. So polling a fresh process every few seconds would cost a cold
pass each time; the pane needs one long-lived process per session.

Decisions:
- **G1 One CLI command shapes the pane, from the repo view's rules.** `multi-link pane --json --cwd <dir> --session
  <id>` prints exactly what the pane draws. Rows are the TUI repo view's (W6, W8), for the repo the cwd maps to
  (`RepoMode::map`; a cwd outside git is its own group, as today): top-level non-imported sessions with activity in
  the 2 h window; each Codex child nested under the Claude session of its latest placing link (the existing
  `parent_links` rule in `crates/core/src/live.rs`: latest `at`, then index), so a child appears once; a child whose
  parent is absent or in another repo stays top-level; an ambiguous or unlinked hand-off is never a child: it shows on
  the parent as `N possible runs` / `no codex run found` (W5, W8). Sections by state: `working` = busy; `waiting` =
  waiting or stale (stale marked); `recent` = every other row (idle, finished, unknown, Codex `turns_complete`), so
  every row has a section and no "ended at" time is invented (Codex "done" = its last turn completed, W5; Claude has no
  end time). Shape: `{ v: 1, repo, now, this: <id>, seen: bool, sections: [ { name, rows: [ { id, harness, label,
  step, state, phrase, is_this, children: [ { id, harness, state, phrase, match: "exact" | "likely" } ], handoffs:
  [ { step, outcome, candidates } ] } ] } ] }`; `label` and `phrase` are W3 and W5 (the same words the TUI shows);
  `match` is `exact` only for an exact link (project rule). `seen` = the session id is in the data; `this` sorts first
  in its section, and when `seen` is false the mod pins a placeholder row (G4). Built in `crates/cli` from the TUI's
  existing repo-view model (the CLI already depends on `multi-link-tui`); no core or tui type changes beyond making
  that model reachable. Passes: the same refresh the TUI worker runs (`refresh_with_live` in `crates/cli/src/tui.rs`:
  the 2 h pass, the all-time step pass, live), one shared `now`, so the pane and the TUI agree. Why: the rules already
  exist, are tested and were chosen with the owner; re-deriving them in a second place would let the two screens
  drift.
- **G2 A long-lived watcher, not polling.** `multi-link pane --watch --json …` keeps one `Scanner` warm and prints one
  G1 object per line (NDJSON) every 3 s, and only when the object minus `now` and every time phrase differs from the last
  one printed, or 30 s have passed (heartbeat), so the change test is not defeated by the clock. It prints its first line as soon as the first (cold) pass ends. Errors print
  `{ v: 1, error: "<text>" }` and the watcher keeps going. It exits when killed (the mod's teardown, G3), and on its own within one tick when
  its parent process is gone (the parent pid captured at start changed, or was already 1 at start), so it never
  outlives Claude Code even if the mod's teardown is missed. Why: a warm refresh is ~0.15 s against
  ~1.2 s cold (measured above); one process per session is the cheapest correct shape.
- **G3 The mod draws C.** In the repo under `mod/multi-link-pane/` (design: repo shape lists `mod/`): `plugin.json`,
  `hooks/hooks.json`, `hooks/register.tsx`, `types/index.d.ts`. On `session.start` it registers `/multi-link` (opens
  the pane) and opens a pane `multi-link`. It spawns the G2 watcher with `$.process.spawn` for the session's life (the
  engine kills it when the loop ends or the module unloads), parses each complete line, keeps the latest object in a
  `$.state` atom and redraws the pane from it. Teardown: on `session.end` and on module unload it ends the spawn loop
  (which kills the child) and cancels any pending retry timer, so no watcher is restarted after the session ends. Layout as board 16 C: header `multi-link · <repo name>`, then
  `working`, `waiting`, `recent (2h)` rules, one row per session (glyph `●` live / `✓` done in its harness colour, short
  id or session name, step), `this session` highlighted with a `▌` bar, its children indented with `└`, a likely link
  shown as `likely`, footer `updated Ns ago`. Overflow: the header, the `this session` row
  (with up to 3 children, then `+N runs`) and the footer are always kept; other rows drop from the bottom of `recent`,
  then `waiting`, then `working`, each section ending `+N more` (N counts sessions; a parent's children go with it);
  every text is cut by display width with `…`; below 4 rows only `this session` and the footer. Colours: Claude orange, Codex blue, done green, running amber,
  through the surface's own text colours where it has them. Why C: the owner's pick; it shows the parallel
  sessions the owner actually runs (the coordinator plus one session per step).
- **G4 States.** No watcher line yet: `reading sessions…`. `multi-link` not on PATH (spawn rejects): `multi-link isn't
  on PATH. See the README.` A watcher that answers an unknown command (an older `multi-link`): `This multi-link is too
  old for the pane. Update it.` `seen: false`: the repo view as usual with a pinned `▌ this session · not seen yet` row at the
  top of `working`.
  An `error` line: the last good data stays, with the error dimmed in the footer. The watcher exiting: restart after
  2 s, then 4, 8, up to 60 s, and say `watcher stopped, retrying` in the footer. Empty repo: `No sessions in this repo
  in the last 2 h.`
- **G5 Undocumented, so confirmed first.** Claude Code's mod API is new to this project, so 16.0 runs a spike in an
  interactive terminal session (a PTY, as 15.4's harness) before any code: (a) the engine's `sessionId` equals the
  Claude transcript id multi-link reads (the file name under `~/.claude/projects/`), in the desktop app as well as the
  terminal; (b) a pane opens and redraws from a `$.state` atom, in the terminal and in the desktop app; (c) a slash
  command registers; (d) `$.process.spawn` streams a long-lived child's lines and unloading the module kills it;
  (e) `claude plugin test` mounts the pane on both `terminal` and `desktop`. 16.3's surface list follows what (b) and
  (e) found. If (a) fails, the mod passes the session's `transcript_path` instead and G1 takes
  `--transcript <path>`; if (b) fails in the desktop app, the phase still ships for the terminal and says so in the
  README. Either is a plan change logged in the Review log, not a stop, unless no surface draws the pane.
- **G6 No new installs.** The mod is checked with `claude plugin validate` and `claude plugin test` (both ship with
  Claude Code); no TypeScript compiler, npm package or bundler is added. Loading it for real uses
  `claude --plugin-dir <repo>/mod/multi-link-pane` (terminal) or `CLAUDE_CODE_PLUGIN_DIRS` (desktop app), which is
  the owner's one paste (stop-and-ask, one ready command).

NFRs: the pane's first data ≤ 2.5 s after a session starts on real `~` (cold pass 1.16 s plus spawn); the watcher's
refresh median ≤ 250 ms (a warm pass, 14.4/15.4 range); the watcher costs no CPU between ticks; no network; no orphan
watcher 5 s after its Claude Code process exits.

Non-goals: the step strip (board 16 B) and the step graph in the pane; actions from the pane (open, resume, jump):
read-only for now; a strip above the prompt; notifications; publishing the mod to a marketplace or GitHub (an owner
decision later); changes to `overview`, `live`, `links` or any existing JSON; any core type change; Windows.

Whole-phase Verify: `cargo test --workspace` → all `ok`; clippy `-D warnings` and `fmt --check` clean; every
committed key unchanged except the new `fixtures/expected/pane/` files; `fixtures/expected/phase9/check.sh 6`,
`phase12/check.sh`, `phase13/check.sh`, `phase14/check.sh` all `ok`; `claude plugin validate mod/multi-link-pane` and
`claude plugin test mod/multi-link-pane` clean; real pane check in 16.4; W10 scan.

### Step 16.0 — Rules, pane goldens, API check (Claude)
- Depends on: 15.4. G1–G6 into `docs/design.md` ("Phase 16 decisions"; FR16 updated to the pane). Commit board 16.
  G5 spike in a throwaway mod in the session scratchpad (never in the repo), loaded with `--plugin-dir` in an
  interactive `claude` session in a PTY and, if the owner turns it on, in the desktop app: log `sessionId` and
  `transcript_path` and compare with the transcript file; open a pane that redraws from an atom on a timer; register
  a command; spawn `sleep`-style child and check it dies on unload; run `claude plugin test` on both surfaces.
  If (a) fails, G1 takes `--transcript <path>` instead (a logged plan change). Hand-written answer keys for G1 on the
  committed fixtures (fixed `--now`): `fixtures/expected/pane/{busy,waiting-stale,done-2h,children-exact-likely,
  unseen,ambiguous,child-other-repo,idle-recent,empty}.json`, each checked by hand against the TUI repo
  view (`home_html` render) and `live` / `links` output for the same fixture. PROGRESS lists the exact command for
  each key (`--root`, `--cwd`, `--session`, `--now`).
- Files: `docs/design.md`, `docs/boards/board16-mod-pane.html`, `fixtures/expected/pane/**`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` (nothing reads the keys yet); G5 (a)–(e) results recorded in
  PROGRESS with the logged values; each key's rows traced to the matching `live`/`links` JSON in PROGRESS.

### Step 16.1 — `multi-link pane --json` (Codex)
- Depends on: 16.0. G1.
- Files: `crates/cli/src/pane.rs` (new), `crates/cli/src/main.rs`, `crates/cli/src/tui.rs` (visibility of
  `refresh_with_live` only, Review log), `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests, clippy, fmt clean; each 16.0 key's command (as listed in PROGRESS) prints that key byte for byte;
  tests: `is_this` sorts first, a child appears once under its latest placing link, an ambiguous hand-off is never a
  child, `exact` only for exact links, idle and Codex-done rows land in `recent`, imported rows are absent, an
  unknown session gives `seen: false`; a temporary git repo with a worktree (built in the test) maps two cwds to one
  repo, since fixture mode skips git; rows and phrases equal the TUI repo view's for the same input; every existing
  key and `check.sh` unchanged.

### Step 16.2 — `pane --watch` (Codex)
- Depends on: 16.1. G2.
- Files: `crates/cli/src/pane.rs`, `crates/cli/src/main.rs`, `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests, clippy, fmt clean; tests with an injected clock and tick: the first line after the first pass, no
  line on a tick where only times moved, a line on a real state change, a heartbeat at 30 s, an error line and the watcher keeps running, every line parses as one G1 object; a
  process test that the watcher exits within one tick once its parent is gone (spawn it from a child process that
  exits), and one that starts with parent pid 1 exits at once; real `~` release: first line time and a 10-tick
  refresh median of the exact pane pass recorded (NFRs: ≤ 2.5 s, ≤ 250 ms; over budget → stop and plan, as F3).

### Step 16.3 — The mod (Codex)
- Depends on: 16.2. G3, G4.
- Files: `mod/multi-link-pane/**` (manifest, hooks, types, `*.test.tsx`), `PROGRESS.md`
- Verify: `claude plugin validate mod/multi-link-pane` clean; `claude plugin test mod/multi-link-pane` → all pass on
  each surface 16.0 found the kit mounts (both, unless G5 (e) said otherwise): the pane draws each 16.0 key as board 16 C (sections, `▌` this session,
  `└` children, `likely`), every G4 state (spawn rejects, too-old answer, no line yet, `seen: false`, error line keeps
  data, watcher exit → retry with backoff on the mocked clock, empty repo), overflow as G3 at 20×6, 30×12 and a
  working-only list taller than the pane (this session and footer kept, `+N more` counts sessions); a line split
  across two chunks parses once; `session.end` and unload during streaming and during a backoff wait leave no running
  child and no pending timer.

### Step 16.4 — Real check, README, owner confirm (Claude)
- Depends on: 16.3. Load the mod with `--plugin-dir` in a real terminal session in this repo and (owner paste) in the
  desktop app: the pane matches board 16 C (screenshot side by side), the coordinator and a step session show under
  `working`, a Codex hand-off appears nested with the right `exact`/`likely`, NFRs measured (first data, refresh
  median, no orphan 5 s after quit). README: a "Claude Code pane" section with the screenshot and the one load
  command. `docs/history/phase16-check.md`.
- Files: `docs/history/phase16-check.md`, `README.md`, `docs/img/**`, `PROGRESS.md`
- Verify: whole-phase Verify; NFRs recorded; the owner's answer recorded.

### Phase 17 — The pane shows the step, acts on rows, and says when Codex finishes (Release 1.14)
Need (owner, 2026-11-11): "in the pane I want to see how my step is going across both tools, do something with a row,
and know when a Codex run I handed off is done without watching for it." Backlog items "pane step strip and actions
(board 16 B)" and "notifications", plus the owner's two Phase 16 polish notes (`docs/history/phase16-check.md` →
Observations: empty section rules stay drawn; `updated Ns ago` counts from the last printed line, up to ~30 s).
Board 17 (claude.ai artifact P8y29q3iki7kbmCWKWytfJ, source `docs/boards/board17-pane-strip.html`): the owner picked
**S1 · Chain** (strip), **A1 · Expand in place** (row actions) and **N2 · What it said** (notification) on 2026-11-11.
Comparables: the TUI's own step graph (Phase 9; S1 is its parts folded to a list), Claude Code's built-in "waiting on
you" notification (so that case is not repeated here), GitHub Actions' "workflow finished" notification (one per run,
the outcome in the body). Facts checked 2026-11-11: `multi-link graph --json --repo --step` already returns the step's
parts in order (`kind` plan/implement/review, `harness`, `status`, `from`/`to`, `active_ms`, `asked`, `said`);
`multi-link open <id>` opens a finished Claude session in the app (FR18) and Codex opening is unsupported (README);
Claude Code's `$.ui.notify` answers `no-surface` in the desktop app (mod API types), so notifications go through
macOS's built-in `osascript`, which needs no install.

Decisions:
- **H1 Strip data in the pane JSON (additive).** `pane --json` gains `strip`: null unless this session is seen and its
  row has a step; else `{ step, title, parts: [ { harness, kind, status, active_min, is_this } ] }` from the same
  graph model `multi-link graph` uses, for (repo, this row's step), in graph order. `status` comes from the part itself and
  the graph's existing live rule, never from the session alone (one session can own several parts): `done` (the
  graph's part status done), `running` (the part's index is in `live_parts` and not stale), `stale` (an open Codex
  turn the graph calls stale), `waiting` (a live Claude part whose session waits), else `null` (W5: no guess).
  `active_min` = `active_ms` rounded down to whole minutes, at least 1. Rebuilt every tick as the TUI does (G11).
  Rows and children also gain `asked` (W3, already ≤ 120 characters), `said` and `openable`. `said`: for a Codex
  session, the final message of its last completed turn, from the same code the graph uses for a hand-off's last
  completed turn (`crates/core/src/graph.rs`), applied to the whole rollout; cut at 120 characters on a char
  boundary; null when no turn completed. For Claude, always null this phase (the graph has no Claude `said`).
  `openable`: true exactly when the real `open` resolver (`crates/core/src/open.rs`) returns `AppLink` for that id;
  false for `Resume`, unavailable and every Codex session. JSON `v` stays 1: every change is a new field (W0 additive rule); the ten 16.0 keys gain the new
  fields and nothing else changes in them. Why: the rules exist in Rust already (graph, FR18); the mod stays a drawer.
- **H2 Strip layout (S1).** Under the header: `step <id> <title>` (title cut to fit), then one line per part:
  harness (in its colour), kind, `✓` done / `●` running / `◆` waiting / `·` unknown, then `Nm`; every part of this session
  marked `▌`. At most 4 part lines: the newest 4, except that if none of them is this session's, this session's newest
  part replaces the oldest shown; the rest fold into `+N earlier` on top. Overflow (G3, extended): kept always:
  header, strip heading, this-session row, footer. Dropped first to last: `recent` rows, `waiting` rows, strip part
  lines (oldest first, `+N earlier` grows), an open row's `said` then `asked` line, `working` rows; an open row's
  buttons go last, with the row itself.
- **H3 Row actions (A1).** Every session and child line is a `Button` keyed by its id (one press target per row).
  Pressing a row toggles it open (one open row at a time); an open row shows `asked` and `said` lines (dim, cut to the
  pane width, `—` when null) and its buttons: `Open in app` when `openable` (runs `multi-link open --app-only <id>`
  by argv: a new flag that refuses, with a message, whenever the resolver's answer at press time is not `AppLink`, so a
  session that changed since the last draw never resumes in a terminal; the message goes to the footer), and `Copy id` always (`$.ui.copy`, result said in the footer). The open row
  survives redraws by id; it closes if its row leaves the data. Keys: the surface's own focus and Enter.
- **H4 Codex-done notifications (N2), at most once per hand-off.** Only a watcher started with `--notify` (the mod
  passes it when its `notify` option is on and the host is macOS) looks for events; others never claim anything. A
  **run** is one hand-off: the link's invocation id plus the child Codex id (a resumed Codex session serving two
  hand-offs is two runs). Events come from the full refresh's links and sessions **before** pane filtering (imports,
  the 2 h window and nesting do not hide a run), for links in this repo with a child (exact or time-matched). A run is
  done when its hand-off window's last turn completed (the graph's window rule, completion evidence `turns_complete`).
  Baseline: every run seen in the watcher's first successful pass is known; a run first seen later that is already
  done is also known (only a not-done → done change the watcher observes is announced); a failed scan changes nothing;
  a run that disappears and comes back keeps its state. On a change, the watcher creates
  `<state dir>/notified/<invocation id>` with `create_new`; only the creator emits
  `{ "v": 1, "event": { "kind": "codex_done", "run", "id", "step", "said" } }` (`said` cut to 120 characters as H1).
  Markers are permanent tombstones (one small file per run, never cleaned), so there is no cleanup race. The mod shows
  it with `osascript` by argv (`on run argv` … `display notification (item 2 of argv) with title (item 1 of argv)`:
  no shell, no text spliced into the script), title `codex finished (<step>)` or `codex finished`, body `said` or
  `no final message`. Delivery is **at most once**: if the emitting pane's pipe breaks or `osascript` fails, that run
  is not announced again (the footer says the notification failed). The README states that notifications show the
  first 120 characters of Codex's final message in Notification Center, and that the text passes through a local
  process argument.
- **H5 Polish.** A section with no rows draws no rule (a pinned `this session` row still shows). The watcher prints
  `{ "v": 1, "tick": "<now>" }` on every tick with no data line, and the footer reads `checked Ns ago` from the last
  line of any kind, so it stays under ~3 s while the watcher lives.
- **H6 Confirmed first.** 17.0 checks in a PTY terminal session that `osascript` posts a notification from a mod's
  `$.process.run` (and what app it is credited to), that a pane `Button` press reaches `ui.press` and `$.ui.copy`
  answers, and that the H1 `said` helper returns a value for completed Codex runs on real data. Raw real-data output
  stays in the scratchpad (W10); committed logs record pass/fail and lengths, never prompt or message text, and the
  notification check uses synthetic text. The desktop app
  half is the owner's, in 17.4.

NFRs: the watcher's warm tick (now with the graph rebuild) ≤ 250 ms CPU on real `~`, measured as 16.4 did (`ps -o
time` after the first line and 30 s later, divided by 10 ticks; 16.4: 140 ms); a notification within one tick (3 s)
of the watcher seeing the run done; at most one notification attempt per hand-off run on this machine.

Non-goals: notifications for "waiting on you" (Claude Code already sends them); notifications on Linux or Windows;
opening Codex sessions; clicking a notification; sound; a strip for other rows' steps; changing the TUI or any
existing JSON field; any core type change beyond a `pub` on the graph helper named in H1.

Whole-phase Verify: `cargo test --workspace` → all `ok`; clippy `-D warnings` and `fmt --check` clean; every
committed key unchanged except the pane keys' new fields (17.0) and new `fixtures/expected/pane/` keys;
`bash fixtures/expected/phase9/check.sh 6`, `phase12`, `phase13`, `phase14` all `ok`; `claude plugin validate` and
`claude plugin test` clean; real check in 17.4; W10 scan.

### Step 17.0 — Rules, pane keys, API check (Claude)
- Depends on: 16.4. H1–H6 into `docs/design.md` ("Phase 17 decisions"). Commit board 17. H6 checks with a throwaway
  mod in the session scratchpad (never in the repo), logged values recorded. The ten pane keys regenerated by hand
  with the H1 fields (each new value traced to `graph` / `open --dry-run` output for the same fixture), plus a new key
  `fixtures/expected/pane/openable.json` (strip coverage comes from the existing keys, Review log) and watcher keys
  `fixtures/expected/pane/watch-{tick,codex-done}.jsonl`. The watcher keys come with their inputs pinned in PROGRESS:
  fixture root, `--now` per tick, and the scripted refresh results per tick (a test data file, e.g. tick 1 run open,
  tick 2 done, tick 3 unchanged), so 17.2's tests replay them exactly. PROGRESS lists each key's full command.
- Files: `docs/design.md`, `docs/boards/board17-pane-strip.html`, `fixtures/expected/pane/**`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` except the tests that read the pane keys (the golden test and 16.2's
  watch test), which now fail on exactly the new fields (recorded); H6 results recorded with logged values; each key traced in PROGRESS.

### Step 17.1 — Pane JSON: strip, asked/said, openable (Codex)
- Depends on: 17.0. H1.
- Files: `crates/cli/src/pane.rs`, `crates/cli/src/main.rs` (`open --app-only`), `crates/core/src/graph.rs` (extract the
  inline Codex `said` expression into one `pub` helper, graph output unchanged; Review log), `crates/cli/Cargo.toml` + `Cargo.lock`
  (the workspace's own `multi-link-codex` as a CLI dependency, review round 1), `crates/cli/tests/**`, `PROGRESS.md`
- Verify: tests, clippy, fmt clean; every 17.0 `pane --json` key byte for byte; tests: strip null without a step or
  unseen, parts in graph order, a busy session owning an old and a current part marks only the current one `running`,
  a stale Codex part is `stale`, `status` null when unknown, `said` cut on a char boundary and null for Claude,
  `openable` true exactly for `AppLink`; `open --app-only` refuses a `Resume` answer (a session whose app record went
  away between draw and press) and opens an `AppLink`; every other key and `check.sh` unchanged.

### Step 17.2 — Watcher: ticks, Codex-done events, one notification per run (Codex)
- Depends on: 17.1. H4 (watcher side), H5 (tick lines).
- Files: `crates/cli/src/pane.rs`, `crates/cli/tests/**`, `PROGRESS.md`
- Verify: `TZ=UTC cargo test --workspace`, clippy `-D warnings`, `fmt --check` clean; with the injected runtime
  and the 17.0 tick scripts: the watch keys line for line; a tick line on every unchanged tick; no events without
  `--notify`; a run done at the first pass, or first seen already done, gives no event; a not-done → done change
  gives one event; two hand-offs sharing one Codex id give two events; a failed scan between ticks changes nothing;
  two watchers on one state dir give one event in total, including both seeing it on the same tick (an injectable
  marker store with a barrier forces the race); a broken output pipe after claiming leaves the tombstone (no second
  attempt); real `~` release: warm tick CPU by the NFR method (≤ 250 ms, else stop and plan).

### Step 17.3 — The mod: strip, row actions, notifications, polish (Codex)
- Depends on: 17.2. H2, H3, H4 (mod side), H5.
- Files: `mod/multi-link-pane/**`, `PROGRESS.md`
- Verify: `claude plugin validate` clean; `claude plugin test` → all pass on terminal and desktop: the strip from
  each 17.0 key as H2 (4-part cap, `+N earlier`, `▌` on this session's part), a press opens and closes a row, one open
  row at a time, `Open in app` only when `openable` and it runs `multi-link open <id>` by argv, `Copy id` calls
  `$.ui.copy`, the watcher gets `--notify` only when `notify` is on, an event line runs `osascript` with exactly the H4 argv, an
  `osascript` failure says so in the footer and is not retried, an open row in a short viewport drops `said`, then
  `asked`, before its buttons, empty sections
  have no rule, the footer says `checked Ns ago` from a tick line; every Phase 16 test still passes.

### Step 17.4 — Real check, README, owner confirm (Claude)
- Depends on: 17.3. Real terminal session (PTY, as 16.4): strip and actions match board 17 S1/A1, a real Codex
  hand-off in `~/multi-link-sandbox/` with a synthetic prompt gives exactly one notification with two panes open
  (one marker file), tick CPU measured by the NFR method. Mocked plugin tests are not the desktop check. The owner: the
  desktop app shows the strip and acts on a row, and macOS shows the notification (allowing notifications for the
  sender if macOS asks). README: the pane section updated (strip, actions, notifications and what they show).
  `docs/history/phase17-check.md`.
- Files: `docs/history/phase17-check.md`, `README.md`, `PROGRESS.md`
- Verify: whole-phase Verify; NFRs recorded; the owner's answer recorded.

### Phase 18 — Jump to a running terminal session's own tab (Release 1.15)
Need (owner, 2026-11-12, backlog "tmux / Herdr jump"): "when a Claude session I started in a terminal is still
running, take me to it instead of telling me it's unavailable." Today `open` on a running Claude session without an
app link answers `unavailable` (`running_without_app_link`) with `claude --resume <id>`, which would start a second
copy. Owner's choices (2026-11-12): targets **Terminal.app and iTerm2 tabs** (no install); offered in the **CLI, TUI
and pane**; **Codex left out**. Board 18 (claude.ai artifact Eu2BQxCGZQAue5s7623CCw, source
`docs/boards/board18-terminal-jump.html`): the owner picked **J1 · Jump straight**. Comparables: claudectl (jumps by
tty with AppleScript; silent, raw AppleScript errors when the tab is gone), Herdr's sidebar (always works, but only for
agents started inside it), tmux `choose-tree` (shows the target first; tmux only). Facts checked 2026-11-12: a
running Claude session's record `~/.claude/sessions/<pid>.json` has `pid` and `procStart` (the liveness probe
already uses them); Terminal.app tabs and iTerm2 sessions expose a `tty` property to AppleScript (iTerm2's scripting
docs; claudectl's Terminal.app script; 18.0 confirms Terminal on this Mac); neither tmux nor Herdr is installed here and iTerm2 is not installed either. Why now with
no daily user (Phase 15 dropped it for that reason): the owner chose to try it; Terminal.app needs no install, so
18.0 and 18.4 can check it on real processes.

Decisions:
- **I1 A new open answer, `Jump`.** For a Claude session that is running (`busy`, `idle`, `waiting`, `stale`) and has
  no app link, the resolver takes **one identity-bearing process snapshot** (`ps -axo pid,ppid,lstart,tty,comm`,
  injectable like `ProcessProbe`, fixture mode reads a table), at most once per resolver build and only when such a
  session exists. The target is the record the existing rule already picks (output-schema "newest record not
  confirmed gone"); two records for one session that are both live in the snapshot → unavailable
  `ambiguous_process`. The record's pid must be in the snapshot **with its `lstart` equal to the record's
  `procStart`** (same snapshot as the tty and ancestors, so a reused pid cannot borrow another terminal); otherwise
  unavailable `process_changed`. A failed, denied, truncated or malformed snapshot, or a duplicate pid row, gives
  unavailable `process_unknown`: it is never exit evidence and never turns into `Resume`. ttys are compared in one
  form, `/dev/ttysNNN` (`ps` prints `ttys004`; `??` or `-` means no tty). Walking up from the session's pid:
  the first ancestor that is Terminal.app's or iTerm2's main binary → `Jump { app, tty, pid }`; a `tmux`, `screen` or
  `zellij` before it → unavailable `inside_multiplexer`; another app bundle (VS Code, Ghostty, WezTerm, Warp…) →
  unavailable `terminal_not_supported` with the app's name; no tty → unavailable `no_tty`. Every unavailable answer
  keeps today's `claude --resume <id>` text, with "(after it ends)". Finished and unknown sessions are unchanged.
  Why: the tty is the one id both the process table and the terminal's AppleScript share; the ancestor walk is what
  tells a Terminal tab from a tmux pane that also has a tty.
- **I2 Running the jump.** `osascript` by argv (`on run argv`, the tty as `item 1 of argv`, no text spliced into the
  script, no shell), one fixed script per app: Terminal.app selects the tab whose `tty` matches and brings its window
  forward; iTerm2 selects the session, its tab and its window. The script returns `window W tab T` or `not found`.
  `osascript` gets a 5 s deadline, then is killed. Every other outcome (missing `osascript`, another AppleScript
  error, malformed output, the deadline) is unavailable, exit 3, with its reason. Outcomes: jumped (exit 0, "jumped to Terminal · window 2 · tab 3 (ttys004)"); tab gone (unavailable, exit 3,
  "its tab is gone"); macOS refused (AppleScript error -1743, exit 3, "blocked by macOS: allow it in System Settings →
  Privacy & Security → Automation"). Never falls back to resume. The answer is re-resolved from a fresh pass right
  before it runs (FR18's fresh-decision rule).
- **I3 Where it shows (J1).** `multi-link open <id>` jumps and prints the line above; `--dry-run` prints the action
  JSON with `"action": "jump"`, `app`, `tty` (no window lookup: cheap); `--fork` on a running session stays
  unavailable as today. The TUI's existing open key `o` (Enter stays navigation, `app.rs` `FreshOpen`) jumps on such
  a row and says the same line in its status message; the TUI is not suspended for a jump (nothing interactive runs). The pane:
  rows and children gain `opens`: `"app"` | `"terminal"` | null (additive, `v` stays 1); `openable` becomes true for
  `AppLink` or `Jump`; the row button reads `Open in app` or `Jump to terminal`, and its press runs
  `multi-link open --no-resume <id>` (new flag: refuses `Resume`, accepts `AppLink` and `Jump`; `--app-only` stays
  and keeps refusing `Jump`).
- **I4 Answer keys first.** 18.0 writes the keys: `open --dry-run` JSON for a fixture set covering every I1 branch
  (Terminal, iTerm2, tmux, VS Code, no tty, `??` tty, pid reused (`lstart` differs), snapshot failed / malformed /
  duplicate pid, two live records, newer record dead with an older live one, app link wins, finished unchanged) and
  the AppleScript texts. The pane keys are **not** changed in 18.0 (so 18.1–18.2 stay green); 18.3 adds `opens`
  and Verify proves the change additive. A fake `osascript` in tests asserts the exact argv.
- **I5 macOS permission.** The first jump makes macOS ask whether the caller (Terminal, the Claude app…) may control
  Terminal or iTerm2. The README says so, with the Settings path, and -1743 gets its own message (Phase 17 lesson:
  a silent macOS permission cost the owner three tries).

Non-goals: Codex sessions; tmux, screen, zellij and Herdr panes; Ghostty, WezTerm, Warp, kitty, Alacritty and the VS
Code terminal (named in the message, not driven); Linux; starting a new terminal for a running session; choosing a
split inside an iTerm2 tab beyond selecting its session.

### Step 18.0 — Facts on real processes, design pins, answer keys (Claude)
- Depends on: Phase 17. I1–I5.
- Real-process facts in `~/multi-link-sandbox/` (scratch, never in the repo): start `claude` in a new Terminal.app
  window by `osascript … do script`; read its record's pid, `ps` tty and ancestor chain; run the I2 Terminal script
  by argv from another process and record its return and which tab is selected after; record the -1743 text if macOS
  refuses. iTerm2: not installed, so its script is written from its scripting docs and marked untested.
- Pins in `docs/design.md` → "Phase 18 decisions" (I1–I5: binary paths matched, reason names, message texts, JSON
  field order). Keys: `fixtures/expected/open-jump/*.json` with a fixture process table, the pane keys gaining
  `opens`, `fixtures/expected/open-jump/scripts/{terminal,iterm2}.applescript`.
- Files: `docs/design.md`, `fixtures/**` (new process table and keys), `PLAN.md`, `PROGRESS.md`
- Verify: `cargo test --workspace` → all `ok` (no existing key changes); the raw `ps` tty and the AppleScript tty
  recorded side by side; the Terminal facts recorded with their commands; W10 scan clean.

### Step 18.1 — Resolver: `Jump` and the process snapshot (Codex)
- Depends on: 18.0. I1, I4.
- Files: `crates/core/src/open.rs`, `crates/core/src/probe.rs` (the snapshot trait and its `ps` and fixture
  implementations), `crates/core/src/scanner.rs` (wiring the snapshot into `open_resolver`), `crates/core/src/lib.rs`
  (exports only), `crates/cli/src/main.rs` (`open --dry-run` JSON, and a temporary `Jump` arm that refuses with exit 3
  until 18.2), `crates/cli/src/tui.rs` (compile compatibility only: `..` in `Unavailable` patterns and a
  temporary refusing `Jump` arm, Review log),
  `crates/*/tests/**`, `docs/output-schema.md` (Open), `PROGRESS.md`
- Verify: tests, clippy `-D warnings`, fmt clean; every `open-jump` key byte for byte; process queries counted
  through the seams: the existing liveness batch plus at most one snapshot per resolver build, none when no session
  needs it; no failure branch yields `Resume` (a test per branch); every old `open` key and `check.sh` unchanged.

### Step 18.2 — Running the jump in the CLI and TUI (Codex)
- Depends on: 18.1. I2, I3, I5.
- Files: `crates/cli/src/main.rs`, `crates/cli/src/tui.rs` (the `o` path and its message), `crates/cli/tests/**`,
  `crates/tui/**` (the `FreshOpen` result message only), `PROGRESS.md`
- Verify: tests, clippy, fmt clean; with a fake `osascript` on `PATH`: exact argv per app, no shell, "jumped …" on a
  `window W tab T` answer, exit 3 and "its tab is gone" on `not found`, exit 3 and the Automation message on -1743,
  exit 3 with a reason for missing `osascript`, another AppleScript error, malformed output and a hung child (killed
  at 5 s), no resume ever spawned on any failure, `--no-resume` refuses `Resume` and accepts `AppLink` and `Jump`,
  `--app-only` refuses `Jump`; the TUI's `o` on a jump row runs the same path without suspending the terminal, shows
  the line, and Enter still navigates.

### Step 18.3 — Pane: `opens` and `Jump to terminal` (Codex)
- Depends on: 18.2. I3.
- Files: `crates/cli/src/pane.rs`, `crates/cli/tests/**`, `mod/multi-link-pane/**`, `PROGRESS.md`
- Verify: Rust tests, clippy, fmt clean; the pane keys regenerated with `opens` and proven additive (removing
  `opens` gives the old keys byte for byte, `openable` changes only where `opens` is `terminal`); `claude plugin validate` clean and
  `claude plugin test` all pass: the button label follows `opens`, its press runs `multi-link open --no-resume <id>`
  by argv, the footer shows the CLI's line or error; every Phase 16–17 test still passes.

### Step 18.4 — Real check, README, owner confirm (Claude)
- Depends on: 18.3. A Claude session started in Terminal.app in the sandbox: `multi-link open` brings its tab to the
  front from another window (selected tab's tty checked by AppleScript), the TUI's Enter does the same (PTY), the
  pane's button is checked by its tests and the owner; tab-gone and inside-tmux (if tmux is ever installed; otherwise
  fixtures only) messages recorded; the Automation prompt seen once. README: the open table and the pane section;
  iTerm2 stated untested unless it was installed. `docs/history/phase18-check.md`. Owner: one jump from the desktop pane to a
  terminal session (stop and ask).
- Files: `docs/history/phase18-check.md`, `README.md`, `PROGRESS.md`
- Verify (whole phase): `TZ=UTC cargo test --workspace`, clippy `-D warnings`, fmt clean; every `fixtures/expected/*/
  check.sh` exit 0; `claude plugin validate` and `claude plugin test` pass; the real-check items above recorded with
  their commands; the owner's answer recorded.
- Status (2026-11-12): real check, README and docs committed (d492bee). **Owner check pinned for later at the owner's
  request**; the next phase may start before it. Steps are in PROGRESS.md "Current state".

### Phase 19 — multi-link in the macOS menu bar (Release 1.16)
Need (owner, 2026-11-12, backlog "desktop menu-bar app"): "see what's working, waiting and done in every repo, and
hear when a Codex run finishes, without a Claude Code window or a terminal open." Today the TUI needs a terminal, the
pane needs a Claude Code window and covers one repo, and notifications are credited to Script Editor (which drops them
until it is allowed once; Phase 17). Owner's choices (2026-11-12): **SwiftUI** (Swift 6.2 and Xcode are already on
this Mac: nothing to install); contents **live across repos**; Codex-done notifications **move into the app**.
Board 19 (claude.ai artifact R7YEig4gwKVznGB19UCcZH, source `docs/boards/board19-menu-bar.html`): the owner picked
**P2 · By repo** and **I1 · Waiting count**. Comparables (from their listings, not tried): VibeBar (per-session state
across tools; no link between a Codex run and its Claude session), Agent Signals (waiting / working / done counters,
focuses iTerm tabs; iTerm only, wide), OpenAgentPeek (reads session files, jumps to windows, Tauri; flat list). What
multi-link adds: hand-off links (`exact` / `likely`), PLAN.md steps, and opening without a second copy (Phases 6, 18).
Owner's follow-up (2026-11-12): a web browser app after this phase (backlog).

Decisions (revised after the Codex critique, Review log 2026-11-12):
- **M1 One display-ready contract, Rust decides, Swift draws.** A new `multi-link menubar --json [--watch]` prints one
  report per line, `v: 1`. **Repos:** every repo with at least one row under the pane's visibility rule (activity in
  the window, default `2h`, **or** `waiting` / `stale` at any age; design "Pinned while writing the keys (Step
  16.0)"), so a quiet waiting session never vanishes. **Order:** the overview's repo order (output-schema RepoGroup:
  `tier` waiting, busy, other; then `last_activity` descending; then `repo`), and within a repo the pane's row order.
  Each repo has `repo` (path), `name` (last path part), `step` and `rows[]` (the pane's row shape: label, state
  words, `openable`, `opens`, children for hand-offs; no `▌`, since the app has no "this session"). **Step header:**
  from the repo's active rows (pinned in 19.0, design "Phase 19 decisions" M1 step): none → `null`; else the first
  row's step `{id, title, more}` (title from PLAN.md, null if not found). Top-level `waiting` (waiting + stale Claude
  sessions shown, I1) and `running` (any `busy` session shown). Labels, states and order come from Rust so the app
  holds no state rules (Phase 16's reason: one place for the rules, checked by Rust tests and answer keys).
  `--watch` keeps one warm `Scanner`, prints a report when it changes and `{"v":1,"tick":…}` every 3 s, like
  `pane --watch`; errors as `{"v":1,"error":…}`.
- **M2 Notifications move to the app, with a lock that only means "the app is delivering".**
  `menubar --watch --notify` prints the pane's own event line `{"v":1,"event":{"kind":"codex_done","run","id","step",
  "said"}}` (`run` = the hand-off invocation, the marker's key; the app builds Phase 17's text; pinned in 19.0) after claiming the marker in `~/.multi-link/notified/` (existing
  `MarkerStore`: first claimer owns the hand-off, so each fires once, even for two hand-offs to one Codex session).
  The app holds an advisory `flock` on `~/.multi-link/menubar.lock` **only while** notification permission is granted
  **and** its watcher is healthy (a line within the last 10 s); it releases the lock when either stops, so a denied
  permission, a missing or old binary, or a restart backoff hands notifications back to the pane. The lock fd is
  opened `O_CLOEXEC` so the watcher child never inherits it; the OS drops it when the app dies. `pane --watch
  --notify` checks the lock **at claim time** (after its own transition is seen, before `claim`), so a pane
  suppressed while the app owns the lock leaves the marker unclaimed for the app's watcher, which sees the same
  transition independently. Accepted loss window, documented: a run that finishes while the app's watcher is
  restarting **and** before the lock is released (≤ 10 s), or while no watcher of either kind runs, is not
  announced (Phase 17 already skips runs finished before a watcher starts). The app also uses the lock as its
  single-instance guard only for delivery: a second app instance shows the popover but never posts.
- **M3 The app is a thin SwiftPM package**, `apps/menubar/` (no Xcode project), macOS 15 deployment target, Swift
  6.2: `MenuBarExtra` with `.window` style, a model that decodes lines with a line-buffered reader (bytes split
  anywhere), and one `Process` running the watcher (restarted with backoff 1 s → 30 s when it exits; never after
  Quit; stderr drained). Process work stays off the main actor; UI state updates on it. It finds `multi-link` in a
  fixed order (GUI apps don't get the shell's `PATH`): a path saved in the app's settings, then `~/.cargo/bin`,
  `/opt/homebrew/bin`, `/usr/local/bin`; "not found" lists what it tried. `apps/menubar/build.sh` builds release and
  writes `build/multi-link.app` (`Contents/MacOS/multi-link-menubar`, `Info.plist` with `CFBundleIdentifier`
  `dev.multi-link.menubar`, `LSUIElement` true, `LSMinimumSystemVersion` 15.0, `NSAppleEventsUsageDescription`), then
  signs it ad hoc and runs `codesign --verify --strict`. Never notarized or published. Ad-hoc identity changes on
  every rebuild, so macOS may ask again for notifications or Automation after a rebuild (19.0 records what happens and
  the recovery).
- **M4 Popover P2 and icon I1.** One block per repo: header `name · step <id> <title>` (`+N` when `more`), then its
  rows with hand-offs under them (`└`), the pane's symbols and colours (boards 16–19). Clicking a row with `openable`
  runs the resolved binary with argv `["open","--no-resume",id]` (no shell; app link or terminal jump, Phase 18);
  failures show its stderr in the footer. A Codex row, or one that can't open, offers Copy id. The footer shows
  `checked Ns ago`, `Open TUI` (Terminal runs the resolved binary's path, shell-quoted, with `tui`) and `Quit`. Icon:
  a fixed mark plus the waiting count when above 0; a hollow mark when nothing is running. Notifications: the app
  keeps a `UNUserNotificationCenterDelegate` alive and presents in the foreground as `[.banner, .sound]`, default
  sound. States: not found, too old (no `menubar` subcommand), notifications off (once, with a button that opens
  System Settings → Notifications), Automation denied (the open's own -1743 message), watcher stopped (keeps the last
  data with its age, retries).
- **M5 Answer keys first.** 19.0 writes `fixtures/expected/menubar/*.json` (one report per scenario) from fixtures
  covering: several repos with competing waiting / busy tiers, a waiting-only repo quiet for more than 2 h, a
  stale-only repo, a running Codex child, a finished one, an app-openable row, a terminal one, repos with zero, one
  and two active steps (one without a PLAN title), and two hand-offs to one Codex session (two notify lines, two
  `run`s). Swift tests read the same files by a path built from `#filePath`, so both sides read one contract.

Non-goals: Windows and Linux; notarization, a signed release or auto-update; launch at login in the MVP (README shows
System Settings → Login Items); a settings window beyond the binary path; per-repo filters; Codex `waiting` (still
unsupported); the web browser app (next phase, backlog).

### Step 19.0 — Facts on this Mac, design pins, answer keys (Claude)
- Facts, each in a scratch spike (never committed), from a SwiftPM-built, ad-hoc signed `.app` launched with `open`:
  `MenuBarExtra` shows; `UNUserNotificationCenter` asks, then shows a banner with sound in the foreground and the
  background; after a rebuild, whether macOS keeps or re-asks the permission (and the recovery); the app runs
  `multi-link open --no-resume <id>` and the terminal jump works (Automation prompt for the app, -1743 when denied);
  `Open TUI` opens Terminal running a path with a space; `flock` drops when the app is killed and is not inherited by
  a child; `swift build` / `swift test` inside the Codex sandbox (the `--add-dir`s needed, for 19.2). Pins in
  `docs/design.md` → "Phase 19 decisions" (M1–M5, field list, ordering, step rule, loss window). Keys, fixtures and
  `check.sh` (usage like the open-jump one: `cargo run`, fixed `--now`).
- Files: `docs/design.md`, `fixtures/expected/menubar/**`, `fixtures/sessions-phase19/**`, `PROGRESS.md`
- Verify: `fixtures/expected/menubar/check.sh` → exit 2, "menubar subcommand missing" (keys ahead of code);
  `TZ=UTC cargo test --workspace` → same counts as before (730 passed, 1 ignored); spike results recorded in the
  PROGRESS entry with their commands.

### Step 19.1 — `multi-link menubar --json [--watch] [--notify]` and the pane lock (Codex)
- Depends on: 19.0. M1, M2.
- Files: `crates/cli/src/menubar.rs` (new), `crates/cli/src/pane.rs` (share the row builder; lock check at claim),
  `crates/cli/src/main.rs` (subcommand), `crates/cli/tests/**`, `docs/output-schema.md` (Menubar), `PROGRESS.md`
- Verify, from the repo root: `TZ=UTC cargo test --workspace` (0 failed), `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo fmt --check`; `fixtures/expected/menubar/check.sh` → exit 0; `fixtures/expected/{open-jump,
  phase12,phase13,phase14}/check.sh` and `phase9/check.sh 6` → exit 0; `crates/cli/tests/pane.rs` keys unchanged
  byte for byte; tests: a held lock makes `pane --watch --notify` claim no marker and emit no notify call, and the
  app's watcher then claims it; releasing the lock restores the pane; two hand-offs to one Codex session give two
  notify lines. Claude measures a warm `menubar --watch` tick on real `~` (`ps` CPU time over 30 s, after the first
  report, 10 ticks; scratch harness, as Phase 17): ≤ 250 ms per tick.

### Step 19.2 — The Swift package: model, watcher, binary lookup, lock (Codex)
- Depends on: 19.1. M2, M3, M5.
- Files: `apps/menubar/Package.swift`, `apps/menubar/Sources/**`, `apps/menubar/Tests/**`, `.gitignore`
  (`apps/menubar/.build/`, `apps/menubar/build/`), `PROGRESS.md`
- Verify, in `apps/menubar`: `swift build -c release` and `swift test` → 0 failures. Tests: every
  `fixtures/expected/menubar/*.json` line decodes; the reader handles lines split mid-UTF-8 and mid-line, several lines
  in one read, tick / error / notify / report dispatch, an unknown `v` (shown as too old); the watcher restarts with
  backoff after a fake binary exits and never after Quit; stderr is drained; lookup order and the not-found list;
  "too old" from the fake's unrecognized-subcommand error; the lock is held only while permission and health are
  both true, released on either loss, opened `O_CLOEXEC`. No UI yet.

### Step 19.3 — Popover, icon, actions, notifications, app bundle (Codex)
- Depends on: 19.2. M2, M4.
- Files: `apps/menubar/Sources/**`, `apps/menubar/Tests/**`, `apps/menubar/build.sh`, `apps/menubar/Info.plist`,
  `PROGRESS.md`
- Verify, in `apps/menubar`: `swift test` → 0 failures (view-model tests: block order and headers incl. `+N`, icon
  text for waiting 0 / 2 / nothing running, row action from `opens`, open argv `["open","--no-resume",id]`, failure
  text in the footer, Open TUI command quoting with a space in the path, a notify line → one request whose identifier
  is `run`, foreground presentation `[.banner, .sound]`); `./build.sh` → exit 0, `codesign --verify --strict
  build/multi-link.app` exit 0, `codesign -dv` shows `Signature=adhoc`, `plutil -p build/multi-link.app/Contents/
  Info.plist` shows the M3 keys.

### Step 19.4 — Real check, README, owner confirm (Claude)
- Depends on: 19.3. `open build/multi-link.app` against real `~`: the icon and popover match board 19 P2 / I1
  (screenshot); a waiting count appears and clears; a row opens in the app or jumps to Terminal; a real `codex exec`
  hand-off with a pane also open gives one notification credited to multi-link (one marker, no `osascript` from the
  pane); quitting the app, or denying its notifications, hands them back to the pane. README: a menu-bar section
  (build, run, permissions, rebuild re-prompts, login items), Limitations (loss window). `docs/history/phase19-check.md`.
  Owner: use it for a while (stop and ask).
- Status (2026-11-12): real check, README and docs done; **owner check pinned for later** with Phase 18's (both need
  the 1.16 binary installed). Steps in PROGRESS.md "Current state".
- Files: `docs/history/phase19-check.md`, `README.md`, `PROGRESS.md`
- Verify (whole phase): the 19.1 Rust commands and check scripts; `swift test` in `apps/menubar`; `claude plugin
  test mod/multi-link-pane` (pane unchanged); the real-check items recorded with their commands; the owner's answer
  recorded.

### Phase 20 — Retire the Claude Code pane (Release 1.17)
Need (owner, 2026-11-12): "I don't think the Claude Code mod pane is good or useful; it might be better without it."
The menu-bar app (Phase 19) now does the pane's job across every repo, with no Claude Code window, and sends
notifications under its own name. Keeping both costs a watcher per Claude session (~200 ms CPU per 3 s each), an
undocumented mod API, and two notifiers racing for each hand-off (the Phase 19 check saw the pane win through Script
Editor). What is lost: the step strip for the session you are in (the TUI's step graph and the menu-bar block header
still show steps) and a button beside the chat. Owner chose (2026-11-12): turn it off now and remove it from the repo.
Git history and the Phase 16–17 check docs keep the record.

Decisions:
- **R1 Delete the mod.** Every tracked file under `mod/multi-link-pane/`. The untracked `tsconfig.json` there is the
  owner's: leave it and say so. The owner removes `CLAUDE_CODE_PLUGIN_DIRS` from `~/.claude/settings.json` with one
  command Claude gives (never hand-edited).
- **R2 Delete the `multi-link pane` command, keep the row builder.** `pane.rs` becomes `rows.rs`: what `menubar`
  uses (row projection and enrichment, the watch loop, `done_runs`, markers, turn cache) stays; the subcommand, the
  step strip, `--cwd` / `--session` / `is_this`, and `PaneMarkers` (the lock probe) go. Why rename: a module named for
  a feature that no longer exists misleads the next reader. The pane keys' row cases move to menubar keys (R4), so
  no row case loses coverage.
- **R3 One notifier; the lock shrinks to a single-instance guard.** Only the menu-bar watcher announces; the marker
  files stay (once per hand-off across restarts). `DeliveryGate`, the health rule and the "who delivers" lock go.
  Kept: notify mode follows permission (the watcher runs `--notify` only while the app can deliver, so a pending or
  denied permission never burns a marker; switching rotates the child as today). The lock file stays as an app
  single-instance guard held for the app's life: a second instance (another copy of the bundle) shows "multi-link is
  already running" and quits, so two watchers never race for markers. Why: the lock's delivery role existed only to
  share with the pane; the instance role is still needed (Codex critique 2).
- **R4 Keys first, from real output.** 20.0 captures today's `menubar --json` for every fixture root and `--now` the
  pane keys used that the menubar keys don't cover yet, cross-checks their rows against the pane keys' rows, adds them
  to `check.sh` and to the byte-for-byte test in `crates/cli/tests/menubar.rs`, and copies every pane fixture a kept
  test reads (`watch-script.json`, `watch-tick.jsonl`, `watch-codex-done.jsonl`, `children-exact-likely.json`) into
  `fixtures/expected/menubar/` (menubar-shaped where the test needs it).
- **R4b Tests move, not vanish.** From `crates/cli/tests/pane.rs` and `pane.rs`'s unit tests, kept behaviour moves to
  menubar / `rows.rs` tests: orphan-process exit, fresh `--app-only` / open resolution, Unicode truncation and
  imported-turn exclusion, a real watcher finding an appended completion and writing its marker, no-notify, restart
  suppression, error recovery, flush, concurrent claim, broken pipe, and the synthetic row cases (started Claude
  children, unlinked hand-offs, hidden-parent promotion). Only strip, `is_this`, `--cwd`/`--session` and lock tests go.
- **R5 Docs.** README: the pane section and its limits go, replaced by one line. `docs/output-schema.md`: Menubar
  becomes self-contained (row, child and hand-off fields, visibility, ordering, `openable`/`opens`, tick/error/event
  lines, markers) with no reference to pane semantics or the lock's delivery role. Phase 16–19 check docs get a
  one-line note.
- **R6 Turn the pane off before the app goes lockless.** Running pane watchers (old binaries) keep racing until their
  Claude Code sessions restart. The owner removes `CLAUDE_CODE_PLUGIN_DIRS` and restarts Claude Code before the 20.3
  real check; the check records that no `multi-link pane` process is running.

Non-goals: a replacement step strip in the menu bar; changing the TUI; changing the menubar contract (byte for byte).

### Step 20.0 — Pins and keys before the deletion (Claude)
- Pins in `docs/design.md` → "Phase 20 decisions". New menubar keys and copied fixtures per R4.
- Files: `docs/design.md`, `fixtures/expected/menubar/**`, `PROGRESS.md`
- Verify: `fixtures/expected/menubar/check.sh` → exit 0 with the new keys; each new key's rows equal the matching
  pane key's rows (minus `is_this`, plus `section`) by a jq comparison recorded in PROGRESS.

### Step 20.1 — Remove the pane command and the mod (Codex)
- Depends on: 20.0. R1, R2, R4, R5 (schema part).
- Files: `crates/cli/src/pane.rs` → `crates/cli/src/rows.rs`, `crates/cli/src/menubar.rs`, `crates/cli/src/main.rs`,
  `crates/cli/tests/pane.rs` (deleted; any row test still useful moves to `crates/cli/tests/menubar.rs`),
  `fixtures/expected/pane/**` (deleted), `mod/multi-link-pane/**` (tracked files deleted), `docs/output-schema.md`,
  `PROGRESS.md`
- Verify, from the repo root: `TZ=UTC cargo test --workspace` (0 failed), `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo fmt --check`; every `fixtures/expected/*/check.sh` (`phase9` with 6) → exit 0; the byte-for-byte
  menubar test covers every key; `cargo run -q -p multi-link -- pane --json` → clap "unrecognized subcommand"; no
  tracked mod file on disk (`git ls-files mod | while read f; do test -e "$f" && echo "$f"; done` prints nothing);
  every R4b behaviour named by a test (list in PROGRESS). Claude, after review: `git ls-files mod` empty once the
  deletions are staged; warm `menubar --watch` tick on real `~` with the 19.1 harness (two 30 s samples after the
  first report, ms = CPU s / 10 ticks) ≤ 250 ms each.

### Step 20.2 — The app without the lock (Codex)
- Depends on: 20.1. R3.
- Files: `apps/menubar/Sources/**`, `apps/menubar/Tests/**`, `PROGRESS.md`
- Verify, in `apps/menubar`: `swift test --disable-sandbox` → 0 failures; tests: `--notify` exactly while permission
  allows (pending → denied → allowed rotates once, no marker claimed while not allowed); no delivery gate or health
  rule; a second instance with the lock held reports "already running" and starts no watcher; `./build.sh` → built
  and verified.
- Also (added 2026-11-13, seen live): the watcher waits for the child with `Process.waitUntilExit()`, which blocked the
  main thread after the child exited (popover frozen 8.7 h, no restart, no "stopped"). Use `terminationHandler` with a
  continuation; never block a thread. Test: a fake child that exits is restarted and "stopped" is published, with the
  main actor free. The repo header stays on one line (title cut with an ellipsis); test the long-title case.

### Step 20.3 — Docs, real check, owner confirm (Claude)
- Depends on: 20.2. README and check-doc notes (R5). Real check after R6 (setting removed, Claude Code restarted, no
  `multi-link pane` process), with the 1.17 binary installed by the owner and the rebuilt app: one real Codex hand-off gives one notification credited to multi-link (this also closes the pinned
  Phase 19 check; the pinned Phase 18 pane check is dropped, since its button is gone and the jump was proven from the
  CLI and TUI). `docs/history/phase20-check.md`. Owner confirm (stop and ask).
- Files: `README.md`, `docs/history/phase16-check.md`, `docs/history/phase17-check.md`, `docs/history/phase18-check.md`,
  `docs/history/phase19-check.md` (one-line notes), `docs/history/phase20-check.md`, `PROGRESS.md`
- Verify (whole phase): the 20.1 Rust commands and check scripts; `swift test`; the real-check items recorded with
  their commands; the owner's answer recorded.
- Status (2026-11-13): done. Owner: "Yes, from multi-link" on the third real hand-off, after turning on Allow
  Notifications for multi-link; the first two were claimed but never shown (`docs/history/phase20-check.md`). → Step 20.4.

### Step 20.4 — Notify only when macOS really allows it (Codex)
- Need (seen live in 20.3): with Allow Notifications off, `alertSetting` stayed `.enabled`, so the app ran `--notify`,
  claimed two markers and macOS dropped both banners without an error. Those hand-offs are lost for good.
- Depends on: 20.3. Change the app's "can deliver" rule (`canDeliver` in `InstanceLock.swift`) to
  `authorizationStatus == .authorized && alertSetting == .enabled`. Why both: the 19.0 spikes saw `authorizationStatus`
  report denied while the alert setting was enabled (and banners dropped), and `requestAuthorization`'s first callback
  is not trusted (design M3 permission); `.provisional` / `.ephemeral` count as not allowed. Update design M3
  permission to say so.
- Files: `apps/menubar/Sources/MenubarCore/InstanceLock.swift`, `apps/menubar/Tests/**`, `docs/design.md` (M3
  permission row), `PROGRESS.md`
- Verify, in `apps/menubar`: `swift test --disable-sandbox` → 0 failures, with a test that every status other than
  `.authorized`, and `.authorized` with alerts disabled, gives "cannot deliver" (the watcher runs without `--notify`);
  `./build.sh` → built and verified. Real check (Claude): rebuild, relaunch, one real hand-off still gives a banner
  from multi-link (permission is on now).
- Status (2026-11-13): done. Rebuilt app chose `--notify` under the new rule; a real hand-off showed its banner
  (owner: "Yes, it showed"). Phase 20 is done.

### Phase 21 — Easy first install: one download, one setup window, a logo (Release 1.18)
Need (owner, 2026-11-13): "the easiest for new users, with minimal downloading or command lines, literally giving
them little to no work to set it up", and "a logo on the multi-link notification". Today a new user clones the repo,
installs Rust, runs `cargo install`, runs `hook check` and the command it prints, restarts Claude, installs Xcode or
the Swift 6.2 tools, runs `build.sh`, opens the app, finds Allow Notifications (Phase 20 lost two banners while it
was off), accepts the Terminal prompt, clears the notch and adds a login item by hand: two toolchains, about ten steps.
The notification shows a blank icon because the app has none (macOS uses the app icon).
Desired state (needs): a user downloads one file, opens it and clicks through one checklist; no toolchain, no
terminal; every part's state is visible and fixable in one click; terminal users get the same checks in one command.
Comparables (2026-11-13): Ollama (drag-to-Applications DMG; first run offers to put its CLI on `PATH` with an admin
prompt, which surprises some users), Rectangle (a permission window that polls macOS and turns each item green as soon
as it is granted; no restart), Stats (an open-source menu-bar app shipped as a DMG and a brew cask). Owner chose
(2026-11-13): a DMG, unsigned for now ("free first", no Apple Developer account); setup in both the app and the CLI;
logo from a board of options.

Decisions (amended after the Codex critique, Review log 2026-11-13):
- **E1 One download.** `multi-link-<version>-arm64.dmg` holds `multi-link.app` and an `Applications` link. The app
  bundles the CLI at `Contents/MacOS/multi-link` (arm64 release build) and uses it before any lookup (saved path,
  `~/.cargo/bin`, Homebrew stay as fallbacks for source builds). Why bundle: one download, and the app and its CLI
  are always the same version. Signed inside out (the CLI, then the app), both ad hoc with bundle-id designated
  requirements; built by `apps/menubar/release.sh` with built-in tools only (`swift`, `cargo`, `iconutil`, `codesign
  -`, `hdiutil`). The owner uploads it to a GitHub release (publishing: stop and ask).
- **E2 Unsigned, said plainly.** First open of a downloaded copy is blocked by Gatekeeper; README shows the one-time
  System Settings → Privacy & Security → Open Anyway step (it asks for the Mac's password; managed Macs may forbid
  it). multi-link never strips quarantine or works around Gatekeeper. Notarization is a later phase if the owner
  enrolls and needs its own signing setup. That permissions survive an update is a hypothesis 21.0 tests.
- **E3 Setup checks and fixes live in Rust.** `multi-link setup` (text; asks before each change; `--yes` applies the
  safe fixes) and `multi-link setup --json` (strictly read-only; schema, exit codes and item ids pinned in 21.0)
  report `cli` (this binary's path, whether it runs from a mounted or translocated copy), `hooks` (the existing hook
  check states, and the settings file it read, so a Finder-launched app shows its real target) and `app` (installed
  in `/Applications` or `~/Applications`). `multi-link hook apply` writes what `hook check --merged` gives today:
  multi-link's `missing` / `outdated` / `duplicate` events are fixed, `customized` events are left as they are,
  unreadable files are refused; plus a backup, a private temp file, the file's mode and an atomic rename. New over
  today's printed command: it re-reads the file just before the rename and refuses if it changed since it was read
  (the remaining race is stated in the README). `multi-link hook remove` takes multi-link's entries out the same way,
  so uninstall needs no hand edit. AGENTS.md's read-only rule for `~/.claude/` gets one narrow exception: these two
  commands, run on an explicit user action, may write the one settings file. Why Rust: one tested writer for the app
  and the CLI.
- **E4 Setup window in the app.** Shown on first launch and from the popover footer (`Setup…`). If the app runs from
  the DMG or a translocated copy it shows only "Move multi-link to Applications" (no hooks, login item or prompts
  before that). Rows, each with state and one button: Claude hooks (`hook apply`, after naming the file and the
  backup; `customized` / unreadable shown with what to do; "start a new Claude session to load them"); notifications
  (the request moves here from app start; green only on the Phase 20 rule `.authorized && alertSetting == .enabled`;
  otherwise `Open Notification Settings`; the watcher re-checks when this changes); start at login
  (`SMAppService.mainApp`: every status, `.requiresApproval` → `Open Login Items Settings`, errors shown, turn off
  too); terminal jump (`AEDeterminePermissionToAutomateTarget` for Terminal: polled without asking, asks only on the
  button; denied → how to re-allow). Rows re-check every 2 s while open (Rectangle) without ever prompting. Notch tip
  in the footer.
- **E5 Hooks follow the app.** Hooks call the bundled CLI's absolute path. If the app moves or is replaced, the app
  re-checks at launch and puts a dot on `Setup…`; `hook check` says `outdated`. README gets Uninstall: the setup
  window's "Remove hooks" (or `multi-link hook remove`), turn off start at login, delete the app. A deleted app leaves
  hooks pointing nowhere until then (stated in the README).
- **E6 Logo.** Board 21 shows 4 icon designs at 148/64/32/16 px, in a mock notification and Dock in light and dark,
  plus the setup window with its error states; the owner picks one and OKs the window. Shipped as `AppIcon.icns`
  (`iconutil` from a committed iconset rendered from the SVG source) and `CFBundleIconFile`. The menu-bar `ml` text
  item stays (board 19 I1).
- **E7 Assumptions to prove first (21.0 spikes).** The DMG is downloaded through Safari from a local web server (real
  quarantine), with a new bundle id per run (`dev.multi-link.spike21a`, `…b`, so no retained permission). (a) Opening
  from the mounted DMG, then from `/Applications` and `~/Applications` after Open Anyway; (b) the bundled CLI runs
  when the app spawns it, as a Claude Code hook, and from Terminal by absolute path, with no second block; (c)
  `SMAppService.mainApp` statuses and register / unregister for an ad-hoc app, and a real login launch (owner logs
  out and in once); (d) a never-seen bundle id gets the notification prompt from a button; (e) the packaged jump's
  Automation attribution (app, not Terminal) and `AEDeterminePermissionToAutomateTarget` without a prompt; (f) a
  second build of the same bundle id keeps notification and Automation permission. A failed (b) or (f) changes E1 /
  E5 (stop and ask), never a quarantine workaround. A fresh macOS user account for the 21.4 check is the owner's
  call (it needs an admin password).

Non-goals: notarization / Developer ID (owner: free first); putting the CLI on `PATH` from the app (deferred: an admin
link into `/usr/local/bin` has too many edge cases for this phase; cargo users already have it); choosing another
Claude config folder in the app; Intel Macs (arm64 only; the DMG says so); auto-update; a Homebrew cask; CI release
builds; Windows/Linux; changing the menubar contract or the TUI.

### Step 21.0 — Spikes, setup contract, board 21 (Claude)
- E7 (a)–(f) on this Mac; results and the `setup --json` contract (items, states, exit codes, which Swift row reads
  which item) pinned in design "Phase 21 decisions". Board 21 (`docs/boards/board21-logo.html`): the owner picks the
  logo and OKs the setup window.
- Files: `docs/design.md`, `docs/boards/board21-logo.html`, `PROGRESS.md`
- Verify: each spike's command and observed result recorded; the owner's logo pick and window OK recorded.
- Status (2026-11-13): done. (b) and (f) passed, so E1 and E5 stand. Amended from the results and the owner
  (design "Phase 21 decisions"): E2, every new version and every copy needs Open Anyway once (permissions do
  survive an update); E4, start at login moves to an "Open at login" popover checkbox turned on by "Turn on
  everything", and the terminal jump is not a row (macOS asks on first jump), so the window has two rows (Claude
  hooks, Notifications). The `setup --json` contract is pinned there. Icon C picked. Real login launch not checked
  (moves to 21.5).

### Step 21.1 — `multi-link setup`, `hook apply`, `hook remove` (Codex)
- Depends on: 21.0. E3, E5. Files: `crates/cli/src/**`, `crates/hook/src/**`, `crates/cli/tests/**`,
  `docs/output-schema.md` ("Setup"), `AGENTS.md` (the one exception), `PROGRESS.md`
- Verify: `TZ=UTC cargo test --workspace`, clippy `-D warnings`, `cargo fmt --check`; tests: `hook apply` writes the
  same bytes as today's printed command on every `hook check` fixture (missing, outdated, duplicate, customized
  events kept, absent file); refuses unreadable files and a file changed between read and rename, original bytes kept;
  backup private and present; a second apply is a no-op; write / rename failures leave the original; symlinked
  settings handled as `hook check` does; `hook remove` leaves only non-multi-link entries; `setup --json` writes
  nothing (fixture home byte-identical after) and matches the pinned contract; `setup` answered no changes nothing.

### Step 21.2 — App bundle: bundled CLI, icon, signing (Codex)
- Depends on: 21.1. E1, E6. Files: `apps/menubar/build.sh`, `apps/menubar/Info.plist`, `apps/menubar/Resources/**`,
  `apps/menubar/Sources/MenubarCore/BinaryLookup.swift`, `apps/menubar/Tests/**`, `PROGRESS.md`
- Verify, in `apps/menubar`: `swift test --disable-sandbox` → 0 failures (bundled CLI preferred over every lookup);
  `./build.sh` → both executables signed inside out, `codesign --verify --strict` on the CLI and the app, icon present
  (`CFBundleIconFile` resolves).

### Step 21.3 — App: setup window (Codex)
- Depends on: 21.2. E4, E5. Files: `apps/menubar/Sources/**`, `apps/menubar/Tests/**`, `PROGRESS.md`
- Verify: `swift test --disable-sandbox` → 0 failures (rows from a fake `setup --json`; fake notification and login
  sources for every state, as amended in 21.0; translocated copy shows only "Move to Applications"; polling never prompts;
  first launch shows the window once); `./build.sh` built and verified; styled screenshots of the window (all green,
  and with each error state) compared with board 21.

### Step 21.4 — `release.sh` and the DMG (Codex)
- Depends on: 21.3. E1, E2. Files: `apps/menubar/release.sh`, `.gitignore`, `PROGRESS.md`
- Verify: `apps/menubar/release.sh` → `apps/menubar/build/multi-link-<version>-arm64.dmg`; `hdiutil verify` passes;
  mounted, it holds the app (both executables verify, icon inside) and an `Applications` link; the copied app
  launches from `~/Applications` (non-quarantined smoke run).

### Step 21.5 — Docs, first-run real check, owner confirm (Claude)
- Depends on: 21.4. README: Install becomes "download, drag, Open Anyway, Setup", with the source build below;
  Uninstall; limits (unsigned, arm64 only, hooks after a deleted app, the hook-write race). Real check: the 21.4 DMG
  downloaded through Safari (real quarantine) under a new bundle id, through every setup row, an upgrade over it
  keeping permissions, one real login launch from "Open at login", and one real hand-off showing the notification with the new icon. `docs/history/phase21-check.md`.
  Owner confirm; the owner publishes the release.
- Files: `README.md`, `docs/history/phase21-check.md`, `PROGRESS.md`, `apps/menubar/Info.plist` (amended 2026-11-14:
  release version, Review log)
- Verify (whole phase): the Rust and Swift commands above, `release.sh`, the real-check items with their commands,
  the owner's answer recorded.
- Status (2026-11-14): done. Owner ran the checklist with Claude (items 1–15 pass; downloads via Chrome, real
  quarantine), recorded in `docs/history/phase21-check.md` "Owner answer". Phase 21 closed; publishing (item 17) is the owner's.

### Phase 22 — Release pipeline: CI, a Homebrew tap, multi-link in Terminal (Release 1.19)
Need (owner, 2026-11-14): after Phase 21's non-goals review, "CLI on PATH from the app, homebrew cask, and CI release
builds", skipping notarization, auto-update and Intel Macs. Today: no CI (`.github/` does not exist), so tests run only
on the owner's Mac and a release is `release.sh` plus a hand-run `gh release create`; a DMG user has no `multi-link`
command in Terminal (TUI, `open`, `hook check`) unless they also build with cargo; there is no `brew install`.
Desired state (needs): every push is tested on a clean machine; a release is "push a tag, check the draft, publish";
a developer installs with one familiar command and upgrades the same way; a DMG user can get `multi-link` in Terminal
in one copied command; the README states exactly what an unsigned app still costs (Open Anyway per version).
Comparables (web search, 2026-11-14, secondary sources): Stats and Rectangle (open-source menu-bar apps: GitHub Actions
builds a DMG on a tag, and a Homebrew cask points at the release asset; both are notarized); small unsigned apps in
their own taps add a Gatekeeper caveat to each cask (e.g. a `moonfruit/homebrew-tap` PR). Homebrew removed
`--no-quarantine` and, from 2026-09-01, ends official-tap support for casks that fail Gatekeeper (Homebrew 5 notes,
`Homebrew/brew#20755`, several tap PRs); the owner's Mac runs Homebrew 7.0.13 with no quarantine flag in
`brew install --help`. Whether Homebrew 7 still installs an unsigned cask from a third-party tap is **unconfirmed**
until 22.0's spike passes; nothing relies on it before then.

Decisions (amended after the Codex critique, Review log 2026-11-14):
- **R1 CI on every push.** `.github/workflows/ci.yml` on `push` to `main`, `pull_request` and `workflow_call`: one
  `macos-15` (arm64) job that prints and asserts `uname -m` = `arm64`, the selected Xcode and `swift --version` (6.2,
  chosen with `xcode-select`; the image defaults to Xcode 16.4) and the Rust toolchain, then runs exactly:
  `TZ=UTC cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo fmt --check`, `swift test --disable-sandbox` in `apps/menubar`, `./build.sh`. Why one macOS job: the app is
  macOS-only, public repos get macOS minutes free, and `release.sh` refuses non-arm64 hosts. Every action (GitHub's
  own included) pinned to a commit SHA; `permissions: contents: read`; `persist-credentials: false`; `concurrency`
  cancels superseded runs. Must pass from a fresh clone: `fixtures/raw/` is not in git.
- **R2 Release on a tag, published by the owner.** `.github/workflows/release.yml` on a tag matching
  `v[0-9]+.[0-9]+(.[0-9]+)?` (no prerelease tags): `tools/release-check.sh` fails unless the tag equals `v` +
  `CFBundleShortVersionString` and the tagged commit is reachable from `origin/main`; then the full R1 job runs on that
  exact commit (`workflow_call`); then `release.sh` builds the DMG and `<dmg>.sha256` holding the DMG's **basename**
  (made in its folder); then a **draft** release with exactly those two files (`gh release create --draft
  --verify-tag`; `contents: write` on that job only, event values passed through quoted env vars). Why draft:
  publishing stays the owner's action (CLAUDE.md), and a release the owner publishes by hand is what triggers R4 (an
  event caused by `GITHUB_TOKEN` would not). Same ad hoc signing as today.
- **R3 Own tap, cask with the CLI on `PATH`.** (Only if 22.0 says go.) A cask template in this repo
  (`packaging/homebrew/multi-link.rb`) rendered by `tools/render-cask.sh <version> <sha256> [--url <url>]` (`--url`
  only for the local test tap): the release-asset URL, `depends_on arch: :arm64`, `depends_on macos: :sequoia`
  (the `">= :sequoia"` form fails `brew style`, 22.0), `app "multi-link.app"`, `binary "#{appdir}/multi-link.app/Contents/MacOS/multi-link"` (Homebrew's documented form
  for a bundled CLI), `uninstall quit: "dev.multi-link.menubar"`, `zap` only multi-link's own preferences, and
  `caveats`: Open Anyway once after a fresh install (22.0: an upgrade keeps the approval when the designated
  requirement matches), "untick Open at login and run `multi-link hook remove` before uninstalling". No `login_item` stanza: the app registers with `SMAppService.mainApp`, which that stanza does
  not manage; the app's own checkbox does. An existing DMG install in `/Applications`: brew
  refuses (22.0); README says to quit and delete the DMG copy first (or `--adopt` at the same version); `--force` is
  never suggested (it deletes without a backup). Homebrew 7 refuses casks from an untrusted tap, so Install is
  `brew trust --cask jar-narvz/tap/multi-link` then `brew install --cask jar-narvz/tap/multi-link`. It lives in `jar-narvz/homebrew-tap`
  (`brew install --cask jar-narvz/tap/multi-link`). Why a tap: the official tap refuses un-notarized casks.
- **R4 The tap follows releases.** `.github/workflows/cask.yml` on `release: published`, serialized (`concurrency`,
  no cancel): refuses prereleases, tags not matching R2's pattern, and versions not newer than the tap's current
  cask; checks the release has exactly the DMG and its `.sha256` and that they match; renders the cask from the
  default branch's template (never code from the tag); pushes to the tap with `TAP_TOKEN` (fine-grained, contents
  read/write on the tap repo only), exposed only to the final push step. A rerun with the same version is a no-op.
  With no token it fails with a clear message and changes nothing. The owner creates the tap repo and token once.
- **R5 "Use in Terminal" for DMG users.** A line under the two setup rows (not a third row; it never counts in "N
  left", and Turn on everything never touches it). It checks two places, each reported on its own:
  `/usr/local/bin/multi-link` and `/opt/homebrew/bin/multi-link`, each `linked` (resolves to this app's bundled CLI),
  `other` (a file or link to something else: shown with its path, no command offered over it), `broken` (a dangling
  link), or absent. Any `linked` → "multi-link is linked at <path>". All absent → a **Copy command** button for
  `sudo mkdir -p /usr/local/bin && sudo ln -s <bundled CLI, shell-quoted> /usr/local/bin/multi-link` (no `-f`: `ln`
  refuses an occupied path, so a file created after the check is never overwritten). Also shown: "check with
  `command -v multi-link`", since the app cannot read a shell's `PATH` and an earlier entry (e.g. `~/.cargo/bin`) wins.
  The app never runs `sudo` or writes outside its own files. Why `/usr/local/bin`: it is in macOS's default
  `/etc/paths` (checked on this Mac). Why copy, not do: Phase 21 deferred the admin link for its edge cases; a visible
  command keeps the password prompt in Terminal (Ollama's surprise prompt was the comparable's weak spot). Hidden on
  the "Move to Applications" gate. README Uninstall gets the matching `sudo rm /usr/local/bin/multi-link`.
- **R6 One canonical CLI path.** `hook check` / `hook apply` / `hook remove` use `current_exe()` without resolving
  links (`crates/cli/src/hook.rs`), unlike `setup` (`canonicalize`); run through the brew or `/usr/local/bin` link
  they would write the link's path into the hooks. Fix: canonicalize in one helper used by both, tested through a real
  symlink against a scratch settings file, with the link named `multi-link` and with another name (22.0: another
  name is not recognized and every apply appends a copy). Hooks stay on the app's bundled path however the CLI is called.
- **R7 Release 1.19** is the first CI-built release: Info.plist `1.19`, tag `v1.19`, cask `1.19`. No throwaway dry-run
  tag (R2 refuses tags off `main`): CI's first remote run (22.5) is on `main` before any tag, and the release
  workflow's first run is the real `v1.19`, whose draft is not published until the owner has checked it.

Non-goals: notarization / Developer ID (owner, 2026-11-14); auto-update; Intel / universal builds; submitting to the
official `homebrew/cask` (needs notarization); a source-built CLI formula (it would avoid Gatekeeper for the CLI, but
needs Rust at install time and leaves out the app, which is the product; backlog if the cask is a no-go); Linux or
Windows CI; publishing crates; the app running `sudo`, editing shell profiles or cleaning hooks on uninstall; changing
the `setup --json` contract.

### Step 22.0 — Spikes and pins (Claude)
- (a) Runner: from the `actions/runner-images` macos-15-arm64 README, the Xcode path that ships Swift 6.2 and whether
  `rustup` / cargo are preinstalled; pin the `xcode-select` line, the toolchain setup and each action's commit SHA.
- (b) Homebrew 7 and an unsigned cask (owner OK needed: it installs through brew). Isolated from the owner's app: a
  build with a never-seen bundle id and app name (`dev.multi-link.check22`, `multi-link check22.app`, CLI link name
  `multi-link-check22`), v1 and v2 DMGs served from `127.0.0.1` over HTTP (so brew downloads them, not `file://`), a
  local test tap. Record: does `brew install --cask` install it; is it quarantined; does first launch need Open
  Anyway; does the `binary` link run before and after Open Anyway; does `brew upgrade` to v2 work and need Open Anyway
  again; what brew does when an app of that name already sits in `/Applications` (copied there first, as a DMG user
  would); does `brew uninstall` remove app and link; do `brew style` / `brew audit --cask` pass. Then uninstall,
  untap, delete the builds and the test id's defaults. A fresh macOS account or VM stays the owner's call.
- (c) Through a real symlink to the bundled CLI: what `setup`, `hook check` and `hook apply --settings <scratch>`
  report and write (confirms R6).
- Go/no-go for (b): if Homebrew refuses or breaks the unsigned cask, R3/R4 and Step 22.3 are dropped (the source-built
  formula goes to the backlog), the README says why, and R5 is the only `PATH` route; not a stop.
- Files: `docs/design.md` ("Phase 22 decisions"), `PROGRESS.md`
- Verify: each spike's command and observed result recorded; the pins and the go/no-go written down.

### Step 22.1 — Canonical CLI path and CI workflow (Codex)
- Depends on: 22.0. R1, R6. Files: `crates/cli/src/**`, `crates/cli/tests/**`, `.github/workflows/ci.yml`,
  `.gitignore` (one exception line for the Phase 9 fixture logs), the 13 untracked `fixtures/sessions-phase9/**/*.log`
  fixtures, `PROGRESS.md` (amended 2026-11-14, Review log)
- Verify: `TZ=UTC cargo test --workspace --locked`, clippy as in R1, `cargo fmt --check`; tests: `hook apply` /
  `hook check` / `setup` invoked through a symlink write and report the canonical target. Workflow: parses
  (`ruby -ryaml`), every action pinned to a 40-character SHA, `permissions`, `persist-credentials` and the version
  asserts present; `actionlint` passes if the owner OKs installing it (else noted, and the remote run in 22.5 is the
  check); in a fresh clone of HEAD with this step's files copied in (`git diff --name-only` plus new files), each
  `run:` step, run in order on this Mac, exits 0.

### Step 22.2 — Release workflow (Codex)
- Depends on: 22.1. R2. Files: `.github/workflows/release.yml`, `tools/release-check.sh`, `tools/tests/**`,
  `apps/menubar/release.sh` (only to write `<dmg>.sha256` with the basename), `PROGRESS.md`
- Verify: workflow checks as in 22.1; `tools/release-check.sh` tests with a scratch git repo: matching tag on a main
  commit → 0; mismatched version, prerelease-shaped tag, commit not on main → non-zero with a message;
  `release.sh` → DMG plus a `.sha256` that `shasum -a 256 -c` accepts from inside the DMG's folder; the `gh` call
  (checked with a stub `gh` on `PATH`) gets `--draft --verify-tag` and exactly two files.

### Step 22.3 — Homebrew cask and tap update (Codex; skipped on a no-go)
- Depends on: 22.2 and 22.0's go. R3, R4. Files: `packaging/homebrew/multi-link.rb`, `tools/render-cask.sh`,
  `tools/update-tap.sh` (cask.yml's logic; amended 2026-11-14, Review log), `tools/tests/**`,
  `.github/workflows/cask.yml`, `.github/workflows/ci.yml` (one step: render with test values and check), `PROGRESS.md`.
  The brew part of Verify (style, audit, install, uninstall) is Claude's: Codex's sandbox can't write Homebrew's folders
  or `/Applications`. Its test cask is the rendered one with only the token, app name, bundle id and `binary` target
  swapped for a never-seen check id (22.0 style), so the owner's `/Applications/multi-link.app` is never touched.
- Verify: the rendered cask for 1.18 equals a committed expected file and `ruby -c` accepts it; bad input (empty,
  non-hex sha, bad version, newer-than check failing) → non-zero; in a fresh 22.0-style local test tap (owner OK,
  isolated id), the rendered cask with `--url http://127.0.0.1…` passes `brew style` and `brew audit --cask`,
  installs, its CLI runs from `PATH`, uninstall removes app and link; `cask.yml`'s logic lives in a script tested with
  stub `gh` / `git`: rejects prereleases, older versions, a missing or mismatched sha, no `TAP_TOKEN`; same-version
  rerun is a no-op.

### Step 22.4 — "Use in Terminal" in the setup window (Codex)
- Depends on: 22.0. R5. Files: `apps/menubar/Sources/**`, `apps/menubar/Tests/**`, `PROGRESS.md`
- Verify: `swift test --disable-sandbox` → 0 failures (each place linked / other / broken / absent, mixed cases, a
  directory at the path, symlink chains, the copied command shell-quotes the path and has no `-f`, nothing shown on
  the gate, Turn on everything and "N left" unchanged); `./build.sh` built and verified; screenshots of the window in
  light and dark with each state, matching board 21's row style.

### Step 22.5 — First remote run (owner push, Claude checks)
- Depends on: 22.1–22.4. Owner pushes `main` (copy-paste command). Claude reads the run with `gh run list` /
  `gh run view --log-failed` (read-only) and fixes failures in this step, with Codex reviewing Claude's edits; then
  the owner pushes again. No tag yet. Owner-only, one time: create `jar-narvz/homebrew-tap` and the `TAP_TOKEN`
  secret (copy-paste commands; the token is made in the browser), skipped on a no-go.
- Files: `.github/workflows/**`, `tools/**`, `docs/history/phase22-check.md`, `PROGRESS.md`
- Verify: the CI run on the pushed `main` commit is green, its log shows arm64, Swift 6.2 and the five commands.

### Step 22.6 — Docs, Release 1.19, owner check (Claude)
- Depends on: 22.5. README: Install gets `brew trust --cask jar-narvz/tap/multi-link` + `brew install --cask jar-narvz/tap/multi-link`
  first (on a go), the DMG second,
  "Use in Terminal", a CI badge, a short Releasing section (bump Info.plist, tag, check and publish the draft), Uninstall
  (`/usr/local/bin` link, brew uninstall, hooks), and limits (Open Anyway per version for brew too; an earlier `PATH`
  entry wins; an existing DMG install and brew). Info.plist `1.19`. Owner, from `docs/history/phase22-check.md`: push, push
  tag `v1.19`, check the draft (two files, sizes), publish it, see the cask land in the tap at 1.19, install with brew
  (over the current app as 22.0 found), Open Anyway, `multi-link setup` from Terminal shows the bundled path, one
  hand-off banner. Release workflow failures found here are fixed in this step (`.github/workflows/**`, `tools/**`).
- Files: `README.md`, `apps/menubar/Info.plist`, `.github/workflows/**`, `tools/**`, `docs/history/phase22-check.md`,
  `PROGRESS.md`
- Verify (whole phase): the local commands above; `gh run list` showing CI, release and cask runs green; the published
  release and the tap's cask at `1.19`; the owner's answer recorded.
- Status (2026-11-17): done. Owner ran the checklist with Claude (items 1–9 pass: CI, release and cask runs green,
  v1.19 published, tap cask at 1.19, brew install, CLI via the brew link reports the bundled path, banner), recorded in
  `docs/history/phase22-check.md` "Owner answer". Phase 22 closed; a real `brew upgrade` waits for the next release.

### Phase 23 — A README a newcomer understands in a minute (docs only)
Need (owner, 2026-11-17): someone landing on the repo (a recruiter, or a developer who runs Claude Code and Codex)
understands within a minute what problem multi-link solves, what it does and who it is for, and can install it without
reading internals. Current state (audit 2026-11-17, `README.md` 601 lines): the opening is a release-by-release
changelog (1.1 … 1.19) instead of the problem; feature sections (home, repo view, step graph, live grid, loading
screen, retired pane) come before Install; Install mixes Homebrew, DMG, Terminal link, source build, uninstall and
hook-merge internals; the menu-bar section hard-codes `/Users/jarednarvaez/...` paths; "States and links", hook
exit codes and a ~100-line Limitations list sit inline. Nothing is wrong, it is in the wrong order and depth.
Non-goals: no code, test, workflow or behaviour change; no new screenshots or measurements (only existing images in
`docs/img/`, only numbers already in the repo with their source); no change to `docs/history/phase*-check.md`, `PLAN.md`
history or `docs/design.md`; no notarization, website or GIF.

### Step 23.1 — Rewrite README.md for the big picture; move the depth to docs/ (Claude)
- Before writing, look at about three well-regarded developer-tool READMEs (e.g. a CLI/TUI tool and a macOS
  menu-bar app distributed through a Homebrew tap): note what they put first, how short their install is, and what
  feels awkward. Record the 3 names and one line each in the PROGRESS entry.
- New `README.md` order, plain words, short sentences:
  1. Title, CI badge, one-sentence description.
  2. **Why**: the problem in 2–4 sentences (several Claude Code and Codex sessions across repos; you lose track of
     which one needs you, which Claude session handed work to which Codex run, and where each repo is in its plan).
  3. One existing screenshot (e.g. `docs/img/home-real.png` or the phase 6 fixture) with a one-line caption.
  4. **What it does**: 5–7 bullets in user terms (menu-bar app with waiting count and Codex-finished notifications,
     terminal dashboard with home / repo timeline / step graph / live grid, Claude → Codex links marked exact or
     guessed, open or jump to a session, JSON CLI). Each bullet may link to its detail section.
  5. **Who it's for / what you'd use it for**: 2–4 concrete use cases.
  6. **Install** (Quick start): requirements in one line (Apple silicon, macOS 15+); Homebrew as numbered steps
     (`brew trust --cask jar-narvz/tap/multi-link`, `brew install --cask jar-narvz/tap/multi-link`, open the app and
     Open Anyway once — why in one clause, Turn on everything, start a new Claude session); then "Or download the
     DMG" in ≤ 5 steps; then **Check it works** (`multi-link setup < /dev/null` → three `ok`/`installed` lines, and
     the `ml` icon). Uninstall, Use in Terminal for DMG users, switching from DMG to brew, build from source go to
     `docs/install.md` with one link line.
  7. **Using it**: menu bar in 3–4 lines; `multi-link tui` with the main keys as a small table; the JSON commands.
  8. **How it works** in ≤ 6 lines: reads Claude Code and Codex transcript files on your Mac, an optional Claude hook
     for exact links, nothing leaves your machine (project code makes no network calls), formats are undocumented.
  9. **Limitations**: the 5–8 that matter most to a user (macOS arm64 only, not notarized → Open Anyway, undocumented
     transcript formats, time-matched links can be wrong, Codex waiting unsupported, iTerm2 untested, brew upgrade
     not yet seen on a real install) and a link to the full list.
  10. **More**: links to the detail doc(s), design, PLAN/PROGRESS, releasing.
- Move, don't delete: every section of the current README that leaves `README.md` goes, reworded only where needed,
  to `docs/install.md` (install, Use in Terminal, DMG → brew switch, build from source, uninstall, hook setup and
  `hook check` details) or `docs/reference.md` (screens: home, repo view, step graph, live grid, loading screen;
  states and links; full Limitations and validation; Releasing). The retired Claude Code pane may shrink to one line
  in `docs/reference.md`. Replace `/Users/jarednarvaez/multi-link/` paths with repo-relative ones.
- Honesty: every number left in any of the three files keeps its existing source link; no new claims. Commands must
  match the cask and `docs/history/phase22-check.md` exactly.
- Files: `README.md`, `docs/install.md` (new), `docs/reference.md` (new), `PROGRESS.md`
- Verify (inline commands in the PROGRESS entry):
  - `grep -c '/Users/' README.md docs/install.md docs/reference.md` → `0` for each.
  - `awk '/^## /{n++} END{print n}' README.md` ≤ 10 and `wc -l < README.md` ≤ 200.
  - A one-off link check (python3 -I, in the scratchpad, not committed): every relative link and `#anchor` in the
    three files resolves to an existing file / GitHub-style heading slug → prints `0 broken`.
  - Coverage: every `##`/`###` heading of `git show HEAD:README.md` appears (same or recorded new name) in one of the
    three files, except the retired-pane section, listed → prints `0 missing`.
  - `grep -n 'brew trust --cask jar-narvz/tap/multi-link\|brew install --cask jar-narvz/tap/multi-link' README.md`
    → both present, and they match `docs/history/phase22-check.md` item 7.
  - No code changed: `git diff --stat` lists only the four files.
- Review: an adversarial reader who did not write it reads only the new README as a newcomer and reports (a) what
  multi-link is in one sentence, (b) anything confusing, (c) any install step that would fail; plus Codex (or the
  Claude-only reviewer) on the diff for lost content and claims without a source.
- Status (2026-11-17): done (`ca45ce0`, pushed by the owner). README 167 lines, 8 sections; depth moved to
  `docs/install.md` and `docs/reference.md`; Verify passed; Codex review round 2 clean. Phase 23 closed.

### Phase 24 — Two setup bugs fixed, shipped as Release 1.20 with the first real brew upgrade
Need (owner, 2026-11-17): a user is never shown an error when nothing is wrong, and never handed a "fix" command that
would point their hooks away from the app they installed; and a Homebrew user can upgrade without losing anything.
Current state: (1) the setup window keeps the orange "Notifications are not allowed for this application" line under a
green Notifications row until relaunch (Phase 21 check item 8): `Setup.swift` stores the transient denial from
`notifications.request()` in the shared `actionError`, which only a later button press clears. (2) `hook check` /
`setup` run from another copy of the CLI (e.g. `~/.cargo/bin/multi-link`) compare the hooks' binary path with their
own, call hooks owned by the installed app `outdated` / `fixable` and print a command (and `setup --yes` / `hook
apply` act on it) that repoints them to that copy (`crates/hook/src/settings.rs` status logic; found 2026-11-14).
(3) A real `brew upgrade` has never run: Phase 22's "not covered".
Non-goals: notarization; changing hook events, templates or the settings-write mechanism; other harnesses; any UI
redesign of the setup window beyond the two lines named; auto-update.

Decisions (critique below may amend):
- D1 Notification errors get their own field (`notificationError`), cleared on every refresh that reads the status as
  authorized with alerts enabled; `actionError` stays for hook actions only. Why: the error belongs to one row, and the
  row's own status is the truth once it is green.
- D2 A new per-event hook status **`other copy`** (amended after critique): a multi-link entry whose stored binary
  path, canonicalized when it exists, is not the running binary's canonical path, and is an existing, executable
  regular file outside `/Volumes/` and `AppTranslocation`. Ownership is separate from health: the tool never changes
  an `other copy` event's entry (even if `async` / `timeout` differ, which are reported in its details) and never
  repairs a duplicate containing one, unless `--take-over` is given; other events are repaired as today. Not a failure
  (exit 0 when every event is `ok` / `other copy`); no fix command. A stored alias that resolves to the running binary
  counts as the same path. A missing, dangling, non-executable or temporary path stays `outdated` (fixable), so a
  deleted app's hooks are still repaired. The tool never runs the other binary. Why: the hooks work as they are; only
  the user can say which copy should own them, so the tool reports owners and needs an explicit flag to move them.
- D3 The app owns its hooks (a new policy, not something R6 gives): `setup --json` adds `owners` (sorted unique paths
  of `other copy` events; empty otherwise). The setup window shows non-empty `owners` as amber "Hooks use another
  copy: <path>" (first path, "+N more"), counts it as not done, and its Turn on / Turn on everything always run
  `hook apply --take-over` (an explicit click); Remove stays flag-free. Why: a click is the user's choice, and the app
  should not show green while its own CLI isn't the one being called.
- D4 Release 1.20 goes through the Phase 22 pipeline unchanged; the owner's check includes `brew upgrade --cask
  multi-link` with no Gatekeeper prompt, which closes Phase 22's "not covered".

### Step 24.1 — Setup window: clear the stale Notifications error (Codex)
- Per D1. Add `notificationError` to `SetupModel`; `requestNotifications()` writes it instead of `actionError`;
  `refresh()` clears it when `NotificationStatus.green`; the view shows it under the Notifications row only.
- Files: `apps/menubar/Sources/MenubarCore/Setup.swift`, `apps/menubar/Sources/MenubarApp/SetupView.swift`,
  `apps/menubar/Tests/**` (the setup tests file), `PROGRESS.md`
- Notification actions stop clearing `actionError` (a hook error survives them).
- Verify: `(cd apps/menubar && swift test --disable-sandbox)` → all pass, including new tests reproducing item 8: a
  fake notifier whose `request()` throws, whose status reads denied on the next refresh (error kept) and authorized
  with alerts enabled on a later `pollTick()` → `notificationError == nil`; one that stays denied → error kept; a hook
  `actionError` set before a notification request and recovery → still set. `(cd apps/menubar && ./build.sh)` → exit 0.

### Step 24.2 — `other copy` hook status and `--take-over` in the CLI (Codex)
- Per D2. `crates/hook/src/settings.rs`: the new status per event with detail `owned by <path>` (plus any
  `async`/`timeout` drift); filesystem checks (exists, regular, executable, canonicalize) behind an injectable probe;
  `needs_fix` and the merged JSON leave `other copy` events byte-identical unless take-over is set. `crates/cli`:
  `hook check` prints them and, when nothing else needs fixing, a closing line naming the owner(s) and
  `multi-link hook apply --take-over`; exit 0. `hook apply --take-over`, `hook check --merged --take-over` and
  `setup --take-over` repoint them to the canonical running binary with the usual backup; bare `setup --take-over`
  still asks unless `--yes`. `setup --json` stays read-only and rejects `--take-over` (clap conflict, like `--yes`);
  it reports hooks `ok` and a new `owners` array when only `other copy` remains, `owners` alongside `fixable` /
  `attention` otherwise (always present, possibly empty).
- Files: `crates/hook/src/settings.rs`, `crates/hook/tests/**`, `crates/cli/src/hook.rs`, `crates/cli/src/setup.rs`,
  `crates/cli/src/main.rs`, `crates/cli/tests/**`, `docs/install.md` (hook states list), `docs/output-schema.md`
  (`owners`), `docs/design.md` (D2 contract, the binding one), `PROGRESS.md`
- Verify (from the repo root): `TZ=UTC cargo test --workspace --locked` → 0 failed, with new tests using a controlled
  second executable named `multi-link` in a temp dir: other copy → `other copy`, exit 0, no fix command, `apply` →
  `no change`, settings bytes unchanged, no backup; same plus `async` drift → still `other copy`, unchanged;
  `--take-over` → repointed to the canonical binary, backup made; missing / non-executable / `/Volumes/` path →
  `outdated` and repaired as before; alias symlink to the running binary → `ok`; two events with two different owners
  → `owners` has both; an `other copy` event next to a `missing` event → `apply` adds the missing one and leaves the
  other byte-identical; `setup --json --take-over` → usage error, no write. `cargo clippy --workspace --all-targets
  --locked -- -D warnings` and `cargo fmt --check` → exit 0. Never touches `~/.claude/settings.json`.

### Step 24.3 — The app takes over hooks on Turn on (Codex)
- Per D3. Decode `owners` in both layers (`SetupReport.Item` and `HooksSetup`); every predicate that treats hooks
  `ok` as done (row colour, remaining count, attention dot at launch, `turnOnHooks()` guard, Turn on visibility, Turn
  on everything) treats non-empty `owners` as not done. Arguments: Turn on / Turn on everything →
  `["hook","apply","--take-over"]` for every hooks state they act on; Remove → `["hook","remove"]` unchanged.
- Files: `apps/menubar/Sources/MenubarCore/Setup.swift`, `apps/menubar/Sources/MenubarApp/SetupView.swift`,
  `apps/menubar/Tests/**`, `PROGRESS.md`
- Verify: `(cd apps/menubar && swift test --disable-sandbox)` → all pass, with new tests: `ok` + owners → amber text,
  not counted done, Turn on visible, runner gets `["hook","apply","--take-over"]`; `fixable` + owners and `attention` +
  owners behave per the mapping; owners empty after the apply's refresh → green; Remove arguments unchanged.
  `(cd apps/menubar && ./build.sh)` → exit 0. A real run from the repo root: the built app's CLI
  `setup --json` with `CLAUDE_CONFIG_DIR` set to a temp dir whose hooks point at a temp executable named `multi-link`
  → `owners` lists it; `hook apply --take-over` there → `owners` empty.

### Step 24.4 — Release 1.20 and owner check (Claude)
- `apps/menubar/Info.plist` both keys `1.20`; README/`docs/install.md` version mentions and the brew-upgrade limitation
  (left as "not yet seen" until the owner's answer); `docs/history/phase24-check.md` with Claude's checks (all local Verify
  commands, a read-only `~/.cargo/bin/multi-link hook check` on the real settings showing `other copy` if that copy
  exists) and the owner checklist: push, CI green, tag `v1.20`, draft with 2 files, publish, tap cask at 1.20,
  `brew upgrade --cask multi-link` → no Open Anyway prompt, app opens at 1.20, setup window rows green with no stale
  line, `/opt/homebrew/bin/multi-link setup < /dev/null` → `cli: ok`, `hooks: ok`, `app: installed`, quarantine flag,
  one hand-off banner. The brew upgrade is persistence evidence only (notifications are already authorized there);
  the stale-error fix rests on 24.1's tests, recorded as such. Then README/install limitation updated from the answer.
- Files: `apps/menubar/Info.plist`, `README.md`, `docs/install.md`, `docs/reference.md`, `docs/history/phase24-check.md`,
  `PROGRESS.md`
- Verify (whole phase): all Rust and Swift commands above; `apps/menubar/release.sh` → DMG 1.20; the owner's answer
  recorded.
- Status (2026-11-17): done. Owner check all pass (`docs/history/phase24-check.md` "Owner answer"): v1.20 published, tap at
  1.20, first real `brew upgrade` with no Open Anyway prompt, setup window all green, banner. Phase 24 closed.

### Phase 25 — A demo GIF at the top of the README (docs only)
Need (owner, 2026-11-26): a recruiter landing on the repo sees multi-link working in the first few seconds, without
installing it. Current state: the README's top image is the loading screen (a splash, not the product); the screens
that show what it does (home, timeline, step graph, live grid) are still images further down or in `docs/reference.md`.
Decision (owner): the GIF replaces the loading-screen banner; the loading screen stays in `docs/reference.md`, where
it already is. Why a GIF recorded with VHS from a scripted tape: it is reproducible (`vhs tools/demo.tape`), so it can
be re-recorded after a UI change, and it runs on the committed synthetic fixture, so no real prompt or path shows.
`fixtures/sessions-phase14` is used because it alone shows all four screens with content (11 working sessions, a
confirmed and a matched-by-time link, a waiting session, a shared checkout).
Non-goals: no code, test or behaviour change; no new measurements; no change to fixtures; no menu-bar app recording
(it needs a screen recording of the real desktop, which would show real data); no hosting outside the repo.

### Step 25.1 — Record the demo with VHS and make it the README banner (Claude)
- `tools/demo.tape`: builds nothing; runs `TZ=America/Los_Angeles ./target/release/multi-link tui --root fixtures/sessions-phase14 --now
  2026-11-10T22:20:00Z --since all` hidden, then shows home → Enter (repo timeline) → `s` (step graph) → Esc → `l`
  (live grid), about 3 s each; writes `docs/img/demo-phase14-fixture.gif`. A comment says to run
  `cargo build --release -p multi-link` first.
- `README.md`: the banner image becomes the GIF, with alt text naming the four screens and a caption that it is the
  synthetic fixture.
- Files: `tools/demo.tape`, `docs/img/demo-phase14-fixture.gif`, `README.md`, `PROGRESS.md`
- Verify: `cargo build --release -p multi-link && vhs tools/demo.tape` → exit 0; `ls -l docs/img/demo-phase14-fixture.gif`
  → exists, under 2 MB; `grep -c 'demo-phase14-fixture.gif' README.md` → 1 and `grep -c 'loading-phase15-fixture.png'
  README.md` → 0; `grep -c 'loading-phase15-fixture.png' docs/reference.md` → 1; four frames extracted from the GIF
  show home, timeline, step graph and live grid, each with content.
- Status (2026-11-26): done. Codex review: 1 finding (host timezone), fixed by pinning `TZ`. Phase 25 closed.

### Phase 26 — Repo polish: license, `--version`, docs layout (no behaviour change for users)
Need (owner, 2026-11-26): someone landing on the public repo can tell they may use it, can tell which version they
run, and finds the user docs first. Current state (Claude audit, 2026-11-26): tests, clippy, fmt and CI are green, but
(1) there is no LICENSE, so GitHub shows no license and the code is legally "all rights reserved"; (2) `multi-link
--version` exits 2 ("unexpected argument"), and the Cargo workspace says `0.1.0` while the app is 1.20, so a bug report
cannot name the CLI version; (3) `docs/` lists 22 build-history files (`phaseN-check.md`, `phase2-hook.md`,
`phase0.md`) before the 4 user docs (`install.md`, `reference.md`, `design.md`, `output-schema.md`).
Decisions:
- D1 License is MIT (owner, 2026-11-26). Why: short and permissive, the norm for dev tools; the owner's goal is reuse
  and a portfolio, not copyleft. Copyright line: the owner's git name, year 2026.
- D2 `Info.plist`'s `CFBundleShortVersionString` stays the release source of truth (the release workflow already checks
  the tag against it). The Cargo workspace version mirrors it as semver: plist `1.20` ↔ Cargo `1.20.0`, plist `1.20.1`
  ↔ Cargo `1.20.1`. A Rust unit test compares the two on every CI run (release.yml runs the CI job on the tag commit too),
  so drift fails before a release, not after. Why not a `build.rs` that reads the plist: more moving parts for a value
  that changes once per release; a failing test with a clear message is enough.
- D3 History docs move with `git mv` to `docs/history/` (names kept), and every relative link to or from them is
  rewritten, including path strings in PLAN.md and PROGRESS.md. Why rewrite the logs: it is a mechanical path change,
  not a content change, and broken links in the build record would defeat keeping it. `docs/boards/` and `docs/img/`
  stay where they are.
Non-goals: no new CLI behaviour beyond `--version` / `-V`; no version shown in the menu-bar app or `setup` output; no
release (1.21 is not cut in this phase: the version bump only aligns Cargo with the already-shipped 1.20); no link
checker in CI; no rewording of history docs.

### Step 26.1 — Add the MIT license and ignore `.claude/` (Claude, docs only)
- `LICENSE`: the standard MIT text exactly as GitHub's template, with `[year]` → `2026` and `[fullname]` → `Jared Narvaez`.
- `README.md`: a short `## License` section at the end ("MIT, see [LICENSE](LICENSE)").
- `.gitignore`: `.claude/` (local Claude Code launch config, hand-off notes and worktrees; nothing in it is tracked).
- Files: `LICENSE`, `README.md`, `.gitignore`, `PROGRESS.md`
- Verify: `diff <(gh api licenses/mit -q .body | sed 's/\[year\]/2026/; s/\[fullname\]/Jared Narvaez/') LICENSE` → no
  output, exit 0 (a public GET, no repo data sent); `grep -c '](LICENSE)' README.md` → 1;
  `git check-ignore -q .claude/launch.json && echo ignored` → `ignored`; `git ls-files .claude | wc -l` → 0. After the
  owner pushes: `gh repo view --json licenseInfo -q .licenseInfo.key` → `mit` (recorded in PROGRESS.md when seen; not a
  gate for the commit).
- Status (2026-11-26): done (2607ca0). Verify re-run by the coordinator: LICENSE matches the template, `.claude/` ignored.

### Step 26.2 — `multi-link --version` reports the app's version (Codex)
- `Cargo.toml`: `[workspace.package]` `version = "1.20.0"` and `license = "MIT"`. Each `crates/*/Cargo.toml` adds
  `license.workspace = true`. `Cargo.lock` updates by `cargo build` only.
- `crates/cli/src/main.rs`: the top-level clap `#[command(...)]` gains `version`, so `--version` and `-V` print
  `multi-link 1.20.0` on stdout and exit 0. Subcommands do not gain the flag. Tests (existing `#[cfg(test)]` module):
  (a) for both `--version` and `-V`, `Cli::try_parse_from` yields `ErrorKind::DisplayVersion`, `use_stderr()` false,
  `exit_code()` 0, and rendered text exactly `format!("multi-link {}\n", env!("CARGO_PKG_VERSION"))`; (b) `multi-link
  overview --version` is rejected (not `DisplayVersion`); (c) a pure `plist_versions(text) -> Result<(String,String)>`
  that extracts `CFBundleShortVersionString` and `CFBundleVersion` by plain string search (no new crate), plus
  `semver_of("1.20") == "1.20.0"` / `semver_of("1.20.1") == "1.20.1"`, tested on in-memory samples: each key mismatched
  on its own, each key missing; (d) `plist_version_matches_cargo` reads `apps/menubar/Info.plist` via
  `CARGO_MANIFEST_DIR` and asserts both keys, normalized, equal `CARGO_PKG_VERSION`; its failure message names
  `apps/menubar/Info.plist` and `Cargo.toml` as the two files to bump. `Info.plist` is not edited.
- `docs/reference.md` → Releasing step 1: also set `version` in the root `Cargo.toml` (`1.21` → `1.21.0`); test (d)
  fails CI if they differ. `docs/reference.md` → Run: one line for `multi-link --version`.
- Files: `Cargo.toml`, `Cargo.lock`, `crates/{claude,cli,codex,core,hook,model,plan,tui}/Cargo.toml`,
  `crates/cli/src/main.rs`, `docs/reference.md`, `PROGRESS.md`
- Verify: `cargo build --release -p multi-link && ./target/release/multi-link --version; echo $?` → `multi-link 1.20.0`
  then `0`; `-V` → same; `cargo test --workspace` → all pass, including (a)–(d); `cargo clippy --workspace
  --all-targets -- -D warnings` → clean; `git diff --stat apps/menubar/Info.plist` → empty;
  `(cd apps/menubar && swift test)` → 48 pass (unchanged).
- Status (2026-11-26): done (243d429, Codex loop). Coordinator re-run: `--version` / `-V` → `multi-link 1.20.0`, exit 0; workspace tests pass; `Info.plist` untouched.

### Step 26.3 — Move build-history docs to `docs/history/` (Claude, docs only)
- Baseline first, on the unchanged tree: write `tools/check-links.py` and run it. Any old broken link in a file this
  step names is fixed here; one in a file it does not name stops the step for a Files amendment.
- `mkdir docs/history`, then `git mv` the 22 history files (Phase 0 findings, the Phase 2 hook notes and every
  phase-N owner check) into it, names kept.
- Two kinds of reference, handled differently:
  - Markdown link destinations (`[text](dest)`, images too), resolved from the file that holds them: links to a moved
    file are repointed (`docs/` files → `history/<name>`, root files → `docs/history/<name>`); links inside moved files
    to anything outside `docs/history/` gain one `../`; links between history files stay bare.
  - Repo-root path strings in backticks or prose (mostly PLAN.md and PROGRESS.md): an old history-doc path becomes
    `docs/history/<name>`; every other root path (`fixtures/…`, commands) is left alone.
- `docs/history/README.md`: one paragraph ("owner checks and Phase 0 findings, one file per phase, kept as the build
  record") and a link list of the files in phase order.
- `tools/check-links.py`: for every `*.md` on disk (working tree, so new files count) outside `fixtures/`, `target/`,
  `.claude/` and `apps/menubar/.build/`, finds Markdown link and image destinations outside inline code and fenced
  blocks; skips `http(s):`, `mailto:` and fragment-only (`#…`) links; strips `#anchor`; reports each destination that is
  not an existing file or directory as `file:line: dest` and exits 1 if any, else prints `check-links: N links ok`.
  `tools/tests/check-links.sh` builds a temp tree and asserts: a good link passes, a broken link fails with its line,
  a link inside backticks and one inside a fence are ignored, an image link is checked, an `https:` link is skipped.
- Files: `docs/history/*` (22 moved + `README.md`), `README.md`, `docs/{design,install,output-schema,reference}.md`,
  `PLAN.md`, `PROGRESS.md`, `AGENTS.md` / `CLAUDE.md` (only if they hold such references), `tools/check-links.py`,
  `tools/tests/check-links.sh`
- Verify (on the finished working tree, before commit): `sh tools/tests/check-links.sh` → exit 0;
  `python3 -I tools/check-links.py` → exit 0; `ls docs/*.md` → exactly `design.md install.md output-schema.md
  reference.md`; `ls docs/history | wc -l` → 23; after `git add -A docs/` (only `docs/`):
  `git diff --cached -M --name-status HEAD -- docs/ | grep -c '^R'` → 22 (each `docs/<name>` →
  `docs/history/<name>`; `R100` only for files the rewrite left untouched, the rest `R9x`), the only
  `A` is `docs/history/README.md`, and there is no `D`; `git grep -nE 'docs/phase[0-9]' -- '*.md' ':!fixtures'` → no output (stale root paths gone).
- Status (2026-11-26): done (f12eaba, Codex review 2 rounds). All 22 moves are renames, but only 4 are `R100`: the other 18 are R094–R099 because the step itself rewrites links inside the moved files, so the "R100 → 22" Verify contradicted the step's own rule. The intent (renames, not delete + add) holds. Phase 26 closed.

### Phase 27 — multi-link in a browser tab on this Mac (Release 1.21)
Need (owner, 2026-11-30, backlog "web browser app"): "see what's working, waiting and done in every repo from a
browser, on this Mac now and on my phone later." Owner's choices (2026-11-30): **read-only plus Copy id** (no endpoint
that runs commands); eventually **phone on LAN**, the **repo timeline / step graph** and **browser notifications**.
This phase is the MVP those build on: the menu-bar view, live, in a localhost tab. Current state: the same data is in
the menu-bar popover (small, Mac only) and the TUI (needs a terminal); nothing reaches a browser or another device.
Comparables (from their READMEs, not tried, 2026-11-30): codedash and CrewView (localhost dashboards that read
`~/.claude` / `~/.codex`; flat session lists, no hand-off links), cocomon (Claude only; `--host 0.0.0.0` plus a QR code
for the phone, no auth mentioned), Agent Console (warns that plain HTTP on a LAN IP is only for a trusted network and
suggests a TLS proxy). What works: one command, a URL, no install. What's weak: binding to every interface with no
token, and lists that don't show which Codex run belongs to which Claude session. multi-link adds the hand-off tree,
PLAN.md steps and the waiting-first order, all already in the `menubar` contract.

Decisions:
- **W1 The server is `multi-link web`, in the Rust CLI.** Why Rust, not the Swift app: the phone phase needs a server
  that runs without the menu-bar app, and the CLI already builds the report; Swift would duplicate the scanner or wrap
  the CLI. Flags: `--port <n>` (default 4747; `0` picks a free port), `--root` / `--now` (fixture mode, as `menubar`),
  `--open` (opens the URL with `/usr/bin/open`). It prints `multi-link web: http://127.0.0.1:<port>/` on stdout as its
  first line, then logs one line per request error on stderr; Ctrl-C stops it.
- **W2 Same contract, no new rules.** The page shows the `menubar` report `v: 1` exactly (docs/output-schema.md →
  Menubar). The server runs the watcher pass in-process on one thread (one warm `Scanner`, 3 s, same change rule and
  `tick` / `error` lines, never `--notify` and never claims markers), keeps the latest report, and fans lines out.
  Why: labels, states and order stay decided once, in Rust, as for the app (Phase 19 M1); the browser holds no state
  rules. Refactor: `menubar.rs`'s pass closure becomes a reusable `MenubarSource`, and `rows.rs`'s `watch_passes`
  splits into a pure per-scan transition (`WatchState::step(scan result) → lines`, holding the comparison, forced
  full report after an error, and tick) that the stdout watcher and the web source both call; the parent-pid loop,
  marker claims and stdout writes stay in the stdout watcher only. `web` has no parent-pid rule (it runs until
  Ctrl-C) and a client's broken pipe only drops that client, never the source. `menubar`'s answer keys and its
  parent-exit and marker tests stay unchanged.
  **State the source keeps:** the latest successful projection (full report, with its own fresh `now` and phrases,
  updated on every successful scan even when no line is emitted) and the latest scan status (ok, or the error text).
  A new client's snapshot is that projection as one full report, followed by the error line when the latest scan
  failed; `/api/menubar` returns the projection (503 `{"v":1,"error":"starting"}` before any success, 503 with the
  error line if no scan has ever succeeded).
- **W3 Routes (all GET; anything else 405).** `/` → `index.html`; `/app.mjs`, `/main.mjs`, `/app.css`, `/icon.svg` → embedded files;
  `/api/menubar` → the latest report as JSON (503 `{"v":1,"error":"starting"}` before the first scan);
  `/api/events` → Server-Sent Events (`Content-Type: text/event-stream`): headers flushed at once, then the snapshot,
  then each watcher line, each as compact JSON framed `data: <line>\n\n` and flushed, plus a `: ping\n\n` comment
  after 15 s without an event. Before any scan the stream sends `data: {"v":1,"error":"starting"}`. Registering a
  subscriber and capturing its snapshot happen under one lock, so no update is lost or arrives before an older
  snapshot. Every other path 404. Responses carry `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer`, `Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; object-src
  'none'; base-uri 'none'` (so no other site can frame the page and run it), and no CORS headers. Why SSE, not WebSocket or polling: one-way, auto-reconnects in every browser, plain
  HTTP, and maps one-to-one onto the watcher's NDJSON lines.
- **W4 Localhost only, guarded against other websites.** Bind `127.0.0.1` only (never `0.0.0.0`; LAN is Phase 28).
  The guard runs before method and path handling: a request needs exactly one `Host` header equal to
  `127.0.0.1:<bound port>` or `localhost:<bound port>` (the real port, also with `--port 0`; no suffix or prefix
  matching), else 421 with no report data; a request carrying an `Origin` header that is not `http://127.0.0.1:<port>`
  or `http://localhost:<port>` gets 403. So a malicious page using DNS rebinding cannot read prompt text, and the page
  is read-only, so there is nothing to forge (no CSRF surface). Accepted limit, documented: another local user account on this Mac can read the page while it runs. Rule
  change: AGENTS.md "No network calls" becomes "No outbound network calls; `multi-link web` only listens on loopback".
- **W5 HTTP library: `tiny_http`.** Why: the workspace is synchronous (no tokio); tiny_http is small, sync, handles
  parsing and chunked streaming, one thread per SSE client is fine for a handful of tabs. Rejected: axum/hyper (pulls
  an async runtime for a one-user server), hand-written HTTP on `TcpListener` (parsing bugs are security bugs). Cap
  of 16 concurrent SSE clients; the 17th gets 503. Each client has a bounded queue (32 lines); the source publishes
  without blocking, and a client whose queue is full or whose write fails is dropped and its slot released at once,
  on every exit path. Its writer thread may stay blocked until the peer closes (no write timeout: Step 27.0 spike).
  A stalled client never delays scanning or other requests.
- **W6 The page: plain HTML, CSS and one ES module, embedded with `include_str!`.** No npm, no bundler, no framework,
  no CDN (CSP blocks it anyway, and the tool works offline). Why: three small files are easier to review and explain
  than a toolchain, and the binary stays one file. `app.js` exports a pure `render(report) → HTML string` (escaping
  every value) and a pure `reduce(state, line) → state` (report / tick / error / recovery: an error keeps the last
  rows and sets the status; recovery clears it), both tested with `node --test`, no packages. The module is
  `app.mjs` so Node and browsers both read it as an ES module with no `package.json`; DOM and `EventSource` set-up
  live in a separate `main.mjs` so importing `app.mjs` touches no browser API. `index.html` declares
  `<meta charset="utf-8">`. **Layout W-B (owner, 2026-11-30)**, target `docs/boards/board27-mockup-b.html`: repo
  cards placed by shortest column (`place`, pure); quiet repos collapse to their header; active cards show every
  waiting / stale session plus at most 2 working ones, then `+N more working · M recent`; Codex rows show `said`,
  others `asked`; a Hide prompts switch; open cards and the switch kept per browser (design "Phase 27 decisions" →
  W6 W-B cards, row text, placement, state). Layout from board 27
  (27.0, W-B): header `name · step <id> <title> (+N)`, rows with hand-off children (`└`, `exact` /
  `likely`), the menu-bar app's state symbols and palette, light and dark (`prefers-color-scheme`). Tab title
  `(<waiting>) multi-link` when waiting > 0; a status line `checked Ns ago` / `reconnecting…` / `error: …` that keeps
  the last data. Copy id per row (`navigator.clipboard`, secure on localhost). The layout is responsive down to
  360 px wide (Phase 28 still needs auth, transport and a clipboard fallback).
- **W7 Release 1.21** through the Phase 22 pipeline unchanged; the cask already links the bundled CLI, so
  `multi-link web` works from Homebrew with no packaging change.

Non-goals: LAN and phone access, tokens, HTTPS (Phase 28); repo timeline and step graph (Phase 29); browser
notifications (Phase 30); opening or acting on sessions; starting the server from the menu-bar app; launch at login;
protecting the page from other local user accounts; Windows and Linux.

Later phases (ordered, planned one at a time after this one closes; each gets its own critique):
- **Phase 28 — Phone on LAN.** `multi-link web --lan` binds the Mac's LAN address too; a random token per launch,
  shown as a URL and a terminal QR code, required on every request (then a `HttpOnly; SameSite=Strict` cookie);
  `Host` must be the LAN IP or loopback. Open decision for the owner then: plain HTTP on a trusted home Wi-Fi
  (anyone on the network who can sniff traffic sees prompt text) vs a self-signed HTTPS certificate (iPhone trust
  steps) vs documenting Tailscale. Copy id needs a non-clipboard fallback over plain HTTP.
- **Phase 29 — Repo timeline and step graph.** A repo page from `overview` (plan steps, rows) and a step page from
  `graph` (parts in time order), as new read-only routes over existing contracts.
- **Phase 30 — Browser notifications.** Codex-done notices in the Mac's localhost tab via the Notification API while
  the tab is open, claiming the same `notified/` markers so a run is announced once whether the menu-bar app or the
  tab sees it first. Phone push is out: iOS web push needs HTTPS, a home-screen install and an outbound push service,
  which breaks "no outbound network calls".

### Step 27.0 — Board 27, design pins, HTTP answer keys (Claude)
- Board 27 (`docs/boards/board27-web.html`, also a claude.ai artifact) built from `fixtures/expected/menubar/
  multi-repo.json`: 2–3 layouts at desktop and 375 px width, light and dark. **Owner picks one (stop and ask).**
- Spike (scratch, never committed): tiny_http serves SSE to Safari and Chrome on `127.0.0.1` with reconnect after a
  server restart; binding loopback raises no macOS firewall prompt; a rebinding-style request with `Host: evil.test`
  gets 421.
- Pins in `docs/design.md` → "Phase 27 decisions" (W1–W7, route table, headers, Host rule, SSE framing, client cap).
  AGENTS.md rule text (W4). Keys: `fixtures/expected/web/check.sh` starts `TZ=UTC cargo run -- web --port 0 --root
  fixtures/sessions-phase14 --now 2026-11-10T22:20:00Z` in the background, waits (≤ 30 s) for the flushed URL line,
  polls `/api/menubar` until 200 (≤ 30 s, 503 allowed meanwhile), every `curl` with `--max-time 5`, then checks:
  `/` 200 `text/html`; `/api/menubar` equals `fixtures/expected/menubar/multi-repo.json` after the same `jq -S`
  normalization `menubar/check.sh` uses (byte equality stays in the Rust tests); `/nope` 404; `POST /` 405;
  `Host: evil.test` 421; a foreign `Origin` 403; the W3 headers on a 200. A `trap` kills and waits for the server's pid
  on every exit.
- Files: `docs/boards/board27-web.html`, `docs/boards/board27-mockup-{a,b,c}.html`, `docs/design.md`, `AGENTS.md`,
  `fixtures/expected/web/check.sh`, `PROGRESS.md`
- Verify: `sh fixtures/expected/web/check.sh` → exit 2, "web subcommand missing" (keys ahead of code); `TZ=UTC cargo
  test --workspace` → 763 passed, 1 ignored (unchanged); the owner's board choice recorded in PROGRESS.md.

### Step 27.1 — `multi-link web`: server, routes, guard, SSE (Codex)
- Depends on: 27.0. W1–W5.
- Files: `Cargo.toml`, `Cargo.lock`, `crates/cli/Cargo.toml` (`tiny_http`), `crates/cli/src/web.rs` (new),
  `crates/cli/src/menubar.rs` (extract `MenubarSource`), `crates/cli/src/rows.rs` (extract `WatchState::step`),
  `crates/cli/src/main.rs` (subcommand),
  `crates/cli/web/{index.html,app.mjs,main.mjs,app.css,icon.svg}` (placeholder page: the raw report in a `<pre>`),
  `crates/cli/tests/web.rs`, `docs/output-schema.md` (Web), `docs/reference.md` (Run), `PROGRESS.md`
- Verify, from the repo root: `TZ=UTC cargo test --workspace` (0 failed), `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo fmt --check`; `sh fixtures/expected/web/check.sh` → exit 0; `fixtures/expected/menubar/check.sh`
  → exit 0 (contract unchanged); `crates/cli/tests/menubar.rs` and the menubar parent-exit and marker tests pass
  unchanged. Tests on an ephemeral port with a real `TcpStream`: every W3 route and status; the Host guard before
  method and path (missing, duplicate, conflicting, wrong host, wrong port, `127.0.0.1:<port>.evil.test`, foreign
  Host on POST and on `/api/events`; `localhost:<port>` accepted); foreign `Origin` 403; W3 headers on every
  response incl. `frame-ancestors 'none'`; SSE parsed into events: `starting` before the first scan, snapshot first,
  then a change line after a fixture file changes, ping after an idle deadline (test clock); unchanged scans refresh
  the snapshot's `now`; a failed scan gives a reconnecting client snapshot + error, and recovery a forced full
  report; 16 stalled clients do not stop scanning or a plain GET, the 17th gets 503, dropping one frees a slot; the
  server never creates `notified/`; the listener's local address is `127.0.0.1`.

### Step 27.2 — The page to board 27 (Codex)
- Depends on: 27.1. W6 and the owner's board 27 choice.
- Files: `crates/cli/web/{index.html,app.mjs,main.mjs,app.css,icon.svg}`, `crates/cli/web/tests/render.test.mjs`,
  `crates/cli/tests/web.rs` (embedded files served), `.github/workflows/ci.yml` (`actions/setup-node` pinned to Node
  22, `node --version`, then `node --test 'crates/cli/web/tests/*.test.mjs'`), `PROGRESS.md`
- Verify: `node --test 'crates/cli/web/tests/*.test.mjs'` → 0 failures: `render` of the five report keys `multi-repo.json`,
  `open-actions.json`, `phase9-early.json`, `phase9-noon.json`, `waiting-quiet.json` (not `watch-script.json`, a
  script): repo order, step header with `+N`, children with `exact` / `likely`, title text with the waiting count,
  empty report message, HTML escaping of a `<script>` label; W-B rules on `multi-repo.json`: quiet repo-r / repo-s
  header-only with `3 sessions` / `1 session`, repo-m shows 2 working rows and `+1 more working · 2 recent`,
  repo-n's waiting row shown, an `open` set shows every row and `Show less`, a synthetic card with 3 waiting rows shows
  all 3, `said` beats `asked` for Codex rows only, prompts hidden removes both; `place([3,9,1,4,1,1], 3)` →
  `[[0,4,5],[1],[2,3]]`, `place([2,2,2], 2)` → `[[0,2],[1]]` (ties leftmost), `n = 1` keeps report order;
  `reduce` over report → tick → error → recovery keeps the rows and moves the status and title correctly; the 27.1
  Rust commands;
  Claude's styled render: `multi-link web --root fixtures/sessions-phase14 --now …` in the built-in browser at desktop
  and 375 px, light and dark, screenshots compared with the picked board 27 option, no console errors, no
  horizontal scroll at 375 px.

### Step 27.2b — Terminal style and the app icon (Codex)
- Depends on: 27.2. Owner approved the terminal-style prototype and asked that the tab icon be the app's own icon
  (2026-12-01). Design: "Phase 27 decisions" W6 page. Target `docs/boards/board27-mockup-t.html` (Claude, this step's
  plan commit): the board's `<style>` minus its `.bar` / `.stage` board rules is the stylesheet to ship.
- Scope: `app.css` replaced by the board's stylesheet (tokens on `:root`, dark under `prefers-color-scheme` guarded by
  `:root:not([data-theme="light"])` and again under `:root[data-theme="dark"]`); `icon.svg` replaced by the bytes of
  `apps/menubar/Resources/AppIcon.svg`. No change to `app.mjs`, `main.mjs`, `index.html`, render rules or tests'
  W-B expectations. Not in scope: a theme switch on the page, web fonts (none may load: CSP and no outbound calls).
- Files: `crates/cli/web/app.css`, `crates/cli/web/icon.svg`, `crates/cli/tests/web.rs` (one test: served
  `/icon.svg` equals `apps/menubar/Resources/AppIcon.svg`, read at test time from `CARGO_MANIFEST_DIR/../../apps/…`),
  `PROGRESS.md`
- Verify: `cmp crates/cli/web/icon.svg apps/menubar/Resources/AppIcon.svg` → exit 0; `node --test
  'crates/cli/web/tests/*.test.mjs'` → 17 pass, 0 fail (unchanged); `TZ=UTC cargo test --workspace` → 0 failed (one
  more web test); `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` clean;
  `sh fixtures/expected/web/check.sh` → 17 ok (Claude, outside Codex's sandbox); `grep -c 'box-shadow\|gradient\|transition'
  crates/cli/web/app.css` → 0. Claude's styled render: fixture `multi-link web` in the built-in browser at 1280 px
  and 375 px, light and dark, compared with `board27-mockup-t.html`; tab icon shows the app icon; no console errors
  (no CSP violations), no horizontal scroll at 375 px.

### Step 27.3 — Real check, docs, Release 1.21, owner check (Claude)
- Depends on: 27.2. `multi-link web --open` against real `~`: rows match the menu-bar popover at the same moment;
  a waiting count appears in the tab title and clears; killing and restarting the server shows `reconnecting…`, then
  live data; Copy id copies; `curl -H 'Host: evil.test'` → 421. README "Using it" gains a short browser section;
  Limitations gain the local-accounts note. `apps/menubar/Info.plist` and `Cargo.toml` to `1.21` / `1.21.0`;
  `docs/history/phase27-check.md` with Claude's checks and the owner checklist (push, CI green, tag `v1.21`, publish,
  `brew upgrade --cask multi-link`, `multi-link web --open` shows real repos). **Owner: release and use it (stop and ask).**
- Files: `README.md`, `docs/install.md`, `docs/reference.md`, `docs/history/phase27-check.md`, `docs/history/README.md`,
  `apps/menubar/Info.plist`,
  `Cargo.toml`, `Cargo.lock`, `PROGRESS.md`
- Verify (whole phase): `TZ=UTC cargo test --workspace` (0 failed), `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo fmt --check`; `sh fixtures/expected/web/check.sh` → exit 0 (27.0's "missing" exit 2 no longer
  holds); `fixtures/expected/menubar/check.sh` → exit 0; `node --test 'crates/cli/web/tests/*.test.mjs'` → 0 failures;
  `(cd apps/menubar && swift test)` → 48 pass (unchanged); `python3 -I tools/check-links.py` → exit 0;
  `apps/menubar/release.sh` → DMG 1.21; the owner's answer recorded.

### Step 27.3b — Release survives a macOS runner shortage (Claude)
- Why: Release run 46769391783 (tag `v1.21`, 2026-12-01) failed with no code error: its reusable `ci / test` job
  was "not acquired by Runner of type hosted even after multiple attempts" and GitHub cancelled it after 15 min
  (annotation: macOS arm64 capacity). The same commit had passed CI on `main` 20 min earlier (run 46766276298).
  The Release workflow queued three macOS jobs in a row (check, a full CI re-run, release), so each tag took three
  chances on a macOS runner, and one of them only repeated work already done.
- Scope: `release.yml` drops the `ci` re-run. A new `gate` job on `ubuntu-latest` (plenty of capacity) runs
  `tools/ci-gate.sh`, which asks the GitHub API for CI runs of the tagged commit pushed to `main`: any success → pass;
  any queued or running → wait and ask again (default every 30 s, up to 45 min); otherwise (none, or all failed or
  cancelled) → fail with a message saying to re-run CI on `main`. The `check` job's tag checks move into the
  `release` job (they need `PlistBuddy`, so macOS), leaving one macOS job per release. A shape test fails if
  `release.yml` runs more than one macOS job or calls `ci.yml` again.
- Not in scope: auto-retrying runner failures (GitHub has no setting for it, and a retry loop could spin without
  bound); the one remaining macOS job can still hit the shortage, the remedy is `gh run rerun <id> --failed`.
- Files: `.github/workflows/release.yml`, `.github/workflows/ci.yml` (one step runs the new test; unused
  `workflow_call` removed), `tools/ci-gate.sh`, `tools/tests/ci-gate.sh`, `docs/reference.md` (release steps),
  `PROGRESS.md`
- Verify: `sh tools/tests/ci-gate.sh` → all PASS, exit 0; `sh tools/tests/release.sh` → exit 0 (unchanged);
  `actionlint` → no output, exit 0. On GitHub (owner, after push): the next tag's Release run shows jobs `gate`
  (ubuntu) and `release` (macOS) only.

### Phase 28 — multi-link on my phone, through Tailscale (Release 2.1, was 1.23; on hold for Phase 29 since 2026-12-12)
Need (owner, 2026-11-30, restated 2026-12-12): "see what's working, waiting and done in every repo from my phone",
with the phone and the laptop on the same connection. Current state: `multi-link web` (Phase 27) serves the page on
`127.0.0.1` only and refuses any other `Host`, so a phone cannot reach it; the page is already responsive to 360 px.
The page shows prompt text, so how the phone reaches it is a security decision, not only a transport one.
Comparables (Phase 27 list): cocomon binds `0.0.0.0` with a QR code and no auth; Agent Console warns that plain HTTP
on a LAN IP is only for a trusted network and suggests a TLS proxy. What's weak in both: prompts in clear text on
whatever Wi-Fi the laptop is on, and no idea who else can connect.
**Owner's choice (2026-12-12): Tailscale** (over plain HTTP + token, self-signed HTTPS, or HTTP plus a Tailscale doc).
Why it wins: the server stays loopback-only (W4 unchanged, AGENTS.md unchanged), Tailscale gives real HTTPS and lets
in only devices the tailnet's access rules allow (a personal tailnet with default rules: the owner's own devices), it works on networks that block device-to-device traffic (campus Wi-Fi) as well as
at home, and multi-link adds no TLS, token or LAN code. Cost: the owner installs a third-party app on the Mac and the
iPhone and signs in; that is an owner step.

Decisions:
- **P1 Transport is `tailscale serve`, run by the owner.** `tailscale serve --bg http://127.0.0.1:4747` makes
  `https://<mac>.<tailnet>.ts.net/` proxy to the loopback server; the audience is whoever the tailnet's access rules
  let reach the Mac's HTTPS port. 28.0 confirms the tailnet has one user (the owner) and no shared nodes before real
  prompts go through it; README states the audience as "anyone on your tailnet". multi-link never runs, configures or
  detects Tailscale (no new process calls, no outbound calls). `--bg` survives restarts, so the forward outlives
  `multi-link web` (the phone then gets a Tailscale error page, harmless); stopping the page and removing the forward
  are separate commands. The undo is scoped to this one forward (`tailscale serve --https=443 off`, never `serve
  reset`, which clears unrelated Serve config), run after checking `tailscale serve status`. How to get the name:
  pinned by 28.0 (e.g. `tailscale status --json` → `.Self.DNSName`). Every owner command is one copy-paste line.
- **P2 The guard learns one more host, only when asked.** Assumption until 28.0 (upstream source, per the Codex
  critique): Tailscale forwards the browser's `Host` (`<mac>.<tailnet>.ts.net`), which today's guard answers with 421.
  New flag `multi-link web --allow-host <name>` (exact DNS name, no port, no wildcard, one name) adds `<name>` to the
  `Host` allow-list and `https://<name>` to the `Origin` allow-list. Host and Origin become two separate sets
  (loopback Origins stay `http://` only; the tailnet Origin is `https://` only), so extending one list cannot admit
  the wrong scheme. No CORS headers are added. Loopback hosts stay allowed; nothing else changes; the
  first stdout line stays the loopback URL and a second line prints `multi-link web: also https://<name>/`. Why a flag
  and not "accept any `*.ts.net`": the guard exists against DNS rebinding, and an exact name keeps it exact. If 28.0
  shows Tailscale rewrites `Host` to `127.0.0.1:4747`, P2 shrinks to the `Origin` entry (or nothing) and the step
  says so.
- **P3 Never on the public internet.** `tailscale funnel` would publish the page to anyone. Docs say never run it
  for multi-link. Upstream source (per the Codex critique) strips incoming copies and sets `Tailscale-Funnel-Request:
  ?1` on Funnel traffic. If 28.0 confirms that in the owner's installed version, the server answers any request
  carrying that header 403 before Host, Origin and routing (defense in depth, not a guarantee against every public
  proxy set-up). If not confirmed, it stays a documented limitation, not code.
- **P4 Copy id uses the real clipboard on the phone** (HTTPS is a secure context); the Phase 27 fallback box stays
  for anything else. No page code change is planned; 28.2 checks the phone layout against board 27 mockup T at 375 px.
  A failed phone check blocks the release: Claude plans a fix step (28.1b, naming the page files) before any repair.
- **P5 Release 2.1** (was 1.23) through the Phase 22 pipeline, now with Step 27.3b's `gate` → `release` flow.

Non-goals: binding a LAN address, tokens, QR codes, self-signed TLS (all made unnecessary by P1); starting the server
from the menu-bar app or at login (the Mac must be awake and `multi-link web` running; README says so); Tailscale
Funnel or any public URL; per-user checks with Tailscale identity headers (the tailnet is the owner's own devices);
Android-specific checks; changing the page's look.

### Step 28.0 — Tailscale spike and pins (Claude, owner installs)
- **Owner first (stop and ask):** install Tailscale on the Mac and the iPhone, sign in to the same account on both,
  and turn on HTTPS certificates for the tailnet (each as one click or one command Claude gives).
- Spike (scratch, never committed), three parts kept apart: (a) baseline: serve forwards to the unchanged Phase 27
  server and the phone gets 421 (proves P2 is needed, or not); (b) serve repointed to a scratch backend that logs
  every request's headers and streams a timed SSE event every 2 s: record `Host`, the `Origin` the phone's Safari
  really sends on the page and on `/api/events` (not made up with curl), `X-Forwarded-*`, Tailscale headers, whether
  events arrive on time (no buffering) and after locking and unlocking the phone; (c) the installed version
  (`tailscale version`), whether its Funnel path sets `Tailscale-Funnel-Request` (docs and source, read-only), the
  name command, `tailscale serve status` before and after, and the scoped undo. The tailnet's users and shared nodes
  are checked (P1) before part (a).
- Pins: `docs/design.md` → "Phase 28 decisions" (P1–P5 as confirmed, the observed headers); answer key additions in
  `fixtures/expected/web/check.sh` for `--allow-host` (allowed name 200, its `https://` Origin 200, a near-miss name
  `<name>.evil.test` 421, `http://<name>` Origin 403, loopback still 200) behind a check that the flag exists.
- Files: `docs/design.md`, `fixtures/expected/web/check.sh`, `PLAN.md` (28.1 scope per findings), `PROGRESS.md`
- Verify (conditional on the pins): if P2 needs code, `sh fixtures/expected/web/check.sh` → the Phase 27 checks
  pass first (any failure there exits 1), then exit 2 "allow-host flag missing" (keys ahead of code). If 28.0 shows
  no code is needed, the keys are unchanged (exit 0), 28.1 is dropped and 28.2 ships docs only. The spike's header log
  summarised in PROGRESS.md (no tailnet name or IPs committed: written as `<mac>.<tailnet>.ts.net`).

### Step 28.1 — `--allow-host` and the Funnel refusal (Codex)
- Depends on: 28.0. P2, P3 (as pinned).
- Files: `crates/cli/src/web.rs` (`WebArgs` lives here), `crates/cli/tests/web.rs`, `fixtures/expected/web/check.sh`
  (only if a key needs a fix found while coding; say why), `docs/output-schema.md` (Web: flag validation, the
  separate Host and Origin rules, the Funnel 403 if pinned, the second stdout line), `docs/reference.md` (Run →
  `--allow-host`), `PROGRESS.md`
- Verify: `TZ=UTC cargo test --workspace` (0 failed), `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`; `sh fixtures/expected/web/check.sh` → exit 0; `node --test 'crates/cli/web/tests/*.test.mjs'`
  → 0 failures. Codex's sandbox denies loopback binds, so Claude re-runs every socket-binding check (the workspace
  tests and `check.sh`) outside it and pastes the real output. Tests on an ephemeral port, on `/`, `/api/menubar` and
  `/api/events`: the allowed name with and without the flag (421 without); exact match only (`<name>.evil.test`,
  `x<name>`, `<name>:443` unless 28.0 shows Tailscale sends a port, case as pinned); with the flag on, `https://<name>`
  Origin allowed, `http://<name>`, `null`, foreign Origins 403, absent Origin allowed, duplicate Host 421, forged
  `X-Forwarded-Host` ignored; error responses keep the W3 headers and no CORS header; a bad flag value (contains `/`,
  `:`, `*`, or is empty) exits 2 with a message; the Funnel header 403 even with a valid Host and Origin (if pinned);
  the listener still `127.0.0.1` only; the second stdout line.

### Step 28.2 — Phone check, README, Release 2.1 (was 1.23), owner check (Claude)
- Depends on: 28.1. Real run before release with the checkout's build (`target/debug/multi-link web --allow-host
  <name>`; Homebrew's 1.21 lacks the flag) and serve pointed at the same port; repeated after `brew upgrade` with
  `/opt/homebrew/bin/multi-link`. On the owner's iPhone: real repos, the waiting count in the tab title, a live change
  within a scan, Copy id pasted and compared with the exact id, reconnect after a server restart and after locking /
  backgrounding Safari, layout compared with board 27 mockup T at 375 px (owner screenshot). A failure blocks the
  release (P4). README: a short "On your phone" section (install Tailscale on both, one serve command, one `web` command,
  how to stop and undo; Funnel warning); Limitations: Mac awake and server running, anyone on the tailnet can read it.
  `apps/menubar/Info.plist` and `Cargo.toml` to `2.1` / `2.1.0`; `docs/history/phase28-check.md` with Claude's
  checks and the owner checklist (push, CI, tag `v2.1` with the new gate flow, publish, `brew upgrade`, phone).
  **Owner: release and use it (stop and ask).**
- Files: `README.md`, `docs/reference.md`, `docs/install.md`, `docs/history/phase28-check.md`,
  `docs/history/README.md`, `apps/menubar/Info.plist`, `Cargo.toml`, `Cargo.lock`, `PROGRESS.md`
- Verify (whole phase): `TZ=UTC cargo test --workspace` (0 failed), clippy and fmt as above; `sh
  fixtures/expected/web/check.sh` → exit 0; `fixtures/expected/menubar/check.sh` → exit 0; node tests 0 failures;
  `(cd apps/menubar && swift test --disable-sandbox)` → 48 pass (unchanged); `python3 -I tools/check-links.py` → exit
  0; `apps/menubar/release.sh` → DMG 2.1; the owner's phone answer recorded.

### Phase 29 — Working, done or waiting on me, at a glance (Release 1.22)
Need (owner, 2026-12-12): "on every dashboard (TUI, menu bar, web, future ones) make it quick to see which sessions
are working, done, or stopped waiting on a response (a multiple-choice question or any general reply)." Planned
before Phase 28 resumes (owner put 28 on hold for it); numbered 29 so Phase 28's committed steps keep their ids.
Current state (audit on `docs/boards/board-states.html`): working is drawn in Claude's orange (`busy_card`,
`--claude`), so state and tool blur; green already means "done" in the TUI; a Claude session whose turn ended and
waits for my next message shows grey `idle`, the same as one I walked away from; "waiting on you" covers permission
prompts only, a question (AskUserQuestion) or plan approval is not detected. Each surface also maps `state` to looks
on its own (`app.mjs` `symbol()`, Swift `BoardPalette`, TUI `theme.rs`), so the three already differ in places.
Comparables (from the board audit, 2026-12-12): CI dashboards (GitHub Actions: blue/amber running, green done, red
failed), macOS menu extras (Apple system colours), the TUI itself. What works: one colour per state family, a symbol
that survives without colour. What's weak here: a tool's brand colour doing a state's job.
**Owner's choice (board, round 3, 2026-12-12): palette G** — blue ● working, green ◇ "done · your turn", amber ◆
needs you (question / approve), red ! stuck, grey ○ ended; Claude orange and Codex blue only on tool names; terminal
cards tinted faintly by state; menu-bar blocks keep only a coloured outline (no fill). Rejected: green for working
(clashes with done), purple (owner unsure), a coloured fill over menu-bar blocks.

Decisions:
- **V1 One status, decided once in Rust.** A new derived `status` ∈ `needs_you | your_turn | working | stuck |
  ended | unknown`, plus `needs` ∈ `question | approve | null` (only with `needs_you`), computed in core next to
  `state` and carried on every Session and SessionRow, and so in `sessions --json`, `overview`, `menubar` and the web
  stream. Additive: `state` and `state_evidence` keep their meaning, order rules and answer keys (Phase 5/6/9
  precedent). Why a new field, not new `state` values: `state` is the evidence-backed contract every key and sort
  rule uses; `status` is the human reading of it, so surfaces stop deriving looks from `state` themselves.
- **V2 Mapping (assumptions until 29.0 confirms on real data):** `waiting` → `needs_you`; `busy` → `working`;
  `stale` → `stuck`; `finished` → `ended`; other `unknown` → `unknown`. Claude `idle` keeps today's liveness rule
  (`state.rs`: a record is trusted as written unless the probe says `Gone`): record `idle` with probe `Alive` or
  `Unavailable` → `your_turn`; `Gone` is already `finished` → `ended`; a record with an unrecognised `status` stays
  `unknown`; a transcript without a record stays `unknown`. Codex `turns_complete` proves the last turn ended, not
  that the session did: if 29.0 finds the rollout tells a `codex exec` run from an interactive one, a finished exec
  run → `ended` (its result went to its Claude parent; word stays "done 9:49pm") and a finished interactive turn →
  `your_turn`; if not, every finished Codex turn → `ended` with word "done …" and the limitation is documented.
  `ended` therefore means "nothing more happens unless someone starts a new turn", not always "process exited".
  `needs`: `question` only if 29.0 observes a signal while the question is pending, with a pinned precedence (which
  base statuses it can override) and a pinned clear rule (answer, cancel, interrupt, resume); else `approve` for
  every `waiting` and plain "needs you" words (the fallback the owner accepted). A question is never inferred after
  the fact. Codex has no waiting signal (unchanged limitation).
- **V3 Words, decided once with the status** (the existing phrase code in `crates/tui/src/view.rs`): `question ·
  since 10:16pm` + the question text when known; `approve · since 10:12pm` + the tool and a short input when known
  (else today's `waiting on you · since …`); `done · your turn · 47 min`; `working · 28 min`; `stuck · quiet since
  9:50pm`; `ended 9:49pm`; `state unknown`. Symbols: ◆ needs you, ◇ your turn, ● working, ! stuck, ○ ended, ? unknown.
  Every state keeps symbol and word, so NO_COLOR and colour-blind readers lose nothing. Two more optional fields
  carry what the words need: `detail` (string | null: the question text, or `Bash: <input ≤ 60 chars>`) and
  `status_since` (timestamp | null), with sources pinned by 29.0. No fake times: with `status_since` null the word
  has no time (`done · your turn`), and `last_activity` is never shown as an end time.
- **V4 Palette G pinned in `docs/design.md`**, with `docs/boards/board-states.html` (palette G) as the acceptance
  authority for all three surfaces; `board27-mockup-t.html` is synced from it first, then copied to the page (the
  27.2b rule). Values: light and dark hex, TUI truecolor and 256-colour indexes, the brighter
  menu-bar edge colours) from `docs/boards/board-states.html`. Every state text colour ≥ 4.5:1 on its background
  (checked on the board). Each surface maps `status` → look and nothing else; Claude/Codex colours only colour the
  tool name.
- **V5 Order unchanged, visibility widened for `your_turn`.** Sorting, tiers and `waiting` counts keep using `state`
  (non-goal to re-rank `your_turn` above `working`; revisit after use). But a `your_turn` row is never folded away
  where a `waiting` row would show: the TUI attention list, the live grid's idle line (it counts `◇ N your turn`),
  the web page's collapsed active cards and the menu-bar blocks all keep it visible, within the same `--since`
  window as today. The summary lines gain counts by `status` (`◆ 2 need you
  · ◇ 1 your turn · ● 5 working · ! 1 stuck`).
- **V6 Release 1.22** through the Phase 22 pipeline with Step 27.3b's gate (its first tag). Phase 28 moves to 1.23 (since 2026-12-31: 2.1).

Non-goals: Codex waiting detection; answering a question or approving from a dashboard (still read-only);
notifications for "your turn" (Phase 31 browser notifications may reuse `status`); re-ordering by `status`; a light
TUI theme; new surfaces.

### Step 29.0 — Real-data check for questions, approvals and "your turn"; pins and keys (Claude)
- Spike (scratch, never committed; transcript formats are undocumented, so every field is an assumption until seen):
  a background logger samples every 2 s the live session record (`status`, `waitingFor`, `statusUpdatedAt`) and the
  transcript tail of chosen sessions while, in turn: (a) a sandbox session (`~/multi-link-sandbox/repo-a`) waits on a
  permission prompt; (b) a Claude session asks the owner an AskUserQuestion; (c) a plan-mode approval is open;
  (d) a session finishes its turn and sits idle, then the owner sends a message. Record per case: the record's
  `status` / `waitingFor`, the last transcript entries (a pending `tool_use` name and input without its
  `tool_result`?), and how long each lags. Logging starts before each prompt and runs through its end: answered,
  cancelled, interrupted, and resumed later, so the clear rule is seen, not guessed. (b) and (c) run in a separate
  interactive session the owner drives, not this one. **Owner joins (b)–(d) (stop and ask).** Also: over all of
  today's real records, does `status: idle` with probe `Alive` ever mean anything but "turn done, waiting for a
  message"? And for Codex: does a rollout tell `codex exec` from interactive / resumed sessions (both observed)?
- Decide from the log: the `question` signal with its precedence and clear rule (or V2's fallback), the `approve`
  detail source (tool name and a ≤ 60-char input, or none), the `your_turn` rule, the Codex split, and the
  `status_since` source per status (or null).
- Inventory (so Codex's Files lists are complete): every constructor and deserializer of Session, SessionRow and
  the live `Card` (`rg 'Session \{|SessionRow \{|Card \{'`), and every place a surface turns `state` into a look
  (`rg 'State::|"busy"|state ==' crates apps`); 29.1–29.4's Files are amended in PLAN.md from it.
- Pins: `docs/design.md` → "Phase 29 decisions" (V1–V6 as confirmed, the observed fields, palette G hex values and
  TUI indexes from the board); `docs/output-schema.md` → `status`, `needs`, `detail`, `status_since` (marked
  planned). Keys: a new fixture `fixtures/sessions-phase29` (session records and transcripts for each status the
  spike confirmed: approve, your turn, working, stuck, ended, unknown, and a question only if detection is pinned,
  else a question-shaped `waiting` that must read plain "needs you"; built from the spike's shapes with made-up text)
  and its expected `sessions --json`, `overview` and `menubar --json` under `fixtures/expected/phase29/`, plus a
  bash `check.sh` with a fixed `--now`.
- Files: `docs/design.md`, `docs/output-schema.md`, `fixtures/sessions-phase29/**`, `fixtures/expected/phase29/**`,
  `PROGRESS.md`
- Verify: `bash fixtures/expected/phase29/check.sh` → exit 2 "status field missing" (keys ahead of code), after
  its own sanity checks pass; `TZ=UTC cargo test --workspace` unchanged (0 failed); the spike's findings per case in
  PROGRESS.md (no real prompts or paths committed).

### Step 29.1 — `status`, `needs` and the words, in Rust (Codex)
- Depends on: 29.0. V1–V3, V5.
- Files: `crates/model/src/lib.rs` (Status, Needs, `detail`, `status_since` on Session, SessionRow and the live
  `Card`), `crates/model/tests/model.rs` (round trips), `crates/claude/src/lib.rs` (fields 29.0 pinned),
  `crates/codex/src/lib.rs` (the exec / interactive split, if pinned), `crates/core/src/state.rs` (pure `status()`,
  taking liveness), `crates/core/src/sessions.rs`, `crates/core/src/overview.rs`, `crates/core/src/live.rs` (Card,
  idle line counts), `crates/core/src/open.rs` (constructors), `crates/tui/src/view.rs` (phrases, attention list),
  `crates/cli/src/rows.rs`, `crates/cli/src/menubar.rs` (summary counts), tests next to each, the existing answer
  keys under `fixtures/expected/**` that gain the fields, `docs/output-schema.md` (planned → current),
  `PROGRESS.md`, plus from 29.0's inventory: `crates/core/src/graph.rs`, `crates/cli/src/tui.rs`,
  `crates/cli/src/web.rs` (only where they read `state` for a look), `crates/core/tests/graph.rs`,
  `crates/core/tests/live.rs`, `crates/tui/tests/started.rs` (constructors); and the literal `Rollout`
  constructors `crates/core/src/link.rs` (unit-test helper only) and `crates/core/tests/sessions.rs` (amendment
  2026-12-12, Codex stopped on scope); test code only, anywhere in the workspace: `crates/*/tests/*.rs` and `#[cfg(test)]`
  modules (e.g. `crates/tui/tests/{home,view,timeline}.rs`, `crates/core/tests/{overview,phase6}.rs`,
  `crates/cli/tests/cli.rs`, `crates/core/src/scanner.rs`, `crates/tui/src/app.rs` tests) where an expectation or
  key guard must take the four new fields or V3's words (second amendment 2026-12-12). Non-test code outside the
  list stays out of scope.
- Answer keys: every existing key that serialises Session / SessionRow / Card gains the new fields. Codex
  regenerates them and lists each; a guard proves nothing else moved: for each changed key, `jq 'walk(if type ==
  "object" then del(.status, .needs, .detail, .status_since) else . end)'` of the new file equals the old file
  except the phrase changes V3 names (listed per file). Old JSON without the fields deserialises with defaults
  (`unknown`, null); the round-trip tests are updated to the new shape.
- Verify (exact, from the repo root, `export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"`):
  `TZ=UTC cargo test --workspace --locked` (0 failed); `cargo clippy --workspace --all-targets --locked -- -D
  warnings`; `cargo fmt --check`; `bash fixtures/expected/phase29/check.sh` → exit 0; `bash
  fixtures/expected/menubar/check.sh`, `bash fixtures/expected/phase12/check.sh`, `bash
  fixtures/expected/phase13/check.sh`, `bash fixtures/expected/phase14/check.sh`, `bash
  fixtures/expected/open-jump/check.sh`, `for n in 1 2 3 4 5 6; do bash fixtures/expected/phase9/check.sh $n;
  done` → each exit 0; the jq guard above → no differences. Socket-free, so Codex runs these itself; `sh
  fixtures/expected/web/check.sh` binds loopback and is re-run by Claude. Unit tests for every V2 row, including
  probe `Unavailable`, an `idle` record whose process is `Gone` (→ `ended`), an unrecognised record status, a
  record-less transcript, both Codex cases, the question precedence and clear rule (or the fallback), and a null
  `status_since` giving a word without a time.

### Step 29.2 — Terminal in palette G (Codex)
- Depends on: 29.1. V3, V4.
- Files: `crates/tui/src/theme.rs`, `crates/tui/src/home.rs`, `crates/tui/src/live.rs`, `crates/tui/src/view.rs`,
  `crates/tui/src/timeline.rs`, `crates/tui/src/graph.rs`, `crates/tui/src/app.rs` (every place 29.0's inventory
  found turning `state` into a look), `crates/tui/tests/*` (snapshots), `fixtures/expected/tui/**` (only re-rendered snapshots, listed),
  `PROGRESS.md`
- Verify: `TZ=UTC cargo test -p multi-link-tui --locked` (0 failed) and the workspace suite; a truecolor render of
  `fixtures/sessions-phase29` at 29.0's pinned `--now` (`COLORTERM=truecolor`, captured through a pty with `script
  -q` the way Step 6.x did, then rendered to HTML or a screenshot) compared by Claude with the board's terminal
  column (blue working, green your turn, amber needs you, faint card tints); the same with `NO_COLOR=1` keeps every
  symbol and word.

### Step 29.3 — Menu bar in palette G (Codex)
- Depends on: 29.1. V3, V4.
- Files: `apps/menubar/Sources/MenubarCore/Model.swift` (decode `status`, `needs`; missing → derive nothing, show
  today's look), `apps/menubar/Sources/MenubarCore/Presentation.swift` (palette G, outline-only blocks),
  `apps/menubar/Sources/MenubarApp/App.swift`, `apps/menubar/Tests/MenubarCoreTests/*`, `PROGRESS.md`
- Verify: `(cd apps/menubar && swift test --disable-sandbox)` → all pass (48 + new); `(cd apps/menubar &&
  ./build.sh)` passes (Claude, outside Codex's sandbox: `iconutil` fails inside it); a screenshot of the built app's popover over `fixtures/sessions-phase29` in light and
  dark, compared by Claude with the board's menu-bar column: coloured outline only, no fill, bright state words.

### Step 29.4 — Web page in palette G (Codex)
- Depends on: 29.1. V3, V4.
- Files: `crates/cli/web/app.mjs` (symbol and class by `status`), `crates/cli/web/app.css` (palette G, light and
  dark), `crates/cli/web/tests/*.test.mjs`, `docs/boards/board27-mockup-t.html` (synced first from
  `board-states.html` palette G, then its `<style>` copied to `app.css` per the 27.2b rule), `PROGRESS.md`
- Verify: `node --test 'crates/cli/web/tests/*.test.mjs'` → 0 failures (render covers every status, `needs`
  question / approve / null, `detail`, a null `status_since`, and a `your_turn` row kept in a collapsed card);
  `sh fixtures/expected/web/check.sh` → exit 0 (Claude, outside the sandbox); the live page over
  `fixtures/sessions-phase29` in the built-in browser, light and dark, compared with the board's web column.

### Step 29.4b — Terminal.app gets 256 colours even with a leaked `COLORTERM` (Codex)
- Bug (owner, 2026-12-26, menu bar → Open TUI in Terminal.app on macOS 15.7.3): grey, white and blue blocks instead of
  the palette. Cause, measured: the menu-bar app had been started from a Claude session, so it carried
  `COLORTERM=truecolor`; Terminal and the TUI inherited it (`TERM_PROGRAM=Apple_Terminal`), and this Terminal.app does
  not support 24-bit colour codes. In a PTY, the installed 1.21 wrote 8799 RGB codes and 0 indexed with the variable,
  0 and 7627 without it.
- Fix: when `TERM_PROGRAM` is exactly `Apple_Terminal`, the TUI ignores `COLORTERM` (so 256 colours). `NO_COLOR` still
  wins. Every other terminal keeps today's rule. Why in the TUI and not in the menu-bar app: any parent can leak the
  variable, and the TUI is the one place that knows its own terminal. Why no version check: 256 colours display
  correctly in every Terminal.app; the cost is slightly less exact card tints on a version that supports 24-bit.
- Files: `crates/cli/src/tui.rs` (a small pure helper next to `run`, plus unit tests), `docs/reference.md` (the
  Colour line), `PROGRESS.md`
- Verify: test first (red, then green): `Apple_Terminal` + `truecolor` / `24bit` → indexed; `Apple_Terminal` +
  `NO_COLOR=1` → no colour; `iTerm.app`, missing and unknown `TERM_PROGRAM` + `truecolor` → truecolor.
  `TZ=UTC cargo test --workspace` (0 failed), `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`. Claude, outside the sandbox: the PTY count on the built binary → 0 RGB codes for
  `Apple_Terminal` + `truecolor`, still RGB for `iTerm.app`; the real Terminal.app window looks right.

### Step 29.4c — A dead session stops saying "needs you" after 24 h (Codex)
- Bug (29.5 real check, 2026-12-26): a sandbox session killed on 2026-12-01 with its permission prompt open still
  showed `◆ approve · since Dec 1` and `ml 1`. It has no session record, no `SessionEnd` record and no clean exit in
  its transcript, so its last hook `waiting` record is never cleared, and design H8 gives that fallback no age limit.
  Without a fix it stays on every surface forever. 1 of the owner's 8 listed Claude sessions.
- Rule (amends H8): a hook-only `waiting` (no session record) counts while `now − latest waiting record's at` ≤ 24 h;
  after that the session falls through to the existing transcript-only row (`unknown` / `no_signal`) and the `--since`
  window hides it like any other. Exactly 24 h still counts; an `at` in the future still counts. A session **with** a
  record is untouched: it may wait for days and stays `needs_you`. Why 24 h: H8's own reason is "a session can wait
  overnight"; every live session seen since Step 2.1 has a record, so the fallback mostly serves missing records.
  Cost, documented: a live session with no record that has waited over 24 h is no longer flagged.
- Files: `crates/core/src/sessions.rs` (or `crates/core/src/scanner.rs`, where the waiting set is built; one place
  only, and it must hold on a cached re-scan as time passes), tests in `crates/core/tests/hook.rs`,
  `docs/output-schema.md` (the hook row of the state table and Hook records → Waiting), `docs/reference.md`
  (Limitations: one line), `PROGRESS.md`. Claude: `docs/design.md` H8 row.
- Verify: test first (red, then green): 24 h → `waiting` / `hook`; 24 h + 1 s → `unknown` / `no_signal`, and hidden by
  a 2 h window; a record-backed `waiting` older than 24 h → still `waiting`; one `Scanner` reused with a later `now`
  crosses the limit without any file change. `TZ=UTC cargo test --workspace` (0 failed), clippy, fmt as in 29.1; every
  answer key exits 0 **unchanged** (if one needs a change, stop and say which). Claude: real data → `needs_you` 0.

### Step 29.4d — Terminal home cards take the most urgent status, like the board (Codex)
- Bug (29.5 real check, 2026-12-26): one repo with 1 working and 2 `your_turn` sessions had a green outline in the menu
  bar and a blue card in the terminal. Board (`repoState`, `RANK`), menu bar (`Presentation.swift`) and web
  (`cardStatus`) use the most urgent top-level status: needs_you, stuck, your_turn, working, unknown, ended. The TUI
  home (`draw_group`) uses the first attention row, which is ordered by `state` (V5), so `working` hides `your_turn`.
- Fix: the home card's border, tint and header glyph follow the most urgent `status` of the group's attention rows, in
  the board's order. Row order, card order, counts and which rows show do not change (V5).
- Files: `crates/tui/src/home.rs`, `crates/tui/src/view.rs` (only if the rank helper belongs there), tests in
  `crates/tui/tests/home.rs`, home goldens under `fixtures/expected/tui/` whose card colour or header glyph changes for
  this reason only (list each), `PROGRESS.md`
- Verify: test first (red, then green): working + your_turn → your_turn; working + stuck + your_turn → stuck; any
  needs_you → needs_you; working only → working. `TZ=UTC cargo test --workspace --locked` (0 failed), clippy, fmt; the
  menubar and phase29 keys exit 0 unchanged. Claude: the real home and menu bar agree per repo.

### Step 29.5 — Real check, docs, Release 1.22, owner check (Claude)
- Depends on: 29.2–29.4d. All three surfaces against real `~` at one moment: the same sessions read the same status
  everywhere; a real approval and "your turn" show as pinned, and a real question shows as `question` if 29.0
  pinned detection, else as plain "needs you". README "Using it" and `docs/reference.md`
  states table use the new words; Limitations keep "Codex waiting unsupported" and add the question fallback if
  used. `apps/menubar/Info.plist` and `Cargo.toml` to `1.22` / `1.22.0`; `docs/history/phase29-check.md` with
  Claude's checks and the owner checklist (push, CI, tag `v1.22` through the gate, publish, `brew upgrade`, a look
  at all three). **Owner: release and use it (stop and ask).** Then Phase 28 resumes at Step 28.0.
- Files: `README.md`, `docs/reference.md`, `docs/history/phase29-check.md`, `docs/history/README.md`,
  `apps/menubar/Info.plist`, `Cargo.toml`, `Cargo.lock`, `PROGRESS.md`
- Verify (whole phase): the 29.1 Rust commands; every answer key exactly as listed in 29.1, plus `sh
  fixtures/expected/web/check.sh` → exit 0; node tests 0 failures; `(cd apps/menubar && swift test --disable-sandbox)` all pass;
  `python3 -I tools/check-links.py` → exit 0; `apps/menubar/release.sh` → DMG 1.22; the owner's answer recorded.

### Phase 29, round 4 — owner's check of 1.22 (2026-12-27): quieter, cheaper, Release 2.0 (planned as 1.23)
Owner's answer to the 29.5 checklist: colours in Terminal fixed; the menu bar is not the board's layout, old sessions
colour everything green, and the app uses too much power. Authority for looks: `docs/boards/board29-quiet.html` (it
overrides palette G where they differ). Measured on this Mac (1.22, 478 Claude + 14 Codex transcripts, 1.2 GB):
`menubar --json` 14.7 s user + 3.1 s sys in 3.2 s; `--watch` 2.75-2.97 s CPU per 30 s plus children, ~44,000 BSD
syscalls and several `git` / `ps` starts per 3 s tick. Cause: `MenubarSource::pass` walks all transcripts four times
(`overview`, the all-time `refresh` in `refresh_with_live`, its own `refresh`, `open_resolver`), and `rows::project`
calls uncached `RepoMode::map`.

Decisions (they replace V2-V5 where they differ):
- **Q1 Words and colours.** `your_turn` keeps its wire name but reads `done · 3 min`, symbol ✓, green. New status
  `idle`: symbol ◌, grey, `idle · 22 min`. Working is orange, needs you yellow, stuck red. All
  colours are muted (owner, 2026-12-27); dark values: working `#cb7f45`, done `#76b08a`, needs you `#d4bb6a`, stuck
  `#d17f7a`, idle `#8b9099`, Claude `#d3a283`, Codex `#8fabcf`; light and 256-colour values follow the same muting. `approve` /
  `question` show minutes (`approve · 2 min`), hours from 60 min (`3 h`). Text on light stays >= 4.5:1.
- **Q2 Idle after 7 minutes.** `your_turn` whose `status_since` is more than 7 min old becomes `idle` in core, from
  `now`, so a cached re-scan crosses the limit with no file change. Exactly 7 min is still `your_turn`. A null
  `status_since` falls back to `last_activity`. Completion evidence (Codex `turns_complete`) is kept apart from `idle`.
- **Q3 Hidden after 60 minutes.** Home, menu bar, web and live grid hide a session whose status is not `needs_you` or
  `working` and that has been quiet > 60 min; a repo with no rows left is not shown. A visible child keeps every
  ancestor that today's report holds; a parent already outside the `--since` window stays out and its child shows at
  top level, as today (a parent waiting on its child is itself active, so this is rare). Quiet is counted from the later of `last_activity` and `status_since`
  (null ignored; a future time counts as now). One shared predicate in `crates/model`, used by every Rust dashboard; it filters
  dashboard rows only, never the report the repo view and JSON history read.
  `needs_you` never hides (a blocked session is what the tool exists to show); H8's 24 h hook limit still applies.
  `sessions`, `overview --json`, `--since` and the repo view's history are not cut.
- **Q4 Box colour = the most recently active session** (owner), not the most urgent. `working` counts as active now;
  otherwise the latest `last_activity`; ties go to the more urgent status. Only needs you, stuck, working and done
  compete; `idle`, `ended` and `unknown` colour a box only when it holds nothing else (they are not active). So a needs-you session can sit in an orange
  box; its own row, the box's counts and the top totals stay yellow. Decided once in Rust over top-level visible rows,
  sent as the repo's `status` with per-repo `statuses` counts; TUI, Swift and web drop their own ranking and use it (old
  JSON without it keeps today's look). The icon's number is `statuses.needs_you`, not the legacy `waiting` (it includes stuck).
- **Q5 Timeline.** Bars use the harness colour again (Claude orange, Codex blue); each session gets an outline in its
  status colour, dotted grey when idle.
- **Q6 Power.** One transcript walk per tick; no `git` for an already mapped cwd; one `ps` per tick where possible.
  Targets on this Mac: watch CPU at least 60 % lower than 1.22, cold start CPU at least 60 % lower.

### Step 29.6 — One scan per tick (Codex)
- Files: `crates/core/src/{scanner,open,probe,repo}.rs`, `crates/cli/src/{menubar,rows,tui}.rs`, their tests, `PROGRESS.md`
- One pass discovers files once (one manifest for prefill, readers and resolver) and shares the raw inputs and the
  liveness evidence. The windowed overview and the all-time sessions and links are each **assembled** from them with
  today's rules (bursts are clipped to the window, links depend on listed endpoints), never filtered from one another.
  `rows` reuses the scanner's repo map. Output stays identical.
- Verify: a test counts real directory enumerations and child processes per warm `pass`: each transcript directory once,
  no `git` for known cwds, at most one liveness `ps` and one snapshot `ps`. Differential tests, old path against new:
  a burst crossing the window edge, an old parent of a new child, links, resolver. Every answer key exits 0 unchanged;
  `TZ=UTC cargo test --workspace --locked` 0 failed; clippy, fmt. Claude: 30 s watch CPU and syscalls vs 1.22.

### Step 29.7 — Cheaper cold start, slower ticks when quiet (Codex)
- Files: `crates/core/src/scanner.rs` (and a new `crates/core/src/scan_cache.rs`), the parsed types it stores in
  `crates/{claude,codex}/src/`, `crates/cli/src/{menubar,rows,web}.rs`, tests, `docs/{output-schema,reference}.md`, `PROGRESS.md`
- No file is skipped: a link's evidence can sit in any old transcript. Parsed results are kept on disk in multi-link's
  own state folder, keyed by path + the existing `Stamp` + a format version. Folder 0700, file 0600, written atomically;
  entries of deleted transcripts are dropped at the next save; a missing, corrupt or old-version cache means a normal
  full parse. Fixture mode (`--root`) neither reads nor writes it. Nothing under `~/.claude` or `~/.codex` is written.
- `--watch` and the web loop tick every 3 s while the report changes or something is working, and every 10 s after 10
  unchanged ticks ("unchanged" = the existing comparison without `now` and `phrase`); a change, an error or a recovery
  returns to 3 s.
- Verify: cached and uncached runs give equal output, also after append, truncate, replace and delete; corrupt and
  old-version caches; permissions; two processes saving at once. Scripted-clock tests for both loops. Report keys
  unchanged; stream keys may change only in timing (list them). Workspace tests, clippy, fmt. Claude: cold CPU vs 1.22.

### Step 29.8 — Idle, hidden, box status in core and JSON (Codex)
- The status age rule, `visible` and `box_status` are pure functions in `crates/model` (new `src/rules.rs`): core, cli and
  tui already depend on it, so no `Cargo.toml` or `Cargo.lock` changes. Swift and web keep their own ranking in this step
  and switch to the repo's `status` / `statuses` in 29.10 and 29.11, before anything is released.
- Files: `crates/model/src/{lib,rules}.rs`, `crates/core/src/{state,sessions,overview,live}.rs`, `crates/cli/src/{menubar,rows}.rs`,
  `crates/tui/src/{view,home,live,theme,timeline,app}.rs` (theme: a grey `idle` role only; timeline: words and completion only), `crates/cli/src/tui.rs`, tests, answer keys whose `status` / words / rows change for Q1-Q4 (list
  each), `docs/output-schema.md`, `PROGRESS.md`
- Verify: test first at 7:00 / 7:01 and 60:00 / 60:01; needs-you at 3 h still shown; old your-turn + working → working;
  all-old repo gone; child keeps parent; `last_activity` and `status_since` far apart; a record-only session with no
  activity; an old record-backed `working`; a Codex run still shown as complete after 7 min. Each on home, menu bar
  and web rows; `sessions` and `overview` history unchanged apart from `status`. Workspace tests, clippy, fmt, keys. Claude checks each changed key by hand.

### Step 29.9 — Terminal look (Codex)
- Files: `crates/tui/src/{theme,home,timeline,live}.rs`, tests, TUI goldens, `PROGRESS.md`
- Verify: workspace tests; Claude compares styled home and timeline renders with the board, 256 colours and NO_COLOR.

### Step 29.10 — Menu bar layout (Codex)
- Uses the wire's repo `status` / `statuses`, not its own ranking (Q4).
- Files: `apps/menubar/Sources/MenubarCore/{Model,Presentation}.swift`, `apps/menubar/Sources/MenubarApp/App.swift`,
  `apps/menubar/Tests/MenubarCoreTests/*`, `PROGRESS.md`
- Totals line; bold repo name with counts at right; status under the title, then `detail`; board spacing; icon `ml ◆N`;
  the list grows with its content up to the screen's height before it scrolls (find why it stops short first).
- Known: `.frame(maxHeight: 440)` is only a ceiling, so the MenuBarExtra host may propose less, and the fixture renderer
  leaves the ScrollView out. Measure the content and give the list an explicit height, capped by the screen.
- Verify: `(cd apps/menubar && swift test --disable-sandbox)` all pass; Claude: short and long lists; render over fixtures and the real popover beside the board.

- **Owner's check, 2026-12-28: list fits, look rejected** ("looks generic, keep the terminal feel"). The layout above is
  replaced by Step 29.10c; the wire decoding, counts and measured height stay. 29.10 is not committed on its own.

### Step 29.10b — Quieter watcher (Codex)
- Why: the 29.10 build still showed 42.9 energy impact in Activity Monitor. Measured on the live watcher (2026-12-28):
  5.7 % of a core on average, one 0.15-0.20 s burst every 3 s, ~18,500 syscalls per burst, popover closed. Profile: each
  tick stats ~1,190 transcripts and then rebuilds links, sessions, overview and rows even when nothing changed, and
  re-parses a whole transcript (24 MB for this session) after any append.
- (a) Skip the rebuild when nothing changed: a cheap fingerprint of every input the report reads (file lists and stamps,
  session and app records, hook records, plan and git inputs, liveness). Unchanged: reuse the last inputs, only
  re-derive what depends on `now` (minutes, 7 / 60 min limits), at most once per minute or at the next limit.
- (b) Pace follows the reader: the app tells its watcher over stdin when the popover opens or closes. Closed: one check
  per 10 s. Open: at once, then the 3 s / 10 s rule of 29.7. No message (a terminal, older app): as 29.7. Closing
  stdin still ends or keeps the watcher exactly as today. A Codex-done notification may arrive up to 10 s late.
- (c) Only if (a) + (b) miss the target: parse only the appended bytes of a grown transcript.
- **Scope, 2026-12-29:** (a) + (b) reached 1.874 % on a synthetic history (before: 4.287 %), so (c) is needed. It belongs
  in the parsers, which have no resumable API: `crates/{claude,codex}/src/**` and their tests are added to Files. Also
  close the audit gaps in the PROGRESS.md entry (indirect git config, symlinked cwd ancestors, local-day change); when
  an input can't be proven covered, rebuild. Review checks the double listing on a changed tick.
- **Amended after review round 1, 2026-12-29:** "can't be proven covered, rebuild" does not apply to git. On the real
  history (9 of 36 cwds deleted, a config that mentions "worktree") it disabled reuse on every tick and re-ran `git` for
  every repo: 2.69 % own + 6.42 % children, against 4.32 % + 0.22 % before the step. A missing cwd is a normal, stable
  input. Git inputs are the stamps of the known files; an uncertain config (includes, worktree config) never disables
  reuse and never clears the repo map. Limit, as in 1.22: an edit only inside an included git config is seen after a
  restart. CPU is measured as own + reaped children; the synthetic run uses fixture mode and cannot see this.
- **Round 3, 2026-12-29 (owner: 10 s delay is fine, try for 1.5 %):** remove the hotspot the profile shows, no new
  caching. `link::gap_ms` subtracts `epoch_ms()` values instead of formatting and re-parsing both timestamps;
  `overview_all` resolves links once and shares the result between the window and all-time assemblies (`resolve` reads
  nothing that differs between them). Reports stay byte-identical. `crates/core/src/link.rs` is added to Files.
- Files: `crates/core/src/{scanner,scan_cache,probe,repo,live}.rs`, `crates/cli/src/{menubar,rows,web}.rs`,
  `apps/menubar/Sources/MenubarCore/{AppController,Watcher}.swift`, tests, `docs/{design,output-schema}.md`, `PROGRESS.md`
- Verify: the report equals a fresh scan after append, truncate, delete, new session, record change, hook change, PLAN.md
  edit, process exit, and at 7:00 / 7:01 and 60:00 / 60:01; no stale minute words; workspace, Swift and web tests, clippy,
  fmt, keys. Claude, same Mac and history: closed popover <= 1.5 % of a core while a session works (1.22: 9.0 %).

### Step 29.10c — Menu bar in the terminal's style (Codex)
- Authority: `docs/boards/board29-menubar-terminal.html`, **variant B** (owner, 2026-12-28): repo name and counts sit in
  the box's top line, dark and light. Starts after 29.10b, which shares `App.swift`. One monospace size, terminal
  background, square 1 px lines, one line per session, ended sessions and finished Codex runs folded to one line. A link
  that is only a time match keeps saying so.
- Values: 432 pt wide, padding 10 / 12; 12 pt monospace, 19 pt line, one size everywhere (setup, login, footer too);
  colours are the board's `.d` / `.l` sets. Boxes: square, 1 px in the box status colour, dashed for idle; the top line is
  cut out behind the repo name + dim step (left) and the counts (right). Row columns: glyph 16, tool 56, title fills and
  truncates, phrase never truncates. Child rows `└ codex`; a need's detail is one dim line under its row.
- Fold per repo, dim line at the end: finished Codex runs under their parent ("3 codex runs finished, last 1:32am"),
  ended sessions ("3 other sessions ended"). A lone one folds too. Never fold needs-you, stuck, working, done or idle.
  Folded rows lose their click; Open TUI still reaches them. Header and box counts stay the wire's.
- Header: `multi-link`, the non-zero totals, age on the right. Footer: login checkbox, setup only when something is left,
  `open tui`, `quit`. "Notifications off" keeps its line, message and buttons in the same style.
- Too long for one line: the step gives way first, then the repo name; counts wrap to a line inside the box before any
  count is cut. Keep hover, click, help text and the accessibility label with the full words. If the wire lacks a fact
  the board shows, leave it out and say so; do not invent it or change Rust.
- Files: as 29.10. Verify: as 29.10, plus the owner's look at the real menu.

### Step 29.11 — Web page look (Codex)
- Uses the wire's repo `status` / `statuses`, not its own ranking (Q4).
- Files: `crates/cli/web/{app.mjs,app.css}`, `crates/cli/web/tests/*`, `docs/boards/board27-mockup-t.html`, `PROGRESS.md`
- Verify: node tests 0 failures; `sh fixtures/expected/web/check.sh` exit 0; Claude: light and dark beside the board.

### Step 29.11b — Sessions nest under the session that started them, everywhere (Codex)
- Need (owner, 2026-12-30): the app's sidebar nests started sessions; menu bar, TUI home and web list them flat. The
  link is already read (`started_by`, Step 8.4c, always exact), but only the repo timeline draws it. This replaces
  8.4c's "home is unchanged". Owner chose all three surfaces, in this release.
- **N1 One rule in Rust.** A pure function in `crates/model/src/rules.rs` takes a repo's shown rows in today's order with
  each row's parent id and returns that list in tree order with a depth. A parent counts only if it is shown in the
  same repo; otherwise the child is depth 0. A family sits where its earliest member stood; siblings likewise. Every row
  appears exactly once, also with a self-link or a cycle. No link: order and output are byte-identical to today.
- **N2 Wire.** Menu-bar / web rows stay a flat list in N1's order. A nested row gains `started_by` and `depth` (1, 2, ...);
  both are omitted at depth 0, so existing answer keys do not change. `section`, `children` (Codex) and counts keep
  their meaning. Older clients ignore the fields and see the same rows, flat.
- **N3 Unchanged:** 7 / 60 min rules, box colour, counts (each session once), repo order, notifications, clicks. A parent
  stays while a session under it is visible (`row_visible` already does this).
- **N4 Look.** A nested row is indented and starts `└`, then its own status glyph, tool, title, phrase:
  ```
  ✓ claude  Resume previous session     done · 1 min
    └ ✓ claude  Finish readability…     done · 1 min
        └ ● claude  Fix 1: stars…    working · 1 min
  ```
  Its Codex runs, need detail and fold line indent with it. Indentation stops growing at depth 3; the phrase is never
  cut. Accessibility label and tooltip add "started by <parent title>".
- **N5 Folds.** Menu bar: an ended session keeps its row while a shown session under it is not ended; ended nested
  sessions join the repo's "N other sessions ended". Web closed card and TUI home card: a shown row brings its ancestors
  with it, and they are not counted again in "recent" / "other sessions". Home selection follows the drawn order and
  survives a refresh by session id.
- Files: `crates/model/src/rules.rs`, `crates/cli/src/{menubar,rows}.rs`, `crates/tui/src/{view,home}.rs`,
  `crates/cli/web/{app.mjs,app.css}`, `apps/menubar/Sources/MenubarCore/{Model,Presentation}.swift`,
  `apps/menubar/Sources/MenubarApp/App.swift`, their tests, `docs/output-schema.md`, `docs/boards/board27-mockup-t.html`
  (added 2026-12-30: the web test compares its CSS with the page's), `PROGRESS.md`
- Web indentation uses classes: the page's CSP (`default-src 'self'`) blocks inline `style` attributes.
- Verify: tests first for N1 (three levels, parent in another repo, hidden parent, two families, cycle, self-link, no
  links = same order), N2 on `fixtures/sessions-started`, N5 on each surface, 432 pt / 80 and 120 columns / narrow web.
  Workspace, web and Swift tests, clippy, fmt; every answer key and TUI golden **unchanged**. Claude: the owner's real
  sessions on all three surfaces against N4 and the app's sidebar; closed CPU still <= 1.5 %.

### Step 29.11c — A box is not done while something under it works (Codex)
- Owner, 2026-12-30, real menu: a green "1 done" box held a Codex run that was still working. Cause: `box_status` and the
  counts read top-level rows only; Codex children are left out. **Amends Q4.** Starts after 29.11b (same files).
- **B1 Box colour** reads every row drawn in the box: sessions, nested sessions and Codex runs at any depth. The rule is
  unchanged otherwise (working is active now; then the latest activity; ties to the more urgent).
- **B2 Counts** (box, header, icon) read the same rows, so colour and words agree: here `1 working · 1 done`, orange.
  A folded finished run is `ended` and still not counted. Legacy `waiting` / `running` / `tier` keep their meaning.
- **B3** A row keeps its own status: the parent stays `✓ done`, because its turn did end.
- **B4 Not idle while something under it works** (owner, 2026-12-30, second screenshot: `idle · 10 min` over a Codex run
  at `working · 17 min`). A session stays `your_turn` while any session or Codex run under it is working. The idle clock
  starts at the later of its own `status_since` and the last activity under it, so it does not jump to idle the moment
  the work ends. The minutes shown stay its own.
- **B5 Idle after 15 minutes**, not 7 (owner; amends Q2). One constant in `rules.rs`; exactly 15:00 is still done. The
  60-minute hide limit is unchanged. Cost: finished sessions, and boxes with nothing newer, stay green 8 min longer.
- **B6 Codex runs look and age like Claude sessions** (owner, 2026-12-30). Cause: `state::status` maps a completed
  `codex_exec` run straight to `ended`. Drop that case: a completed run is `your_turn` (`✓ done · 3 min`), then `idle` at
  15 min, hidden at 60, like any Codex session. `state`, evidence, links, reopening and notifications do not change.
- **B7 Same row format.** A run under a session is a nested row: `└`, status glyph, `codex`, title, phrase, indented one
  level, whether or not its parent is nested. Title: `home_label`'s text (the hand-off's step, else its prompt), sent as
  an additive `label` on the wire's child; ` · likely` stays for a time match. All three surfaces.
  ```
  ✓ claude  Resuming previous session   done · 3 min
    └ ✓ codex  step 29.11b              done · 2 min
    └ ● codex  step 29.11c           working · 1 min
  ```
- **B8 Fold.** A run keeps its row while working, needing you, stuck or done. Once idle it folds into its parent's
  "2 codex runs finished, last 1:33am" (clock from `status_since`), so a busy hour stays short; folded runs are not
  counted. A Codex session without a parent keeps its idle row. One predicate in `rules.rs`, used by every surface.
- One shared list of rows in Rust for B1 and B2; menu bar, web and TUI home use it; the live grid only if it draws
  boxes from the same rule.
- Files (widened 2026-12-30 after a scope stop: ages are applied before links are known): anything B1-B8 need in
  `crates/{model,core,cli,tui}/{src,tests}/**`, `crates/cli/web/**`, `apps/menubar/{Sources,Tests}/**`, `docs/output-schema.md`,
  `docs/boards/board27-mockup-t.html`, `PROGRESS.md`, and answer keys / goldens whose `status`, words, rows or counts change
  (Claude checks each by hand). `overview_all` already resolves links before it assembles: apply ages after the tree exists.
- Verify: done parent + working Codex run -> working, both counted; done parent + ended run -> done, one counted; a
  needs-you child; three levels; the same on all three surfaces. A completed exec run at 1, 15:00, 15:01
  and 60:01 min; the notification for a finished run still fires once. 15:00 / 15:01; working child at 20 min, then ended:
  done until 15 min after its last activity; the cached report crosses both limits with no file change. Workspace, web, Swift tests, clippy, fmt, keys.

### Step 29.11e — At most three idle rows per repo (Codex, runs before 29.11d)
- Owner, 2026-12-30, screenshot: seven grey rows around one working session. Need: active sessions easy to see.
- **C1** Every row that is not idle is shown, as today. Of a repo's idle sessions only the **3** idle for the shortest time
  (latest `status_since`, else `last_activity`; ties by id) keep a row. The rest become one dim line at the end of the
  box, `4 more idle`, so the box's `7 idle` is explained and nothing looks lost.
- **C2** An idle session with a shown row under it keeps its row and does not use up one of the 3: a child never loses its
  parent. Order and depth stay N1's.
- **C3** Counts and box colour do not change: `7 idle` counts all of them. The 15 / 60 minute rules do not change.
- **C4** One pure function in `rules.rs`, one constant (3). The wire keeps every row and marks the extra ones
  `folded: true` (omitted otherwise). Menu bar and TUI home draw the line; the web's closed card folds them too and its
  opened card shows all. A web repo with only idle sessions stays one closed line, as before (added in review).
  Review decisions (2026-12-30): an ended row alone does not keep an idle parent (nothing is drawn under it), an unknown one
  does (menu and web draw it); the web's closed card shows every working row, not two, as the owner asked ("show them all");
  its button follows the idle line, names other hidden rows, and `Show less` appears only when it hides something. The repo timeline and `sessions` still list everything.
- **C5** TUI home: selection skips folded rows and survives a refresh when the selected row folds (nearest shown row).
- Example (owner's screenshot): `Resume` done, `Finish readability` working, then Fix 3 (22 min), Fix 4 (48), Fix 1 (51),
  `3 more idle`.
- Files: as 29.11c. Verify: 0 / 3 / 4 / 8 idle; idle parent over a working child; idle parent over an idle child in the top
  3; equal times; a session that turns idle or wakes up; a cached report (no file change) re-picks; all three surfaces.
  Workspace, web, Swift tests, clippy, fmt, keys (each change listed and checked by hand).

### Step 29.11f — One row for running subagents (runs before 29.11d)
- Owner, 2026-12-30: four subagents were working and the dashboard gave no sign of them. Asked for one row nested under the
  main session with the number running, not a row each and not text on the session's own row.
- Seen on disk 2026-12-30 (undocumented; 9 files): a subagent's own file has no end record. Its parent transcript has a
  `toolUseResult` with status `completed` for a foreground one, or `async_launched` and later a `task-notification` for a
  background one. The four running ones had `async_launched` and no notification.
- Counted across 57 local sessions of the last 10 days (structure only): 150 subagent files; 145 have a finish record, 3 were
  running, 1 was launched over 60 min ago with no finish, 1 is never mentioned. Finish records: main-transcript `user` with
  `toolUseResult {agentId, status: "completed"}`; `queue-operation` (`enqueue` / `remove`) and `user` with `origin.kind:
  "task-notification"`, both carrying `<task-id>agent id</task-id>` and `<status>` (`completed` or `killed` seen for agents).
  Background shell commands use the same notifications: an id without a subagent file is not a subagent.
- **S1** Under a session with running subagents, directly below it and above its Codex rows: `└ ● 4 subagents` with
  `working · 1 min` (since the earliest running one started), in the nested-row look. `1 subagent` when single. No action, not
  selectable. It goes away when none run; finished ones are never listed.
- **S2** Running = the subagent file has owned activity later than the parent's last finish record for that agent id, or there
  is no finish record; the parent's process is alive; and the file was active in the last 60 min, so one that died silently
  does not stay forever. A resumed subagent counts again. Subagents started by a subagent count under the same session.
  Added in review: activity within 60 s of a finish is not a resume (2 of 149 files); one interrupted with Esc is finished by
  its own file; one silent since before the current process started is not running; the start is its first message, not the
  parent context copied above it; the idle clock also counts work done by subagents; a restart the parent recorded
  (`resumedAgentId`, 28 seen here) runs at once and dates the run.
- **S3** A session whose own status is `your_turn` or `idle` is `working` while its subagents run (it will go on by itself).
  `needs_you` and `stuck` stay. Box colour, counts, B4 and C1-C2 then follow from that status; the subagent row itself is not
  counted as a session. `state`, evidence, links and finished notifications do not change.
- **S4** Core owns the count: additive `subagents_running: {count, since}` on the session and its row, omitted when none, never
  prompts or agent names. No new file reads: use the parent and subagent records the scanner already caches.
- Files: `crates/{model,core,claude,cli,tui}/{src,tests}/**`, `crates/cli/web/**`, `apps/menubar/{Sources,Tests}/**`,
  `docs/output-schema.md`, `docs/boards/board27-mockup-t.html`, `PROGRESS.md`, synthetic fixtures, keys whose rows change.
- Verify: foreground and background, finish, failed / stopped notification, resume, nested, parent gone, exactly 60 min and
  1 ms more, inherited fork records, cached report picks up a finish; done parent + 4 running is orange on all surfaces;
  full Verify; closed CPU <= 1.5 %; real sessions compared with the app's own subagent count.

### Step 29.11d — Edge-case review of statuses on every surface (Claude, then Codex for fixes)
- Also list (found 2026-12-30): sibling order (oldest first in TUI, newest first elsewhere); count order (menu `working · done`,
  TUI `done · working`); TUI header keeps an old step (`step 29.5`); repo `step 29.11e` stays after its run finished; TUI
  counts drawn idle rows again as `N older sessions`; a session opened with a skill shows `Base directory for this skill: /…`
  as its prompt on the web page.
- Owner, 2026-12-30: look for other cases like 29.11c, as one full review, later. After 29.11c, before 29.12.
- List every combination that can mislead (parent / child status, idle and hidden limits, folds, counts, icon,
  notifications, links that are only time matches), show the owner the ones that look wrong, fix what they choose.
- Files: named after the review. Verify: each accepted case has a test that failed first.

- **Done 2026-12-30 (Claude, synthetic homes in the scratchpad, plus a separate Claude reviewer).** An oracle written apart from the
  code agreed on 551 random repos (4,472 sessions: status, age, visibility, counts, box colour, folds, subagents) and 3,581
  terminal rows; the live watcher equalled a fresh scan in 100 rounds of random changes. What it did find is fixed in 29.11g
  (untrue or missing facts) and 29.11h (words and order). Not a defect: the old header step, which is read from the main
  checkout until the branch is merged. Left for the owner: a turn that ended with a blocking question (`wrap_up`, `blocked: true`,
  desktop app only) reads `done`, while the app marks it as waiting for them. Backlog: one unreadable transcript blanks the whole report.

### Step 29.11g — Facts the review found wrong (Codex)
- **G1 Minutes never freeze.** The watch comparison drops `phrase`, so menu and web keep `approve · 2 min` until something else
  changes. A changed phrase (any depth) sends a full report. The 3 s / 10 s pace keeps using the phrase-free comparison, so a quiet
  repo still slows down. Then the `subagents_phrase` exception is not needed. Shared by the menu-bar and web loops.
- **G2 No lost "Codex done".** With the closed menu's 10 s pace a run that starts and ends between two checks is first seen done
  and never notified (1 of 4 five-second runs; 4 of 4 in 1.22). The first successful pass is the baseline: a run first seen done
  later notifies if it completed after that baseline. Runs already done at the baseline never notify; markers keep at-most-once.
- **G3 Hide prompts hides them everywhere** on the web: no `detail` in `title` / `aria-label`; a label that is a quoted prompt
  (`“…”`) reads `prompt hidden`, also inside `started by …`. Titles and steps stay.
- **G4 Enter opens the session that was selected.** Repo view lists only sessions with activity in the window, and falls back to
  lane 0, so `o` / `f` can act on another session. The entered session always gets a lane (empty, dated from its own record) while
  it is the entered one; the same from the live grid. Never select a different session silently.
- **G5** The live grid's footer counts done sessions as idle (`2 done · 3 idle` for 2 + 1). Count each once, by status.
- **G6 An interrupted Codex run is over.** Observed 2026-12-30 with codex exec + SIGINT in a sandbox: `event_msg` with payload
  `{type: "turn_aborted", turn_id, reason: "interrupted"}` closes the turn and no `task_complete` follows. Today it reads `working`,
  then `stuck`. It becomes `ended`: state `finished`, additive evidence `turn_aborted`; it folds with the finished runs and never sends
  a "done" notification. A later `task_started` opens the session again; an abort of another turn id changes nothing. Parse cache
  version goes up, since cached rollouts lack the fact.
- **G7** "multi-link is already running" can open behind other windows, leaving a menu that never loads. Bring the app to the front
  before the alert.
- Files: `crates/{model,codex,core,cli,tui}/{src,tests}/**`, `crates/cli/web/{app.mjs,tests/**}`, `docs/boards/board27-mockup-t.html`,
  `apps/menubar/Sources/MenubarApp/App.swift`, `docs/output-schema.md`, keys and goldens only where G1-G7 change them (list each), `PROGRESS.md`
- Verify: each of G1-G6 has a test that failed first. G1: only the clock moves 60 s -> one full report, pace still reaches 10 s. G2:
  short run at the 10 s pace, run done before start, restart. Workspace, web, Swift tests, clippy, fmt, 13 key runs. Claude: the
  same synthetic homes again; closed CPU <= 1.5 %.

### Step 29.11h — Same words and order on every surface (Codex, after 29.11g)
- **H1** TUI home's `N other sessions` counts rows that are drawn just above it (`1 other session` in a box with one session). Count
  only sessions not drawn and not in `N more idle` or a finished-runs line; none left: the activity sentence, and no `Hidden` target.
- **H2** One count order everywhere, the menu's: needs you, working, done, idle, stuck (TUI boxes and header, live header).
- **H3** One row order in menu, web and TUI home: needs you first, then working, stuck, the rest; newest start first; ties by id.
  Today TUI is oldest first, and menu / web list a needs-you session under every working one. One comparator in
  `rules.rs`; families still sit where their earliest member stood (N1). The wire's `section` values do not change.
  Changed when the three sets were combined (2026-12-30): ended and unknown sessions rank after done and idle, and a row's unfolded Codex
  runs count for its place. Without both, menu and TUI placed the same family differently (random repos, seeds 3, 16, 22).
- **H4** TUI's one-line repos say `idle` for unknown and ended sessions: use the box status words (`state unknown`, `ended`).
- **H5** TUI header `N done or unknown` -> `N ended or unknown`, left out when 0.
- **H6** A long repo name in the TUI is cut with `…` before the counts are dropped; in the repo view header it never touches the window text.
- **H7** `active about 1 min …, in 0 stretches` -> `no activity in the last 2h`.
- **H8** Menu: no gap in the box's top line when there are no counts; `1 session ended` without "other" when nothing else is drawn.
- **H9** Web: the `N recent` button counts ended sessions; say `N ended` / `N other` by what it hides.
- **H10** A prompt that starts `Base directory for this skill:` is not the owner's words: skip it for labels and the prompt line (next real
  prompt, else none).
- Files: as 29.11g plus `apps/menubar/{Sources,Tests}/**`, `crates/cli/web/app.css`, `README.md:134` and `docs/reference.md:316` (web card shows all working rows).
- Verify: failing test first for each; Workspace, web, Swift, clippy, fmt, keys (each change listed). Claude: synthetic homes on all three.

### Step 29.11i — A session that stopped to ask you is "needs you" (Codex, after 29.11h)
- Owner, 2026-12-30: yes, yellow. Follow-up question: would most sessions then be yellow? Counted on this Mac, 10 days, 1,744 turns:
  172 (10 %) ended with the desktop app's `wrap_up` tool and `blocked: true`; 257 more offered an optional next step (`ask` without `blocked`) and
  about 190 others end in `?`. Only the first group counts, so done stays the normal end of a turn.
- **I1** A live Claude session whose own status is `your_turn` and whose latest turn has a last `wrap_up` call with `blocked: true` is `needs_you`,
  need `question`, detail = its `ask` text, dated from the turn's end. An `ask` without `blocked`, a recap, or a `?` in the text stays done.
  Tool name: ends with `ccd_turn__wrap_up`. Undocumented, desktop app only: any other shape means done, as today.
- **I2** It ends when anything starts a new turn (any later `user` prompt, notification or message), then the new turn decides. Never read from
  subagent files or inherited fork records. A session with running subagents stays `needs_you`.
- **I3** The rest follows from the status: counts, icon `ml ◆N`, box colour, order (H3), never idle, never hidden while its process lives.
  `state`, legacy `waiting`, notifications and links do not change.
- **I4** (found when combining, 2026-12-30) Whatever picks or ranks by `state` must also read the status: TUI home rows, live cards and their
  order, repo tier. Before that a yellow session was hidden as `1 other session`, missing from the live grid, or below every working repo.
- Seen: all 3 blocked sessions in the owner's sidebar had the orange dot; 2 orange ones did not have the call (reason unknown), so this matches
  the app for this cause only.
- Files: `crates/{model,claude,core}/{src,tests}/**`, `crates/cli/src/**`, `docs/output-schema.md`, `PROGRESS.md`; cache version stays the one of 29.11g.
- Verify: failing test first: blocked, not blocked, recap, later prompt, later notification, two calls in one turn, malformed input, dead process, subagent
  file, hidden prompts on web. Workspace, web, Swift, clippy, fmt, keys unchanged. Claude: scenario a18 on all three surfaces and real sessions.

### Step 29.11j — Alerts you can read and click (Codex, after 29.11i)
- Owner, 2026-12-30: check the notifications and make them easier to read; picked format A. Checked first: a real hand-off showed a banner 7 s after
  Codex finished. Wrong today: no repo, text cut inside a word, raw markdown, a click does nothing, and runs whose log path holds a
  variable (`S=/tmp/x; codex exec ... > $S/a.log`, two of three on this Mac today) stay `unlinked`, so they never alert or nest.
- **J1** Rust owns the words, as for every phrase. The `codex_done` event gains `title`, `subtitle`, `body` and `parent` (the Claude session id);
  `kind`, `run`, `id`, `step`, `said` stay as they are. The app shows the three lines; an event without them shows today's text.
  - `title`: `Codex finished · <repo folder name>`, the name cut at 30 characters with `…`.
  - `subtitle`: `Step 29.11h · 21 min`; without a step the child's prompt in curly quotes, cut at 40 characters at a word (same filter as row
    labels), without either only the time. Time = hand-off to `task_complete`: `under 1 min`, `21 min`, `1 h 5 min`, `2 h`. A heuristic link
    ends in ` · likely`, as in the menu: a guess is never shown as certain.
  - `body`: the first sentence of Codex's last message as plain text. Skip code fences, and headings when other text exists; drop list, quote and
    emphasis marks and backticks, `[text](url)` -> `text`, control characters. A sentence ends at `.`, `!` or `?` followed by space or line
    end, so `PLAN.md` and `29.11h` do not end one. At most 140 characters, cut at a word with `…`. No message: empty.
- **J2** Clicking the banner opens the Claude session that handed off, by the same action as a menu row (`open --no-resume <parent>`), also when the
  click starts the app. An event without `parent` does nothing. A failure goes to the menu's notice line. Only the default action; dismiss does nothing.
- **J3** A redirect target may hold `$NAME` or `${NAME}` when an earlier segment of the same command, at the same level, is only
  `NAME=<literal>` or `export NAME=<literal>`, assigned exactly once before the launch, and the target is unquoted or in double quotes. Still
  nothing from the environment, no nesting, no other expansion; single quotes and `\$` stay literal text; anything unsure is not read. The
  resolved path passes the same safe-read rules. The hook shares the function. Parsed-cache version up only if a cached value depends on it.
- When an alert is sent does not change: markers, baseline, one per hand-off. Non-goals: alerts for needs you (the Claude app may send its own), stuck or
  interrupted runs, buttons in the banner.
- Files: `crates/claude/{src/invocation.rs,tests/**}`, `crates/core/{src,tests}/**`, `crates/hook/tests/**`, `crates/cli/{src,tests}/**`,
  `apps/menubar/{Sources,Tests}/**`, `fixtures/expected/menubar/watch-codex-done.jsonl`, `docs/{output-schema,reference}.md`, `PROGRESS.md`.
- Verify: failing test first for each line of J1 (table), J2 (click, cold start, no parent, dismiss, failure) and J3 (both forms, export, two assignments,
  single quotes, unset, value with `$`, subshell, outside the allowed folders). Workspace, web, Swift, clippy, fmt, 13 key runs.
  Claude: a real hand-off with a `$S` log path shows format A, and the owner clicks it.

### Step 29.11k — Last check before release (Claude-only while Codex is LOW, after 29.11j)
- Owner, 2026-12-30: one final in-depth check of everything on made-up repos with adversarial review, fix what matters, then docs and publish.
- Two fresh reviewers (core; screens) and seeds 81-140 (826 repos, 6,610 sessions). Accepted from the screens review and the seeds:
  - **K1** Web: opening a card in one tab must never turn Hide prompts off. Each preference is written alone; other tabs follow a change.
  - **K2** Menu and web: ` · likely` never gets cut off by a long title (29.11c B7).
  - **K3** Terminal: a long title without a usable space is cut by character, not to a bare `…`.
  - **K4** Web: the empty page and the footer state the real rule (finished sessions hide after 60 min).
  - **K5** Terminal: with the last target selected, the end of the list is on screen when it fits below that row.
  - **K6** Terminal: a narrow box keeps 12 cells of its repo name (or the whole name) and drops counts instead: idle, done, stuck, working, needs you.
  - **K7** Terminal: when the top line is too narrow, counts of zero go first. Wide screens keep today's line.
  - **K8** Menu and web: repos with only ended or unknown sessions come last, as in the terminal.
- Accepted from the core review (owner, 2026-12-30: "dont wait for codex limits to reset do it yourself right now", so Claude implements K9-K15 too and a fresh
  adversarial Claude agent reviews K1-K15):
  - **K9** A redirect log is evidence for a hand-off only if the run named in it can be its own: it started no earlier than 5 s before it, and no later hand-off
    that could own the run names it too. There is no upper limit: the time is the tool call's, which may wait for a permission or run tests first (drafts of 60 s and
    10 min each lost a correct link). A `resume --last`: the run has a later turn that started after the resume. If the rollout is missing, the latest hand-off
    naming the id keeps it. A loser falls back to the hook or time match. Never `exact` for a wrong run.
  - **K10** An invocation a forked session inherited is not its own: it never places a run under the fork and never sends an alert. It may stay in `links`.
    The original session keeps the run, whichever id sorts first. `known` in the watcher never mixes two links of one invocation.
  - **K11** A hand-off already done at the baseline never alerts later in that watcher's life, also when someone continues that Codex session.
  - **K12** Yellow stays until a real answer: a local-command echo or an `isMeta` user record alone does not clear a blocking question; an `isMeta` record followed by an
    assistant record does. The project's own `is_turn` rule decides.
  - **K13** One unreadable or misplaced path (transcript, subagent file, project folder, Codex day folder, a file where a folder belongs) costs only itself; it is reported
    like an unreadable rollout. The source folders themselves (`.claude/projects`, `.claude/sessions`, `.codex/sessions`) stay errors:
    an empty screen would hide that nothing could be read. Only regular files are opened as session records, so a FIFO cannot hang the scan.
  - **K14** `$NAME` paths: `codex ... > $S/a.log 2>&1 &` is read (the launch's own `&` changes nothing before it); a background list before the launch still refuses. `exit` and
    `wait` without `-p` join the allow list. An unquoted heredoc body with `$((` or `$[` refuses. Only space, tab and newline split words.
  - **K15** (owner, 2026-12-30: "this repo is still actively working but it also says green") A session whose own status is `your_turn` or `idle` is `working` while a
    background command it started still runs, because its end wakes the session. Same shape as S2-S3 (29.11f): `needs_you` and `stuck` stay; `state`, links, alerts do not change.
    Seen on disk (undocumented): the `user` record of the launch has `toolUseResult.backgroundTaskId`; the end is a `task-notification` with that `<task-id>` (any final
    status), as for subagents. Also ended by a successful stop of that id, if the record shows one. Counted here, 10 days: 378 commands, 349 with an end, 29 without
    (18 look like dev servers). So: the process that started it is alive, the launch is not inherited from a fork, is not older than the current process, and is at most
    **60 min** old. Phrase, owned by Rust: `background · 7 min`, dated from the oldest running command; when subagents also run, today's subagent words win. No new row,
    no command text anywhere. No new file reads: the parent transcript the scanner already caches; parsed-cache version up if a cached value changes.
    The 60 min limit must pass without a file change (like the idle rule), in the open and closed menu.
- Review of K1-K15 (fresh adversarial Claude agent, 2026-12-30, 7 findings). Accepted: no upper time limit in K9; only the hand-off's own `&` is exempt in K14 (bash
  runs `S=/x && node s &` in a subshell); `resume --last` needs a later turn; TaskOutput's "completed" ends a background command; a folder that cannot be entered does not
  rebuild every tick. Rejected: (4a) hand-off, untracked creator and explicit resume all on one run and one log, and (4b) two hand-offs on one log 3 s apart with one still
  waiting for permission: both need rarer coincidences than they cost in rules, 1.22 has the first; (7) open cards per tab: each browser tab keeps its own, by choice.
  Round 2: all five fixes hold. Known limit, documented: a log rewritten by something that is no hand-off links to the newer run, however late (1.22 too).
  - Backlog, not this release: a change to only the redirect log reaches an open menu after up to about 60 s (it corrects itself).
- Files: `crates/{claude,codex,core,hook,model}/{src,tests}/**` (K9-K14), `crates/cli/web/{main.mjs,app.mjs,app.css,tests/**}`, `docs/boards/board27-mockup-t.html`, `apps/menubar/{Sources,Tests}/**`, `crates/tui/{src,tests}/**`,
  `crates/cli/{src,tests}/**`, `fixtures/expected/**`, `docs/output-schema.md`, `PROGRESS.md`, plus what the core findings name.
- Verify: a failing test first per item; workspace, web, Swift, clippy, fmt, 13 key runs; seeds 81-140 with no repo-order difference; closed CPU ≤ 1.5 %.

### Step 29.12 — Real check, docs, Release 2.0 (Claude)
- Owner, 2026-12-31: this release is **2.0**, not 1.23.
- Files: `README.md`, `docs/{design,reference}.md`, `docs/history/{README,phase29-round4-check}.md`, `docs/img/*`, `tools/demo.tape`,
  `apps/menubar/Info.plist`, `Cargo.toml`, `Cargo.lock`, `PROGRESS.md`; one fix found while documenting: the web tab title counts
  `statuses.needs_you` like the menu icon; one regression found by the docs review: 29.10c showed `setup` only while something was left, so
  Remove hooks and Use in Terminal became unreachable; the footer keeps a dim `setup` link (`apps/menubar/{Sources,Tests}`, `docs/install.md`);
  tab title in (`crates/cli/web/{app.mjs,tests/render.test.mjs}`, board 27 mockup)
- Verify: the 29.5 list; before / after power table; the owner looks at the real menu bar, TUI and web **before** the
  tag. Phase 28 moves to Release 2.1.

### Backlog (ordered, uncommitted)
`hook check` shipped in Phase 10 · live grid shipped in Phase 14 · faster cold first load in Phase 15 · Claude Code pane in Phase 16 · pane strip, actions and Codex-done notifications in Phase 17 · terminal tab jump in Phase 18 (tmux / Herdr panes stay optional backlog) · desktop menu-bar app in Phase 19 · Claude Code pane retired in Phase 20 · easy first install and logo in Phase 21 · release pipeline (CI, tap, Terminal) in Phase 22 · stale Notifications error, hooks owned by another copy, first real brew upgrade in Phase 24 (Release 1.20) · MIT license, `--version`, `docs/history/` in Phase 26 · web browser app in Phase 27 (localhost, terminal style in 27.2b), phone through Tailscale in Phase 28 (owner choice 2026-12-12, replacing "phone on LAN"; on hold), state colours in Phase 29 (board-states, palette G), timeline / step graph and browser notifications as Phases 30–31 · notarized download (if the owner enrolls).

## Review log

### 2026-12-27 — Step 29.8 scope stop (Codex)
Codex stopped before coding: the step named no way to share the rules with the TUI, and Q4 asked for Swift / web changes
that belong to 29.10 / 29.11. Accepted. The rules move to `crates/model`; the client switch is stated in those steps; Q3's
"ancestors before any window" is dropped, because it would change the windowed report for a rare case.

### 2026-12-29 — Step 29.10c review round 1 (Claude, renders beside board 29c variant B + diff, Codex loop)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | An ended parent is folded but its children are not: an active child is drawn under the previous session, a finished-runs line has no parent | Fix: keep the parent's row while a child is not ended; otherwise fold its runs with it |
| 2 | Folded runs lose "likely", so a time match reads as a certain link | Fix: "3 codex runs finished (1 likely), last 1:32am" |
| 3 | Repo name and step sit about 2 pt above the counts on the box's top line | Fix: one baseline |
| 4 | The one-second timeline wraps the whole menu, so everything is laid out each second while open | Fix: only the age text |

### 2026-12-29 — Step 29.10b round 3 (owner's request, Claude's profile, Codex loop)
Absolute numbers follow the size of the live transcripts, so both builds now run at the same moment (90 s, own +
children, new vs before): open 9.06 vs 10.44 % and 5.44 vs 6.22 %; closed 2.37 vs 8.52 % and 1.61 vs 5.45 %.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | Round 2's "open costs more than before" (5.21 vs 4.43 %) compared runs from different moments; side by side the new build is cheaper in both pairs | Claim withdrawn, then partly restored: at a quieter moment round 2 did cost more (5.20 / 5.15 vs 4.75 / 4.83 %) |
| 2 | 321 of 701 working samples (46 %, popover open) are in `link::resolve`; `gap_ms` formats and parses both timestamps for every hand-off / run pair | Fix: subtract epoch milliseconds |
| 3 | `overview_all` calls `resolve` twice with the same inputs | Fix: once, shared |

Result after the fix (own + children): closed alone, 120 s, **1.12 %** (target met). Three builds at once, 60 s, two
runs: closed 1.18 / 1.22 % (round 2: 1.57 / 1.58, before the step: 4.70 / 4.75); open 3.96 / 3.95 % (round 2: 5.20 /
5.15, before: 4.75 / 4.83). A busier moment costs more: round 2 measured 1.61 and 2.37 % closed the same day.

### 2026-12-29 — Step 29.10b review round 2 (Claude, real-history profile, Codex loop)
Real history, a session working, own + children: closed 2.20 % + 1.05 %, open 7.27 % + 3.50 % (before the step 4.19 % +
0.20 %, 3 s ticks). While a session works every tick is a changed tick, so the fingerprint's own cost is what counts.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | A full `ps -axo` snapshot runs in every fingerprint, twice per changed tick | Fingerprint uses the pid liveness batch only; the snapshot is taken by a rebuild that needs it, as in 29.6. A reparented live process is seen at the next rebuild (<= 60 s) |
| 2 | The fingerprint is taken again after a rebuild | Keep the one taken before it: any later change differs on the next tick; a new dependency costs one more rebuild |
| 3 | Two stats and formatted strings per file, ~3,000 files | One `lstat`, a second `stat` only for symlinks, hashed values |
| 4 | The mtime of a `.git` directory is an input, so any git write remaps every repo | Directory identity only; HEAD and config stamps stay |

### 2026-12-29 — Step 29.10b review round 1 (Claude, diff + real-history measurement, Codex loop)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | A deleted cwd or an uncertain git config disables reuse and clears the git caches every tick (9.1 % of a core) | Fix; plan rule amended |
| 2 | Writing to a dead watcher's stdin raises SIGPIPE and kills the app (reproduced, exit 141) | Fix, `F_SETNOSIGPIPE` |
| 3 | An append during a parse fails the whole pass ("transcript changed while parsing") | Fix: parse up to the first length, keep it |
| 4 | One resume slot per harness: two working sessions evict each other | Fix: several slots, bounded |
| 5 | The exact prefix witness re-reads and holds up to 32 MiB per harness each tick | Replaced by head + tail samples; transcripts are append-only, limit documented |
| 6 | The resumed state keeps every tool result's text | Fix: only for calls we keep |
| 7 | The stdin reader runs on a terminal too; a background job could be stopped by SIGTTIN | Fix: only when stdin is not a terminal |

### 2026-12-27 — Phase 29 round 4 critique (Codex, read-only, Codex loop)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | Skipping transcripts older than 24 h can lose links: a parent is found inside Claude transcripts | Accepted; the skip is dropped for an on-disk cache of parsed files, so output cannot change |
| 2 | `idle` needs one shared visibility rule | Accepted: one core predicate (Q3), tested per surface |
| 3 | "Quiet" has no defined clock | Accepted: later of `last_activity` and `status_since` |
| 4 | Filtering in core would cut the history | Accepted: dashboard rows only; ancestors kept first |
| 5 | Repo status not specified for each client; `waiting` includes stuck | Accepted: wire fields, all clients migrate, icon uses `needs_you` |
| 6 | Counting refreshes does not prove Q6 | Accepted: count enumerations and child processes |
| 7 | Windowed output is not a filter of the all-time output | Accepted: assemble each from shared inputs; differential tests |
| 8 | Slower ticks change stream keys; web has its own loop | Accepted: both loops tested, only timing may change |
| 9 | 29.8 omits `timeline.rs` completion | Accepted: added |
| 10 | 440 pt is a ceiling | Accepted: explicit measured height |

### 2026-12-26 — Step 29.4c amends design H8 (Claude, found in the 29.5 real check)
H8 said "no freshness limit" for hook `waiting`. That holds for a record-backed wait (H11), but a session killed at a
prompt leaves only the hook record, and nothing ever clears it. Rejected: dropping the hook fallback (it still covers
missing records); probing for the process (no record means no pid to check). Accepted: a 24 h limit on the fallback only.

### 2026-12-12 — Step 29.1 second Files amendment (Codex stopped on test scope)
Codex implemented the code and the three Phase 29 keys pass, then stopped: historical guards in
`crates/core/tests/{overview,phase6}.rs` must also strip `status / needs / detail / status_since`, and
`crates/tui/tests/{home,view}.rs` hold the old phrases. Its diagnostic run also fails tests in `cli/tests/cli.rs`,
`tui/tests/timeline.rs` and test modules of `core/src/scanner.rs` and `tui/src/app.rs`, mostly because the existing
keys are not yet regenerated. "Tests next to each" was too vague; 29.1 now allows test code anywhere in the
workspace, limited to the new fields and V3's words. Non-test code scope is unchanged. Codex's partial PROGRESS
entry stays and is completed on resume.

### 2026-12-12 — Step 29.1 Files amendment (Codex stopped on scope)
Codex stopped before any code: keeping `session_meta.payload.originator` on `Rollout` (V2's exec / app split) also
needs the literal `Rollout` in `crates/core/src/link.rs` (test helper `run`, line 311). Claude found one more in
`crates/core/tests/sessions.rs:141`. Both added to 29.1's Files; no other scope change. Codex's blocked notes in
PROGRESS.md were dropped (this entry records it); its full entry comes with the implementation.

### 2026-12-12 — Phase 29 plan critique (Codex, read-only, Codex loop)
| # | Finding | Decision |
|---|---|---|
| 1 | Question detection has no precedence or clear rule; a stale `tool_use` could survive an interrupt | Accepted: V2 needs a pinned precedence and clear rule, seen live (answer, cancel, interrupt, resume) in a separate session; never inferred afterwards; else fallback |
| 2 | "Process not gone" overstates `your_turn`; `Unavailable` and unknown record statuses differ | Accepted: V2 spells out Alive / Unavailable (trusted, as `state.rs` already does) / Gone, unknown status, record-less; liveness passed to `status()` |
| 3 | Codex `turns_complete` is not termination | Accepted: 29.0 checks exec vs interactive; `ended` defined as "nothing more without a new turn"; word stays "done …"; limitation documented if no split |
| 4 | Additive fields change every key; round-trip test breaks | Accepted: Codex regenerates and lists keys; a jq guard proves only the new fields and named phrases moved; defaults for old JSON; round-trip tests updated |
| 5 | Files lists miss constructors, round-trip tests, timeline | Accepted: 29.0 inventories constructors and state→look sites and amends Files; `open.rs`, `model.rs` tests, `live.rs`, `timeline.rs`, `graph.rs` added |
| 6 | Live grid `Card` has no status; idle line aggregates | Accepted: Card gains the fields in 29.1; the idle line counts `◇ N your turn` |
| 7 | No contract for question text / tool input / since-time | Accepted: optional `detail` and `status_since`, sources pinned by 29.0, no fake end times |
| 8 | Unchanged visibility hides `your_turn` in collapsed cards and the attention list | Accepted: V5 keeps order but keeps `your_turn` visible wherever `waiting` would be, within the same window |
| 9 | Verify commands inexact (clippy, build.sh dir, phase9 arg, bash vs sh, TUI capture) | Accepted: exact commands, PATH, arguments, `COLORTERM=truecolor` pty capture; loopback checks assigned to Claude |
| 10 | Gates assume a question fixture; old web board as authority | Accepted: fixtures and final check conditional on detection; `board-states.html` palette G is the authority; mockup T synced from it |

### 2026-12-12 — Phase 28 plan critique (Codex, read-only, Codex loop)
| # | Finding | Decision |
|---|---|---|
| 1 | "Only the owner's own devices" overclaims: Serve follows tailnet access rules | Accepted: P1 states the audience as the tailnet's rules; 28.0 checks one user, no shared nodes, before real prompts; README says "anyone on your tailnet". Rejected requiring custom ACLs: a one-user tailnet with default rules already limits it to the owner's devices |
| 2 | Funnel refusal needs a firm contract; upstream sets `Tailscale-Funnel-Request: ?1` | Accepted: 28.0 confirms it in the installed version; then 403 before Host / Origin / routing, tested with an otherwise valid request; called defense in depth |
| 3 | `serve reset` clears unrelated config; `--bg` outlives the server | Accepted: scoped `--https=443 off` after `serve status`; stopping the page and the forward documented as separate |
| 4 | The spike cannot see SSE through the unchanged server (421 first); a listener on another port gets nothing | Accepted: 28.0 split into baseline 421, a scratch header / SSE backend that serve is repointed to, and the app test in 28.2; Origin taken from the phone's real Safari |
| 5 | Guard tests must block the easy wrong shortcut (one list for Host and `http://` Origin) | Accepted: P2 makes Host and Origin separate sets; tests for foreign / `null` / absent Origin, duplicate Host, forged `X-Forwarded-*`, on all three routes, error headers kept |
| 6 | 28.0 Verify contradicts the "no code needed" branch; exit 2 could hide Phase 27 failures | Accepted: Verify is conditional; Phase 27 failures exit 1 before the deliberate exit 2; no-code branch drops 28.1 |
| 7 | Socket-binding checks beyond `check.sh` can't run in Codex's sandbox; Swift needs `--disable-sandbox` | Accepted: Claude re-runs all of them outside and pastes output; Swift command fixed |
| 8 | The pre-release phone run would use Homebrew's 1.21, which lacks the flag | Accepted: checkout build before release, `/opt/homebrew/bin` after upgrade; how to get the name is pinned by 28.0 |
| 9 | `WebArgs` is in `web.rs`, so `main.rs` is not needed; schema needs the guard contract | Accepted (checked `web.rs:24`): `main.rs` dropped; output-schema gets flag validation, both guard sets, the Funnel rule |
| 10 | Phone acceptance has no repair path; clipboard and reconnect checks too weak | Accepted: a failed phone check blocks the release and Claude plans a 28.1b with the page files first; paste compared with the exact id; reconnect after lock / background too |

### 2026-12-04 — Step 27.3b: release gate (adversarial Claude subagent review)
| # | Finding | Decision |
|---|---|---|
| 1 | A tagged commit whose main CI run was cancelled by a later push (or skipped in a multi-commit push) now fails the gate; the old flow ran CI on the tag itself | Accepted as docs: reference says tag the commit CI ran on, or `gh run rerun` its cancelled run; the gate's error says the same. Rejected "accept a passing descendant": it would release code CI never tested as such |
| 2 | No CI run yet (tag pushed with main) fails at once | Accepted: the first `CI_GATE_EMPTY_TRIES` (4, 2 min) asks treat "no run" as pending; tested |
| 3 | `docs/reference.md` still said the workflow runs CI on the tag | Accepted: rewritten, plus the runner-shortage rerun command; file added to the step |
| 4 | A 4xx (permissions, renamed workflow) was retried for 45 min | Accepted: fail at once on HTTP 4xx, retry others; tested |
| 5 | A bad tag is caught only after the gate's wait, on macOS | Rejected: tags are made from the reference steps, and a second macOS job is what this step removes |
| 6 | Tests never exercised the `--jq` filter | Accepted: the fake `gh` builds raw API JSON and runs real `jq` with the gate's filter |
| 7 | The shape grep can be fooled (`matrix.os`, odd spacing) | Rejected: low risk; it guards against the plain regression (re-adding the `ci` job) |
| 8 | Annotated tags | Rejected: `GITHUB_SHA` is the commit (run 46769391783 `headSha` = `v1.21^{commit}`) |
| 9 | `workflow_call` in ci.yml is now unused | Accepted: removed |

### 2026-12-01 — Step 27.2b: terminal style and app icon (Claude, owner request)
| # | Finding | Decision |
|---|---|---|
| 1 | Owner asked for better styling that mirrors the terminal, using UI/UX and anti-slop skill guidance from GitHub (Anthropic `frontend-design`, `agiwhitelist/auteur`, `bitjaru/styleseed`) | Accepted. Claude captured `multi-link tui` on `sessions-phase14` and built a CSS-only prototype on the real page code; owner approved it (2026-12-01). Kept from the skills: one role per colour, status never by colour alone (glyph + words), no shadows / gradients / rounded tiles / motion, visible focus, data first. Rejected: "avoid a near-black terminal background by reflex" — here it is deliberate, it is the TUI's own `screen` colour |
| 2 | Owner: the tab icon must be the app's icon (the one on its desktop notifications) | Accepted. `icon.svg` becomes `apps/menubar/Resources/AppIcon.svg` byte for byte, guarded by a test, rather than an `include_str!` across crate roots, so `crates/cli` still builds on its own files |
| 3 | Why a step of its own rather than reopening 27.2 | 27.2 is committed and reviewed against board W-B; the change is style only, so W-B's rules and tests stand and the diff stays small |

### 2026-11-30 — Step 27.2 Verify amendment: `node --test` and directories (Claude, Codex blocker)
| # | Finding | Decision |
|---|---|---|
| 1 | Codex stopped: `node --test crates/cli/web/tests/` fails on Node 22.14.0 with `MODULE_NOT_FOUND` (Node 22 reads test arguments as file patterns, not directories). Claude reproduced it | Accepted. Verify, CI and the whole-phase Verify use the quoted glob `node --test 'crates/cli/web/tests/*.test.mjs'` (Node expands it, so no shell difference). Why the glob rather than the one file Codex suggested: a later test file is picked up without another amendment |

### 2026-11-30 — Step 27.0 amendments from the spike (Claude)
| # | Finding | Decision |
|---|---|---|
| 1 | tiny_http 0.12's streamed `Response` buffers chunked output: an SSE stream sent no bytes in 3.5 s | Accepted. W3 SSE is written by hand on `Request::into_writer()` with a flush per event (pinned in design) |
| 2 | W5's "10 s write timeout" cannot be built: tiny_http exposes no per-connection socket, and `SO_SNDTIMEO` on the listener did not end a stalled write | Accepted. A full or failed subscriber is removed and frees its slot at once; its thread may linger until the peer closes. The 27.1 test "16 stalled clients do not stop scanning, dropping one frees a slot" still holds. Why not replace tiny_http: the guarantee that matters (scan and other tabs never wait) holds without it |
| 3 | macOS `sh` rejects `<(…)`; the key is run as `sh …` | Accepted. The key is POSIX `sh` with temp files; `ML_WEB_BIN` lets it be tested against a stub, which it was |
| 4 | Owner asked for a full mockup of each option before choosing (2026-11-30) | Accepted. `docs/boards/board27-mockup-{a,b,c}.html` (artifacts HyDSBjqMBH8wHfXwKCRmP7, EqJKmZaLQZYMkHv3XHkiyu, S5rzV3F9Ju5mGhGyhQeVHU): one full-size page per layout, built from the board's CSS and render code, with desktop / phone, theme and simulated states (live tick, reconnecting, scan error, nothing running) and working Copy id. They are the picked option's target for 27.2's styled render |
| 5 | Owner leaning W-B; asked for collapse / expand and agreed to Hide prompts; then asked that quiet repos show only their name and that working sessions be capped (2026-11-30) | Accepted; **owner picked W-B with these rules (2026-11-30)**, pinned in design "Phase 27 decisions" (W6 W-B cards, row text, placement, state): (a) a repo with no `busy` / `waiting` / `stale` row shows only its header (`▸ name · N sessions · <first row's phrase>`) until clicked; an active card shows every `waiting` / `stale` top-level row (never capped: they need the owner) plus the first 2 `busy` ones, with children, and one button `● +N more working · M recent` (or `M recent`) / `Show less`, open state per repo kept across live updates and per browser; (b) Codex rows show `said` when present, Claude rows `asked`; (c) Hide prompts switch hides both, per browser, off by default; (d) cards placed by shortest column in report order (pure `place(heights, n)` on estimated line counts), replacing CSS grid rows (gaps) and CSS columns (gap moved to column 1). W6 and 27.2's tests now carry these rules |

### 2026-11-30 — Phase 27 plan critique (Codex, read-only)
| # | Point | Decision |
|---|---|---|
| 1 | `default-src 'self'` does not stop another site framing the page and holding SSE slots | Accepted. CSP adds `frame-ancestors 'none'`, `object-src 'none'`, `base-uri 'none'`; foreign `Origin` → 403; tests for both |
| 2 | Host guard ambiguous (port 0, duplicates, suffix tricks, precedence); "no flag exists" proves nothing about binding | Accepted. Exactly one Host equal to the real bound port, checked before method and path; tests for each trick; assert the listener's local address is `127.0.0.1` |
| 3 | A 16-client cap does not bound memory or stop a stalled client blocking fan-out | Accepted. Bounded 32-line queue per client, non-blocking publish, 10 s write timeout, drop and release the slot on every exit path; stalled-client tests |
| 4 | The comparison, error recovery, ticks and parent check live in `rows.rs`, outside the Files list | Accepted. `rows.rs` added; a pure `WatchState::step` is shared; parent-pid, markers and stdout stay in the stdout watcher; web has no parent rule; one client's broken pipe never stops the source |
| 5 | Caching only emitted reports leaves new clients with stale `now`/phrases and can hide a current error | Accepted. The source keeps the latest successful projection (refreshed every scan) and the latest status; snapshot = projection + error line when failing |
| 6 | SSE framing and snapshot ordering unspecified | Accepted. `text/event-stream`, compact `data: …\n\n`, flushed; `starting` event; register + snapshot under one lock; tests parse events |
| 7 | Shell key can race startup or hang; byte equality vs `jq` normalization | Accepted. Bounded waits, `--max-time`, `trap` kill + wait, pinned `TZ`/`--now`; the shell key normalizes like `menubar/check.sh`, byte equality stays in Rust tests |
| 8 | `watch-script.json` is not a report; render tests cannot prove error retention | Accepted. Five report keys named; a pure `reduce` tested over report → tick → error → recovery; DOM set-up in `main.mjs` |
| 9 | Node not set up in CI; ES-module detection implicit | Partly. CI uses `actions/setup-node` (Node 22) and prints the version. Rejected the `package.json`: naming the module `.mjs` makes it ESM in Node and the browser with no extra file |
| 10 | "Phase 28 is only a binding change" overpromises; final Verify says "all commands above"; history README missing | Accepted. Reworded to "responsive to 360 px"; whole-phase Verify listed explicitly; `docs/history/README.md` added to 27.3 Files |

### 2026-11-26 — Step 26.3 Verify amendment: renames are not all `R100` (Claude)
| # | Finding | Decision |
|---|---|---|
| 1 | Verify asked for 22 `R100` renames, but the same step makes links inside 17 moved files gain `../` (to `design.md`, `output-schema.md`, `img/`), so those can only be `R9x` once staged | Accepted. Verify counts `^R` = 22 with each file landing at `docs/history/<same name>`, the README as the only `A` and no `D`. Why: the check exists to prove the files moved with history kept, not that their bytes are untouched |
| 2 | `phase0-deps.md` in `docs/` (merged into `phase0.md` and deleted in Step 0.6) is still named in PLAN.md, PROGRESS.md and `phase0.md`, so the final `git grep` for `docs/phase[0-9]` could never be empty | Accepted. The step's rule applies to it like any history-doc path: it becomes `docs/history/phase0-deps.md`; the surrounding text already says it was deleted |

### 2026-11-26 — Phase 26 plan critique (Codex, read-only)
| # | Point | Decision |
|---|---|---|
| 1 | The link checker would flag literal link examples in inline code (PLAN.md itself) | Accepted. Checker ignores inline code and fences, skips external and fragment-only links, checks images; `tools/tests/check-links.sh` added to Files |
| 2 | The final grep for bare `](phase…` links contradicts "links between history files stay bare" and matches its own pattern in PLAN.md | Accepted. Replaced by the checker (destinations resolve) plus `git grep` for stale root paths, with the plan text written so it does not match |
| 3 | "Tracked file" semantics conflict with the new untracked history README; `git mv` stages part of the change | Accepted. Checker reads the working tree; Verify runs on the finished tree before commit |
| 4 | Testing drift by editing `Info.plist` touches a file outside Files and cannot prove both keys are checked | Accepted. Pure extractor tested on in-memory samples (each key mismatched or missing); `Info.plist` stays untouched, Verify checks its diff is empty |
| 5 | Moved docs and the logs mix Markdown destinations with repo-root path strings (`fixtures/…`) | Accepted. Step 26.3 now handles the two kinds separately; only history-doc root paths change |
| 6 | clap renders a trailing newline; subcommand rejection untested | Accepted. Exact `"multi-link {}\n"`, `DisplayVersion`, stdout, exit 0 for both flags; `overview --version` rejected |
| 7 | "Exit 0" vs "listed in PROGRESS.md" contradict for old breaks; fixing them may need other files | Accepted. Baseline on the unchanged tree first; zero failures required; a break outside Files stops the step for an amendment |
| 8 | Rename check depends on staging and branch, misses untracked files; `docs/history/` must exist first | Accepted. `mkdir` first; stage `docs/` only, compare to `HEAD`, count `R100` = 22 and the README as the only add |
| 9 | Heading + copyright check accepts an incomplete license; `.claude/` check needs the folder to exist | Accepted. `diff` against GitHub's MIT template; `git check-ignore` on `.claude/launch.json` |

### 2026-11-17 — Phase 24 plan critique (Codex, read-only)
| # | Point | Decision |
|---|---|---|
| 1 | "Existing executable" conflates ownership with health; temporary/odd paths undefined | Accepted. D2 now names the tests (exists, regular, executable, canonical, outside `/Volumes/` / AppTranslocation), treats temporary/missing/non-executable as `outdated`, probe injectable, never runs the binary |
| 2 | An `other copy` with `async` drift would still be repointed by plain apply via the merger | Accepted. Ownership is independent of drift: `other copy` events stay byte-identical without `--take-over`; tests for drift, duplicate and a mixed missing event |
| 3 | R6 does not establish app ownership; stored strings are compared literally | Accepted. D3 calls app ownership a new policy; alias resolving to the running binary counts as the same path; take-over writes the canonical path; tests for alias / different / dangling |
| 4 | One `owner` cannot describe five events | Accepted. `owners` array (sorted unique), always present |
| 5 | `--json` with `--take-over` and bare `setup --take-over` undefined; `docs/design.md` is the binding contract | Accepted. `--json` rejects `--take-over`; bare setup still asks unless `--yes`; `docs/design.md` added to 24.2 Files |
| 6 | Step 24.3 misses every `ok` predicate and the two decoding layers | Accepted. Named all predicates and both layers |
| 7 | Arguments mapping for fixable hooks ambiguous | Accepted. App apply always passes `--take-over`; Remove unchanged |
| 8 | Notification test must reproduce the delayed transition; hook errors must survive | Accepted. Test via denied refresh then `pollTick()`; notification actions stop clearing `actionError` |
| 9 | Verify commands lack working dirs; generic executable unrecognized; brew upgrade can't prove the regression | Accepted. Subshell `cd`s, a temp executable named `multi-link`, brew upgrade recorded as persistence evidence only |


### 2026-11-15 — Step 22.5 Files amendment: cooperative-pool deadlock (Claude)
| # | Finding | Decision |
|---|---|---|
| 1 | CI run 43678448297 hung 28 min in `swift test` with no output. Cause: `Watcher` (2 readers per child) and `MenubarActions.run` did blocking `read()` / `readDataToEndOfFile` / `waitUntilExit` inside `Task.detached`, which runs on Swift's cooperative pool (one thread per core; macos-15 runners have 3). Parallel tests blocked every pool thread, so the tasks that quit the children never ran. Reproduced locally with `LIBDISPATCH_COOPERATIVE_POOL_STRICT=1`. A real app bug too, not only a test artifact | Accepted. Files gain `apps/menubar/Sources/MenubarCore/{BlockingIO,Watcher,Actions}.swift` (blocking calls move to dedicated threads) and `apps/menubar/Tests/MenubarCoreTests/CoreTests.swift` (one regression test: more watchers and actions than cores). No other source or test changes |

### 2026-11-14 — Step 22.3 Files amendment: tap update script (Claude)
| # | Finding | Decision |
|---|---|---|
| 1 | Verify says "cask.yml's logic lives in a script tested with stub `gh` / `git`", but Files name no such script; `render-cask.sh` should stay a pure renderer | Accepted. Files gain `tools/update-tap.sh`. Why: the workflow stays a thin caller (env values in, script runs), and the release checks, version order and push are testable on this Mac with stubs |
| 2 | Brew style / audit / install need writes to Homebrew's folders and `/Applications`, outside Codex's sandbox; the real cask's `multi-link.app` and link would collide with the owner's app | Accepted. Claude runs the brew part with the rendered cask, swapping only token, app name, bundle id and link name for a never-seen id; owner OK 2026-11-14 ("Yes, both") |

### 2026-11-14 — Step 22.1 Files amendment: Phase 9 fixture logs (Claude)
| # | Finding | Decision |
|---|---|---|
| 1 | Codex's fresh-clone run of `cargo test` fails (`menubar_matches_claudes_five_keys_byte_for_byte`): `.gitignore`'s `*.log` kept 13 synthetic Phase 9 redirect logs (`fixtures/sessions-phase9/**/*.log`, 41–336 bytes, "synthetic banner", `/home/dev/…` paths, no personal data) out of git since Step 9.x, so tests passed only on the owner's Mac | Accepted. Step 22.1 Files gain `.gitignore` (one line `!fixtures/sessions-phase9/**/*.log`) and those 13 files. Why: R1 must pass from a fresh clone; the fixtures are already scrubbed synthetic data, so committing them is the fix, not skipping the test. `fixtures/raw/` stays ignored |

### 2026-11-14 — Phase 22 amendments from the Step 22.0 spikes (Claude)
| # | Finding | Decision |
|---|---|---|
| 1 | Homebrew 7 refuses casks from an untrusted tap | Accepted. `brew trust --cask` before install in R3, the README (22.6) and test taps |
| 2 | `depends_on macos: ">= :sequoia"` fails `brew style` | Accepted. `:sequoia` |
| 3 | Upgrades keep the Gatekeeper approval when the designated requirement matches | Accepted. Caveats: Open Anyway once after a fresh install, not after every upgrade |
| 4 | Brew refuses an existing app in `/Applications`; `--adopt` only at the same version; `--force` deletes without a backup | Accepted. README: delete the DMG copy first or `--adopt`; never suggest `--force` |
| 5 | Through a link with another name, hook entries aren't recognized and apply appends copies | Accepted. R6 tests both link names |

### 2026-11-14 — Phase 22 plan critique (Codex, read-only)
| # | Finding | Decision |
|---|---|---|
| 1 | The brew spike with a `file://` URL and the already-approved 1.18 app proves nothing about a fresh install and can collide with the owner's app | Accepted in part. Never-seen bundle id, app name and link name; v1/v2 served over HTTP so brew downloads them; first launch, CLI before/after Open Anyway, upgrade, existing-app case. A VM or fresh account stays the owner's call (as in 21.0). Unsigned-tap support stays unconfirmed until it passes |
| 2 | `sudo ln -sf` can overwrite a file made after the check; quoting; no uninstall step | Accepted. No `-f`, shell-quoted path, tests for occupied / directory / dangling paths, README Uninstall line |
| 3 | A matching tag doesn't prove the tagged commit passed CI; checksum file with an absolute runner path | Accepted. Tag commit must be on `main`; the full R1 job runs on it (`workflow_call`) before the draft; `.sha256` holds the basename |
| 4 | Tap token trust boundary | Accepted. Strict tag pattern, env-passed event values, exactly two expected assets, template from the default branch only, `persist-credentials: false`, token only on the push step, every action SHA-pinned |
| 5 | Pin the `binary` stanza; `hook.rs` uses `current_exe()` without canonicalizing | Accepted. `#{appdir}` form pinned; new R6 and Rust work in 22.1, tested through a real symlink |
| 6 | `login_item` doesn't manage `SMAppService`; adopting a DMG install, links surviving uninstall | Accepted. No `login_item` stanza; caveats and README cover Open at login, hooks and the link; existing-app behaviour found in 22.0; no automatic hook cleanup |
| 7 | Mixed or broken link states; a cargo copy isn't in those two folders | Accepted. Per-place states including `broken`; `command -v` hint; the wrong cargo example removed |
| 8 | Verify gaps: clean clone lacks the step's files; YAML parsing misses workflow semantics; no test URL override | Accepted. Step files copied into the clone; `actionlint` if the owner OKs installing it; `--url` for the test tap; release and tap logic in scripts tested with stub `gh` / `git` |
| 9 | Image defaults to Xcode 16.4; pin and assert toolchains; exact clippy; `--locked` | Accepted (R1) |
| 10 | 22.5 mixed first remote run, release and repair with no files for fixes; no-go branch; prereleases, ordering, reruns | Accepted. Split: 22.5 first remote run on `main` (fix files listed), 22.6 docs and release; 22.3 skipped on a no-go; cask workflow serialized, refuses prereleases and older versions, rerun no-op; owner publishes by hand so the `release` event fires |

### 2026-11-14 — Step 21.5 Files amendment: release version (Claude)
| # | Finding | Decision |
|---|---|---|
| 1 | The DMG was named from `CFBundleShortVersionString` `1.0`, while the project's releases are numbered 1.x (this phase is Release 1.18); the crate is `0.1.0` and the CLI has no `--version`, so the release label is the only version a user sees | Accepted. `apps/menubar/Info.plist` → `1.18` (`CFBundleShortVersionString` and `CFBundleVersion`), added to Step 21.5's Files. Why: the DMG, the GitHub release tag and the README say one number; `1.0` would read as a separate product line. No code or test reads the version |

### 2026-11-13 — Phase 21 plan critique (Codex, read-only)
| # | Finding | Decision |
|---|---|---|
| 1 | AGENTS.md forbids writes in `~/.claude/`; E3 said customized files stay unchanged, but today's merger keeps customized events and fixes the rest | Accepted. One narrow AGENTS.md exception (21.1); `hook apply` keeps today's per-event behaviour |
| 2 | Hand-set quarantine is weak evidence; a clean `CLAUDE_CONFIG_DIR` doesn't reset macOS permissions | Accepted in part. Safari download from a local server (real quarantine), new bundle id per run, open from the DMG and both Applications folders. A fresh macOS account or VM is the owner's call (admin password), not required |
| 3 | Byte-equal to today's command inherits its lost-update race; test failures | Accepted. Re-read before rename, refuse stale writes, failure and no-op tests; the remaining race goes in the README |
| 4 | Notification row must use Phase 20's full rule; move the startup request into the setup action | Accepted |
| 5 | SMAppService has more states than registered / not | Accepted. All statuses, Login Items settings action, unregister, one real login launch |
| 6 | The admin CLI link is unspecified and edge-case heavy | Accepted: deferred (non-goal for Phase 21) |
| 7 | One harmless Terminal script doesn't prove the packaged jump's permission; never prompt while polling | Accepted. `AEDeterminePermissionToAutomateTarget`, ask only on the button; spike (e) checks attribution |
| 8 | Nested signing; `hdiutil verify` doesn't prove launch; permission retention across builds is a hypothesis | Accepted. Inside-out signing, both verified, smoke launch, spike (f) |
| 9 | Persistent setup from a mounted/translocated copy; uninstall needs a writer too | Accepted. Move-to-Applications gate; `hook remove`; README states hooks after a deleted app |
| 10 | Pin the setup contract; split 21.2; board needs the setup panel and error states | Accepted. Contract in 21.0; 21.2 split into bundle (21.2) and window (21.3); board 21 gets error states. Choosing another config folder in the app is a non-goal |

### 2026-11-12 — Phase 20 plan critique (Codex, read-only)
| # | Finding | Decision |
|---|---|---|
| 1 | Always-on `--notify` burns markers while permission is pending or denied | Accepted: notify mode keeps following permission (R3) |
| 2 | The lock also kept two app instances from racing | Accepted: lock kept as a single-instance guard; second instance quits (R3) |
| 3 | Old pane watchers keep running after the deletion | Accepted: owner turns the pane off and restarts Claude Code before the real check (R6) |
| 4 | "Any row test still useful" drops real behaviour tests | Accepted: R4b lists every behaviour to migrate |
| 5 | Kept tests read pane fixtures that would be deleted | Accepted: every `include_str!` input copied first (R4) |
| 6 | Pane output can't make whole menubar keys; `check.sh` sorts keys | Accepted: keys captured from real `menubar` output, rows cross-checked, added to the byte test (R4, 20.0) |
| 7 | `git ls-files mod` can't be empty without staging; tick harness unspecified | Accepted: on-disk check for Codex, index check by Claude; 19.1 harness named (20.1) |
| 8 | No Pane schema section to move; Menubar leans on pane semantics | Accepted: Menubar made self-contained, lock delivery text removed (R5) |

### 2026-11-12 — Phase 19 plan critique (Codex, read-only)
| # | Finding | Decision |
|---|---|---|
| 1 | App-lifetime lock silences both front ends when permission is denied or the watcher is down | Accepted: lock only while permission granted and watcher healthy; `O_CLOEXEC`; second instance never posts (M2) |
| 2 | Lock release alone doesn't restore delivery; transitions recorded before claim | Accepted: pane checks the lock at claim time; app watcher sees the transition itself; loss window ≤ 10 s documented (M2) |
| 3 | `notify.id` loses the hand-off identity | Accepted: `run` (invocation) plus `session`, `step`; request id = `run`; test two hand-offs to one session (M2, M5) |
| 4 | Repo inclusion / ordering contradict pane and overview | Accepted: pane visibility rule (quiet waiting/stale kept), overview repo order; keys for each case (M1, M5) |
| 5 | No source for a repo-level step header | Accepted: rule from `active_steps` (none / one / several → newest + `more`) (M1) |
| 6 | Terminal actions from a GUI app need an Automation check and quoting | Accepted: 19.0 spikes jump and Open TUI from the `.app`; `NSAppleEventsUsageDescription`; argv, quoting test (M3, M4) |
| 7 | A posted request isn't a visible, audible notification | Accepted: retained delegate, `[.banner, .sound]` in the foreground; 19.0 checks both (M4) |
| 8 | Bundle and signing contract implicit; ad-hoc identity changes per build | Accepted: macOS 15 target, bundle contents pinned, `codesign --verify --strict`, launch via `open`, rebuild re-prompt recorded (M3) |
| 9 | Streaming boundary untested; fixture path unspecified | Accepted: split-chunk, multi-line, dispatch, unknown `v`, stderr, no restart after Quit; fixtures via `#filePath` (19.2) |
| 10 | Verify lines not reproducible | Accepted: exact commands, working dirs, script list; tick measured by Claude with a scratch harness, as Phase 17 (19.1) |

### 2026-11-12 — Step 18.1 scope (Claude, Codex stop)
- Codex stopped: the new `detail` field breaks the exhaustive `OpenAction::Unavailable { reason, command, cwd }`
  pattern in `crates/cli/src/tui.rs` (`open_result`). **Accepted:** 18.1 may touch `tui.rs` for compile compatibility
  only (`..` in such patterns, and a temporary `Jump` arm that refuses like `main.rs`'s); the TUI's real jump stays
  18.2.

### 2026-11-12 — Step 18.0 amendments (Claude, during the step)
- **Which record is the target.** "The existing output-schema pick" was replaced by a rule on the snapshot itself:
  of a session's records, exactly one live (pid present with matching `lstart`) → it; none → `process_changed`; two
  → `ambiguous_process`. It needs no other probe and handles newer-dead/older-live (fixture 18000009) directly.
- **Fixture snapshot.** Fixture mode reads `<root>/fixture-ps.txt` (raw `ps` text, so the real parser is tested); a
  root without it keeps today's answer, so the phase 9 open keys stay unchanged. Snapshot failure, malformed text and
  duplicate pids are whole-snapshot cases and go to 18.1 unit tests, not keys.
- **Unavailable `command` unchanged.** "(after it ends)" was dropped: the `command` text stays today's so existing
  consumers and keys do not change; a new `detail` field (only when present) names the multiplexer or app.
- **iTerm2 by bundle id**, so a Mac without iTerm2 never shows a "Where is iTerm2?" dialog; it stays untested.

### 2026-11-12 — Phase 18 plan critique (Codex, read-only, Codex loop)
`codex-quota.py` → `CODEX: OK`. Nine findings; all accepted.
1. **Snapshot failures had no "never resume" rule.** **Accepted**: any failed, denied, truncated, malformed or
   duplicate-pid snapshot → unavailable `process_unknown`, never exit evidence, never `Resume`; a test per branch.
2. **Liveness and tty came from different `ps` calls (pid reuse).** **Accepted**: one snapshot with `lstart`; the pid
   must match the record's `procStart` in that same snapshot, else `process_changed`.
3. **Which record when a session has several.** **Accepted**: the existing output-schema pick; two live → `ambiguous_
   process`; fixtures for newer-dead/older-live and two live.
4. **TUI Enter is navigation.** **Accepted**: the jump uses the existing open key `o` (`FreshOpen`); Enter unchanged.
5. **18.1 cannot compile without a `Jump` arm in `main.rs`.** **Accepted**: a temporary refusing arm (exit 3) in 18.1.
6. **`scanner.rs` builds the resolver.** **Accepted**: added to 18.1's files; one snapshot per resolver build.
7. **tty forms differ (`ttys004` vs `/dev/ttys004`, `??`).** **Accepted**: one canonical `/dev/ttysNNN`; 18.0 records
   both raw values; fixtures for `??`.
8. **No deadline; the TUI waits on its child.** **Accepted**: 5 s deadline then kill; every other failure is a reason;
   the TUI is not suspended for a jump.
9. **Pane keys changed in 18.0 would fail 18.1–18.2; no whole-phase Verify.** **Accepted**: pane keys change in 18.3
   only, proven additive; Step 18.4 spells out the whole-phase Verify.

### 2026-11-11 — Step 17.4 scope (Claude, real check)
- The real PTY check found two mod bugs: the pane sized itself from `e.viewport` (the whole screen) instead of its
  own body (`e.props.bodyColumns`, `e.props.scroll.bodyRows`), so long rows wrapped and overflow never ran, a Phase 16
  bug that Phase 17's longer lines exposed; and a 1.13 binary's `unexpected argument '--notify'` looped as a crash
  instead of "too old". **Accepted:** `mod/multi-link-pane/hooks/register.tsx` and `register.test.tsx` join 17.4's
  files for these two fixes only. Claude made them, so Codex reviewed them (read-only, clean). Also fixed: the
  wrong date on design H6 (2026-11-12 → 2026-11-11).

### 2026-11-11 — Step 17.2 tick cost (Claude, review)
- Host measurement (release, real `~`, this repo, method of 16.4): warm tick **363 ms CPU** with the strip on,
  388 ms with `--notify`, **189 ms** with a session that has no step (no strip). The 250 ms budget fails, and the
  per-pass `scanner.graph` for the strip is about 175 ms of it. **Decision:** keep the strip but rebuild it only
  when its inputs change: this row's step, or any session's `(id, state, last_activity)` or link set in the
  all-time refresh; and at least every 30 s regardless, so `live_parts`' 5-minute staleness and active minutes
  still move. Between rebuilds the pane reuses the last strip. Same file (`pane.rs`), done as 17.2 review round 1;
  the budget then has to pass with `--notify` on, since 17.3's mod runs with it.
- Round 1 result: 190 ms/tick (193 with `--notify`) on an idle repo. But a working session's `last_activity`
  moves on nearly every tick, which would bring back the per-tick rebuild exactly while someone works. **Round 2:**
  drop `last_activity` from the key; the strip's minutes and live/stale edges move with the 30 s rebuild, which is
  fine for a display in whole minutes.

### 2026-11-11 — Step 17.1 scope (Claude, Codex stop)
- Codex stopped: `graph.rs` has no `said` helper to make `pub`; the logic is inline in the Codex part builder
  (`last.filter(completed).and_then(last_agent_message)`). **Accepted:** 17.1 may extract it into one `pub` helper
  that both graph and pane call, with `graph --json` output unchanged (its golden tests prove it). Nothing else in
  `graph.rs` changes.
- Review round 1 moved the raw-rollout reader into `pane.rs` (graph keeps a one-mode helper), so the CLI needs the
  workspace's own `multi-link-codex` crate (compressed rollouts). **Accepted:** `crates/cli/Cargo.toml` and
  `Cargo.lock` join 17.1's files; no outside crate is added.

### 2026-11-11 — Step 17.0 amendments (Claude, during the step)
- **No `strip-chain` / `strip-none` keys.** With H1 applied, the existing keys already cover the strip: `idle-recent`
  (7 parts, this session on two, so the 4-part fold), `children-exact-likely` (a running Codex part and a done Claude
  part), `ambiguous` (null statuses), `busy` (one part, not this session's), and `waiting-stale` / `unseen` (null).
  Duplicate keys would test nothing new. `openable.json` is added (the only fixture session whose `open` answers
  `AppLink`: phase9 `92000002` at 06:00).
- **Two tests read the keys, not one.** 16.2's watch unit test includes `children-exact-likely.json` and counts its
  top-level fields; it fails with the golden test after the key change and is 17.1's to update.
- **H3 uses `onPress`.** The spike showed a `ui.press` hook must answer `{ element }`; a `Button`'s `onPress` is the
  simple path (design → Phase 17 decisions).

### 2026-11-11 — Phase 17 plan critique (Codex, read-only, Codex loop)
`codex-quota.py` → `primary: 0%`, `secondary: 60%`, `CODEX: OK`. Ten findings; all accepted. (The plan was first
committed in `ada2d4b` before these fixes; this entry and the revised Phase 17 text supersede it.)
1. **`said` had no Claude source and Codex `said` is per hand-off.** **Accepted**: Claude `said` is null this phase;
   Codex `said` is the last completed turn's final message via the graph's helper on the whole rollout (a `pub` on it
   is the only core change).
2. **The marker claimed delivery before it could happen.** **Accepted**: only `--notify` watchers (notify on, macOS)
   claim; delivery is at most once and said so in the README; a failure is shown, not retried.
3. **7-day cleanup raced with claims and broke dedupe.** **Accepted**: markers are permanent tombstones, no cleanup.
4. **A Codex id is not a run.** **Accepted**: a run is a hand-off (invocation id + child); markers keyed by
   invocation id; test two hand-offs sharing one Codex id.
5. **`Open in app` could resume in a terminal if the answer changed.** **Accepted**: `openable` = `AppLink` exactly;
   new `open --app-only` re-checks at press time and refuses anything else.
6. **A busy session could mark old parts running.** **Accepted**: part status from the graph's `live_parts` and
   stale rule, with a `stale` status; test old and current parts of one session.
7. **Event source and baselines were vague.** **Accepted**: events from the refresh before pane filtering, completion
   by the hand-off window's `turns_complete`; baselines for first pass, late discovery, failed scans, reappearance.
8. **Privacy of notification text and check logs.** **Accepted**: body capped at 120 characters; raw real data stays
   in scratch, committed logs scrubbed, synthetic text for the notification check; README states the exposure.
9. **Strip folding and expanded rows had no overflow rule.** **Accepted**: every part of this session is marked; the
   fold keeps this session's newest part; a full drop order including an open row's lines.
10. **Verify inputs were not reproducible.** **Accepted**: 17.0 pins tick scripts and commands; 17.2 gets an
   injectable marker store with a barrier; CPU by 16.4's `ps -o time` method; mocked tests kept apart from the owner's
   desktop check.


### 2026-11-11 — Step 16.1 file scope (Claude, Codex blocker, Codex loop)
- Codex stopped before coding: G1 says the pane runs the TUI worker's exact refresh, but `refresh_with_live` in
  `crates/cli/src/tui.rs:114` is private. **Accepted**: 16.1's Files gain `crates/cli/src/tui.rs` for one change,
  `refresh_with_live` becomes `pub(crate)`, with no behaviour change. Why: copying the pass into `pane.rs` would let
  the pane and the TUI drift, which is what G1 exists to prevent.

### 2026-11-11 — Step 16.0 amendments (Claude, G5 spike and while writing the keys)
- **G5 (a) passed in the terminal**, so G1 keeps `--session <id>` (no `--transcript` change). The desktop-app half of
  (a) and (b) is pending for 16.4 (owner turns the mod on). (e): the test kit mounts the pane on all four surfaces;
  16.3 tests `terminal` and `desktop` as planned.
- **Started Claude children are rows.** G1 said "top-level sessions", but in the repo view a step session started by
  the coordinator (S3) nests under it at any depth. Every Claude lane is now a pane row (only Codex lanes nest), or the
  coordinator's step sessions, the reason board C was picked, would hide inside the coordinator's row. No fixture key
  has a started child (none of the nine cases needs one); 16.1 tests it.
- **Placement is the overview's (T11)**, the repo view's own rule: G1 named `live.rs` `parent_links`, which nests a
  child under a parent in another repo; the repo view keeps such a child top-level in its own repo, which is what G1's
  "a child whose parent is in another repo stays top-level" asks for. In the phase14 fixture the two rules pick the
  same parent for every same-repo child, including the 21:32 tie on `14290000`.
- **Quiet waiting and stale sessions stay** (review finding 1): the repo view's "activity in the window" rule hid a
  waiting session after 2 h quiet, so G1's `waiting` section and the owner's own row could go empty. Visible now also
  means `waiting` or `stale`. New key `waiting-quiet.json` (phase9 at 12:00, both rows have no activity in the window).
- **Review round 1** (fresh adversarial Claude subagent; rebuilt all nine keys from the pins: byte for byte equal).
  Accepted: 1 (above); 2 order is a flat `started_at` sort, not pre-order; 3 `seen` = in this object (narrows G1's
  "in the data"); 5 Codex step = `home_label`'s placing link, else latest hand-off, stated; 6 `repo` = mapped cwd
  even with no group; 7 `step` set even when a title wins; 9 candidates in links-report order. Rejected: 4 a
  cross-repo run missing from its parent's pane (G1 chose "a child appears once, in its own repo"; backlog
  candidate); 8 durations clipped to the window (the TUI shows the same words; the pane matches the TUI).
- **Pinned** (field rules, order, `TZ=UTC` for the keys, pretty vs compact JSON) in `docs/design.md` → Phase 16
  decisions, "Pinned while writing the keys".

### 2026-11-11 — Phase 16 plan critique (Codex, read-only, Codex loop)
`codex-quota.py` → `primary: 0%`, `secondary: 56%`, `CODEX: OK`. Ten findings; all accepted, most by reusing rules
the TUI already has.
1. **"Done" had no evidence behind it** (Claude has no end time; Codex "done" is `turns_complete`). **Accepted**: the
   third section is `recent` = every other row with activity in the window, using W5's phrases; no end time invented.
   Board 16 C relabelled `recent (2h)`.
2. **Nesting could duplicate a child or pick an old parent.** **Accepted**: G1 uses the existing `parent_links` rule
   (latest placing link, then index), a child appears once, and an absent or other-repo parent leaves it top-level.
3. **No place for ambiguous or unlinked hand-offs.** **Accepted**: they are never children; they show on the parent as
   `N possible runs` / `no codex run found` (W5, W8) through a `handoffs` field.
4. **Idle and unknown sessions had no section; `seen` was vague.** **Accepted**: they go in `recent`; `seen` means
   found in the data; an unseen session gets a pinned placeholder row; imported rows are left out as the TUI does.
5. **Change suppression compared clock fields.** **Accepted**: compare the object minus `now` and time phrases, with a
   30 s heartbeat; tests split "only time moved" from a real change.
6. **The API check was too narrow and `-p` is not interactive.** **Accepted**: 16.0 is a spike in an interactive PTY
   session covering session id, pane redraw, command, long-lived spawn and its kill on unload, and the test kit's
   surfaces; 16.3's surface list follows what it finds.
7. **Parent-pid alone is not session cleanup.** **Accepted**: the mod ends the spawn loop and cancels retry timers on
   `session.end` and unload; the pid check stays as a backstop (and covers a parent pid of 1 at start); tests for
   unload during streaming and during backoff.
8. **Answer-key commands were not reproducible, and fixture mode skips git.** **Accepted**: PROGRESS lists each key's
   full command; 16.1 adds a test that builds a temporary git repo with a worktree.
9. **The refresh path was unspecified.** **Accepted**: the pane runs the TUI worker's exact refresh with one shared
   `now`, and 16.2 measures that exact pass against the 250 ms budget (over → stop and plan).
10. **Overflow undefined when working rows alone overflow.** **Accepted**: header, this session (with up to 3
   children) and footer are always kept; other rows drop from `recent`, then `waiting`, then `working`; `+N more`
   counts sessions; display-width cuts; tests at small sizes and a working-only overflow.

### 2026-11-11 — Step 15.2 input type (Claude, Codex blocker, Codex loop)
- Codex stopped before coding: rendering from `multi_link_core::LoadSnapshot` needs `multi-link-core` in
  `crates/tui/Cargo.toml`, outside 15.2's files. **Rejected the manifest change**: `multi-link-tui` depends only on
  `multi-link-model` and ratatui, and the CLI already translates core results into tui-owned types (`app::Refresh`).
  Pulling core (scanner, readers) into the presentation crate for three numbers would break that layering. Instead
  `loading.rs` defines its own plain input (`LoadPhase` enum `Listing | Reading | Linking | Done`, `files_done`,
  `files_total`); in 15.3 the CLI maps `LoadSnapshot` (phase string) to it each frame. F5's "pure function of (time,
  progress, size, theme)" is unchanged; 15.2's Files are unchanged.
- **Listing counter (review).** F5 names no counter for phase `listing` (totals hidden as 0 / 0 by 15.1). Codex drew
  `listing transcripts…` with an empty bar. **Accepted**: it says what is happening, where `reading transcripts  0 / 0`
  would claim a total of zero before one exists. No golden covers it; a test pins the text.

### 2026-11-11 — Step 15.1 F1 amendment (Claude, during review, Codex loop)
- **F1 now also prefetches Claude desktop-app records** (`multi_link_claude::app_record_paths` /
  `read_app_record`, the `app_records` cache). Measured on real `~` after the first 15.1 implementation: 166 records,
  87 MB, read serially in 544–554 ms per cold pass (scratch harness, 3 runs), outside F1's list and about a quarter of
  the 2.0 s budget; F3 (b) was 1842 / 1881 ms medians, a 6 % margin. Same rules as transcripts: stamp before the read,
  failures uncached, the serial loop the only reporter (a `Bad` read stays a bad record there); they count in
  `files_total`. Why: same per-file hot spot, same file, no new risk. Not taken here: the all-time pass's serial
  `git rev-parse` per new cwd (~390 ms cold, `RepoMode::map`), which is repo lookup, not parsing; a lever for 15.1a if
  F3 ever misses.

### 2026-11-11 — Step 15.0 amendments (Claude, while writing the goldens)
- **F5 centre.** "Centre (W/2, art height/2)" puts the 76×22 centre at row 7.5, but the board's `drawC` uses
  `cy = 7.2` at 15 art rows, so the 76×22 golden could not equal the board's frame (15.0 Verify). Now 0.48 × art rows
  (7.2 / 15), scaled like the radii.
- **F6 to-do bar cells** are `border`, not dim text: the board's track shade is rgb(40,44,52), `border` is #2A2F3A;
  `secondary` (dim text) would make the empty bar as bright as the hint.
- **F7 order** stated (tiny first): "width 30–59 or height 6–15" alone put 29×6 in the middle tier.
- **`loading-76x22-zero`** is phase reading with `0 / 0`, not linking: as linking it was byte-identical to
  `-linking` and never drew `0 / 0` or the T = 0 bar branch (adversarial review, 15.0).
- Everything else F5–F8 left open (rounding, speck wrap, draw order, tail roles, bar rounding, small-size rows, fade
  steps) is pinned in `docs/design.md` → Phase 15 decisions, "Pinned while writing the goldens".

### 2026-11-11 — Phase 15 plan critique (Codex, read-only, Codex loop)
Codex gave 10 points; 8 accepted, 2 in part.
1. F2 `Arc` cannot avoid clones where assembly moves fields out — **accepted in part**: F2 is now measurement-gated
   (only if clones still cost > 0.3 s cold / 50 ms warm after F1), clone only the moved fields.
2. Progress lifecycle (two readers, worker's all-time pass, root reset drops the handle) — **accepted**: one
   generation, total published once after listing both harnesses, handle set by the worker and kept across the reset,
   phases listing → reading → linking → done, monotonic tests.
3. Splash could hide a failed first refresh; terminal restore is CLI-side — **accepted**: error / disconnect end it
   at once with the error footer; CLI test that `q` returns without joining; PTY check in 15.4.
4. Retry policy for failed or changed files — **accepted**: results stored with the pre-parse stamp, failed parses
   uncached and their diagnostics dropped, the serial loop the only reporter; append/replace/delete/malformed/
   unreadable tests. Simulating a failure in the middle of a read is rejected (no seam without a fault-injecting
   reader); an unreadable file covers the error path.
5. One-thread mode is not an independent oracle — **accepted in part**: the committed answer keys (pre-change
   outputs) are the oracle; 1-vs-many and reverse-completion tests compare diagnostics and stats too; a
   `#[doc(hidden)]` thread-count constructor reachable from integration tests.
6. Board time and geometry mismatch (`drawC(t + 1)`) — **accepted**: goldens at `drawC(4.0)`, exact rows H-7/H-5/
   H-3/H-2 and radius scaling.
7. Continuous board shades vs discrete theme roles — **accepted**: F6 quantisation rules; truecolor, 256 and
   NO_COLOR style goldens.
8. Tiny-size coverage — **accepted**: boundary goldens and bounded-buffer tests (0×0 … 60×16, origin, big counts).
9. Fade vs timing; no runtime seam — **accepted**: deadline-based 250 ms fade, explicit timeline, no new timer (the
   existing 50 ms loop draws from the clock), skip key consumed once.
10. Gate does not prove the TUI's readiness — **accepted**: F3 budgets (a)–(d), worker path with and without
   `--live`, baseline recorded in 15.0, numeric warm rule.

### 2026-11-10 — Step 14.3 Files amendment (Claude, during the step, Codex loop)
- Codex stopped before coding: L9's per-session call cache needs the scanner's transcript list (core-private) and
  the reader crates (not CLI dependencies). Accepted. Options weighed: (a) cache inside `Scanner::live` — the worker
  already owns one `Scanner` and every other parse cache lives there, so this keeps L9's "cached in the CLI worker"
  meaning (the worker's state) with no API growth; (b) a public reader API plus CLI Cargo deps — more surface for
  no gain. Chose (a): Files gain `crates/core/src/live.rs`, `crates/core/src/scanner.rs`, `crates/core/tests/**`.

### 2026-11-10 — Phase 14 plan critique (Codex, read-only, Codex loop)
Quota check: `CODEX: OK` (31% / 44%). Ten points, each checked against the code; outcome:
1. Busy/stale Codex never have `state_since`, so stale order and `stale since T` had no data → **accepted**: wait /
   stale start = `state_since`, else `last_activity`; busy order uses the last burst's start.
2. Window semantics: cards come from the TUI's windowed pass and bursts are clipped → **accepted**: stated that a
   stale run older than the window is not a card; a clipped burst prints `for over <period>`.
3. Parent choice underspecified; `started_by` is Claude-only → **accepted**: latest non-ambiguous incoming link by
   `at`, ties by report order; no `started_by` fallback; cross-repo parents allowed.
4. G3 kinds need chain position; `back T` undefined; a resumed child could make an old hand-off say `running` →
   **accepted**: card line 1 is `last_asked` for both harnesses; `back T` dropped; outcomes defined from the child's
   turns, `running` only for the child's latest incoming link.
5. `graph::tally` drops `at` → **accepted**: 14.1 extracts a shared summary that keeps the latest `at`; graph JSON
   unchanged and checked; hand-offs on cards are `▸ codex exec` (+ step), no chain words.
6. Continuation rows had no sort key; movement undefined → **accepted**: groups (head + children), flattened order,
   `↑↓` by group head, `←→` within the group, fallback to the same flattened index.
7. Cache keyed on the main file misses subagent files → **accepted**: dependency set (main + subagents, with inode),
   as T1; cold, warm and changed-file timings in 14.4.
8. 14.0 changed footer goldens before 14.3's code; `phase9/check.sh` needs `6` → **accepted**: footer goldens move to
   14.3; every check command spelled out.
9. `codex_steps` is private in the CLI → **accepted**: 14.1 moves `codex_steps` / `started_steps` into core and adds
   `crates/cli/src/tui.rs` to its Files.
10. Small sizes untested → **accepted in part**: a 60×20 golden and display-width cutting are added, and a card that
   cannot fit is clipped with `↓ N more`; arbitrarily small sizes beyond that are not tested (no screen does today).

### 2026-11-10 — Phase 13 plan critique (Codex, read-only, Codex loop)
Quota check: `CODEX: OK`. Nine points; outcome:
1. C1 ignored control flow (`|`, `||`, `;` after a failed `cd`) → **accepted in part**: operator rules added (`||`,
   `|`, `&` → unknown; `||` before the `cd` → unknown). `;` is kept with the stated assumption that the `cd`
   succeeded: 10 real cases use it, and a failed `cd` to a literal path usually leaves no run in that folder.
2. `CDPATH` redirects plain relative names → **accepted**: only absolute, `./` and `../` targets resolve.
3. Brace expansion → **accepted**: literal grammar is an allow-list of characters.
4. Opaque commands and wrapped `cd` → **accepted** as a deny-list of folder-changing builtins plus "bare `cd`
   only". An allow-list of commands was **rejected**: real commands put `export`, `$(date)`, `timeout`, `cat <<EOF`
   between the `cd` and the launch, and external commands cannot change the shell's folder.
5. C3 precedence and unknown options → **accepted**: known flags listed; unknown option, `--`, `-` or redirect → no id.
6. `overview.rs` builds `Link` → **accepted**: added to 13.1's Files.
7. Resize check passes on a crash → **accepted**: startup and a zero exit status are required.
8. Final resize repeated the same size → **accepted**: the last resize goes to a third size. Proving the write
   stalled **rejected**: no portable signal; the 5/5 FAIL at 8d2cc22 shows the condition is reached.
9. K1 grouping must use the launch folder → **accepted**: fixture (i) uses different session folders converging.
Real effect of the stricter C1, recomputed (scratch, counts only): all 31 literal cases still resolve.


### 2026-11-10 — Step 12.0 amendments (Claude, while writing the keys)
- **K1 tightened.** Writing case (i) showed "h''s unique nearest" removes a run even when h' itself stays ambiguous and
  takes nothing, then can hand h a far run (critique point 2 only half closed). K1 now removes r only when r is h''s
  own choice (K2/K3 on its original list). Real data: identical transitions to the K4 table (simulated on the
  2026-11-10 export, counts only).
- **K3 words and graph edge.** With `candidates` = survivors, a K1 pick has an edge count of 1, so "nearest of N runs"
  could not come from it. Words are now `matched by time · nearest run`; the graph `Edge` gains `nearest_run: true`,
  omitted when false (no existing graph key changes). 12.1 Files gain `crates/core/src/graph.rs`.
- **K2 scope** stated: launch hand-offs only; R7 unchanged (was implied by K4 and the 12.1 Verify).
- **Files.** `crates/core/tests/keys-before-phase6.json` holds a copy of `links-amb-hidden.json`, so its amb-1 value
  changes with the key; added to 12.0's Files.
- **Found:** option-first explicit-id resume is not recognised as a resume (case h pins today's behaviour); backlog.

### 2026-11-10 — Step 12.1 amendment (Codex stopped on scope)
- `Edge` is defined in `crates/model/src/lib.rs` and built in `crates/model/tests/graph.rs`; adding `nearest_run` needs
  that test to compile. Accepted: 12.1 Files gain `crates/model/tests/**` (constructor updates only).

### 2026-11-10 — Phase 12 plan critique (Codex, read-only, Codex loop)
Quota check: `primary 0%, secondary 39%, CODEX: OK`. Ten points; outcome:
1. K1 can give a delayed background run to a failed later launch → **accepted in part**: stated as an assumption
   with that counterexample in K1. Kept, because today both hand-offs claim that run (duplicate attribution) and
   the link stays `matched by time`.
2. K1 drops a run even when the other hand-off does not take it → **accepted**: a run is removed only when it is the
   other hand-off's unique nearest original candidate with a strictly smaller gap; fixture (i).
3. Competitor eligibility → **accepted**: competitors are exactly today's creation-window hand-offs (no exact, no
   `dir_moved`, no `resume_id`, no id-less `resume --last`); fixtures (h), (k).
4. Calibration does not validate 5 s / 10 s → **accepted**: margins labelled provisional, the known failure named,
   a masked check on all 29 exact links run now (28 right, 0 wrong, 1 unlinked) and again in 12.2 as a stop gate.
5. Keeping losing runs in `candidates` changes its meaning → **accepted**: `candidates` = survivors after K1, the
   per-match counts written out, and the revision recorded in the schema doc (K0 no longer claims "additive only").
6. Graph and overview consequences → **accepted**: Phase 12 keys include `overview.json` and a `graph-*.json`.
7. `view.rs` missing; graph has no evidence → **accepted**: `view.rs` in 12.1's Files; the graph words come from the
   edge's candidate count, so `Edge` is unchanged; truncation tested.
8. Equal-gap fixture wrong → **accepted**: (f1) and (f2) with exact expected results; ms boundary fixtures (j).
9. Verify commands and invariants → **accepted**: commands named, `phase12.rs` in `cargo test`, order and checkout
   invariance, exact and R7 unchanged. History-window invariance **rejected**: links already use `--since all`.
10. K4 arithmetic → **accepted**: full transition table summing to 234 (118 launch heuristics, not 124; the other
    6 are `resume_turn`), marked descriptive, not an acceptance target.

### 2026-11-10 — Step 11.3 Files amendment (Claude, during the step)
The real check needs a record like `docs/history/phase9-check.md` (method, frames, board comparison) that the README links
to; `docs/history/phase11-check.md` added to the Files. Synthetic content only (W10): real frames are summarised, not pasted.

### 2026-11-10 — Step 11.2 Files amendment (Claude, during the step, Codex loop)
Codex stopped before writing code: `Refresh` is built with exhaustive struct initializers in TUI tests outside
`crates/tui/tests/graph.rs` (`started.rs:179`), so adding `graph_live` must touch them. Files widened to
`crates/tui/tests/**`; only initializer additions are allowed outside `graph.rs`.

### 2026-11-10 — Phase 11 plan critique (Codex, read-only, Codex loop)
Quota check: `primary 20%, secondary 35%, CODEX: OK`. Ten points, all accepted (two in part):
1. "Latest part + Busy" marks an old step live when its session is busy on another step → **accepted**: a Claude part
   also needs its `to` within 5 min of now (L1); test an old step whose parent is busy elsewhere.
2. One global latest part suppresses another parent's work; "no commit" hides work resumed after a commit →
   **accepted**: L1 is per session (last part of its session, ties by index); the commit condition is dropped (the
   5-min rule ends old steps).
3. `Working` on a run window superseded by a resume → **accepted**: a Codex part must also be its child's last part;
   live is tracked by part index.
4. TUI has no core dependency and `Refresh` has no sessions → **accepted**: the CLI worker computes L1 and sends
   `Refresh::graph_live`; `crates/cli/src/tui.rs` and its tests added to 11.2 (L7).
5. `Axis::col` is `None` in folds; zero-width end segment; fitted end is `min(now, window.end)` → **accepted**: N1 now
   names a presentation-only resolver (end → last cell, fold → its last cell).
6. Label can overflow near the right edge; end-label priority unclear → **accepted**: N3 shifts it left inside the
   axis and replaces the end clock when now is the end; tests that expect `now` to vanish are updated and named.
7. Paint collisions undefined → **accepted**: N2 fixes the order (after links, before lanes) and the row range.
8. Visibility must match slots; narrow badge can be clipped; no narrow off-screen rule → **accepted** (L4, L5).
9. Dimmed harness word on `graph_selected` is 3.06:1 / 3.61:1, under 4.5:1; grey boxes would turn harness-coloured →
   **accepted in part**: only borders and `●` dim (non-text, 3:1), harness word and text keep today's colours, grey
   boxes stay grey. This is a departure from board 11d, which dimmed the harness word; 11.3 compares it.
10. Verify gaps: no live snapshot, screenshot example not authorised, no transition check → **accepted in part**: new
    `repo-now` and `step-live` snapshots, `home_html.rs` authorised, 11.3 runs plan → implement → review → fix → idle.
    `step-phase8` must stay unchanged (graph-1.1 has no live part).

### 2026-11-09 — Phase 10 plan critique (Codex, read-only, Codex loop)
Quota check: `primary 6%, secondary 33%, CODEX: OK`. Ten points; outcome:
1. `cat > T` can leave half-written JSON → **accepted**: H6 writes a `mktemp` file and `mv`s it onto the resolved
   target (atomic, symlink kept, `chmod` keeps the mode).
2. Fixed temp names collide; lost updates → **accepted in part**: `mktemp` for temp and backup, absent-file branch
   checks `[ ! -e ]` before `mv`. **Rejected**: a lock or source hash check. No lock is shared with Claude Code, and
   the window is milliseconds on a single-user file; documented as a limit instead.
3. Replacing entries drops user fields (`if`, `shell`, `args`) → **accepted**: such entries are `customized`, never
   changed, named for a hand edit.
4. Numbers and duplicate keys silently change → **accepted**: refuse (exit 2) on the source text. Not
   `arbitrary_precision`: it changes `Number` equality workspace-wide and could break answer-key comparisons.
5. Shell quoting and file privacy → **accepted**: absolute paths, the existing `'\''` quoting, newline paths refused,
   `mktemp` 0600, tests for space, apostrophe, `$(…)`, backtick, leading `-`.
6. `--merged` exit 1 would stop the `&&` chain; stdout must be JSON only → **accepted** (H7).
7. `""`/`"*"`/absent matchers are equal; a narrower matcher is intent → **accepted**: equal forms normalised; other
   matchers are `customized`.
8. One file cannot prove hooks are active; `CLAUDE_CONFIG_DIR` → **accepted in part**: `CLAUDE_CONFIG_DIR` honoured,
   output names the file, exit 0 wording limited to that file, `disableAllHooks` reported. **Rejected**: reading other
   settings levels and managed policy (non-goal; out of proportion to the need).
9. Verify misses failure cases → **accepted in part**: failing merge (stub binary), non-regular, dangling and
   unreadable targets added. **Rejected**: a concurrent-run test (not deterministic; the race is documented).
10. 10.2 proves agreement with the checker, not running hooks → **accepted**: 10.2 Verify needs a post-merge session
    that ends `finished` / `session_end`.

### 2026-11-08 — Step 9.4 scope amendment (Claude)
Codex stopped before coding: R5 clears an `ended` record only on a later main-transcript *turn*, and `Transcript`
exposes no turn timestamps (`activity_timestamps` and `last_activity` also count meta records, `/exit` echoes and
subagent activity, so using them could clear a real `/exit`, whose echo records follow the `cost-state`). Accepted:
Files gain `crates/claude/src/lib.rs` and `crates/claude/tests/**`, limited to one new field with the last turn's
timestamp (turn as defined at 9.0). Rejected the alternative (re-reading the transcript in the core hook reader):
a second scan of every file for one value.

### 2026-11-08 — Step 9.6 / R7 critique (Codex, read-only, Codex loop)
Owner added R7 and Step 9.6 to Phase 9 after the step 8.7 screenshot. 8 points; 7 accepted, 1 in part. Accepted:
(1) the graph already cuts Codex parts by turns between hand-offs (G4), so the G2 "one part = one turn" amendment is
dropped and linking alone must split step 8.7; (2) `--last` is classified as a resume, ignores exact-launch claims
and never falls back to the creation match; (3) turns counted on the non-imported list in both readers; (4) R0 and
the schema amended: `resume_turn` is allowed on a heuristic link, `gap_ms` = turn start − hand-off; (6) the panel
rule stays, with exact assertions; (7) `crates/claude/tests/**` and `crates/cli/tests/**` added. In part: (5) the
10 s window stays but is documented as uncalibrated, with boundary tests, and 9.7 counts more real resumes;
(8) key tests are named and must fail with resume matching off; no generated allowed-diff tool (existing key
tests already fail on any other change).

### 2026-11-08 — Phase 9 plan critique (Codex, read-only, Codex loop)
10 points; 8 accepted, 2 in part. Accepted: (1) `SessionEnd` must not outlive a resume: an `ended` record counts
only with no later turn or hook record, and `process_exit` stays ahead of it (R5). (2) Redirect reads: regular
files only via `fstat` on the opened file (a FIFO would hang the refresh), containment checked on the opened file
(R4). (4) `core/src/sessions.rs` added to 9.2 and 9.4. (5) 9.3 adds `model` (`RedirectFile`) and `core/src/hook.rs`
(the reader rejects unknown evidence, so persisted links would be lost). (6) The opener had no entrypoint or app
mapping: an internal core resolver, no Session keys; `sdk-cli` resumes, unknown/ambiguous → `unavailable` (R3).
(7) One `.zst` opener for discovery, `scan` and `read_details`; failures go to `unreadable`; the cap is `.zst`
only; `Cargo.lock` added (R1, 9.1). (8) Fixture mode trusts records, so SIGKILL is a core test with
`FakeProcessProbe::Gone`. (10) R6 keeps `own_step`'s same-repo and latest-tagged rules, tested worker to App.
In part: (3) `>>` reuse and multiple redirects: exact needs exactly one `session id:` line and one stdout
redirect, and a relative path after `cd` is not read; full shell semantics (subshell redirects, `exec >`) are
not modelled, they simply give no exact link. (9) Verify now compares parsed JSON with `cargo run` and a fixed
`--now`, and only Claude edits keys; an explicit per-value allowlist is kept as 9.0's PROGRESS list plus
`git diff --stat`, not a generated diff tool, because the existing key tests already fail on any other change.

### 2026-11-08 — Step 8.7 Files amendment (Claude, during the step, Codex loop)
Codex stopped twice, both times correctly. (1) My hand-off said "regenerate goldens only via the existing update
mechanism", but the pinned phase6/phase8 goldens have none; the step already allows them to change in clock cells, so I
withdrew that rule, kept the step's diff greps as the guard, and said never to hand-edit golden content. (2) `app.rs`
in-file tests assert `21:54` / `22:25 now` on the repo axis; added `crates/tui/src/app.rs` to Files for those clock
expectations only.

### 2026-11-08 — Step 8.5 review rounds 1–2 (Claude, adversarial subagents, Claude-only mode)
Round 1, 0 Critical / 2 Important / 7 Minor. Accepted and fixed: the coordinator list read the overview's windowed
`children`, so children quiet for 2 h vanished (fix: the worker sends all-time `started_steps`, same rule); the cache test
passed with the fix reverted (fix: counter is `Option`, warm `Some(0)`, one touched file `Some(1)`); `s` during a pending
open; a Codex lane took a step from another repo's parent. Rejected (parked, reasons in PROGRESS): rapid `[ ]` builds each
intermediate graph (~230 ms, last wins); keys before the first graph after a failed refresh (`esc` works, error shows);
the all-time pass runs twice with a graph open (35 ms; removing it needs a core API change); `q quit` hidden at 101–109
columns (the footer already cuts from the end below 120). Round 2: the four fixes ADDRESSED; one new Important parked at
the 2-round cap: the Codex-lane fix checks the windowed group, so a Codex lane whose parent is outside the window says
`no step on this session`. For 8.6's README as a known limit; a later fix sends per-Codex-id steps from the worker.

### 2026-11-08 — Step 8.5 Files amendment (Claude, during the step, Claude-only mode)
G11 measured first: warm `Scanner::graph` 4.7 s on real step 8.4, 4.5 s of it a fresh `multi_link_claude::scan`. 8.3's
entry had flagged this ("a cached or per-file path needs the claude crate"). Fix in core instead: reuse the scanner's
file-key cache of parsed Claude files (no claude-crate change needed). Files gain `crates/core/src/{graph,scanner}.rs`,
`crates/core/tests/**` and `crates/tui/src/graph.rs` (make the `o`/`f` drawing rule shareable so keys cannot drift
from it). Readings pinned for the app: a Codex lane's step is its own latest tagged incoming hand-off; a started child
"has a graph" when it has its own tagged hand-off (its latest one is listed); `[ ]` walks PLAN.md steps with a tagged
hand-off from a Claude session in the repo (all time), then tagged ids not in PLAN.md by first hand-off.

### 2026-11-08 — Step 8.4c review round 1 (Claude, adversarial subagent, Claude-only mode)
9 findings, 0 critical. Accepted and fixed in round 1: 1 the plain-text `overview` count is one level deep
(`crates/cli/src/main.rs`; added to Files because S3 says counts walk recursively); 2 record-only sessions (no
transcript) got `started_by` (S1 names both ends by transcript id; now transcript-backed only); 3 the hand-off count
test compared two empty lists (now compares A's `made` and its Codex child's `handoffs`); 4 cycles were found after the
`--since` filter (now on the full record graph first); 5 deep nesting drew over the bars (indent clamped); 7 a record
deleted mid-scan counted as bad (not-found now passes through). Ruled, not code: 6 the repo view keeps W6's
newest-first order at every level; S3's keys decide order, the direction follows W6 (JSON stays ascending);
9 two records sharing one app id drop only links that name that id as parent; both records still link as children
(written into design.md S1). Parked: 8 `home::selectable` (exported, no callers, outside Files) still stops at depth 1.

### 2026-11-08 — Step 8.4b Verify amendment (Claude, during the step)
Codex's run showed the key check (`git diff c45fbcd -- fixtures/expected | grep …`) also reads the TUI text goldens
in `fixtures/expected/tui/`. The hook fixture has one session with a (scrubbed) `custom-title`, so U2 changes row 14
of `home-hook.txt` / `home-hook-full.txt` and their style files, which the grep then flags. The check's purpose is
JSON keys ("every committed key equal except the added `title`"); text goldens have their own rule. Amended: the grep
excludes `fixtures/expected/tui`, and the goldens rule now names the other home goldens too (changed rows listed in
PROGRESS). No goal or differentiator change, so no owner stop.

### 2026-11-08 — Step 8.4c plan (Claude, Codex critique, read-only)
The draft read the parent's `start_session` result plus the live record's `hostSessionId`; while planning, Claude
found the desktop app's own per-session records (survive exit, `cliSessionId` + `spawnedFrom`) and rebuilt S1 on them.
10 points, 8 accepted, 2 in part: 1 G0 amendment contradicts nesting (accepted: tree changes allowed only where
`started_by` is non-null; whole-phase pinned diff amended from 8.4a on); 2 conflicts and cycles (accepted, rules and
tests added); 3 `open.rs` builds a Session, `app.rs` bell walks one level (accepted, both added, recursion everywhere);
4 home has no tree (accepted: home unchanged, ancestry in home a non-goal); 5 connector has no `Link.at` (accepted:
separate ancestry mark at child `started_at`, sub line defined); 6 T11 ordering (accepted: Codex keys kept, started
children by `started_at`, parent state its own, quiet eligibility recursive); 7 diagnostics boundaries (accepted;
refresh tests trimmed to add/change/delete/cache reuse, root switching left out as not reachable from the TUI); 8
executable checks and keys first (accepted: `git diff | grep` check, Claude writes keys before the Codex hand-off,
W10, graph regression); 9 counts overlap (accepted: 59 eligible, 2 grandparents, cwd ≠ repo case); 10 graph part to
8.5 (accepted in part: G9 amendment with precedence, direct children only, in 8.5's text and Verify; the `started
by` graph header dropped, it would need a new report key).

### 2026-11-07 — Steps 8.4a/8.4b plan (Claude, Codex critique, read-only)
10 points, all accepted
(2 in part): 1 split and explicit G0 amendment (accepted); 2 U5 time comparison not implementable, PROGRESS has dates
only (accepted, comparison cut); 3 tags cannot prove done/running (accepted, wording is "latest hand-off"); 4 title must
reach SessionRow, overview, open, model tests (accepted); 5 busy duration has no source (accepted, duration text cut);
6 keep placing-parent rule, per-candidate preamble rejection (accepted); 7 U4 option boundary (accepted, defined;
`--version` dropped as already unrecognised); 8 title ownership and malformed records (accepted; second real session
confirmed as 47/60 transcripts instead of one fixture); 9 executable regression checks, `FakeProcessProbe` for Alive
(accepted); 10 snapshot comparison, W10 for titles, extra files (accepted in part: CLAUDE.md is the coordinator's
change, not the step's).

### 2026-11-06 — Phase 8 plan (Claude, Codex critique, read-only)
Owner approved board 9 and did not answer what the view must answer, where it lives, or replay; Claude's defaults are
marked in the phase. Claude measured real hand-offs, rollouts and Codex record shapes first. Codex checked G0–G11 and
8.1–8.6 against the code. 9 accepted, 1 accepted in part.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P1: G4 bursts lose or merge resumed runs; status and `asked` are per session | Accepted: runs come from Codex turns (`codex_turns`), per-part status, prompt, message; two-resume fixture |
| 2 | P1: one chain per parent cannot show A → B → A | Accepted: another step's hand-off splits a chain; an untagged one does not (G1 is the evidence rule) and is counted in the panel |
| 3 | P1: an exact link may have no rollout | Accepted: `run_available` separate from link confidence; `run unavailable` part keeps the edge |
| 4 | P2: Claude parts cover silent Codex runs; return may fall outside any burst; naming precedence open | Accepted: Claude parts are the time outside runs; chain-end and precedence rules written; silence and overlap tests |
| 5 | P2: allow-list still copies Verify commands and three words | Accepted in part: notable calls are fixed category labels (`$ cargo test`), sentinel tests. Rejected for the header: its Verify text is the repo's own PLAN.md, not transcript text |
| 6 | P2: Claude call ownership undefined | Accepted: W1's ownership, subagent files, dedupe by tool id, results by id |
| 7 | P2: report lacks stretches; strip with overlaps | Accepted: `active_ms`, `stretches`; strip defined as shares of summed lengths |
| 8 | P2: TUI does not depend on core | Accepted: report types in `crates/model`, added to 8.3 Files |
| 9 | P2: rebuilding only on file change freezes clock-driven state | Accepted: rebuild every refresh, cache parsed calls only; 8.5 measures the whole refresh |
| 10 | P3: fixture ids invalid, CLI Verify not executable | Accepted: numeric ids, fixed `--now`, an integration test over every key |

### 2026-11-02 — Phase 7 plan (Claude, Codex critique, read-only)
Owner chose "Polish leftovers first". Codex (`codex exec -s read-only`) gave 7 points:
1. P4 priorities contradicted themselves (end label first, then dropped for a fold length). **Accepted:** P4
   is now a placement order (fold lengths, end label in shrinking forms, interior now, ticks).
2. "The header still gives the time" is false in fitted mode (header shows the activity range). **Accepted
   the fact, kept the rule:** P4 says the clock can disappear and why that is acceptable; a header change is
   out of scope.
3. `<system-reminder` prefix also matches other tags; "matching" undefined for nesting. **Accepted:** exact
   tag, first closing tag, no nesting, plus a negative test.
4. 7.2 render tests cannot prove the app passes the window. **Accepted:** App-level and `home_html --since`
   tests added.
5. P4 Verify missed explicit-range cases. **Accepted:** tests for end-minute ticks, interior now, range
   ending before now.
6. Real count had no command or baseline. **Accepted in part:** jq command and baseline `[181,43]` at 26af6f2
   added; a frozen scratch copy of the transcripts is rejected (overkill; changes are explained instead).
7. "Byte-identical to HEAD" moves with each commit. **Accepted:** pinned `git diff --exit-code 26af6f2`.

### 2026-11-02 — Step 6.7 review (Claude, diff + Step 6.7)
Phase6 pair unchanged; three tests present; real route-impact view shows `✓ done` after the 16:02 Codex run.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P2: clearance checked 6 cells for the 7-cell `" ✓ done"`; at width 120 the `e` could land at col 118, outside the bar area | Accepted: check x+1..=x+7; tests moved (fit end=66, fallback end=67) |

### 2026-11-02 — Step 6.6 review (Claude, diff + Step 6.6)
All X1–X4 shapes tested (incl. the route-impact launch with a synthetic brief); 6.1 goldens unchanged; W10 clean.
Real data: launches 124 → 149; 2h Codex `asked` null 1 → 0; the route-impact 16:02 run nests under its parent.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P2: `docs/output-schema.md` still said older Codex fixtures get `asked` null and named only `user_message` | Accepted: file added to Step 6.6's Files; both passages describe X4 |
| 2 | P3: `((a << 2))` reads as a heredoc; an unquoted `#` comment with `'` breaks quote tracking | Kept as known limits (outside X1–X4), noted in PROGRESS |

### 2026-11-02 — Step 6.5 review (adversarial Claude subagent, diff + Step 6.5 + W0–W10)
The reviewer re-ran `cargo test` (35 ok) and clippy (clean), checked README claims against the code and the counts
in docs/history/phase6-check.md against each other, and looked at both images (synthetic only). 0 P1, 2 P2, 5 P3; all accepted.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P2: example `parse_since` panics on `2ч` and on overflow, rejects `90s`, unlike the CLI it claims to follow | Accepted: the CLI's rule (ASCII digits, `s/m/h/d`, `checked_mul`, same message) |
| 2 | P2: README and phase6-check say folds show their length; difference 5 says the real 13 h fold's label is not drawn | Accepted: "when there is room"; the real-data line says the band draws, the label does not |
| 3 | P3: README fallback label written `no prompt`; the screen says `claude · no prompt` | Accepted |
| 4 | P3: "first row selected, as the TUI opens it" is only true from the repo's title line | Accepted: wording in the example and the doc |
| 5 | P3: `--repo NAME` silently takes the first of several matching repos | Accepted: exact path wins; several suffix matches is an error listing them |
| 6 | P3: doc does not say the example's repo render needs `--since 16h` too | Accepted |
| 7 | P3: "A card for each repo that needs you" also covers working/stale-only repos | Accepted: "with a waiting, working or stale session" |

### 2026-11-01 — Step 6.1 review (adversarial Claude subagent, diff + Step 6.1 + W0–W10 + board 7c/8c descriptions)
Claude also clarified W1 while writing the keys: the Codex `session_meta` header is not activity (in an import it carries
the copy time, so every import would draw a fake one-cell burst). The reviewer recomputed all 13 sessions' four fields
from the fixture lines and every golden cell from the written rules: all matched. 0 P1, 3 P2, 6 P3; no key or golden changed.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P2: schema said old fixtures' `asked` is null; `CASE-<name>: <prompt>` prompts don't start with `<` | Accepted: schema states which old sessions get a string and which get null |
| 2 | P2: W1 counted inherited history (resumed/forked files) as activity | Accepted: Claude records with another `sessionId` are not activity (as W3); W1 and 6.2 Verify updated |
| 3 | P2: W5 never listed which phrases are relative (`started 21:29` could render `56 min ago`) | Accepted: only `last active …` is relative; every other time is a clock time |
| 4 | P3: legend colours ambiguous (`◆ waiting on you` all yellow; `│ ╎ ≈` colour unstated) | Accepted: rule states both |
| 5 | P3: hidden-imports time source, idle `last active` source, quiet-line position, "first text block" unpinned | Accepted: all four pinned in design.md / schema |
| 6 | P3: 2 of 140 real all-import rollouts have an `event_msg` outside every turn → non-empty activity | Accepted: an `imported` rollout has `activity` `[]` and `asked` null; 6.2 test added |
| 7 | P3: PLAN.md W1 edited outside Step 6.1's Files, not logged | Accepted: this entry records it (Claude owns PLAN.md) |
| 8 | P3: shape test counts chars, not display width; accepts CRLF; doesn't check the four fields | Partly accepted: CRLF rejected and four fields checked; width rejected (no width table in deps; 6.3/6.4's cell-for-cell compare catches a wide glyph) |
| 9 | P3: canvas artifact id (22 chars) trips the W10 "long id" check | Accepted: recorded in design.md as a W10 exception (owner's private canvas link, not a session id) |

### 2026-11-01 — Phase 6 plan (Claude, Codex critique, read-only)
Owner rejected Phase 5's bars on the real screen and approved boards 7c (home in words) and 8c (board 2's
swimlanes on real data). Claude measured the burst rule (2 of 117 real turns split at 5 min) and the import
marker (140 of 260 rollouts) before planning. Codex checked W0–W9 and 6.1–6.5 against the code. All 10 accepted.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P1: 6.2 cannot compile; `model/tests` and `core/src/open.rs` build `Session` literals | Accepted: both added to 6.2 Files |
| 2 | P1: dropping imports in core leaves nothing for `i`; quiet line and zoom need data the window drops | Accepted: imports stay in every report with `imported`; the TUI hides them; quiet line lists only repos the overview lists; zoom stays inside the report window |
| 3 | P1: changing `last_activity` and hiding rows breaks the JSON contract | Accepted: W0 keeps every existing value; the TUI filters; only four additive fields |
| 4 | P1: W5 needs times the model drops; Codex "finished" overclaims | Accepted: `state_since` from the evidence `state` uses; Codex `done` defined as last turn complete; `working now` without a burst |
| 5 | P2: imported-turn boundaries unspecified | Accepted: file-order state machine in W2 with close rules; malformed, interrupted and appended-to-cache tests |
| 6 | P2: first-prompt rule fragile; "no `?`" fails on real prompts | Accepted: `sessionId` filter, text blocks, trimmed `<` check, blanks, char-boundary cut; rule is no generated `?` placeholder |
| 7 | P2: privacy checks come too late; boards hold real prompts | Accepted: W10 from 6.1 on; synthetic fixture prompts; boards described, not pictured; every step reviews committed files |
| 8 | P2: bursts underspecified; "worked" overclaims | Accepted: sources incl. subagents, sort/dedupe, `[t, t]`, clipping; screens say "active" |
| 9 | P2: axis rules contradict pan/zoom and can overflow | Accepted: fitted vs explicit range, longer tick ladder, at most 3 five-column folds with the length in the axis row, empty-window line |
| 10 | P2: acceptance checks not executable; old tests encode removed design | Accepted: 6.1 shape test; 6.3/6.4 retire Phase 5 home and timeline goldens by name and keep behaviour coverage; selection/refresh tests added |

### 2026-10-30 — Step 5.1 review (adversarial Claude subagent, diff + Step 5.1 + board 7 HTML)
The reviewer checked by script: the styles file covers all 4800 cells; every bar cell agrees with the mapping;
columns, counts and local times are right; the CLI output equals both keys apart from `made`/`hook`; the
fixture has every shape item; the contrast table holds; nothing personal is in the files. 10 findings, all accepted.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | The waiting lane's ` · ` is yellow; the docs said only `waiting since …` is yellow | Accepted: the docs now say the separator is included (the golden is unchanged; the phrase reads as one unit) |
| 2 | No precedence for border, tint and title glyph when a card has waiting and busy sessions | Accepted: they follow the group `tier` (waiting > busy > other) |
| 3 | Which times sort a combined lane and put it in the window | Accepted: sorted by the Claude row's `started_at`; in the window when either row's `last_activity` is |
| 4 | Source of `waiting since <time>` not stated | Accepted: the row's `last_activity` |
| 5 | Verify colours ambiguous | Accepted: ✓ grey, ✗ red, unclear grey |
| 6 | Plan wording overflowing into the counts undefined | Accepted: cut with `…` on a word boundary, at least 3 blanks kept |
| 7 | The title counts leave out done/unknown, but the idle line counts them | Accepted as intended, now written down (those lanes are on screen) |
| 8 | Board-7 differences list incomplete | Accepted: confirmed vs matched, Codex-only idle repo, no pill, hook note wording, lighter track added |
| 9 | Track `#1A1D24` nearly invisible on the card (1.08:1) | Accepted: track `#22262F` (1.21–1.26:1; dim bars on it 2.88 / 3.40); golden regenerated |
| 10 | `made` key order in the key differs from the schema | Accepted: the key now puts `made` before `children` |

### 2026-10-30 — Phase 5 plan (Claude, Codex critique, read-only)
Owner approved board 7 and asked to prioritise UX/UI, readability and colour. Codex checked 5.1–5.5 against
the code. Verdict: revise before implementing. All 10 accepted.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P1: the window and 8-row cap could hide an overnight waiting session | Accepted: V3 always shows waiting/busy/stale rows outside the cap; overflow line keeps the rest reachable; yesterday's waiting row in the 5.1 fixture |
| 2 | P2: filtering/capping in core breaks the JSON contract | Accepted: V0, presentation in a TUI view model; JSON additive only; 5.2 tests existing keys minus new fields |
| 3 | P2: hook presence is not "installed" or "needs-you off" | Accepted: V8 reports observed records; waiting count always shown; "partial: no hook records seen" only at zero waiting |
| 4 | P2: 5.2 lacked `scanner.rs`, which owns window and hook records | Accepted: added to Files |
| 5 | P2: one lane per step is not guaranteed by placement | Accepted: V2 combines only on one child with matching (or null) step; `o` opens Claude, `enter` splits |
| 6 | P2: a child can run past its parent's span | Accepted: independent mapping, overlap rule, fixture child ending after its parent |
| 7 | P2: 46-column labels cannot fit at 60 columns | Accepted: V10 width tiers, field priority, ellipsis, scrolling; renders at 5 widths and 10 rows |
| 8 | P2: colour readability untested; golden format dropped dim/reversed | Accepted: V4 explicit pairs, 4.5:1 contrast test, NO_COLOR track; golden records every modifier |
| 9 | P2: local time underspecified; `time` lacks `local-offset` | Accepted: V7 rules; Cargo.toml in 5.4; offsets −7/0/+5:30 and midnight tests; DST limitation stated |
| 10 | P2: idle summary could claim states the data lacks | Accepted: V9 uses real counts and existing plan wording; stale/FR17 repos never collapse |

### 2026-10-30 — Step 4.6 review (adversarial Claude subagent)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P2: "worktree was removed" was not yet true | Accepted: removed with `git worktree remove` before commit |
| 2 | P2: non-blank counts called "full length"; blank separator rows hide real height (31 → 18, 262 → 46) | Accepted: heights added; README says "non-blank" |
| 3 | P2: classifier counted the `↓ N more lines` hint as a session row (35 → 34) | Accepted: number fixed, rule's leak noted |
| 4 | P2: an earlier 200-row trial's "18 lines" had no kept output | Accepted: number dropped |
| 5 | P3: "~150-line" script is an estimate (126) | Accepted: exact count |
| 6 | P3: clippy log was a cached run without exit status | Accepted: re-run uncached, exit recorded |
| 7 | P3: unpinned links file identical to pinned after file | Accepted: stated in the doc |
| 8 | P3: bars also need height ≥ 4 | Accepted: README says so |
| 9 | P3: emulator limits (one column per char, no scroll regions, chunked UTF-8) | Accepted: listed as method limits |

### 2026-10-30 — Step 4.5 review (Claude)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | Deviation: shared axis labels drawn on their own line under the U4 summary, not on the header line | Accepted: at 100 columns the summary already uses ~92 columns (`now` dropped), so labels there would cut the counts U4 exists for; costs one body row |
| 2 | P3: lane text is cut one cell before the bar column, so long hand-off metadata clips at 100 columns (two existing tests moved to 160 columns) | Accepted for now; 4.6's real pty captures decide whether it hurts the need |

### 2026-10-30 — Phase 4 plan (Claude, Codex critique, read-only)
Codex (`codex exec -s read-only`) checked Steps 4.1–4.6 against the code. Verdict: revise before implementing.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P2: tokeniser drops quoting, so `'$PWD'` / `\$PWD` (literal) look like `"$PWD"` | Accepted: U1 keeps per-word expandability; negative cases added to 4.1 |
| 2 | P2: tier `other` includes stale-only groups (unfinished work) | Accepted: U3 collapses only groups with no `stale` session; test in 4.4 |
| 3 | P2: 4.2's "fails only on overview keys" is wrong (model round-trip, snapshots, counts) | Accepted: 4.2 adds an isolated `fixtures/sessions-phase4` root; existing keys change only in 4.3 |
| 4 | P2: new fixtures break hard-coded counts outside 4.3's files | Accepted: isolated fixture root (as #3); 4.3 Files list widened |
| 5 | P2: 4.1 and 4.2 both run the workspace gate in parallel | Accepted: 4.1 verifies crate-local; coordinator runs the workspace gate |
| 6 | P2: App restores a merged selection as (repo, None), so two merged rows swap on refresh | Accepted: 4.3 owns `app.rs`, identity is (repo, harness), with a test |
| 7 | P2: overview keeps only the latest hand-off per group, so it can't give a hand-off count | Accepted: U4 counts `Refresh.links` |
| 8 | P2: merged-row bars undefined; "remaining width" breaks the shared axis | Accepted: no bar on merged rows; fixed bar column; test in 4.5 |
| 9 | P3: cutting 4.5 depended on 4.6, which depended on 4.5 | Accepted by dropping the cut: 4.5 is in scope (bars are what the owner missed most) |
| 10 | P3: two live scans differ; captures don't prove the need | Partly accepted: pinned `--now`, back-to-back runs and an owner confirmation stop. Rejected a frozen scrubbed copy of real `~` (hundreds of MB of private transcripts; fixtures already give the controlled check) |

### 2026-10-30 — Step 3.3 review (Claude, adversarial Claude review, Codex-off mode)
A fresh subagent saw only the diff, Step 3.3 and the schema's Session + overview sections. It re-ran Verify
(all `same`) and found 0 P1 / 0 P2. Verdict: approve. One fix round.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P3: fixture plan folder of `/`, `""` or `..` escapes `<root>/repos` | Accepted: `plan_folder` → `None`, plan `missing`, no lookup; unit test |
| 2 | P3: two listed sessions with one id both get the placed child (breaks "exactly once") | Accepted: the child attaches to the first matching parent; unit test |
| 3 | P3: CLI plan lookup uses `to_string_lossy` (non-UTF-8 repo paths) | Rejected for 3.3: the plan crate takes strings everywhere; backlog nit |
| 4 | P3: `refresh_timing` stubbed the plan parse (core doesn't depend on plan) | Accepted: planner widened 3.3's files to `crates/core/Cargo.toml` + `Cargo.lock` for a dev-dependency only; the example uses the real parser. The injected lookup stays (core runtime deps unchanged) |
| 5 | P3: placement also requires a Claude parent (stricter than the contract) | Accepted as is, with a comment: link parents are always Claude |
| 6 | P3: test gaps (odd basename, exactly-once) | Covered by the tests for #1 and #2 |

### 2026-10-30 — Step 3.2 contract (Claude, adversarial Claude review, Codex-off mode)
A fresh general-purpose subagent saw only the diff, the Phase 3 header, Steps 3.2–3.4 and the fixtures.
Round 1: answer keys all correct by hand-check; 10 findings on the contract. Round 2 (fixes only): 2 P3
wording fixes, both accepted; verdict "clean, 3.3 can start". No stop-and-ask.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P1: several records per `sessionId` (a crashed one plus a live resume) could make a running session `finished` → resumed twice | Accepted: `finished` only when every matching record is gone; otherwise state from the live record with the greatest `updatedAt`; 3.4 test. Rejected the extra "transcript ≤ record `updatedAt` + 5 s" guard: a Session carries no record `updatedAt` for a transcript session; the record-less `-p --resume` case is written down as a known limit |
| 2 | P2: T7 / 3.4 said "probe unavailable → Unavailable", but `action(&Session)` can't see the probe and fixture keys rely on `app_link` | Accepted: reworded T7 and 3.4: a probe that cannot run makes nothing `finished`, records follow their status |
| 3 | P2: 3.4 "record + Gone → Resume" contradicts `no_transcript` | Accepted: 3.4 now says record + transcript + Gone → Resume; record-only → `no_transcript` |
| 4 | P2: merge decided by the parent's state could hide a busy Codex child in `claude ×N` | Accepted: quiet needs every child `idle` / `unknown` / `finished`; keys unchanged (all repo-b children `unknown`) |
| 5 | P2: 3.5 said "over 4", schema "4 or more"; no fixture on the boundary | Accepted: 3.5 reworded; 3.3 unit tests at exactly 3 and 4 |
| 6 | P2: open lookup unspecified (window, no match, TUI miss) | Accepted: window off, no match → exit 4, TUI footer; added to 3.4 Verify (round 2) |
| 7 | P2: resume is crash-only if Claude deletes records on clean exit; consider fork on `unknown` | Accepted the limit sentence (3.8 checks the real behaviour). Rejected fork on `unknown`: the original may be live and mid-write; command text is offered |
| 8 | P3: 3.2 Verify text "every overview id in sessions.json" fails for the hook key | Accepted: each overview key pairs with its own sessions key, id sets equal |
| 9 | P3: fixture plan lookup by basename can collide | Accepted: allowed, same plan, 3.3 unit test |
| 10 | P3: stale / finished row place, busy child, equal-activity tie unpinned | Accepted: "Required 3.3 unit tests" paragraph in the schema |
| R2-1 | P3: known-limit sentence named the wrong condition | Accepted: "old record remains but its process has exited" |
| R2-2 | P3: 3.4 Verify didn't test window-off lookup or exit 4 | Accepted: added |

### 2026-10-30 — Phase 3 plan (Claude, Codex critique, read-only)
Planned from a real-data measurement (Phase 3 header): `sessions --json` 16.4–16.9 s warm, ~10 s of it
per-session `git` / `ps` spawns. Decisions T1–T11. No stop-and-ask: nothing changes the goal or needs the
owner. Codex verdict: "Revise before implementation"; 2 P1, 8 P2.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P1: `unknown` (completed Codex turn, record-less Claude) can be a live process; a y/n confirm doesn't make resume safe | Accepted: `Resume` only for `finished` (positive exit evidence); `unknown`, all Codex and an unavailable probe → `Unavailable` with the command as text. Rejected cutting open from Release 1: FR18 is in the Release 1 Verify, and with this rule the risk is bounded |
| 2 | P1: open could act on a stale report (resumed elsewhere since, or a failed refresh kept the old one) | Accepted: T7 recomputes the action from a fresh pass for the full id right before running; 3.7 tests finished→running and failed refresh |
| 3 | P2: `read_session_record` drops `hostSessionId`; 3.3's file list can't add it | Accepted: `crates/claude/src/lib.rs` added to 3.3 with absent / different-id tests |
| 4 | P2: fixture mode can't produce `finished`, so the dry-run `Resume` check had no input | Accepted: `Resume` tested in core with `FakeProcessProbe`; CLI dry-run checks only the non-resume cases; 3.8 records honestly what a real record does on exit |
| 5 | P2: fixture `repo` is `/home/dev/repo-a`, plans live under `fixtures/sessions/repos/`; overview would find no plan | Accepted: 3.2 specifies the fixture-mode lookup `<root>/repos/<basename>` and requires a real latest step + Verify in the key |
| 6 | P2: unchanged rescans don't measure refresh; 3.8 couldn't edit the example | Accepted: the example reports files/bytes re-parsed and needs `k ≥ 1`; 3.3 extends it with overview; 3.7 depends on offset tailing if 3.1 misses |
| 7 | P2: one Codex child has two parents (exec + resume); nesting and `claude ×N` selection undefined | Accepted as T11: under its latest hand-off's parent, all hand-offs kept, merged rows expand before `o` / `f` |
| 8 | P2: suspending for an external program needs raw mode off, input paused, restore on every path | Accepted: T9 sequence + `Drop` guard in 3.7; 3.8 pty check with a stub and a missing program, plus a resize; small-size renders in 3.5 |
| 9 | P2: 3.4 ∥ 3.5 workspace tests / clippy read each other's unfinished work | Accepted: parallel steps run crate-local checks; the coordinator runs the workspace gate and writes both PROGRESS entries |
| 10 | P2: `started_at..last_activity` is not busy time | Accepted: drawn and labelled as a session span; clip / out-of-window / zero-length tests in 3.6; no busy swimlanes |

### 2026-10-30 — Phase 2 close (Step 2.8 results, coordinator)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | The `/dev/null` hand-off came out `ambiguous`, not "heuristic or unlinked" as the Verify words it | Accepted: the Verify's intent is "never `exact` without an observed id", which held. Read the Phase 2 / 2.8 wording as "not `exact`" |
| 2 | The held prompt showed `waiting` / `session_record`, not `waiting` / `hook` | Accepted: H11 (record first) postdates the Verify text; the hook's `waiting` records agreed. Read the wording as "`waiting`, from the record or the hook" |
| 3 | A clean-environment `claude -p` sends no `scratchpad_dir`, so background hand-offs get only the `child: null` hook record and fall back to heuristic/ambiguous once the temp output file is gone | Open: decide in Phase 3 planning (candidate fallback: read the "Output is being written to" path from the transcript `tool_result`). Sample is 1 clean + 1 inherited run; the controlling env var was not isolated |

Phase 2 is closed. Next: plan Phase 3 (TUI, Release 1).

### 2026-10-30 — Step 2.1 finding: session records show waiting (H11)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | During a held permission prompt, `~/.claude/sessions/<pid>.json` showed `status: "waiting"` + `waitingFor`, back to `idle` after the answer. Phase 0 P3 said no record field signals waiting (only 5 records sampled, none waiting) | Accepted as H11: record first, hook as fallback. Folded into 2.4 (fixture + expected row) and 2.6 (state). Why: no hook install needed for needs-me; the hook still covers `-p` sessions and missing records |
| 2 | Failed commands fire `PostToolUseFailure` with the Codex id in `error` | Accepted: already flagged for 2.5 in PROGRESS "Current state"; 2.7's snippet must register it |
| 3 | `-p` kills unfinished async hooks at teardown | Accepted: 2.5 writes the hand-off record first, then appends the child |

### 2026-10-29 — Phase 2 plan (Claude, Codex critique, read-only)
Hook facts were checked against the Claude Code hooks docs (claude-code-guide agent, 2026-10-29): 33 events
exist, including `PermissionRequest`; `PostToolUse` carries `tool_use_id`; `async: true` hooks can't decide
and have no enforced timeout; `-p` runs project settings hooks and kills unfinished async hooks at
teardown; background `tool_response` and Notification firing rules are undocumented (hence Step 2.1).
Decisions H1–H10 in `docs/design.md`. No stop-and-ask: nothing needs a write to `~/.claude/` (the sandbox
uses project-scope settings). Codex verdict: "Revise before implementation"; 3 P1, 6 P2, 1 P3.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | P1: a UUID check doesn't contain writes; `$MULTI_LINK_HOME` or a symlink could point into `~/.claude` / `~/.codex` | Accepted: absolute state dir, refuse if inside `~/.claude` / `~/.codex`, no symlink following (`symlink_metadata` + `O_NOFOLLOW`); five refusal tests in 2.5 |
| 2 | P1: the spike's `cat >>` stores whole payloads (commands, outputs) | Accepted: the capture hook keeps an allowlist (ids, times, paths, enums, found uuids) and reduces every other value to type + length; 2.1 Verify checks the stored value shapes. Sandbox prompts are placeholders anyway, but the rule should hold for the spike too |
| 3 | P1: no process-wide deadline (stalled stdin, blocked write) and `catch_unwind` alone still prints the panic message | Accepted: watchdog thread `exit(0)` at 30 s started first, no-op panic hook; 2.7 tests an injected panic and held-open stdin via a debug-only env var |
| 4 | P2: 2.2 adopts the waiting rule before the spike, so it can't run parallel with 2.1 | Partly accepted: the `waiting` row moved to 2.4 (after 2.1). Rejected serialising the rest: step tags and `hook` link evidence don't depend on any payload field, so 2.2 ∥ 2.1 stays |
| 5 | P2: the model test rejects unknown expected filenames, so 2.4's new files turn 2.3 red; 2.4 can't edit that test | Accepted, fixed differently: 2.4's files go in `fixtures/expected/hook/` (the test's scan is non-recursive), keeping 2.3 ∥ 2.4; 2.3 adds `links-tagged.json` to the test. Also made explicit that 2.2's answer-key change leaves Phase 1 tests red until 2.3 |
| 6 | P2: amb-1 keeps its transcript-exact child in the Hook variant, so "not exact" was wrong | Accepted: the null-child fixture now targets an organic repo-c invocation (stays `unlinked`) |
| 7 | P2: a transcript-only session waiting overnight drops out of the 2 h window | Accepted: an uncleared `waiting` session is always listed; `hook/sessions-2h.json` tests the default window |
| 8 | P2: `-p` kills unfinished async hooks, so background polling may never write | Accepted: spike question (k); if killed, 2.5 writes the hand-off first and appends the child later |
| 9 | P2: the real Verify can pass on `task_output` without exercising the hook reader; phase could close without waiting | Accepted: 2.8 deletes the sandbox task output file after the hook records, then requires `exact` / `hook`; Phase 2 stays open until the waiting check passes (owner-run if `expect` can't do it) |
| 10 | P3: 2.3 bundles five crates (model, tags, invocation, linker, hook skeleton) | Rejected: every piece is a few lines implementing one contract change from 2.2 under one Verify; the skeleton (2 files) sits there so 2.5 ∥ 2.6 never edit a manifest in parallel; a separate step would cost a full session round for no review benefit |

### 2026-10-29 — Phase 0: design revision and Phase 1 split (Step 0.6, Codex critique, read-only)
Phase 0 decisions: (a) go, (b) no-go for waiting only, (c) no-go, (d) go; none changes the goal or the
differentiator. Design decisions P1–P12 in `docs/design.md`. Codex verdict: "broadly sized for individual
runs and commits", needs contract and Verify fixes. All 10 were P2.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | Session has no `checkout` field, so a worktree session in a subfolder can't be identified | Partly accepted: Step 1.5 now tests nested subfolders; the output field is deferred to Phase 3 (noted there). Phase 1 keeps `cwd`, which is what the linker's exact-checkout match uses; only the TUI's worktree labels need the toplevel, and adding it now would rewrite all 27 expected sessions for no Phase 1 consumer |
| 2 | `cd d && codex exec` makes the heuristic match against the wrong directory | Accepted: a `cd` before the launch or `-C` / `--cd` → no heuristic, `unlinked` (schema, design, Step 1.8 test). Conservative: never guess. No fixture has either, so expected files are unchanged (checked) |
| 3 | Probe "can't tell" doesn't separate gone from unavailable | Accepted: `Alive` / `Gone` / `Unavailable`, with real-adapter tests for an exited child and a missing `ps` (Step 1.5) |
| 4 | Codex state uncovered when an earlier turn is open but the last one completed | Accepted: the latest turn governs; added a `no_signal` row for files with no `task_started`; Step 1.7 test. No fixture has either case (all 9 rollouts have matched turns) |
| 5 | Real-data smoke `jq` expression fails (`.sessions|length, (.skipped|length)` binds wrong) | Accepted: `(.sessions|length), (.skipped|length)` on a saved temp file, so the CLI's exit status is checked too |
| 6 | No test proves a record and a transcript with the same id merge | Accepted: merge test in Step 1.7 (fixtures have no such pair) |
| 7 | `--since` link visibility can pass untested because Verify uses `--since all` | Accepted: four visibility tests in Step 1.8 |
| 8 | Parallel steps still share `PROGRESS.md` (and the git index) | Accepted: in parallel steps Codex returns the entry text, Claude prepends it at commit time and commits with `git commit -- <paths>`, so another session's staged files can't ride along |
| 9 | Missing-task-output test leaves the answer to the implementer | Accepted: concrete expected result (heuristic, child `01a189e3-f419…`, gap 474 ms). Checked: call 22:59:39.748Z, child start 22:59:40.222Z; the amb children 57 s later in repo-b are excluded as exact children |
| 10 | Design excludes any exact-linked child from candidates; schema excludes only non-resume | Accepted: design now says non-resume (schema was right); regression test in Step 1.8 |
Not raised by Codex, decided by Claude in this step: step ids may carry one letter suffix (P11, schema
`id` row updated); incremental tailing moved to Phase 3 (Phase 1 reads whole files); Phase 2 must add a
`waiting` step via the hook, Phase 3 needs-you uses only that signal.

### 2026-10-29 — Step 0.4 review (Claude)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | Verify pattern `sk-` matches ordinary `task-*` values (`task-notification`, `task-resume-candidate`), so the scrub had to corrupt real data to pass | Changed to `\bsk-`: still catches `sk-` keys, no longer matches inside words |

### 2026-10-29 — Claude roadmap read-through (design doc vs PLAN.md)
| # | Finding | Decision |
| --- | --- | --- |
| 1 | Design's supported convention (`## Step N: title`) doesn't match the owner's real PLAN.md (`### Step <id> — <title>`, dotted ids); multi-link couldn't read its own plan | Accepted: Phase 1 now names the real convention. Sampled only 2 repos with a PLAN.md (route-impact, multi-link) |
| 2 | Design's `hook install` writes `~/.claude/settings.json`, contradicting AGENTS.md "never write to `~/.claude/`" | Accepted: install prints a snippet for the owner to paste; keeps the read-only rule absolute and the install visible and reversible. Rejected an opt-in `--write` flag: one exception makes the rule harder to trust |
| 3 | Step 0.2 omitted the ambiguous fixture (two hand-offs seconds apart, one checkout) that Phase 1's Verify needs | Accepted: added to Step 0.2 |
Design doc (claude.ai) still has the old convention and install wording; update it in Step 0.6.

### 2026-10-29 — Gaps for autonomous running (owner asked for an unattended loop)
| # | Gap | Decision |
| --- | --- | --- |
| 1 | Claude couldn't commit, so the loop stopped at every step | Owner approved local commits under their identity; never push. Rules in CLAUDE.md |
| 2 | No Rust toolchain | Installed rustup (owner approved); stable 1.99.1 |
| 3 | Codex's sandbox can't fetch crates | Codex runs with network on and `~/.cargo`, `~/.rustup` writable; smoke-tested `cargo build` with a crates.io dep |
| 4 | Phase 0 cases depended on the owner happening to create them | New Step 0.2a: Claude generates them in `~/multi-link-sandbox/` with recorded ground truth, which also makes labelling exact |
| 5 | Codex would write both the answer key and the code tested against it | Split: Codex scrubs fixtures (0.4), Claude writes schema + expected outputs (0.5) |
| 6 | Expected outputs had no defined schema | `docs/output-schema.md` in Step 0.5 |
| 7 | Phase 2 Verify needed the owner to paste a hook | Test in a sandbox repo with project-scope settings; real repos stay the owner's paste |
| 8 | Codex couldn't read the claude.ai design doc | Exported into `docs/design.md`; the repo copy is now the source of truth |

### 2026-10-29 — Codex critique of the design doc (`codex exec`, read-only)
Verdict: ready with changes. Full table in `docs/design.md` → Review log.
| # | Finding | Decision |
| --- | --- | --- |
| 1 | Exact links lack a correlation protocol | Accepted: exact only when the child id is observed; Phase 0 (a) is go / no-go |
| 2 | One step per session can't model the workflow | Accepted: work segments; explicit tags or `unknown` |
| 3 | Transcript activity doesn't establish state | Accepted: evidence-based state machine with stale / unknown |
| 4 | Heuristic can invent parents | Accepted: recognised invocations, exact checkout, `ambiguous`, score not probability |
| 5 | Verify has no evidence contract | Accepted: per-step Verify with source and staleness |
| 6 | Verify gates can pass without proof | Accepted: negative / ambiguous fixtures, fixed clock, snapshots, 2 s threshold |
| 7 | Time window hides active sessions | Accepted: active discovery separate from history window |
| 8 | Scope expands before dependencies are proven | Partly accepted: Phase 0 go / no-go, backlog; kept repo timeline in Release 1 |
| 9 | Session opening contradicts its safety rule | Accepted: unreachable running session → "unavailable" |
| 10 | Concurrent activity ≠ concurrent writing | Accepted: renamed warning |
