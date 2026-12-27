//! Pure presentation rules shared by Rust dashboard surfaces. History is never filtered.
use crate::{SessionRow, Status, Timestamp};

/// Done becomes idle strictly after seven minutes, even on a cached scan.
pub fn aged_status(
    status: Status,
    since: Option<Timestamp>,
    last_activity: Timestamp,
    now: Timestamp,
) -> Status {
    if status == Status::YourTurn
        && now.epoch_ms() - since.unwrap_or(last_activity).epoch_ms() > 420_000
    {
        Status::Idle
    } else {
        status
    }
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
