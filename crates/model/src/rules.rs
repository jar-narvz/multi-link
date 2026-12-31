//! Pure presentation rules shared by Rust dashboard surfaces. History is never filtered.
use crate::{SessionRow, Status, SubagentsRunning, Timestamp};

/// Dashboard row order before N1 keeps families together at their earliest member.
/// Done and idle share one group, ordered by newest start then id. Ended and unknown sessions
/// come last: most are only counted, and an undrawn one must not move its family.
pub fn dashboard_order(
    a: (Status, Timestamp, &str),
    b: (Status, Timestamp, &str),
) -> std::cmp::Ordering {
    let rank = |status| match status {
        Status::NeedsYou => 0,
        Status::Working => 1,
        Status::Stuck => 2,
        Status::YourTurn | Status::Idle => 3,
        Status::Ended | Status::Unknown => 4,
    };
    rank(a.0)
        .cmp(&rank(b.0))
        .then_with(|| b.1.cmp(&a.1))
        .then_with(|| a.2.cmp(b.2))
}

/// Done remains done through exactly fifteen minutes.
pub const IDLE_AFTER_MS: i64 = 15 * 60_000;

/// Done becomes idle strictly after the shared limit, even on a cached scan.
pub fn aged_status(
    status: Status,
    since: Option<Timestamp>,
    last_activity: Timestamp,
    now: Timestamp,
) -> Status {
    if status == Status::YourTurn
        && now.epoch_ms() - since.unwrap_or(last_activity).epoch_ms() > IDLE_AFTER_MS
    {
        Status::Idle
    } else {
        status
    }
}

/// Apply aging once, after the family is known. Descendant activity postpones
/// idle but never replaces the parent's own status_since used by its phrase.
pub fn family_status(
    status: Status,
    since: Option<Timestamp>,
    last_activity: Timestamp,
    descendants: impl IntoIterator<Item = (Status, Timestamp)>,
    now: Timestamp,
) -> Status {
    let mut clock = since.unwrap_or(last_activity);
    for (child_status, activity) in descendants {
        if status == Status::YourTurn && child_status == Status::Working {
            return status;
        }
        clock = clock.max(activity);
    }
    aged_status(status, Some(clock), last_activity, now)
}

/// A subagent that wrote nothing for longer than this died without a finish record.
/// Exactly this long still counts as running; report caches use the same limit.
pub const SUBAGENT_SILENT_MS: i64 = 60 * 60_000;

/// A finished subagent's file can still get its last lines just after the finish record
/// (18 s and 34 s seen on 2 of 149); without a recorded restart, only activity later
/// than this is a resume.
pub const SUBAGENT_RESUME_MS: i64 = 60_000;

/// First and last own activity of one subagent file, and its latest finish record.
pub struct SubagentRun {
    pub first: Timestamp,
    pub last: Timestamp,
    pub finished: Option<Timestamp>,
    /// Latest recorded restart by its parent.
    pub resumed: Option<Timestamp>,
}

/// S2: the subagents of one live session that run at `now`. Activity well after the latest
/// finish record is a resumed subagent, so it counts again. A future clock has zero age,
/// as in `visible`. None when none run.
pub fn subagents_running(
    runs: impl IntoIterator<Item = SubagentRun>,
    now: Timestamp,
) -> Option<SubagentsRunning> {
    runs.into_iter()
        .map(
            |run| match run.resumed.filter(|at| Some(*at) > run.finished) {
                // Restarted since it last finished: that is this run's start.
                Some(at) => SubagentRun {
                    first: at,
                    last: run.last.max(at),
                    finished: None,
                    ..run
                },
                None => run,
            },
        )
        .filter(|run| {
            run.finished
                .is_none_or(|at| run.last.epoch_ms() - at.epoch_ms() > SUBAGENT_RESUME_MS)
                && now.epoch_ms() - run.last.epoch_ms() <= SUBAGENT_SILENT_MS
        })
        .fold(None, |running: Option<SubagentsRunning>, run| {
            Some(match running {
                None => SubagentsRunning {
                    count: 1,
                    since: run.first,
                    oldest_activity: Some(run.last),
                },
                Some(all) => SubagentsRunning {
                    count: all.count + 1,
                    since: all.since.min(run.first),
                    oldest_activity: all.oldest_activity.min(Some(run.last)),
                },
            })
        })
}

/// A background command older than this no longer counts: most that never report an end
/// are servers. Exactly this long still counts.
pub const BACKGROUND_MAX_MS: i64 = 60 * 60_000;

/// K15: start of the oldest background command that still runs. `runs` are unfinished
/// commands of the session's live process.
pub fn background_since(
    runs: impl IntoIterator<Item = Timestamp>,
    now: Timestamp,
) -> Option<Timestamp> {
    runs.into_iter()
        .filter(|at| now.epoch_ms() - at.epoch_ms() <= BACKGROUND_MAX_MS)
        .min()
}

/// S3: a done or idle session goes on by itself while its subagents run.
pub fn status_with_subagents(status: Status) -> Status {
    match status {
        Status::YourTurn | Status::Idle => Status::Working,
        other => other,
    }
}

/// Only nested runs fold; callers retain standalone idle sessions.
pub fn fold_run(status: Status) -> bool {
    matches!(status, Status::Idle | Status::Ended)
}

/// The single row list used for both box ownership and all presentation counts.
/// Inputs are visible rows at every depth; the flag identifies a nested Codex run.
pub fn box_rows(
    rows: impl IntoIterator<Item = (Status, Timestamp, bool)>,
) -> Vec<(Status, Timestamp)> {
    rows.into_iter()
        .filter(|(status, _, run)| !run || !fold_run(*status))
        .map(|(status, at, _)| (status, at))
        .collect()
}

/// Maximum idle sessions that keep their own row, excluding retained ancestors.
pub const IDLE_ROW_LIMIT: usize = 3;

/// Id, parent id, own status, status clock and activity clock of a visible row.
pub type IdleRow<'a> = (
    &'a str,
    Option<&'a str>,
    Status,
    Option<Timestamp>,
    Timestamp,
);

/// Pick over a repo's visible rows, excluding runs already folded by fold_run.
/// Return a flag per input; neither order nor depth changes. N1 normalizes missing
/// parents and cycles. Closing each pick bottom-up makes ancestors free at every depth.
pub fn fold_idle(rows: &[IdleRow<'_>]) -> Vec<bool> {
    let family: Vec<_> = rows.iter().map(|r| (r.0, r.1)).collect();
    let order = nesting(&family);
    let mut parents = vec![None; rows.len()];
    let mut stack = Vec::new();
    for &(i, depth) in &order {
        stack.truncate(depth);
        parents[i] = stack.last().copied();
        stack.push(i);
    }
    let close = |shown: &mut [bool]| {
        for &(i, _) in order.iter().rev() {
            if shown[i]
                && let Some(parent) = parents[i]
            {
                shown[parent] = true;
            }
        }
    };
    // An ended row has no line of its own, so alone it must not keep an idle parent.
    let mut shown: Vec<_> = rows
        .iter()
        .map(|r| !matches!(r.2, Status::Idle | Status::Ended))
        .collect();
    close(&mut shown);
    let mut candidates: Vec<_> = (0..rows.len())
        .filter(|&i| rows[i].2 == Status::Idle)
        .collect();
    candidates.sort_by_key(|&i| (std::cmp::Reverse(rows[i].3.unwrap_or(rows[i].4)), rows[i].0));
    for i in candidates {
        if shown[i] {
            continue;
        }
        let mut has_shown_child = vec![false; rows.len()];
        for (child, parent) in parents.iter().enumerate() {
            if shown[child]
                && let Some(parent) = parent
            {
                has_shown_child[*parent] = true;
            }
        }
        let used = (0..rows.len())
            .filter(|&j| shown[j] && rows[j].2 == Status::Idle && !has_shown_child[j])
            .count();
        if used == IDLE_ROW_LIMIT {
            break;
        }
        shown[i] = true;
        close(&mut shown);
    }
    rows.iter()
        .zip(shown)
        .map(|(row, shown)| row.2 == Status::Idle && !shown)
        .collect()
}

/// Quiet is measured from the later clock; future clocks have zero age.
pub fn visible(
    status: Status,
    last_activity: Timestamp,
    since: Option<Timestamp>,
    now: Timestamp,
) -> bool {
    matches!(status, Status::NeedsYou | Status::Working)
        || now.epoch_ms()
            - since
                .unwrap_or(last_activity)
                .max(last_activity)
                .min(now)
                .epoch_ms()
            <= 3_600_000
}

/// A visible descendant keeps all ancestors already present in the report.
pub fn row_visible(row: &SessionRow, now: Timestamp) -> bool {
    !row.imported
        && (visible(row.status, row.last_activity, row.status_since, now)
            || row.children.iter().any(|child| row_visible(child, now)))
}

/// Active statuses own the box before idle/ended/unknown; recency then urgency break ties.
pub fn box_status(rows: impl IntoIterator<Item = (Status, Timestamp)>, now: Timestamp) -> Status {
    rows.into_iter()
        .max_by_key(|(status, last)| {
            (
                matches!(
                    status,
                    Status::NeedsYou | Status::Stuck | Status::Working | Status::YourTurn
                ),
                if *status == Status::Working {
                    now
                } else {
                    *last
                },
                std::cmp::Reverse(urgency(*status)),
            )
        })
        .map_or(Status::Unknown, |(status, _)| status)
}

fn urgency(status: Status) -> u8 {
    match status {
        Status::NeedsYou => 0,
        Status::Stuck => 1,
        Status::YourTurn => 2,
        Status::Working => 3,
        Status::Idle => 4,
        Status::Unknown => 5,
        Status::Ended => 6,
    }
}

/// Return indices and depths for one repo's shown rows. Each family (and sibling
/// branch) occupies its earliest input position. Missing parents are roots;
/// every edge within a cycle is discarded, retaining descendants of its members.
pub fn nesting(rows: &[(&str, Option<&str>)]) -> Vec<(usize, usize)> {
    use std::collections::HashMap;
    let ids: HashMap<_, _> = rows.iter().enumerate().map(|(i, r)| (r.0, i)).collect();
    let mut parents: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| r.1.and_then(|id| ids.get(id).copied()).filter(|p| *p != i))
        .collect();
    // Visit each parent chain once; the watcher also calls this on changed ticks.
    let mut visited = vec![0_u8; rows.len()];
    for start in 0..rows.len() {
        if visited[start] != 0 {
            continue;
        }
        let mut path = Vec::new();
        let mut cursor = Some(start);
        while let Some(i) = cursor {
            if visited[i] != 0 {
                if visited[i] == 1 {
                    let at = path.iter().position(|p| *p == i).expect("current chain");
                    for &member in &path[at..] {
                        parents[member] = None;
                    }
                }
                break;
            }
            visited[i] = 1;
            path.push(i);
            cursor = parents[i];
        }
        for i in path {
            visited[i] = 2;
        }
    }
    let mut children = vec![Vec::new(); rows.len()];
    let mut roots = Vec::new();
    for (i, parent) in parents.into_iter().enumerate() {
        if let Some(parent) = parent {
            children[parent].push(i);
        } else {
            roots.push(i);
        }
    }
    // Reverse traversal propagates the minimum position without imposing any
    // ordering other than the caller's existing order.
    let mut traversal = roots.clone();
    let mut cursor = 0;
    while cursor < traversal.len() {
        let i = traversal[cursor];
        traversal.extend(&children[i]);
        cursor += 1;
    }
    let mut earliest: Vec<_> = (0..rows.len()).collect();
    for &i in traversal.iter().rev() {
        for &child in &children[i] {
            earliest[i] = earliest[i].min(earliest[child]);
        }
    }
    roots.sort_by_key(|i| earliest[*i]);
    for siblings in &mut children {
        siblings.sort_by_key(|i| earliest[*i]);
    }
    let mut stack: Vec<_> = roots.into_iter().rev().map(|i| (i, 0)).collect();
    let mut out = Vec::with_capacity(rows.len());
    while let Some((i, depth)) = stack.pop() {
        out.push((i, depth));
        stack.extend(children[i].iter().rev().map(|&child| (child, depth + 1)));
    }
    out
}
