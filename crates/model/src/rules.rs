//! Pure presentation rules shared by Rust dashboard surfaces. History is never filtered.
use crate::{SessionRow, Status, Timestamp};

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
