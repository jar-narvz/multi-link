//! Step 29.11f: finish records and own activity of subagents. Synthetic records only.
use std::{fs, path::Path};

use multi_link_claude::{Transcript, scan};
use multi_link_model::Timestamp;
use serde_json::{Value, json};

fn stamp(minute: u32) -> String {
    format!("2026-12-30T10:{minute:02}:00Z")
}

fn at(minute: u32) -> Timestamp {
    Timestamp::parse(&stamp(minute)).unwrap()
}

fn write(root: &Path, relative: &str, records: &[Value]) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = records.iter().map(|r| format!("{r}\n")).collect();
    fs::write(path, text).unwrap();
}

fn parse(main: &[Value], subagent: &[Value]) -> Transcript {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), ".claude/projects/p/main.jsonl", main);
    write(
        root.path(),
        ".claude/projects/p/main/subagents/agent-a1.jsonl",
        subagent,
    );
    scan(root.path()).unwrap().transcripts.remove(0)
}

fn note(id: &str, status: &str) -> String {
    format!(
        "<task-notification>\n<task-id>{id}</task-id>\n<tool-use-id>t</tool-use-id>\n<output-file>/x</output-file>\n<status>{status}</status>\n<summary>Synthetic</summary>\n</task-notification>"
    )
}

#[test]
fn every_observed_finish_form_is_kept_with_its_latest_time() {
    let forms = [
        json!({"type":"user","sessionId":"main","toolUseResult":{"agentId":"a1","status":"completed"}}),
        json!({"type":"user","sessionId":"main","toolUseResult":{"agentId":"a1","status":"failed"}}),
        json!({"type":"queue-operation","operation":"enqueue","sessionId":"main","content":note("a1","completed")}),
        json!({"type":"queue-operation","operation":"enqueue","sessionId":"main","content":note("a1","killed")}),
        json!({"type":"user","sessionId":"main","origin":{"kind":"task-notification"},"message":{"content":note("a1","stopped")}}),
        json!({"type":"user","sessionId":"main","origin":{"kind":"task-notification"},"message":{"content":[{"type":"text","text":format!("Synthetic lead-in\n{}", note("a1","failed"))}]}}),
        // A resumed subagent that answers in the resuming call names itself in `pin`.
        json!({"type":"user","sessionId":"main","toolUseResult":{"success":true,"inlineHandback":{"content":"x"},"pin":{"id":"a1"}}}),
    ];
    for form in forms {
        let records: Vec<_> = [5, 9, 7]
            .into_iter()
            .map(|minute| {
                let mut record = form.clone();
                record["timestamp"] = json!(stamp(minute));
                record
            })
            .collect();
        let parsed = parse(&records, &[]);
        assert_eq!(parsed.finished_subagents.get("a1"), Some(&at(9)), "{form}");
        // Nested: the subagent that launched another one holds the same records.
        let parsed = parse(&[], &records);
        assert_eq!(parsed.finished_subagents.get("a1"), Some(&at(9)), "{form}");
    }
}

#[test]
fn launches_typed_text_tool_output_events_and_inherited_records_are_not_finishes() {
    let text = note("a1", "completed");
    for (name, record) in [
        (
            "launch",
            json!({"type":"user","sessionId":"main","toolUseResult":{"agentId":"a1","status":"async_launched"}}),
        ),
        (
            "no status",
            json!({"type":"user","sessionId":"main","toolUseResult":{"agentId":"a1"}}),
        ),
        (
            "resumed",
            json!({"type":"user","sessionId":"main","toolUseResult":{"success":true,"resumedAgentId":"a1","pin":{"id":"a1"}}}),
        ),
        (
            "typed",
            json!({"type":"user","sessionId":"main","message":{"content":text}}),
        ),
        (
            "typed by a person",
            json!({"type":"user","sessionId":"main","origin":{"kind":"human"},"message":{"content":text}}),
        ),
        (
            "tool output",
            json!({"type":"user","sessionId":"main","toolUseResult":{"stdout":text},"message":{"content":[{"type":"tool_result","tool_use_id":"t","content":text}]}}),
        ),
        (
            "notified tool output",
            json!({"type":"user","sessionId":"main","origin":{"kind":"task-notification"},"message":{"content":[{"type":"tool_result","tool_use_id":"t","content":text}]}}),
        ),
        (
            "assistant",
            json!({"type":"assistant","sessionId":"main","message":{"content":[{"type":"text","text":text}]}}),
        ),
        (
            "queued prompt",
            json!({"type":"queue-operation","operation":"enqueue","sessionId":"main","content":format!("why did I get {text}")}),
        ),
        (
            "event",
            json!({"type":"queue-operation","operation":"enqueue","sessionId":"main","content":"<task-notification>\n<task-id>a1</task-id>\n<summary>s</summary>\n<event><status>completed</status></event>\n</task-notification>"}),
        ),
        (
            "cut",
            json!({"type":"queue-operation","operation":"enqueue","sessionId":"main","content":"<task-notification><task-id>a1"}),
        ),
        (
            "taken off the queue later",
            json!({"type":"queue-operation","operation":"remove","sessionId":"main","content":note("a1", "completed")}),
        ),
        (
            "inherited",
            json!({"type":"user","sessionId":"other","toolUseResult":{"agentId":"a1","status":"completed"}}),
        ),
        (
            "inherited note",
            json!({"type":"queue-operation","operation":"enqueue","sessionId":"other","content":text}),
        ),
    ] {
        let mut record = record;
        record["timestamp"] = json!(stamp(5));
        assert!(
            parse(&[record.clone()], &[]).finished_subagents.is_empty(),
            "{name}"
        );
        assert!(
            parse(&[], &[record]).finished_subagents.is_empty(),
            "{name} in a subagent"
        );
    }
    let untimed = json!({"type":"user","sessionId":"main","toolUseResult":{"agentId":"a1","status":"completed"}});
    assert!(parse(&[untimed], &[]).finished_subagents.is_empty());
}

#[test]
fn subagent_file_keeps_only_its_own_first_and_last_activity() {
    let record = |session: &str, minute| json!({"type":"assistant","sessionId":session,"timestamp":stamp(minute)});
    let parsed = parse(
        &[record("main", 1)],
        &[
            record("other", 2),
            record("main", 6),
            record("main", 4),
            record("other", 30),
        ],
    );
    let file = &parsed.subagent_files[0];
    assert_eq!(
        (file.first_activity, file.last_activity),
        (Some(at(4)), Some(at(6)))
    );
    let parsed = parse(&[record("main", 1)], &[record("other", 2)]);
    let file = &parsed.subagent_files[0];
    assert_eq!((file.first_activity, file.last_activity), (None, None));
}

#[test]
fn a_subagent_starts_at_its_first_message_not_at_copied_context() {
    let record = |kind: &str, minute| json!({"type":kind,"sessionId":"main","agentId":"a1","timestamp":stamp(minute)});
    let parsed = parse(
        &[record("user", 1)],
        &[
            record("attachment", 2),
            record("attachment", 3),
            record("user", 20),
            record("assistant", 21),
        ],
    );
    let file = &parsed.subagent_files[0];
    assert_eq!(
        (file.first_activity, file.last_activity),
        (Some(at(20)), Some(at(21)))
    );
}

#[test]
fn an_interrupted_subagent_is_finished_by_its_own_file() {
    let own = |minute, text: &str| json!({"type":"user","sessionId":"main","agentId":"a1","timestamp":stamp(minute),"message":{"content":[{"type":"text","text":text}]}});
    let main = json!({"type":"user","sessionId":"main","timestamp":stamp(1)});
    let parsed = parse(
        std::slice::from_ref(&main),
        &[
            own(2, "Synthetic task"),
            own(3, "[Request interrupted by user]"),
        ],
    );
    assert_eq!(parsed.finished_subagents.get("a1"), Some(&at(3)));
    // Mentioning the words is not an interrupt.
    let parsed = parse(&[main], &[own(2, "Explain [Request interrupted by user]")]);
    assert!(parsed.finished_subagents.is_empty());
}
