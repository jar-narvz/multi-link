//! Presentation rules derived from reports; core grouping and values stay unchanged.
use multi_link_model::{
    Harness, Link, LinkEvidence, Match, OverviewReport, RepoGroup, Row, SessionRow, State,
    Timestamp,
};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

pub fn datetime(at: Timestamp) -> OffsetDateTime {
    OffsetDateTime::parse(&at.to_string(), &Rfc3339).expect("model timestamp")
}
pub fn local_offset(at: Timestamp) -> UtcOffset {
    UtcOffset::local_offset_at(datetime(at)).unwrap_or(UtcOffset::UTC)
}
/// Compact local clock shared by every TUI view; the caller selects the offset.
pub fn clock_label(at: OffsetDateTime, with_seconds: bool) -> String {
    let hour = match at.hour() % 12 {
        0 => 12,
        hour => hour,
    };
    let seconds = if with_seconds {
        format!(":{:02}", at.second())
    } else {
        String::new()
    };
    let suffix = if at.hour() < 12 { "am" } else { "pm" };
    format!("{hour}:{:02}{seconds}{suffix}", at.minute())
}
pub fn clock(at: Timestamp, now: Timestamp, offset: UtcOffset) -> String {
    let at = datetime(at).to_offset(offset);
    let now = datetime(now).to_offset(offset);
    let time = clock_label(at, false);
    let age = now - at;
    if (age >= time::Duration::ZERO && age < time::Duration::hours(24))
        || (age < time::Duration::ZERO && at.date() == now.date())
    {
        time
    } else {
        let month = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ][at.month() as usize - 1];
        format!("{month} {}", at.day())
    }
}
pub fn offset_label(offset: UtcOffset) -> String {
    let seconds = offset.whole_seconds();
    if seconds == 0 {
        return "UTC".into();
    }
    let minutes = seconds.abs() / 60;
    format!(
        "UTC{}{}{}",
        if seconds < 0 { "-" } else { "+" },
        minutes / 60,
        if minutes % 60 == 0 {
            String::new()
        } else {
            format!(":{:02}", minutes % 60)
        }
    )
}
pub fn rank(state: State) -> u8 {
    match state {
        State::Waiting => 0,
        State::Busy => 1,
        State::Stale => 2,
        State::Idle => 3,
        State::Unknown => 4,
        State::Finished => 5,
    }
}
pub fn sessions(group: &RepoGroup) -> impl Iterator<Item = &SessionRow> {
    group
        .rows
        .iter()
        .flat_map(|r| match r {
            Row::Session(r) => std::slice::from_ref(r),
            Row::Merged(r) => r.rows.as_slice(),
        })
        .flat_map(subtree)
}
/// A row and every descendant at any depth (Codex children and started Claude children, S3),
/// in pre-order: a parent comes before its whole subtree, children in report order.
pub fn subtree(row: &SessionRow) -> impl Iterator<Item = &SessionRow> {
    let mut stack = vec![row];
    std::iter::from_fn(move || {
        let next = stack.pop()?;
        stack.extend(next.children.iter().rev());
        Some(next)
    })
}
/// A started child is a Claude row nested under the session that started it (S3); Codex
/// children hang off a hand-off instead.
pub fn started_child(child: &SessionRow, parent: Option<&str>) -> bool {
    child.harness == Harness::Claude && parent.is_some() && child.started_by.as_deref() == parent
}
pub fn placing<'a>(child: &'a SessionRow, parent: Option<&str>) -> Option<&'a Link> {
    child
        .handoffs
        .iter()
        .rev()
        .find(|l| parent.is_none_or(|p| p == l.parent))
}
pub fn link_words(link: &Link) -> String {
    match link.r#match {
        Match::Exact => "confirmed".into(),
        Match::Heuristic if link.evidence == Some(LinkEvidence::NearestRun) => {
            "matched by time · nearest run".into()
        }
        Match::Heuristic => "matched by time".into(),
        Match::Ambiguous => format!("{} possible runs", link.candidates.len()),
        Match::Unlinked => "no run found".into(),
    }
}
pub fn finished_runs(row: &SessionRow, now: Timestamp) -> Vec<&SessionRow> {
    row.children
        .iter()
        .filter(|c| {
            c.harness == Harness::Codex
                && multi_link_model::rules::fold_run(c.status)
                && multi_link_model::rules::row_visible(c, now)
        })
        .collect()
}

/// A folded run belongs to a visible parent, never to the standalone idle list.
pub fn folded_run(group: &RepoGroup, row: &SessionRow, now: Timestamp) -> bool {
    row.harness == Harness::Codex
        && multi_link_model::rules::fold_run(row.status)
        && sessions(group).any(|p| {
            multi_link_model::rules::row_visible(p, now)
                && p.children.iter().any(|c| c.id == row.id)
        })
}

/// Rust-owned idle pick, shared by the wire and home. Folded runs never compete.
pub fn idle_folds(group: &RepoGroup, now: Timestamp) -> std::collections::HashSet<String> {
    let rows: Vec<_> = sessions(group)
        .filter(|r| multi_link_model::rules::row_visible(r, now) && !folded_run(group, r, now))
        .collect();
    let inputs: Vec<_> = rows
        .iter()
        .map(|r| {
            let parent = r.started_by.as_deref().or_else(|| {
                (r.harness == Harness::Codex)
                    .then(|| {
                        rows.iter()
                            .find(|p| {
                                p.harness == Harness::Claude
                                    && p.children.iter().any(|c| c.id == r.id)
                            })
                            .map(|p| p.id.as_str())
                    })
                    .flatten()
            });
            (
                r.id.as_str(),
                parent,
                r.status,
                r.status_since,
                r.last_activity,
            )
        })
        .collect();
    multi_link_model::rules::fold_idle(&inputs)
        .into_iter()
        .enumerate()
        .filter(|(_, folded)| *folded)
        .map(|(i, _)| rows[i].id.clone())
        .collect()
}

/// The same pure list as the wire owns both the box and its words.
pub fn box_rows(group: &RepoGroup, now: Timestamp) -> Vec<(multi_link_model::Status, Timestamp)> {
    multi_link_model::rules::box_rows(
        sessions(group)
            .filter(|r| multi_link_model::rules::row_visible(r, now))
            .map(|r| (r.status, r.last_activity, folded_run(group, r, now))),
    )
}

/// Home attention rows are individual sessions; imports never affect presentation counts.
pub fn attention(group: &RepoGroup, now: Timestamp) -> Vec<&SessionRow> {
    attention_depth(group, now)
        .into_iter()
        .map(|(row, _)| row)
        .collect()
}

/// N1 owns both the order and the depth used by home rendering and selection.
pub fn attention_depth(group: &RepoGroup, now: Timestamp) -> Vec<(&SessionRow, usize)> {
    let mut rows: Vec<_> = sessions(group)
        .filter(|r| {
            multi_link_model::rules::row_visible(r, now)
                && !folded_run(group, r, now)
                && (rank(r.state) < 3
                    || matches!(
                        r.status,
                        // A session that stopped to ask keeps its own idle state.
                        multi_link_model::Status::NeedsYou
                            | multi_link_model::Status::YourTurn
                            | multi_link_model::Status::Idle
                    )
                    // Raised to working while its own state stays idle.
                    || r.subagents_running.is_some()
                    || r.background_since.is_some()
                    || r.children
                        .iter()
                        .any(|c| multi_link_model::rules::row_visible(c, now)))
        })
        .collect();
    rows.sort_by(|a, b| {
        multi_link_model::rules::dashboard_order(
            (a.status, a.started_at, &a.id),
            (b.status, b.started_at, &b.id),
        )
    });
    let inputs: Vec<_> = rows
        .iter()
        .map(|r| {
            let parent = r.started_by.as_deref().or_else(|| {
                (r.harness == Harness::Codex)
                    .then(|| {
                        rows.iter()
                            .copied()
                            .find(|p| p.children.iter().any(|c| c.id == r.id))
                            .map(|p| p.id.as_str())
                    })
                    .flatten()
            });
            (r.id.as_str(), parent)
        })
        .collect();
    multi_link_model::rules::nesting(&inputs)
        .into_iter()
        .map(|(i, depth)| (rows[i], depth))
        .collect()
}

pub fn minutes(milliseconds: i64) -> i64 {
    (milliseconds / 60_000).max(1)
}

pub fn last_active(at: Timestamp, now: Timestamp, offset: UtcOffset) -> String {
    let age = now.epoch_ms() - at.epoch_ms();
    if age < 3_600_000 {
        format!("{} min ago", minutes(age))
    } else {
        clock(at, now, offset)
    }
}

pub fn status(row: &SessionRow, now: Timestamp, offset: UtcOffset) -> String {
    if row.state_evidence == multi_link_model::StateEvidence::TurnAborted {
        return row.status_since.map_or_else(
            || "ended".into(),
            |at| format!("ended {}", clock(at, now, offset)),
        );
    }
    let phrase = status_phrase(
        row.status,
        row.needs,
        row.harness,
        row.status_since,
        now,
        offset,
    );
    background_phrase(phrase, row.background_since)
}

/// `background · 7 min`: the turn is over, a command it started still runs (K15).
pub fn background_phrase(phrase: String, since: Option<Timestamp>) -> String {
    if since.is_some() {
        phrase.replacen("working", "background", 1)
    } else {
        phrase
    }
}

/// Words of a session's running-subagents row (S1), the same on every surface.
pub fn subagent_words(count: usize) -> String {
    format!("{count} subagent{}", if count == 1 { "" } else { "s" })
}

/// Age of the earliest running subagent; it needs no clock time, so no offset.
pub fn subagent_phrase(since: Timestamp, now: Timestamp) -> String {
    status_phrase(
        multi_link_model::Status::Working,
        None,
        Harness::Claude,
        Some(since),
        now,
        UtcOffset::UTC,
    )
}

pub fn status_glyph(status: multi_link_model::Status) -> &'static str {
    use multi_link_model::Status::*;
    match status {
        NeedsYou => "◆",
        YourTurn => "✓",
        Idle => "◌",
        Working => "●",
        Stuck => "!",
        Ended => "○",
        Unknown => "?",
    }
}

pub fn status_phrase(
    status: multi_link_model::Status,
    needs: Option<multi_link_model::Needs>,
    harness: Harness,
    since: Option<Timestamp>,
    now: Timestamp,
    offset: UtcOffset,
) -> String {
    use multi_link_model::{Needs, Status};
    let (word, time) = match status {
        Status::NeedsYou => (
            match needs {
                Some(Needs::Question) => "question",
                Some(Needs::Approve) => "approve",
                None => "needs you",
            },
            0,
        ),
        Status::YourTurn => ("done", 1),
        Status::Idle => ("idle", 1),
        Status::Working => ("working", 1),
        Status::Stuck => ("stuck", 2),
        Status::Ended => (
            if harness == Harness::Codex {
                "done"
            } else {
                "ended"
            },
            3,
        ),
        Status::Unknown => return "state unknown".into(),
    };
    let Some(at) = since else {
        return word.into();
    };
    match time {
        0 | 1 => {
            let elapsed = minutes(now.epoch_ms() - at.epoch_ms());
            if elapsed >= 60 {
                format!("{word} · {} h", elapsed / 60)
            } else {
                format!("{word} · {elapsed} min")
            }
        }
        2 => format!("{word} · quiet since {}", clock(at, now, offset)),
        _ => format!("{word} {}", clock(at, now, offset)),
    }
}

pub fn session_label(row: &SessionRow) -> String {
    session_label_for(row, None)
}

/// A nested run uses its placing parent's link even when it has later hand-offs elsewhere.
pub fn home_label(group: &RepoGroup, row: &SessionRow) -> String {
    let parent = sessions(group).find(|r| r.children.iter().any(|c| c.id == row.id));
    session_label_for(row, parent.map(|r| r.id.as_str()))
}

fn session_label_for(row: &SessionRow, parent: Option<&str>) -> String {
    if let Some(title) = &row.title {
        return title.clone();
    }
    let step = if row.harness == Harness::Claude {
        row.made.first().map(String::as_str)
    } else {
        placing(row, parent).and_then(|l| l.step.as_deref())
    };
    if let Some(step) = step {
        format!("step {step}")
    } else if let Some(prompt) = row
        .last_asked
        .as_deref()
        .filter(|s| prompt_label(s))
        .or_else(|| row.asked.as_deref().filter(|s| prompt_label(s)))
    {
        format!("“{prompt}”")
    } else {
        format!(
            "{} · no prompt",
            if row.harness == Harness::Claude {
                "claude"
            } else {
                "codex"
            }
        )
    }
}

pub fn handed(link: &Link) -> String {
    link.step.as_ref().map_or_else(
        || "handed work to codex".into(),
        |step| format!("handed step {step} to codex"),
    )
}

pub fn outcome(link: &Link, report: &OverviewReport) -> String {
    match link.r#match {
        Match::Unlinked => "no codex run found".into(),
        Match::Ambiguous => format!("{} possible runs", link.candidates.len()),
        _ => {
            let child = report
                .repos
                .iter()
                .flat_map(sessions)
                .find(|r| Some(&r.id) == link.child.as_ref());
            use multi_link_model::{Needs, Status};
            match child {
                Some(r) if r.state_evidence == multi_link_model::StateEvidence::TurnAborted => {
                    "codex ended"
                }
                Some(r) => match r.status {
                    Status::Ended | Status::YourTurn | Status::Idle => "codex done",
                    Status::Working => "codex running",
                    Status::Stuck => "codex stuck",
                    Status::NeedsYou => match r.needs {
                        Some(Needs::Question) => "codex question",
                        Some(Needs::Approve) => "codex approve",
                        None => "codex needs you",
                    },
                    Status::Unknown => "codex state unknown",
                },
                None => "codex state unknown",
            }
            .into()
        }
    }
}

fn prompt_label(s: &str) -> bool {
    !s.trim().is_empty()
        && !s.trim_start().starts_with("Base directory for this skill:")
        && !s
            .trim_start()
            .starts_with("Background (from the session that started this one):")
}

pub fn place(row: &SessionRow) -> &str {
    row.place.as_deref().or(row.branch.as_deref()).unwrap_or("")
}
