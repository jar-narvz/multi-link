//! Step 29.11f: subagents that run right now, from synthetic transcripts.
use std::{fs, path::Path};

use multi_link_core::{
    FakeProcessProbe, FixtureProcessProbe, Liveness, Options, ProcessProbe, RepoMode, Scanner,
};
use multi_link_model::{Session, State, StateEvidence, Status, Timestamp};
use serde_json::{Value, json};

const MIN: i64 = 60_000;

fn base() -> i64 {
    Timestamp::parse("2026-12-30T10:00:00Z").unwrap().epoch_ms()
}
fn at(ms: i64) -> Timestamp {
    Timestamp::from_epoch_ms(base() + ms).unwrap()
}

struct Home(tempfile::TempDir);
impl Home {
    /// One session that finished its turn at minute 0, with a live process record.
    fn new(status: &str) -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        home.lines(
            ".claude/projects/p/main.jsonl",
            &[
                json!({"type":"user","sessionId":"main","cwd":"/synthetic","timestamp":at(0),
                "message":{"content":"Synthetic prompt"}}),
            ],
        );
        home.record(status, 0);
        home
    }
    fn record(&self, status: &str, ms: i64) {
        self.record_from(status, ms, 0);
    }
    fn record_from(&self, status: &str, ms: i64, started: i64) {
        let path = self.0.path().join(".claude/sessions/7.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, json!({"pid":7,"procStart":"start","sessionId":"main","cwd":"/synthetic","status":status,
            "statusUpdatedAt":at(ms).epoch_ms(),"startedAt":at(started).epoch_ms(),"updatedAt":at(ms).epoch_ms()}).to_string()).unwrap();
    }
    fn lines(&self, relative: &str, records: &[Value]) {
        use std::io::Write;
        let path = self.0.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for record in records {
            writeln!(file, "{record}").unwrap();
        }
    }
    fn main(&self, record: Value) {
        self.lines(".claude/projects/p/main.jsonl", &[record]);
    }
    fn agent(&self, id: &str, times: &[i64]) {
        let records: Vec<_> = times
            .iter()
            .map(|ms| json!({"type":"assistant","sessionId":"main","agentId":id,"timestamp":at(*ms)}))
            .collect();
        self.lines(&agent_file(id), &records);
    }
    fn session(&self, scanner: &mut Scanner, now: i64) -> Session {
        self.probed(scanner, now, &FixtureProcessProbe)
    }
    fn probed(&self, scanner: &mut Scanner, now: i64, probe: &dyn ProcessProbe) -> Session {
        let options = Options {
            state_dir: self.0.path().join(".multi-link"),
            now: at(now),
            since: None,
            repo_mode: RepoMode::Fixture,
            probe,
        };
        scanner
            .sessions(self.root(), &options)
            .unwrap()
            .report
            .sessions
            .into_iter()
            .find(|s| s.id == "main")
            .unwrap()
    }
    fn root(&self) -> &Path {
        self.0.path()
    }
}
fn agent_file(id: &str) -> String {
    format!(".claude/projects/p/main/subagents/agent-{id}.jsonl")
}
fn running(session: &Session) -> Option<(usize, i64)> {
    session
        .subagents_running
        .as_ref()
        .map(|r| (r.count, r.since.epoch_ms() - base()))
}
fn result(id: &str, status: &str, ms: i64) -> Value {
    json!({"type":"user","sessionId":"main","timestamp":at(ms),"toolUseResult":{"agentId":id,"status":status}})
}
fn notified(id: &str, status: &str, ms: i64) -> Value {
    json!({"type":"queue-operation","operation":"enqueue","sessionId":"main","timestamp":at(ms),
        "content":format!("<task-notification>\n<task-id>{id}</task-id>\n<status>{status}</status>\n</task-notification>")})
}

#[test]
fn foreground_and_background_subagents_run_until_their_finish_and_again_when_resumed() {
    let home = Home::new("idle");
    let mut scanner = Scanner::default();
    assert_eq!(running(&home.session(&mut scanner, MIN)), None);
    home.agent("fore", &[MIN, 2 * MIN]);
    home.main(result("back", "async_launched", 2 * MIN));
    home.agent("back", &[2 * MIN, 3 * MIN]);
    assert_eq!(
        running(&home.session(&mut scanner, 3 * MIN)),
        Some((2, MIN))
    );
    home.main(result("fore", "completed", 4 * MIN));
    assert_eq!(
        running(&home.session(&mut scanner, 4 * MIN)),
        Some((1, 2 * MIN))
    );
    for (i, status) in ["completed", "failed", "killed", "stopped"]
        .iter()
        .enumerate()
    {
        let start = (5 + 2 * i as i64) * MIN;
        home.main(notified("back", status, start));
        assert_eq!(
            running(&home.session(&mut scanner, start)),
            None,
            "{status}"
        );
        // A resumed subagent writes to the same file well after its last finish record.
        home.agent("back", &[start + MIN + 1]);
        assert_eq!(
            running(&home.session(&mut scanner, start + MIN + 1)),
            Some((1, 2 * MIN)),
            "{status}"
        );
    }
    // A shell command's notification names no subagent file.
    home.main(notified("bshell", "completed", 20 * MIN));
    assert_eq!(
        running(&home.session(&mut scanner, 20 * MIN)),
        Some((1, 2 * MIN))
    );
}

#[test]
fn nested_subagents_count_under_the_session_and_finish_from_either_file() {
    let home = Home::new("idle");
    let mut scanner = Scanner::default();
    home.agent("outer", &[MIN]);
    home.agent("inner", &[2 * MIN]);
    assert_eq!(
        running(&home.session(&mut scanner, 2 * MIN)),
        Some((2, MIN))
    );
    home.lines(
        &agent_file("outer"),
        &[result("inner", "completed", 3 * MIN)],
    );
    assert_eq!(
        running(&home.session(&mut scanner, 3 * MIN)),
        Some((1, MIN))
    );
}

#[test]
fn silence_limit_is_inclusive_and_a_finished_process_has_no_running_subagents() {
    let home = Home::new("idle");
    let mut scanner = Scanner::default();
    home.agent("a", &[0]);
    assert_eq!(running(&home.session(&mut scanner, 60 * MIN)), Some((1, 0)));
    let quiet = home.session(&mut scanner, 60 * MIN + 1);
    assert_eq!((running(&quiet), quiet.status), (None, Status::Idle));
    for (live, expected) in [
        (Liveness::Alive, Some((1, 0))),
        (Liveness::Gone, None),
        // As for "done": a failed check is not evidence of an exit.
        (Liveness::Unavailable, Some((1, 0))),
    ] {
        let probe = FakeProcessProbe {
            results: [((7, "start".to_owned()), live)].into(),
        };
        let session = home.probed(&mut scanner, MIN, &probe);
        assert_eq!(running(&session), expected, "{live:?}");
        if live == Liveness::Gone {
            assert_eq!(session.status, Status::Ended);
        }
    }
    // Without a record there is no process to run them.
    fs::remove_file(home.root().join(".claude/sessions/7.json")).unwrap();
    assert_eq!(running(&home.session(&mut scanner, MIN)), None);
}

#[test]
fn inherited_fork_records_neither_run_nor_finish_a_subagent() {
    let home = Home::new("idle");
    let mut scanner = Scanner::default();
    let foreign = |mut record: Value| {
        record["sessionId"] = json!("earlier");
        record
    };
    home.lines(
        &agent_file("copied"),
        &[json!({"type":"assistant","sessionId":"earlier","timestamp":at(MIN)})],
    );
    assert_eq!(running(&home.session(&mut scanner, 2 * MIN)), None);
    home.lines(
        &agent_file("fork"),
        &[json!({"type":"assistant","sessionId":"earlier","timestamp":at(0)})],
    );
    home.agent("fork", &[2 * MIN]);
    home.main(foreign(result("fork", "completed", 3 * MIN)));
    home.main(foreign(notified("fork", "completed", 3 * MIN)));
    assert_eq!(
        running(&home.session(&mut scanner, 3 * MIN)),
        Some((1, 2 * MIN))
    );
}

#[test]
fn only_done_and_idle_become_working_and_evidence_stays() {
    for (record, own, raised) in [
        ("idle", Status::YourTurn, Status::Working),
        ("busy", Status::Working, Status::Working),
        ("waiting", Status::NeedsYou, Status::NeedsYou),
        ("other", Status::Unknown, Status::Unknown),
    ] {
        let home = Home::new(record);
        let mut scanner = Scanner::default();
        let before = home.session(&mut scanner, 3 * MIN);
        assert_eq!(before.status, own, "{record}");
        home.agent("a", &[2 * MIN]);
        home.agent("b", &[MIN]);
        let after = home.session(&mut scanner, 3 * MIN);
        assert_eq!(running(&after), Some((2, MIN)), "{record}");
        assert_eq!(after.status, raised, "{record}");
        assert_eq!(
            (after.state, after.state_evidence, after.state_since),
            (before.state, before.state_evidence, before.state_since)
        );
        if record == "idle" {
            assert_eq!(
                (after.state, after.state_evidence),
                (State::Idle, StateEvidence::SessionRecord)
            );
            assert_eq!(after.status_since, Some(at(MIN)));
        }
        if record == "waiting" {
            assert_eq!(after.status_since, before.status_since);
        }
    }
    // Already past the idle limit: still working while they run.
    let home = Home::new("idle");
    home.agent("a", &[30 * MIN]);
    let session = home.session(&mut Scanner::default(), 31 * MIN);
    assert_eq!(
        (session.status, session.status_since),
        (Status::Working, Some(at(30 * MIN)))
    );
    // A session already working keeps its own clock, not the subagent's start.
    let home = Home::new("busy");
    home.agent("a", &[10 * MIN]);
    home.main(json!({"type":"assistant","sessionId":"main","timestamp":at(20 * MIN)}));
    let session = home.session(&mut Scanner::default(), 21 * MIN);
    assert_eq!(session.status_since, Some(at(20 * MIN)));
}

#[test]
fn a_raised_session_is_a_live_card_with_its_subagent_clock() {
    let home = Home::new("idle");
    home.agent("a", &[2 * MIN]);
    let options = Options {
        state_dir: home.root().join(".multi-link"),
        now: at(3 * MIN),
        since: None,
        repo_mode: RepoMode::Fixture,
        probe: &FixtureProcessProbe,
    };
    let live = Scanner::default().live(home.root(), &options).unwrap();
    assert_eq!(live.idle.count, 0);
    assert_eq!(live.groups[0].head.status, Status::Working);
    assert_eq!(live.groups[0].head.since, Some(at(2 * MIN)));
}

#[test]
fn subagents_of_an_earlier_process_do_not_run_after_a_resume() {
    let home = Home::new("idle");
    home.agent("a1", &[MIN]);
    let mut scanner = Scanner::default();
    assert_eq!(
        running(&home.session(&mut scanner, 2 * MIN)),
        Some((1, MIN))
    );
    // The session is reopened at minute 10 in a new process.
    home.record_from("idle", 10 * MIN, 10 * MIN);
    let session = home.session(&mut scanner, 11 * MIN);
    assert_eq!(running(&session), None);
    assert_eq!(session.status, Status::YourTurn);
}

#[test]
fn a_session_stays_done_for_fifteen_minutes_after_its_last_subagent() {
    let home = Home::new("idle");
    home.agent("a1", &[MIN, 30 * MIN]);
    home.main(result("a1", "completed", 30 * MIN));
    let mut scanner = Scanner::default();
    for (now, status) in [
        (31 * MIN, Status::YourTurn),
        (45 * MIN, Status::YourTurn),
        (45 * MIN + 1, Status::Idle),
    ] {
        let session = home.session(&mut scanner, now);
        assert_eq!(session.status, status, "{now}");
        // The minutes it shows stay its own.
        assert_eq!(session.status_since, Some(at(0)));
    }
}

#[test]
fn a_recorded_restart_runs_at_once_and_an_inline_answer_ends_it() {
    let home = Home::new("idle");
    home.agent("a1", &[MIN]);
    home.main(result("a1", "completed", 2 * MIN));
    let second = MIN / 60;
    let restart = |ms: i64, extra: Value| {
        let mut result = json!({"success":true,"resumedAgentId":"a1","pin":{"id":"a1"}});
        if !extra.is_null() {
            result["inlineHandback"] = extra;
        }
        json!({"type":"user","sessionId":"main","timestamp":at(ms),"toolUseResult":result})
    };
    home.main(restart(2 * MIN + 20 * second, Value::Null));
    home.agent("a1", &[2 * MIN + 30 * second]);
    let mut scanner = Scanner::default();
    let session = home.session(&mut scanner, 9 * MIN);
    assert_eq!(running(&session), Some((1, 2 * MIN + 20 * second)));
    assert_eq!(session.status, Status::Working);
    home.main(restart(10 * MIN, json!({"content":"x"})));
    assert_eq!(running(&home.session(&mut scanner, 10 * MIN)), None);
}

#[test]
fn later_main_records_do_not_turn_an_idle_session_green_again() {
    let home = Home::new("idle");
    home.agent("a1", &[MIN]);
    home.main(result("a1", "completed", MIN));
    let mut scanner = Scanner::default();
    assert_eq!(home.session(&mut scanner, 19 * MIN).status, Status::Idle);
    home.main(json!({"type":"system","subtype":"away_summary","sessionId":"main","timestamp":at(20 * MIN)}));
    assert_eq!(home.session(&mut scanner, 21 * MIN).status, Status::Idle);
}

/// K15 of Step 29.11k: a finished turn with a background command still goes on by itself.
fn background(task: &str, ms: i64) -> Value {
    json!({"type":"user","sessionId":"main","timestamp":at(ms),"toolUseResult":{"stdout":"","backgroundTaskId":task},
        "message":{"content":[{"type":"tool_result","tool_use_id":task,"content":"started"}]}})
}

#[test]
fn a_background_command_keeps_its_session_working_until_it_ends() {
    let home = Home::new("idle");
    home.main(background("one", MIN));
    home.main(background("two", 3 * MIN));
    let mut scanner = Scanner::default();
    let seen = |scanner: &mut Scanner, now| {
        let session = home.session(scanner, now);
        assert_eq!(session.state, State::Idle, "legacy state does not change");
        (session.status, session.background_since)
    };
    assert_eq!(
        seen(&mut scanner, 5 * MIN),
        (Status::Working, Some(at(MIN)))
    );
    home.main(notified("one", "completed", 6 * MIN));
    assert_eq!(
        seen(&mut scanner, 7 * MIN),
        (Status::Working, Some(at(3 * MIN)))
    );
    // Exactly 60 minutes still counts; time alone ends it, without a file change.
    assert_eq!(seen(&mut scanner, 63 * MIN).0, Status::Working);
    assert_eq!(seen(&mut scanner, 63 * MIN + 1), (Status::Idle, None));
    home.main(json!({"type":"user","sessionId":"main","timestamp":at(8 * MIN),
        "toolUseResult":{"message":"Successfully stopped task: two","task_id":"two","task_type":"local_bash","command":"x"},
        "message":{"content":[{"type":"tool_result","tool_use_id":"stop","content":"stopped"}]}}));
    assert_eq!(seen(&mut scanner, 9 * MIN), (Status::YourTurn, None));
}

#[test]
fn only_a_live_sessions_own_background_command_counts() {
    let home = Home::new("busy");
    home.main(background("one", MIN));
    let mut scanner = Scanner::default();
    let busy = home.session(&mut scanner, 2 * MIN);
    assert_eq!(
        (busy.status, busy.background_since),
        (Status::Working, None)
    );
    // Started before this process: it went down with the previous one.
    home.record_from("idle", 2 * MIN, 2 * MIN);
    assert_eq!(home.session(&mut scanner, 3 * MIN).status, Status::YourTurn);
    home.record("idle", 2 * MIN);
    assert_eq!(home.session(&mut scanner, 3 * MIN).status, Status::Working);
    let mut dead = FakeProcessProbe::default();
    dead.results.insert((7, "start".into()), Liveness::Gone);
    let gone = home.probed(&mut scanner, 3 * MIN, &dead);
    assert_eq!((gone.status, gone.background_since), (Status::Ended, None));
    // A fork's copied history is not its own command.
    let fork = Home::new("idle");
    let mut copied = background("one", MIN);
    copied["sessionId"] = json!("parent");
    fork.main(copied);
    assert_eq!(
        fork.session(&mut Scanner::default(), 2 * MIN).status,
        Status::YourTurn
    );
}

#[test]
fn a_question_and_running_subagents_come_before_a_background_command() {
    let home = Home::new("idle");
    home.main(background("one", MIN));
    home.agent("a", &[2 * MIN]);
    let mut scanner = Scanner::default();
    let session = home.session(&mut scanner, 3 * MIN);
    assert_eq!(session.status, Status::Working);
    assert_eq!(
        (session.status_since, session.background_since),
        (Some(at(2 * MIN)), None)
    );
    home.main(json!({"type":"assistant","sessionId":"main","timestamp":at(3 * MIN),
        "message":{"content":[{"type":"tool_use","id":"w","name":"mcp__ccd_turn__wrap_up","input":{"blocked":true,"ask":"Which?"}}]}}));
    let asked = home.session(&mut scanner, 4 * MIN);
    assert_eq!(
        (asked.status, asked.background_since),
        (Status::NeedsYou, None)
    );
}

#[test]
fn a_read_output_that_says_a_background_command_ended_ends_it() {
    let home = Home::new("idle");
    home.main(background("one", MIN));
    let read = |status: &str, ms: i64| {
        json!({"type":"user","sessionId":"main","timestamp":at(ms),
            "toolUseResult":{"task":{"task_id":"one","status":status}},
            "message":{"content":[{"type":"tool_result","tool_use_id":"read","content":"x"}]}})
    };
    let mut scanner = Scanner::default();
    home.main(read("running", 2 * MIN));
    assert_eq!(home.session(&mut scanner, 3 * MIN).status, Status::Working);
    home.main(read("completed", 4 * MIN));
    assert_eq!(home.session(&mut scanner, 5 * MIN).status, Status::YourTurn);
}
