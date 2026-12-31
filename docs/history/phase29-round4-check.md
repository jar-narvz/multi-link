# Phase 29 round 4 check: quieter, cheaper, true about work in progress, Release 2.0

Step 29.12, 2026-12-31. This release answers the owner's check of 1.22: old sessions coloured everything green, the menu
bar looked like another product, and the app used too much power. What changed and why is in the
[design](../design.md#phase-29-round-4-release-20-quieter-cheaper-and-true-about-work-in-progress); the words and colours
are in [Session status](../reference.md#session-status). It was planned as 1.23; the owner made it 2.0.

## Power

Version 1.22 (the installed app's CLI) and this release, one after the other on the same Mac (14 cores), on the real
history: 355 Claude and 732 Codex transcripts, 1.7 GB, with a session working. CPU is a share of one core, the watcher's
own time plus its child processes (`git`, `ps`), after 25 s of warm-up.

| Case | 1.22 | 2.0 |
| --- | --- | --- |
| Menu closed, 120 s, run 1 | 30.65 % | 2.07 % |
| Menu closed, 120 s, run 2 | 16.31 % | 1.28 % |
| Menu open, 90 s | 15.84 % | 2.14 % |
| One report, no cache (median of 3) | 19.55 s CPU, 3.93 s | 14.67 s CPU, 3.14 s |
| One report, with the cache (median of 3) | has no cache | 1.15 s CPU, 1.28 s |

- The two versions did not run at the same moment, and the work on the Mac changed between runs, so read the size of the
  gap, not the decimals. Run 1 was the busier moment for both.
- The goal of at most 1.5 % closed was met in run 2 and in the 300 s run of the final build below, not in run 1.
- The first start after an install has no cache: 25 % less CPU than 1.22, not the 60 % aimed for. Every later start has it.
- CPU time only. Battery use was not measured.

## Checked by Claude

Version 2.0, final build:

| Check | Observed |
| --- | --- |
| Rust tests, clippy, format | 983 passed, 0 failed, 2 ignored; clippy and format clean |
| Web page tests | 56 pass, 0 fail |
| Menu app tests (`swift test`) | 80 passed |
| Answer keys | 13 of 13 runs exit 0; HTTP key exit 0, 17 `ok` |
| Watcher, menu closed, 300 s, real history | 1.15 % + 0.15 % child processes = 1.30 % |
| Made-up repos (random sessions; menu data, page data and terminal compared with a separate Python model of the rules) | seeds 701-720: 275 repos, 2,244 sessions, 0 differences. Step 29.11k, same rules: seeds 601-640, 556 repos, 4,492 sessions, 0 differences |
| Live updates against a fresh scan | 74 of 74 rounds equal |
| Real Codex runs, menu closed | 4 short runs, 4 notification events |
| Links in the docs | `check-links: 155 links ok` |
| Local release build | `multi-link-2.0-arm64.dmg`, 3,533,404 bytes. CI builds its own, so its size may differ. |

Reviews: the whole release was read by two fresh agents before 29.11k's fixes, the fixes by a third (two rounds), and these
docs by a fourth, which also found that the new menu had lost its way back to the setup window (fixed: `setup` in the footer).

Not checked: VoiceOver on the real menu, iTerm2, a second Mac.

## Owner's look

The owner restarted the test app on 2026-12-31 and looked at the menu, a real Codex alert and its click before this version
number was set: "yes everything looks good". The `setup` link came after that look.

## Known limits

In the [reference](../reference.md#limitations-and-validation): questions asked only in text show as done, a forgotten
background command keeps its session orange for 60 minutes, and a log rewritten by something that is no hand-off gives a
wrong link.
