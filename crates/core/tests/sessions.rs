use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use multi_link_claude::SessionRecord;
use multi_link_codex::{Rollout, Turn};
use multi_link_core::{
    FakeProcessProbe, FixtureProcessProbe, Liveness, Options, ProcessProbe, RepoMode,
    sessions_report,
    state::{claude_state, codex_state},
};
use multi_link_model::{SessionsReport, State, StateEvidence, Timestamp};
use serde_json::{Value, json};

fn stamp(text: &str) -> Timestamp {
    Timestamp::parse(text).unwrap()
}
fn now() -> Timestamp {
    stamp("2026-10-29T23:15:00Z")
}
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}
fn expected() -> Value {
    serde_json::from_slice(&fs::read(fixtures().join("expected/sessions.json")).unwrap()).unwrap()
}
fn options(since: Option<Duration>) -> Options<'static> {
    Options {
        state_dir: PathBuf::new(),
        now: now(),
        since,
        repo_mode: RepoMode::Fixture,
        probe: &FixtureProcessProbe,
    }
}
fn record(status: &str) -> SessionRecord {
    SessionRecord {
        waiting_for: None,
        pid: 42,
        proc_start: "start".into(),
        session_id: "merged".into(),
        cwd: "/record-cwd".into(),
        status: status.into(),
        status_updated_at: stamp("2026-10-29T23:10:00Z"),
        started_at: stamp("2026-10-29T20:00:00Z"),
        updated_at: now(),
        record: ".claude/sessions/42.json".into(),
        host_session_id: None,
    }
}

#[test]
fn fixture_report_equals_every_expected_field() {
    let output = sessions_report(&fixtures().join("sessions"), &options(None)).unwrap();
    assert_eq!(serde_json::to_value(&output.report).unwrap(), expected());
    assert!(output.bad_records.is_empty());
    assert!(output.incomplete.is_empty());
    assert!(output.unreadable.is_empty());
}

#[test]
fn since_two_hours_filters_only_transcript_history() {
    let output = sessions_report(
        &fixtures().join("sessions"),
        &options(Some(Duration::from_secs(7200))),
    )
    .unwrap();
    let mut expected: SessionsReport = serde_json::from_value(expected()).unwrap();
    let cutoff = stamp("2026-10-29T21:15:00Z");
    assert!(
        expected
            .sessions
            .iter()
            .any(|session| session.record.is_none() && session.last_activity < cutoff)
    );
    assert!(
        expected
            .sessions
            .iter()
            .any(|session| session.transcript.is_none() && session.last_activity < cutoff)
    );
    expected
        .sessions
        .retain(|session| session.record.is_some() || session.last_activity >= cutoff);
    // The contract is the JSON: fields kept out of it are not in the key.
    assert_eq!(
        serde_json::to_value(&output.report).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
}

#[test]
fn claude_freshness_status_and_probe_precedence() {
    let mut record = record("busy");
    for liveness in [Liveness::Alive, Liveness::Unavailable] {
        assert_eq!(
            claude_state(now(), Some(&record), liveness),
            (State::Busy, StateEvidence::SessionRecord)
        );
        assert_eq!(
            claude_state(stamp("2026-10-29T23:15:01Z"), Some(&record), liveness),
            (
                if liveness == Liveness::Alive {
                    State::Busy
                } else {
                    State::Stale
                },
                StateEvidence::SessionRecord,
            )
        );
    }
    record.status = "idle".into();
    record.status_updated_at = stamp("2026-10-29T20:15:00Z");
    assert_eq!(
        claude_state(now(), Some(&record), Liveness::Unavailable),
        (State::Idle, StateEvidence::SessionRecord)
    );
    record.status = "future-status".into();
    assert_eq!(
        claude_state(now(), Some(&record), Liveness::Alive),
        (State::Unknown, StateEvidence::SessionRecord)
    );
    assert_eq!(
        claude_state(now(), None, Liveness::Gone),
        (State::Unknown, StateEvidence::NoSignal)
    );
    let mut probe = FakeProcessProbe::default();
    for start in ["gone", "different start"] {
        probe.results.insert((42, start.into()), Liveness::Gone);
        record.proc_start = start.into();
        assert_eq!(
            claude_state(
                now(),
                Some(&record),
                probe.probe(record.pid, &record.proc_start)
            ),
            (State::Finished, StateEvidence::ProcessExit)
        );
    }
}

#[test]
fn latest_codex_turn_governs_and_open_turn_uses_last_activity() {
    let mut rollout = Rollout {
        originator: None,
        id: "codex".into(),
        transcript: "rollout.jsonl".into(),
        cwd: "/repo".into(),
        branch: None,
        started_at: stamp("2026-10-29T20:00:00Z"),
        last_activity: stamp("2026-10-29T23:10:00Z"),
        turns: vec![],
        activity_timestamps: Vec::new(),
        asked: None,
        last_asked: None,
        imported: false,
        last_real_complete: None,
    };
    assert_eq!(
        codex_state(now(), &rollout),
        (State::Unknown, StateEvidence::NoSignal)
    );
    rollout.turns.push(Turn {
        turn_id: "interrupted".into(),
        started_at: rollout.started_at,
        aborted_at: None,
        completed_at: None,
    });
    for clock in [stamp("2026-10-29T23:14:59Z"), now()] {
        assert_eq!(
            codex_state(clock, &rollout),
            (State::Busy, StateEvidence::OpenTurn)
        );
    }
    assert_eq!(
        codex_state(stamp("2026-10-29T23:15:01Z"), &rollout),
        (State::Stale, StateEvidence::OpenTurn)
    );
    rollout.turns.push(Turn {
        turn_id: "last".into(),
        started_at: rollout.last_activity,
        aborted_at: None,
        completed_at: Some(now()),
    });
    assert_eq!(
        codex_state(now(), &rollout),
        (State::Unknown, StateEvidence::TurnsComplete)
    );
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn write_record(root: &Path, pid: u32, updated_at: i64, status: &str) {
    write(
        root,
        &format!(".claude/sessions/{pid}.json"),
        &json!({
            "pid": pid, "procStart": "start", "sessionId": "merged", "cwd": "/record-cwd",
            "status": status, "statusUpdatedAt": 1793315700000_i64,
            "startedAt": 1793304000000_i64, "updatedAt": updated_at,
        })
        .to_string(),
    );
}
fn write_transcript(root: &Path) {
    write(
        root,
        ".claude/projects/project/merged.jsonl",
        &format!(
            "{}\n{}\n",
            json!({"type":"user", "cwd":"/transcript-cwd", "gitBranch":"main", "timestamp":"2026-10-29T19:00:00Z"}),
            json!({"type":"assistant", "timestamp":"2026-10-29T20:00:00Z"})
        ),
    );
}

#[test]
fn merge_uses_transcript_fields_latest_record_and_bypasses_since() {
    let temp = tempfile::tempdir().unwrap();
    write_transcript(temp.path());
    write_record(temp.path(), 42, 1793315700000, "busy");
    write_record(temp.path(), 43, 1793315600000, "idle");
    let output = sessions_report(temp.path(), &options(Some(Duration::from_secs(7200)))).unwrap();
    assert_eq!(
        serde_json::to_value(output.report).unwrap(),
        json!({
            "now":"2026-10-29T23:15:00.000Z", "skipped":[], "sessions":[{
                "status":"working", "needs":null, "detail":null, "status_since":null,
                "id":"merged", "harness":"claude", "transcript":".claude/projects/project/merged.jsonl",
                "record":".claude/sessions/42.json", "host_session_id":null, "cwd":"/transcript-cwd",
                "repo":"/transcript-cwd", "checkout":"/transcript-cwd", "branch":"main",
                "started_at":"2026-10-29T19:00:00.000Z", "last_activity":"2026-10-29T20:00:00.000Z",
                "state":"busy", "state_evidence":"session_record", "subagents":[],
                "activity":[], "asked":null, "last_asked":null, "title":null, "started_by":null, "imported":false, "state_since":null,
                "segments":[{"from":"2026-10-29T19:00:00.000Z", "to":"2026-10-29T20:00:00.000Z", "step":null, "step_source":"unknown"}]
            }]
        })
    );
}

#[test]
fn report_uses_gone_probe_for_merged_and_record_only_sessions() {
    for merged in [false, true] {
        for start in ["start", "different start"] {
            let temp = tempfile::tempdir().unwrap();
            if merged {
                write_transcript(temp.path());
            }
            write_record(temp.path(), 42, 1793315700000, "busy");
            let path = temp.path().join(".claude/sessions/42.json");
            let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            record["procStart"] = json!(start);
            fs::write(path, record.to_string()).unwrap();
            let mut probe = FakeProcessProbe::default();
            probe.results.insert((42, start.into()), Liveness::Gone);
            let mut options = options(None);
            options.probe = &probe;
            let output = sessions_report(temp.path(), &options).unwrap();
            assert_eq!(output.report.sessions.len(), 1);
            let session = &output.report.sessions[0];
            assert_eq!(session.transcript.is_some(), merged);
            assert_eq!(session.record.as_deref(), Some(".claude/sessions/42.json"));
            assert_eq!(
                (session.state, session.state_evidence),
                (State::Finished, StateEvidence::ProcessExit)
            );
        }
    }
}

#[test]
fn report_trusts_stale_busy_record_when_probe_is_unavailable() {
    let temp = tempfile::tempdir().unwrap();
    write_record(temp.path(), 42, 1793315700000, "busy");
    let mut probe = FakeProcessProbe::default();
    probe
        .results
        .insert((42, "start".into()), Liveness::Unavailable);
    let mut options = options(None);
    options.now = stamp("2026-10-29T23:20:01Z");
    options.probe = &probe;
    let output = sessions_report(temp.path(), &options).unwrap();
    assert_eq!(output.report.sessions.len(), 1);
    let session = &output.report.sessions[0];
    assert_eq!(
        (session.state, session.state_evidence),
        (State::Stale, StateEvidence::SessionRecord)
    );
}

#[test]
fn busy_record_uses_process_liveness_before_age() {
    for (clock, liveness, state, evidence) in [
        (
            "2026-10-29T23:35:00Z",
            Liveness::Alive,
            State::Busy,
            StateEvidence::SessionRecord,
        ),
        (
            "2026-10-29T23:21:00Z",
            Liveness::Unavailable,
            State::Stale,
            StateEvidence::SessionRecord,
        ),
        (
            "2026-10-29T23:16:00Z",
            Liveness::Alive,
            State::Busy,
            StateEvidence::SessionRecord,
        ),
        (
            "2026-10-29T23:35:00Z",
            Liveness::Gone,
            State::Finished,
            StateEvidence::ProcessExit,
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        write_record(temp.path(), 42, 1793315700000, "busy");
        let mut probe = FakeProcessProbe::default();
        probe.results.insert((42, "start".into()), liveness);
        let mut options = options(None);
        options.now = stamp(clock);
        options.probe = &probe;
        let output = sessions_report(temp.path(), &options).unwrap();
        assert_eq!(output.report.sessions.len(), 1);
        let session = &output.report.sessions[0];
        assert_eq!(
            (session.state, session.state_evidence),
            (state, evidence),
            "{clock} {liveness:?}"
        );
        assert_eq!(
            session.state_since,
            if state == State::Stale {
                Some(now())
            } else {
                None
            }
        );
    }
}

#[test]
fn transcript_only_and_incomplete_transcripts_have_no_invented_fields() {
    let temp = tempfile::tempdir().unwrap();
    write_transcript(temp.path());
    write(temp.path(), ".claude/projects/project/empty.jsonl", "");
    write(
        temp.path(),
        ".claude/projects/project/no-cwd.jsonl",
        &format!(
            "{}\n",
            json!({"type":"user", "timestamp":"2026-10-29T19:00:00Z"})
        ),
    );
    write(
        temp.path(),
        ".claude/projects/project/no-time.jsonl",
        &format!("{}\n", json!({"type":"user", "cwd":"/repo"})),
    );
    let output = sessions_report(temp.path(), &options(None)).unwrap();
    assert_eq!(
        output.incomplete,
        vec![
            ".claude/projects/project/empty.jsonl",
            ".claude/projects/project/no-cwd.jsonl",
            ".claude/projects/project/no-time.jsonl",
        ]
    );
    assert_eq!(output.report.sessions.len(), 1);
    assert_eq!(
        (
            output.report.sessions[0].state,
            output.report.sessions[0].state_evidence
        ),
        (State::Unknown, StateEvidence::NoSignal)
    );
    write(temp.path(), ".claude/projects/project/merged.jsonl", "");
    write_record(temp.path(), 42, 1793315700000, "idle");
    let output = sessions_report(temp.path(), &options(None)).unwrap();
    assert_eq!(output.report.sessions.len(), 1);
    assert_eq!(
        output.incomplete,
        vec![
            ".claude/projects/project/empty.jsonl",
            ".claude/projects/project/merged.jsonl",
            ".claude/projects/project/no-cwd.jsonl",
            ".claude/projects/project/no-time.jsonl",
        ]
    );
    assert_eq!(output.report.sessions[0].transcript, None);
    assert_eq!(output.report.sessions[0].segments, vec![]);
}

#[test]
fn file_diagnostics_are_separate_from_schema_skips() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), ".claude/sessions/bad.json", "bad json");
    write(
        temp.path(),
        ".codex/sessions/rollout-invalid.jsonl",
        "\u{fffd}",
    );
    fs::write(
        temp.path().join(".codex/sessions/rollout-invalid.jsonl"),
        [0xff, b'\n'],
    )
    .unwrap();
    let output = sessions_report(temp.path(), &options(None)).unwrap();
    assert_eq!(output.bad_records, vec![".claude/sessions/bad.json"]);
    assert!(output.unreadable.is_empty());
    assert_eq!(
        serde_json::to_value(output.report).unwrap(),
        json!({"now":"2026-10-29T23:15:00.000Z", "sessions":[], "skipped":[{
            "file":".codex/sessions/rollout-invalid.jsonl", "line":1, "reason":"invalid_json"
        }]})
    );
}

#[test]
fn since_boundary_is_inclusive_and_future_activity_is_retained() {
    let temp = tempfile::tempdir().unwrap();
    write_transcript(temp.path());
    let mut options = options(Some(Duration::from_secs(7200)));
    options.now = stamp("2026-10-29T22:00:00Z");
    assert_eq!(
        sessions_report(temp.path(), &options)
            .unwrap()
            .report
            .sessions
            .len(),
        1
    );
    options.now = stamp("2026-10-29T22:00:00.001Z");
    assert!(
        sessions_report(temp.path(), &options)
            .unwrap()
            .report
            .sessions
            .is_empty()
    );
    options.now = stamp("2026-10-29T19:00:00Z");
    assert_eq!(
        sessions_report(temp.path(), &options)
            .unwrap()
            .report
            .sessions
            .len(),
        1
    );
}

#[test]
fn waiting_record_has_no_freshness_limit_and_process_exit_wins() {
    let mut record = record("waiting");
    record.status_updated_at = stamp("2026-10-27T00:00:00Z");
    for (liveness, expected) in [
        (
            Liveness::Alive,
            (State::Waiting, StateEvidence::SessionRecord),
        ),
        (
            Liveness::Unavailable,
            (State::Waiting, StateEvidence::SessionRecord),
        ),
        (
            Liveness::Gone,
            (State::Finished, StateEvidence::ProcessExit),
        ),
    ] {
        assert_eq!(claude_state(now(), Some(&record), liveness), expected);
        let temp = tempfile::tempdir().unwrap();
        write_record(temp.path(), 42, 1793315700000, "waiting");
        let mut probe = FakeProcessProbe::default();
        probe.results.insert((42, "start".into()), liveness);
        let mut opts = options(None);
        opts.probe = &probe;
        let output = sessions_report(temp.path(), &opts).unwrap();
        let session = &output.report.sessions[0];
        assert_eq!((session.state, session.state_evidence), expected);
    }
}

#[test]
fn several_records_for_one_id_follow_the_not_gone_record() {
    // (pid, updatedAt, status, hostSessionId)
    let write_host = |root: &Path, pid: u32, updated_at: i64, status: &str, host: &str| {
        write(
            root,
            &format!(".claude/sessions/{pid}.json"),
            &json!({
                "pid": pid, "procStart": "start", "sessionId": "merged", "cwd": "/record-cwd",
                "status": status, "statusUpdatedAt": 1793315700000_i64,
                "startedAt": 1793304000000_i64, "updatedAt": updated_at,
                "hostSessionId": host,
            })
            .to_string(),
        );
    };
    let run = |records: &[(u32, i64, &str, Liveness)]| {
        let temp = tempfile::tempdir().unwrap();
        write_transcript(temp.path());
        let mut probe = FakeProcessProbe::default();
        for (pid, updated_at, status, liveness) in records {
            write_host(
                temp.path(),
                *pid,
                *updated_at,
                status,
                &format!("local_{pid}"),
            );
            probe.results.insert((*pid, "start".into()), *liveness);
        }
        let mut options = options(None);
        options.probe = &probe;
        let output = sessions_report(temp.path(), &options).unwrap();
        assert_eq!(output.report.sessions.len(), 1);
        let session = output.report.sessions.into_iter().next().unwrap();
        (
            session.record.unwrap(),
            session.host_session_id.unwrap(),
            session.state,
            session.state_evidence,
        )
    };
    let record = |pid: u32| format!(".claude/sessions/{pid}.json");
    // A crashed record (newer, gone) never hides the live resume.
    assert_eq!(
        run(&[
            (42, 1793315700000, "busy", Liveness::Gone),
            (43, 1793315600000, "idle", Liveness::Alive),
        ]),
        (
            record(43),
            "local_43".into(),
            State::Idle,
            StateEvidence::SessionRecord
        )
    );
    // An unavailable probe is "not confirmed gone": it wins over a gone record.
    assert_eq!(
        run(&[
            (42, 1793315600000, "idle", Liveness::Unavailable),
            (43, 1793315700000, "busy", Liveness::Gone),
        ])
        .0,
        record(42)
    );
    // Every record gone: finished, from the greatest updatedAt.
    assert_eq!(
        run(&[
            (42, 1793315600000, "idle", Liveness::Gone),
            (43, 1793315700000, "busy", Liveness::Gone),
        ]),
        (
            record(43),
            "local_43".into(),
            State::Finished,
            StateEvidence::ProcessExit
        )
    );
    // Among not-gone records the greatest updatedAt wins; ties by file name.
    assert_eq!(
        run(&[
            (42, 1793315600000, "idle", Liveness::Alive),
            (43, 1793315700000, "busy", Liveness::Alive),
        ])
        .0,
        record(43)
    );
    assert_eq!(
        run(&[
            (43, 1793315700000, "busy", Liveness::Alive),
            (44, 1793315700000, "idle", Liveness::Alive),
        ])
        .2,
        State::Busy
    );
}

#[test]
fn phase29_status_rows_use_liveness_and_completion_evidence() {
    use multi_link_core::state::status;
    use multi_link_model::{Harness, Status};
    for (raw, live, expected) in [
        ("waiting", Liveness::Unavailable, Status::NeedsYou),
        ("busy", Liveness::Alive, Status::Working),
        ("busy", Liveness::Unavailable, Status::Working),
        ("idle", Liveness::Unavailable, Status::YourTurn),
        ("idle", Liveness::Alive, Status::YourTurn),
        ("idle", Liveness::Gone, Status::Ended),
        ("busy", Liveness::Gone, Status::Ended),
        ("future", Liveness::Unavailable, Status::Unknown),
    ] {
        let (state, evidence) = claude_state(now(), Some(&record(raw)), live);
        assert_eq!(
            status(state, evidence, Harness::Claude, live),
            expected,
            "{raw} {live:?}"
        );
    }
    let (state, evidence) = claude_state(now(), None, Liveness::Unavailable);
    assert_eq!(
        status(state, evidence, Harness::Claude, Liveness::Unavailable),
        Status::Unknown
    );
    for (state, evidence, expected) in [
        (State::Stale, StateEvidence::OpenTurn, Status::Stuck),
        (
            State::Finished,
            StateEvidence::TranscriptExit,
            Status::Ended,
        ),
        (
            State::Unknown,
            StateEvidence::TurnsComplete,
            Status::YourTurn,
        ),
        (State::Unknown, StateEvidence::NoSignal, Status::Unknown),
    ] {
        assert_eq!(
            status(state, evidence, Harness::Codex, Liveness::Unavailable),
            expected
        );
    }
}

#[test]
fn phase29_record_decides_transcript_refines_and_details_are_bounded() {
    use multi_link_claude::PendingTool;
    use multi_link_core::state::needs;
    use multi_link_model::Needs;
    let tool = |name: &str, input| PendingTool {
        id: name.into(),
        name: name.into(),
        input,
    };
    let question = tool(
        "AskUserQuestion",
        json!({"questions":[{"question":"Which\ncolour?"}]}),
    );
    let plan = tool(
        "ExitPlanMode",
        json!({"plan":"Intro\n## Plan: add hello.txt\nbody"}),
    );
    let bash = tool("Bash", json!({"command":"cat\nhello.txt"}));
    let mut r = record("waiting");
    r.waiting_for = Some("permission prompt".into());
    assert_eq!(
        needs(State::Waiting, Some(&r), &[question.clone(), bash.clone()]),
        (Some(Needs::Question), Some("Which colour?".into()))
    );
    assert_eq!(
        needs(State::Waiting, Some(&r), &[plan]),
        (Some(Needs::Question), Some("Plan: add hello.txt".into()))
    );
    assert_eq!(
        needs(State::Waiting, Some(&r), &[bash]),
        (Some(Needs::Approve), Some("Bash: cat hello.txt".into()))
    );
    for state in [
        State::Idle,
        State::Busy,
        State::Stale,
        State::Unknown,
        State::Finished,
    ] {
        assert_eq!(
            needs(state, Some(&r), std::slice::from_ref(&question)),
            (None, None)
        );
    }
    assert_eq!(
        needs(State::Waiting, None, &[question]),
        (Some(Needs::Approve), None)
    );
    for (waiting, expected) in [
        (Some("input needed"), Some(Needs::Question)),
        (Some("dialog open"), None),
        (None, None),
    ] {
        r.waiting_for = waiting.map(str::to_owned);
        assert_eq!(needs(State::Waiting, Some(&r), &[]), (expected, None));
    }
    r.waiting_for = Some("permission prompt".into());
    for (input, text) in [
        (json!({"file_path":"/a", "path":"/b"}), "Read: /a"),
        (json!({"file_path":9, "path":"/b"}), "Read: /b"),
        (
            json!({"url":"https://example.test"}),
            "Read: https://example.test",
        ),
        (json!({"pattern":"abc"}), "Read: abc"),
        (json!({}), "Read"),
    ] {
        assert_eq!(
            needs(State::Waiting, Some(&r), &[tool("Read", input)]),
            (Some(Needs::Approve), Some(text.into()))
        );
    }
    let (_, detail) = needs(
        State::Waiting,
        Some(&r),
        &[tool("Bash", json!({"command":"é".repeat(70)}))],
    );
    assert_eq!(detail, Some(format!("Bash: {}…", "é".repeat(53))));
}

#[test]
fn phase29_question_clears_on_answer_cancel_interrupt_and_resume() {
    use multi_link_core::{Scanner, state::needs};
    use multi_link_model::{Needs, Status};
    for result in [
        "Synthetic answer",
        "The user doesn't want to proceed",
        "[Request interrupted by user]",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let path = ".claude/projects/project/merged.jsonl";
        let mut lines = vec![
            json!({"type":"user","sessionId":"merged","cwd":"/synthetic","timestamp":"2026-10-29T23:09:00Z","message":{"content":"Synthetic prompt"}}),
            json!({"type":"assistant","sessionId":"merged","timestamp":"2026-10-29T23:10:00Z","message":{"content":[{"type":"tool_use","id":"question","name":"AskUserQuestion","input":{"questions":[{"question":"Which colour?"}]}}]}}),
        ];
        let save = |lines: &[Value]| {
            write(
                temp.path(),
                path,
                &lines
                    .iter()
                    .map(|line| format!("{line}\n"))
                    .collect::<String>(),
            )
        };
        save(&lines);
        let mut r = record("waiting");
        r.waiting_for = Some("permission prompt".into());
        let parsed =
            multi_link_claude::parse_file(temp.path(), &temp.path().join(path), false).unwrap();
        assert_eq!(
            needs(State::Waiting, Some(&r), &parsed.transcript.pending),
            (Some(Needs::Question), Some("Which colour?".into()))
        );
        // An unrelated result cannot clear the pending question.
        lines.push(json!({"type":"user","sessionId":"merged","message":{"content":[{"type":"tool_result","tool_use_id":"other","content":"Other result"}]}}));
        save(&lines);
        let parsed =
            multi_link_claude::parse_file(temp.path(), &temp.path().join(path), false).unwrap();
        assert_eq!(parsed.transcript.pending.len(), 1);
        // Record precedence wins even during the lag before the matching result arrives.
        write_record(temp.path(), 42, 1793315700000, "idle");
        let mut scanner = Scanner::default();
        let s = scanner
            .sessions(temp.path(), &options(None))
            .unwrap()
            .report
            .sessions
            .remove(0);
        assert_eq!(
            (s.status, s.needs, s.detail),
            (Status::YourTurn, None, None)
        );
        lines.push(json!({"type":"user","sessionId":"merged","timestamp":"2026-10-29T23:11:00Z","message":{"content":[{"type":"tool_result","tool_use_id":"question","content":result}]}}));
        save(&lines);
        let parsed =
            multi_link_claude::parse_file(temp.path(), &temp.path().join(path), false).unwrap();
        assert!(parsed.transcript.pending.is_empty(), "{result}");
        assert_eq!(
            needs(State::Waiting, Some(&r), &parsed.transcript.pending),
            (Some(Needs::Approve), None)
        );
        // Resume with a newer turn: the cached scanner cannot resurrect the old question.
        lines.push(json!({"type":"user","sessionId":"merged","timestamp":"2026-10-29T23:14:00Z","message":{"content":"Synthetic resumed prompt"}}));
        save(&lines);
        write_record(temp.path(), 42, 1793315700000, "busy");
        let s = scanner
            .sessions(temp.path(), &options(None))
            .unwrap()
            .report
            .sessions
            .remove(0);
        assert_eq!((s.status, s.needs, s.detail), (Status::Working, None, None));
    }
}

#[test]
fn cached_record_only_done_crosses_fifteen_minutes_without_history_loss() {
    use multi_link_core::Scanner;
    use multi_link_model::Status;
    let temp = tempfile::tempdir().unwrap();
    write_record(temp.path(), 42, 1793315700000, "idle");
    let mut scanner = Scanner::default();
    let mut opts = options(None);
    opts.now = stamp("2026-10-29T23:30:00Z");
    let before = scanner.sessions(temp.path(), &opts).unwrap().report;
    assert_eq!(before.sessions.len(), 1);
    assert_eq!(before.sessions[0].status, Status::YourTurn);
    assert!(before.sessions[0].activity.is_empty());
    opts.now = stamp("2026-10-29T23:30:01Z");
    let after = scanner.sessions(temp.path(), &opts).unwrap().report;
    assert_eq!(after.sessions[0].status, Status::Idle);
    let mut expected = before;
    expected.now = opts.now;
    expected.sessions[0].status = Status::Idle;
    assert_eq!(after, expected);
}

#[test]
fn idle_codex_keeps_completion_evidence_for_repo_history() {
    use multi_link_model::Status;
    let mut opts = options(None);
    opts.now = stamp("2026-12-12T20:10:01Z");
    let report = sessions_report(&fixtures().join("sessions-phase29"), &opts)
        .unwrap()
        .report;
    let child = report
        .sessions
        .iter()
        .find(|s| s.id == "2910000a-0000-4000-8000-00000000000a")
        .unwrap();
    assert_eq!(child.status, Status::Idle);
    assert_eq!(child.state_evidence, StateEvidence::TurnsComplete);
    assert_eq!(child.status_since, Some(stamp("2026-12-12T19:55:00Z")));
}

#[test]
fn interrupted_codex_is_ended_until_a_new_turn_starts() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(".codex/sessions/rollout-aborted.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let header = json!({"type":"session_meta","timestamp":"2026-10-29T23:10:00Z",
        "payload":{"id":"aborted","cwd":"/repo","timestamp":"2026-10-29T23:10:00Z"}});
    let event = |kind, id, second| {
        json!({"type":"event_msg",
        "timestamp":format!("2026-10-29T23:10:{second:02}Z"),
        "payload":{"type":kind,"turn_id":id,"reason":"interrupted"}})
    };
    let mut events = vec![
        header,
        event("task_started", "one", 1),
        event("turn_aborted", "one", 2),
    ];
    for (kind, id, expected_state, expected_evidence, expected_status) in [
        (None, "", "finished", "turn_aborted", "ended"),
        (Some("task_started"), "two", "busy", "open_turn", "working"),
        (Some("turn_aborted"), "one", "busy", "open_turn", "working"),
    ] {
        if let Some(kind) = kind {
            events.push(event(kind, id, 3 + events.len()));
        }
        fs::write(
            &path,
            events.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
        let report = sessions_report(temp.path(), &options(None)).unwrap().report;
        let session = report.sessions.iter().find(|s| s.id == "aborted").unwrap();
        let value = serde_json::to_value(session).unwrap();
        assert_eq!(value["state"], expected_state);
        assert_eq!(value["state_evidence"], expected_evidence);
        assert_eq!(value["status"], expected_status);
        if expected_state == "finished" {
            assert_eq!(value["status_since"], "2026-10-29T23:10:02.000Z");
        }
    }
}

/// K13: one damaged path costs only itself and is reported.
#[test]
fn unreadable_paths_never_hide_the_other_sessions() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let at = |path: &str| root.path().join(path);
    let put = |path: &str, text: &str| {
        std::fs::create_dir_all(at(path).parent().unwrap()).unwrap();
        std::fs::write(at(path), text).unwrap();
    };
    let line = |id: &str| {
        format!(
            "{}\n",
            serde_json::json!({"type":"user","sessionId":id,"cwd":"/repo","timestamp":"2026-12-30T10:00:00Z","message":{"content":"go"}})
        )
    };
    put(".claude/projects/p/good.jsonl", &line("good"));
    put(".claude/projects/p/flat.jsonl", &line("flat"));
    put(".claude/projects/p/flat", "a file where a folder belongs");
    put(".claude/projects/p/locked.jsonl", &line("locked"));
    put(".claude/projects/closed/other.jsonl", &line("other"));
    put(".codex/sessions/2026/12/29/x", "");
    for path in [
        ".claude/projects/p/locked.jsonl",
        ".claude/projects/closed",
        ".codex/sessions/2026/12/29",
    ] {
        std::fs::set_permissions(at(path), std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    if std::fs::read_dir(at(".claude/projects/closed")).is_ok() {
        return; // Elevated privileges: nothing is unreadable.
    }
    let fifo = at(".claude/sessions/1.json");
    std::fs::create_dir_all(fifo.parent().unwrap()).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let options = multi_link_core::Options {
        state_dir: at("state"),
        now: multi_link_model::Timestamp::parse("2026-12-30T10:01:00Z").unwrap(),
        since: None,
        repo_mode: multi_link_core::RepoMode::Fixture,
        probe: &multi_link_core::FixtureProcessProbe,
    };
    let output = multi_link_core::Scanner::default()
        .sessions(root.path(), &options)
        .unwrap();
    for path in [".claude/projects/closed", ".codex/sessions/2026/12/29"] {
        std::fs::set_permissions(at(path), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let mut ids: Vec<_> = output
        .report
        .sessions
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    ids.sort();
    assert_eq!(ids, ["flat", "good"]);
    let mut files: Vec<_> = output.unreadable.iter().map(|f| f.file.as_str()).collect();
    files.sort();
    assert_eq!(
        files,
        [
            ".claude/projects/closed",
            ".claude/projects/p/flat/subagents",
            ".claude/projects/p/locked.jsonl",
            ".codex/sessions/2026/12/29",
        ]
    );
}
