# Phase 27 check: multi-link in a browser tab, Release 1.21

Step 27.3, 2026-12-01. Phase 27 adds `multi-link web`: the menu bar's report as a live, read-only page on
`http://127.0.0.1:4747/` (see PLAN.md Phase 27, decisions W1–W7, and [design](../design.md#phase-27-decisions)):

- **Step 27.0:** board 27, three full mockups (the owner picked **W-B**, a card per repo), the design pins and the
  HTTP answer key `fixtures/expected/web/check.sh`.
- **Step 27.1:** the loopback server: routes, the `Host` / `Origin` guard, security headers and a hand-written SSE
  stream fed by the menu bar's own scan.
- **Step 27.2:** the page: W-B cards (quiet repos fold to one line, a folded card shows at most 2 working top-level sessions with their
  hand-offs, waiting rows are never hidden), Hide prompts, Copy id, shortest-column placement, reconnect banner; pure render code tested by node.
- **Step 27.2b:** the terminal style (board 27 mockup T, the TUI's palette) and the app's icon as the tab icon.

This file has two parts: what Claude checked without the owner, and the owner checklist for the push, the tag,
publishing, the upgrade and a look at the page in Safari.

## Checked by Claude

### Local Verify (Step 27.3)

Run on this Mac, 2026-12-01, with `apps/menubar/Info.plist` at `1.21` (both keys) and `Cargo.toml` at `1.21.0`.
Logs were kept in the session scratchpad.

| Check | Command | Observed |
| --- | --- | --- |
| Rust tests | `TZ=UTC cargo test --workspace --locked` | exit 0; summed `test result` lines: 774 passed, 0 failed, 1 ignored. |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0. |
| Format | `cargo fmt --check` | exit 0. |
| HTTP key | `sh fixtures/expected/web/check.sh` | exit 0; 17 `ok`. |
| Menu-bar key | `fixtures/expected/menubar/check.sh` | exit 0; 5 `ok`. |
| Page tests | `node --test 'crates/cli/web/tests/*.test.mjs'` | 17 pass, 0 fail. |
| Swift | `(cd apps/menubar && swift test --disable-sandbox)` | "✔ Test run with 48 tests in 0 suites passed after 11.267 seconds." |
| Links | `python3 -I tools/check-links.py` | exit 0; `check-links: 142 links ok`. |
| Local release build | `apps/menubar/release.sh` | exit 0; `multi-link-1.21-arm64.dmg` 3,129,248 bytes and its `.sha256` 92 bytes (`01b4c763…a30ea0fa2`); `shasum -a 256 -c` → `OK`; built app reads `1.21`, its CLI `multi-link 1.21.0`. CI builds its own DMG for the release, so its size may differ. |

### The real page on this Mac (2026-12-01)

From the repo's debug build (`target/debug/multi-link web --port 4748`, reading the real `~/.claude` and `~/.codex`
read-only), opened in the Claude desktop app's built-in browser. Repo names and prompts are not recorded here.

| Check | How | Observed |
| --- | --- | --- |
| Same rows as the menu bar | `/api/menubar` vs `multi-link menubar --json` from the same build and from the installed app (`/Applications/multi-link.app`, 1.20), seconds apart; compared waiting count, running flag, and per repo the name, tier and every row's and child's id and state | all three equal: 2 repos, 2 rows, 0 waiting, running. |
| Waiting count in the title | a sandbox Claude session (`~/multi-link-sandbox/repo-a`, `--permission-mode default`) asked permission for one `rm` | within 4 s: title `(1) multi-link`, `◆ 1 waiting` in the top line, repo-a's card gold-edged with `waiting on you · since 2:49pm`. |
| …and it clears | the session was closed without answering (Claude does not approve prompts) | title back to `multi-link` within 3 s; repo-a folded to `▸ repo-a · 2 sessions · finished`. |
| Reconnect | stopped the server, then started it again from a terminal (no page reload: same `performance.timeOrigin`) | banner "Lost the connection to multi-link web. Retrying…" and `reconnecting…`; about 1 s after the restart the banner went, `starting…`, then `checked 1s ago` with all 3 cards. |
| Copy id | clicked the first `[copy id]` | the built-in browser refuses clipboard access, so the fallback box opened with exactly that 36-character id selected (the designed fallback). The real clipboard copy is owner item 8. |
| Host guard | `curl -H 'Host: evil.test' http://127.0.0.1:4748/` | `421`; plain request `200`; `Origin: http://evil.test` on `/api/menubar` `403`. |
| Loopback only | `lsof -nP -iTCP:4748 -sTCP:LISTEN` | listening on `127.0.0.1:4748` only. |
| Ctrl-C | Ctrl-C in the terminal | `exit=0`. |

Not checked by Claude: `--open` (it opens your default browser; owner item 8 runs it) and Safari (owner item 8).

### State before the owner check (2026-12-01)

| Check | Command | Observed |
| --- | --- | --- |
| Branch | `git rev-parse main origin/main`, `git merge-base --is-ancestor origin/main HEAD` | `main` = `origin/main` = `2e0caeb`; this work is on branch `claude/project-work-options-89b8d3` in a worktree, ahead of `main` and a fast-forward of it. Item 1 fast-forwards `main` (no merge commit, no rewrite). |

## Owner checklist

Each item is one command (copy and run it in Terminal) or one click, with what to look for. Stop and tell Claude at the
first item that doesn't look as described. Claude never pushes, tags or publishes. After each item Claude checks it
read-only (the "Claude checks" line).

1. **Bring the branch into `main` and push it.**
   ```bash
   git -C ~/multi-link merge --ff-only claude/project-work-options-89b8d3
   ```
   Look for: `Fast-forward` and no conflict. Then:
   ```bash
   git -C ~/multi-link push origin main
   ```
   Look for: `main -> main`.
   Claude checks: `git status -sb` → `main...origin/main` with no ahead/behind; `git show origin/main:apps/menubar/Info.plist`
   → `1.21`.
2. **Wait for CI to pass** (about 5 minutes; it now also runs the node page tests).
   ```bash
   cd ~/multi-link && gh run watch "$(gh run list --workflow ci.yml --commit "$(git rev-parse HEAD)" --limit 1 --json databaseId --jq '.[0].databaseId')" --exit-status
   ```
   Look for: every step green, including `node --test`. If it says it needs a run id, wait 10 seconds and run it again.
   If CI fails, stop here.
   Claude checks: `gh run view <id> --json conclusion,headSha` → `success` on the pushed commit; the node step's 17 tests.
3. **Tag the release and push the tag.**
   ```bash
   cd ~/multi-link && git tag v1.21 && git push origin v1.21
   ```
   Look for: `* [new tag] v1.21 -> v1.21`. Then wait for the run (about 10 minutes):
   ```bash
   cd ~/multi-link && gh run watch "$(gh run list --workflow release.yml --commit "$(git rev-parse 'v1.21^{commit}')" --limit 1 --json databaseId --jq '.[0].databaseId')" --exit-status
   ```
   Look for: jobs `check`, `ci` and `release` all green.
   Claude checks: the three jobs `success`, and `v1.21` points at the commit CI passed in item 2.
4. **Check the draft.**
   ```bash
   gh release view v1.21 --repo jar-narvz/multi-link --web
   ```
   Look for: title "multi-link 1.21", marked **Draft**, exactly two assets: `multi-link-1.21-arm64.dmg` and
   `multi-link-1.21-arm64.dmg.sha256`.
   Claude checks: `isDraft` true, those two names only, their byte sizes.
5. **Publish it**: on that page click **Edit** (pencil) → **Publish release**. Look for: **Latest**, no longer Draft.
   Claude checks: `isDraft` false, `publishedAt` set.
6. **See the cask land in the tap.**
   ```bash
   cd ~/multi-link && gh run watch "$(gh run list --workflow cask.yml --event release --commit "$(git rev-parse 'v1.21^{commit}')" --limit 1 --json databaseId --jq '.[0].databaseId')" --exit-status
   ```
   Look for: the run green. Then:
   ```bash
   gh api repos/jar-narvz/homebrew-tap/contents/Casks/multi-link.rb --jq .content | base64 -d | head -3
   ```
   Look for: `version "1.21"`.
   Claude checks: the cask's `sha256` equals the release's `.sha256` file.
7. **Upgrade.** Click `ml` → **Quit** first, then:
   ```bash
   brew update && brew upgrade --cask multi-link && open /Applications/multi-link.app
   ```
   Look for: `multi-link 1.20 -> 1.21` (or similar) with no error, and `ml` back in the menu bar.
   Claude checks: `brew list --cask --versions multi-link` → `multi-link 1.21`; `multi-link --version` →
   `multi-link 1.21.0` through `/opt/homebrew/bin`.
8. **Open the page in Safari.** Make Safari your default browser for this, or copy the printed URL into Safari:
   ```bash
   multi-link web --open
   ```
   Look for: the first line `multi-link web: http://127.0.0.1:4747/`; a tab with the app's icon (dark rounded square,
   orange and blue dots) titled `multi-link`; your real repos as terminal-style cards that match the `ml` popover;
   **Hide prompts** hides the quoted lines; clicking a `[copy id]` shows `Copied` and pastes a session id. Ctrl-C in
   Terminal stops it, and the page then says it lost the connection.
   Claude checks: nothing more to read here; your answer is the result.

## Owner answer

2026-12-04: **all pass.** The owner ran items 1–8 with Claude; Claude checked each read-only.

| Item | Result |
|---|---|
| 1 push | `main` fast-forwarded and pushed; `origin/main` later at `80f53f3` (with Step 27.3b), Info.plist `1.21` |
| 2 CI | run 46766276298 on `670fb57` → `success` |
| 3 tag | `v1.21` → `670fb57`; release run 46769391783 first failed only because `ci / test` never got a macOS runner (the reason for Step 27.3b); `gh run rerun --failed` → `check`, `ci / test`, `release` all `success` |
| 4 draft | `multi-link 1.21`, `isDraft` true, exactly `multi-link-1.21-arm64.dmg` 3,129,327 bytes and `.sha256` 92 bytes |
| 5 publish | `gh release edit v1.21 --draft=false --latest`; `isDraft` false, `publishedAt` 2026-12-05T05:37:41Z, marked Latest |
| 6 tap | `cask.yml` run 47484799740 (event `release`) → `success`; tap cask `version "1.21"`, `sha256 "1d857a9f…5161"` = the release `.sha256` |
| 7 brew upgrade | owner quit the app, ran `brew update && brew upgrade --cask multi-link` (1.20 → 1.21), opened it: no prompt. `brew list --cask --versions` → `multi-link 1.21`; `/opt/homebrew/bin/multi-link --version` → `multi-link 1.21.0`; quarantine `03c1;…` (approval kept); `multi-link-menubar` and its watcher running |
| 8 page | `multi-link web --open` printed `multi-link web: http://127.0.0.1:4747/` and opened the default browser (Chrome). In Safari: app icon, real repos as cards, Copy id → `Copied` and a pasted session id, Ctrl-C → the page reports the lost connection. Claude, in the built-in browser on the same server: title `(1) multi-link`, `/icon.svg` byte-identical to `AppIcon.svg`, Hide prompts hides and restores the quoted lines, cards update live |

Found during item 8: Chrome showed Step 27.2's old placeholder favicon (orange square with arrows), cached from the
owner's Dec 1 visit to the same origin. The server already sent the app icon; a hard reload of `/icon.svg` fixed
it. No released build ever served the old icon, so no change was made.

Phase 27 is closed. Still not covered live: a real server restart seen from Safari (reconnect was checked in the
built-in browser on Dec 1).
