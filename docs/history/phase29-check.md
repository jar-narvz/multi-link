# Phase 29 check: working, done or waiting on me, at a glance, Release 1.22

Step 29.5, 2026-12-26. Phase 29 gives every session one status, decided in Rust and drawn the same way in the terminal,
the menu bar and the web page (PLAN.md Phase 29, V1–V6; [design](../design.md#phase-29-decisions); words and colours in
[Session status](../reference.md#session-status)). Three bugs found while closing the phase are fixed in it:

- **29.4b:** garbled colours in Terminal.app. The menu-bar app, started from a Claude session, passed on
  `COLORTERM=truecolor`; Terminal.app on macOS 15 garbles 24-bit colour codes. The TUI now always uses 256 colours there.
- **29.4c:** a session killed at a permission prompt said "needs you" forever. Without a session record, a hook's
  waiting signal now expires after 24 h.
- **29.4d:** a terminal card took its first session's colour, so a repo with one working and two "your turn" sessions was
  blue there and green in the menu bar. It now follows the most urgent session, as on the board.

## Checked by Claude

### Local Verify (version 1.22)

| Check | Command | Observed |
| --- | --- | --- |
| Rust tests | `TZ=UTC cargo test --workspace --locked` | 793 passed, 0 failed, 1 ignored |
| Clippy, format | `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --check` | exit 0, exit 0 |
| Answer keys | `check.sh` of phase29, menubar, phase12, phase13, phase14, open-jump, phase9 1–6 | each exit 0 |
| HTTP key | `sh fixtures/expected/web/check.sh` | exit 0; 17 `ok` |
| Page tests | `node --test 'crates/cli/web/tests/*.test.mjs'` | 37 pass, 0 fail |
| Swift | `(cd apps/menubar && swift test --disable-sandbox)` | 52 tests passed |
| Links | `python3 -I tools/check-links.py` | exit 0; `check-links: 147 links ok` |
| Local release build | `apps/menubar/release.sh` | exit 0; `multi-link-1.22-arm64.dmg` 3,169,248 bytes, checksum `OK`; app `1.22`, its CLI `multi-link 1.22.0`. CI builds its own DMG, so its size may differ. |

### Real sessions on this Mac (2026-12-26)

Prompts and screenshots are not recorded here, because they show real work.

| Check | How | Observed |
| --- | --- | --- |
| Same status everywhere | `sessions`, `overview`, `menubar`, `live` and the web page's `/api/menubar`, started together; compared `status`, `needs` and `status_since` per session | 9 of 9 sessions equal in overview, menu bar and web, 1 of 1 live card equal; menu bar and web rows identical |
| Approval | sandbox session asked to run `rm` | `approve · since 4:08pm`, detail `Bash: rm phase29-check.txt`; Esc → `done · your turn`; exit → `ended` |
| Question | sandbox session used AskUserQuestion | `question · since 4:09pm` with the question's text for 44 s of polling; Esc → `done · your turn`; exit → `ended`. In one of two runs the first sample had no text yet (probably read before Claude Code wrote the transcript line). |
| Your turn | sandbox session answered `ok` | `done · your turn · 1 min`; exit → `ended` |
| Terminal colours | PTY over the app built before 29.4d with `COLORTERM=truecolor` | `Apple_Terminal`: 0 RGB codes, 8499 indexed; `iTerm.app`: 8287 RGB, 0 indexed. Before the fix (1.21): 8799 RGB in `Apple_Terminal`. |
| Terminal window | the final 1.22 build (and the 29.4b build) in a real Terminal.app window with `COLORTERM=truecolor` | palette G on a dark background; with 29.4d the two repo cards shown have the menu bar's colours (both green) |
| Menu bar | the built app's popover drawn from the real report | blue, green and grey rows as pinned, outline only, each repo's outline in its most urgent session's colour |
| False "needs you" | the session killed on 2026-12-01 | `needs_you` 1 → 0 after 29.4c |

Not checked: the web page's look on real data (compared with the board on fixtures in 29.4), a real `stuck` session
(fixtures only), iTerm2's real window. README and reference images predate the new colours and say so.

## Owner checklist

Each item is a command to copy into Terminal or one click. Stop and tell Claude at the first item that looks different.
Claude never pushes, tags or publishes, and checks each item read-only afterwards.

1. **Push `main`.** Claude already fast-forwarded local `main` to this work. Check it first; look for `1.22`:
   ```bash
   git -C ~/multi-link show main:apps/menubar/Info.plist | grep -m1 1.22
   ```
   Then push. Look for `main -> main`.
   ```bash
   git -C ~/multi-link push origin main
   ```
2. **Wait for CI** (about 5 minutes). Look for every step green. If it asks for a run id, wait 10 seconds and repeat.
   ```bash
   cd ~/multi-link && gh run watch "$(gh run list --workflow ci.yml --commit "$(git rev-parse HEAD)" --limit 1 --json databaseId --jq '.[0].databaseId')" --exit-status
   ```
3. **Tag the release.** Look for `[new tag] v1.22 -> v1.22`.
   ```bash
   cd ~/multi-link && git tag v1.22 && git push origin v1.22
   ```
   Then wait for the run. Look for `gate` and `release` green; this is the first tag to use them.
   ```bash
   cd ~/multi-link && gh run watch "$(gh run list --workflow release.yml --commit "$(git rev-parse 'v1.22^{commit}')" --limit 1 --json databaseId --jq '.[0].databaseId')" --exit-status
   ```
4. **Check the draft, then publish it.** Look for "multi-link 1.22", **Draft**, and two files (`.dmg` and `.dmg.sha256`).
   Then click **Edit** (pencil) → **Publish release**.
   ```bash
   gh release view v1.22 --repo jar-narvz/multi-link --web
   ```
5. **Wait for Homebrew's copy.** Look for the run green.
   ```bash
   cd ~/multi-link && gh run watch "$(gh run list --workflow cask.yml --event release --commit "$(git rev-parse 'v1.22^{commit}')" --limit 1 --json databaseId --jq '.[0].databaseId')" --exit-status
   ```
6. **Upgrade.** Click `ml` → **Quit** first. Look for `1.21 -> 1.22` and `ml` back in the menu bar.
   ```bash
   brew update && brew upgrade --cask multi-link && open /Applications/multi-link.app
   ```
7. **Look at all three.** Click `ml`, then **Open TUI**, then run the command below. Look for: normal colours in
   Terminal, and the same status words and colours for the same session in all three.
   ```bash
   multi-link web --open
   ```

## Owner answer

Pending.
