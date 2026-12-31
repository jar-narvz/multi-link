use std::fs;

use multi_link_core::{
    FakeProcessProbe, FixtureProcessProbe, Liveness, Options, RepoMode, sessions_report,
};
use multi_link_model::{Needs, State, Status, Timestamp};
use serde_json::json;

#[test]
fn blocked_done_session_needs_you_without_changing_legacy_state() {
    let home = tempfile::tempdir().unwrap();
    let projects = home.path().join(".claude/projects/p");
    let records = home.path().join(".claude/sessions");
    fs::create_dir_all(&projects).unwrap();
    fs::create_dir_all(&records).unwrap();
    let transcript = [
        json!({"type":"user","sessionId":"main","cwd":"/synthetic","timestamp":"2026-12-30T10:00:00Z","message":{"content":"Start"}}),
        json!({"type":"assistant","sessionId":"main","cwd":"/synthetic","timestamp":"2026-12-30T10:01:00Z","message":{"content":[{"type":"tool_use","id":"w","name":"mcp__ccd_turn__wrap_up","input":{"blocked":true,"ask":"Which option?"}}]}}),
        json!({"type":"assistant","sessionId":"main","timestamp":"2026-12-30T10:02:00Z","message":{"content":[{"type":"text","text":"Waiting."}]}}),
    ].iter().map(|v| format!("{v}\n")).collect::<String>();
    fs::write(projects.join("main.jsonl"), &transcript).unwrap();
    let now = Timestamp::parse("2026-12-30T11:00:00Z").unwrap();
    let options = Options {
        state_dir: home.path().join("state"),
        now,
        since: None,
        repo_mode: RepoMode::Fixture,
        probe: &FixtureProcessProbe,
    };
    for (record_status, expected) in [
        ("idle", Status::NeedsYou),
        ("busy", Status::Working),
        ("waiting", Status::NeedsYou),
    ] {
        fs::write(records.join("7.json"), json!({"pid":7,"procStart":"start","sessionId":"main","cwd":"/synthetic","status":record_status,
            "statusUpdatedAt":now.epoch_ms(),"startedAt":now.epoch_ms()-3600000,"updatedAt":now.epoch_ms()}).to_string()).unwrap();
        let output = sessions_report(home.path(), &options).unwrap();
        let session = &output.report.sessions[0];
        assert_eq!(session.status, expected, "{record_status}");
        if record_status == "idle" {
            assert_eq!(session.state, State::Idle);
            assert_eq!(session.needs, Some(Needs::Question));
            assert_eq!(session.detail.as_deref(), Some("Which option?"));
            assert_eq!(
                session.status_since,
                Some(Timestamp::parse("2026-12-30T10:02:00Z").unwrap())
            );
            // The live grid picks cards by the shown status: idle state, yellow card.
            assert!(multi_link_core::live::is_card(session));
            // Subagent activity must not replace a question with working.
            let agents = projects.join("main/subagents");
            fs::create_dir_all(&agents).unwrap();
            fs::write(agents.join("agent-a.jsonl"), format!("{}\n", json!({"type":"assistant","sessionId":"main","agentId":"a","timestamp":now,"cwd":"/synthetic"}))).unwrap();
            let with_agent = sessions_report(home.path(), &options).unwrap();
            assert_eq!(with_agent.report.sessions[0].status, Status::NeedsYou);
            assert_eq!(
                with_agent.report.sessions[0]
                    .subagents_running
                    .as_ref()
                    .unwrap()
                    .count,
                1
            );
            let mut dead = FakeProcessProbe::default();
            dead.results.insert((7, "start".into()), Liveness::Gone);
            let ended = sessions_report(
                home.path(),
                &Options {
                    probe: &dead,
                    state_dir: options.state_dir.clone(),
                    now,
                    since: None,
                    repo_mode: RepoMode::Fixture,
                },
            )
            .unwrap();
            assert_eq!(ended.report.sessions[0].status, Status::Ended);
            assert_eq!(ended.report.sessions[0].needs, None);
        }
    }
}
