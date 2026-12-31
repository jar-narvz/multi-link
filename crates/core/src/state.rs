//! Pure state decisions; callers supply both the clock and process evidence.

use std::time::Duration;

use multi_link_claude::SessionRecord;
use multi_link_codex::Rollout;
use multi_link_model::{State, StateEvidence, Timestamp};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::Liveness;

/// A missing record carries no exit evidence, even for an old transcript.
pub fn claude_state(
    now: Timestamp,
    record: Option<&SessionRecord>,
    liveness: Liveness,
) -> (State, StateEvidence) {
    let Some(record) = record else {
        return (State::Unknown, StateEvidence::NoSignal);
    };
    if liveness == Liveness::Gone {
        return (State::Finished, StateEvidence::ProcessExit);
    }
    let state = match record.status.as_str() {
        "busy" if liveness == Liveness::Alive => State::Busy,
        "busy" => activity_state(now, record.status_updated_at),
        "idle" => State::Idle,
        "waiting" => State::Waiting,
        _ => State::Unknown,
    };
    (state, StateEvidence::SessionRecord)
}

pub fn codex_state(now: Timestamp, rollout: &Rollout) -> (State, StateEvidence) {
    if rollout
        .turns
        .last()
        .is_some_and(|turn| turn.aborted_at.is_some())
    {
        return (State::Finished, StateEvidence::TurnAborted);
    }
    match rollout.last_turn_complete() {
        None => (State::Unknown, StateEvidence::NoSignal),
        Some(true) => (State::Unknown, StateEvidence::TurnsComplete),
        Some(false) => (
            activity_state(now, rollout.last_activity),
            StateEvidence::OpenTurn,
        ),
    }
}

fn activity_state(now: Timestamp, activity: Timestamp) -> State {
    if within_window(now, activity, Duration::from_secs(300)) {
        State::Busy
    } else {
        State::Stale
    }
}

pub(crate) fn within_window(now: Timestamp, activity: Timestamp, window: Duration) -> bool {
    // Timestamp exposes ordering and formatting but not arithmetic. Its canonical
    // RFC3339 representation preserves all its millisecond precision.
    let instant = |stamp: Timestamp| {
        OffsetDateTime::parse(&stamp.to_string(), &Rfc3339)
            .expect("Timestamp always formats as RFC3339")
    };
    (instant(now) - instant(activity)).whole_nanoseconds() <= window.as_nanos() as i128
}

/// Presentation only: state remains the authority for ordering and history windows.
pub fn status(
    state: State,
    evidence: StateEvidence,
    harness: multi_link_model::Harness,
    liveness: Liveness,
) -> multi_link_model::Status {
    use multi_link_model::{Harness, Status};
    match state {
        State::Waiting => Status::NeedsYou,
        State::Busy => Status::Working,
        State::Stale => Status::Stuck,
        State::Finished => Status::Ended,
        State::Idle if harness == Harness::Claude && liveness != Liveness::Gone => Status::YourTurn,
        State::Unknown if harness == Harness::Codex && evidence == StateEvidence::TurnsComplete => {
            Status::YourTurn
        }
        _ => Status::Unknown,
    }
}

/// The record decides whether help is needed; the transcript only refines that need.
pub fn needs(
    state: State,
    record: Option<&SessionRecord>,
    pending: &[multi_link_claude::PendingTool],
) -> (Option<multi_link_model::Needs>, Option<String>) {
    use multi_link_model::Needs;
    if state != State::Waiting {
        return (None, None);
    }
    let Some(record) = record else {
        return (Some(Needs::Approve), None);
    };
    let question = pending
        .iter()
        .rev()
        .find(|p| matches!(p.name.as_str(), "AskUserQuestion" | "ExitPlanMode"));
    let need = if question.is_some() || record.waiting_for.as_deref() == Some("input needed") {
        Some(Needs::Question)
    } else if record.waiting_for.as_deref() == Some("permission prompt") {
        Some(Needs::Approve)
    } else {
        None
    };
    let detail = match need {
        Some(Needs::Question) => question.and_then(|p| {
            if p.name == "AskUserQuestion" {
                p.input
                    .pointer("/questions/0/question")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            } else {
                p.input["plan"].as_str().and_then(|plan| {
                    plan.lines().find_map(|line| {
                        let line = line.trim_start();
                        let text = line.trim_start_matches('#');
                        (text.len() < line.len() && text.starts_with(char::is_whitespace))
                            .then(|| text.trim().trim_end_matches('#').trim_end().to_owned())
                    })
                })
            }
        }),
        Some(Needs::Approve) => pending.last().map(|p| {
            let input = if p.name == "Bash" {
                p.input["command"].as_str()
            } else {
                ["file_path", "path", "url", "pattern"]
                    .iter()
                    .find_map(|key| p.input[*key].as_str())
            };
            input.map_or_else(|| p.name.clone(), |input| format!("{}: {input}", p.name))
        }),
        None => None,
    }
    .map(|text| {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() > 60 {
            text.chars().take(59).chain(['…']).collect()
        } else {
            text
        }
    });
    (need, detail)
}
