use multi_link_codex::{Rollout, parse_file};
use multi_link_model::Timestamp;
use serde_json::{Value, json};
use std::{fs, path::Path};
fn parse(events: Vec<Value>) -> Rollout {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("rollout-synthetic.jsonl");
    let header = json!({"type":"session_meta","timestamp":"2026-11-03T06:00:00Z","payload":{"id":"synthetic","cwd":"/synthetic","timestamp":"2026-11-03T06:00:00Z"}});
    fs::write(
        &path,
        std::iter::once(header)
            .chain(events)
            .map(|v| format!("{v}\n"))
            .collect::<String>(),
    )
    .unwrap();
    parse_file(temp.path(), Path::new(&path), &mut Vec::new())
        .unwrap()
        .unwrap()
}
fn event(kind: &str, id: &str, second: u8) -> Value {
    json!({"type":"event_msg","timestamp":format!("2026-11-03T06:00:{second:02}Z"),"payload":{"type":kind,"turn_id":id,"message":"Synthetic prompt"}})
}
fn t(second: u8) -> Timestamp {
    Timestamp::parse(&format!("2026-11-03T06:00:{second:02}Z")).unwrap()
}
#[test]
fn all_import_even_with_records_outside_turns_has_no_activity_prompt_or_completion() {
    let rollout = parse(vec![
        event("thread_settings_applied", "", 1),
        event("task_started", "external-import-a", 2),
        event("user_message", "", 3),
        event("task_complete", "external-import-a", 4),
        event("thread_settings_applied", "", 5),
    ]);
    assert!(rollout.imported);
    assert_eq!(rollout.activity_timestamps, vec![]);
    assert_eq!(rollout.asked, None);
    assert_eq!(rollout.last_asked, None);
    assert_eq!(rollout.last_real_complete, None);
    assert_eq!(rollout.last_activity, t(5));
    assert_eq!(rollout.last_turn_complete(), Some(true));
}
#[test]
fn unmatched_complete_does_not_close_import_and_real_start_interrupts_it() {
    let rollout = parse(vec![
        event("task_started", "external-import-a", 1),
        event("task_complete", "unmatched", 2),
        event("user_message", "", 3),
        event("task_started", "real", 4),
        event("user_message", "", 5),
        event("task_complete", "real", 6),
    ]);
    assert!(!rollout.imported);
    assert_eq!(rollout.activity_timestamps, vec![t(4), t(5), t(6)]);
    assert_eq!(rollout.asked.as_deref(), Some("Synthetic prompt"));
    assert_eq!(rollout.last_real_complete, Some(t(6)));
    assert_eq!(rollout.turns[0].completed_at, None);
}
#[test]
fn mixed_import_closes_inclusively_and_next_import_stays_excluded_through_eof() {
    let rollout = parse(vec![
        event("task_started", "external-import-a", 1),
        event("task_complete", "external-import-a", 2),
        event("user_message", "", 3),
        event("task_started", "real", 4),
        event("task_complete", "real", 5),
        event("task_started", "external-import-b", 6),
        event("user_message", "", 7),
    ]);
    assert!(!rollout.imported);
    assert_eq!(rollout.activity_timestamps, vec![t(3), t(4), t(5)]);
    assert_eq!(rollout.last_real_complete, Some(t(5)));
    assert_eq!(rollout.last_turn_complete(), Some(false));
}
#[test]
fn no_import_or_no_turns_preserve_prompt_and_skip_metadata_activity() {
    for events in [
        vec![event("user_message", "", 1)],
        vec![
            event("task_started", "real", 1),
            event("user_message", "", 2),
            event("task_complete", "real", 3),
        ],
    ] {
        let expected: Vec<_> = (1..=events.len() as u8).map(t).collect();
        let rollout = parse(events);
        assert!(!rollout.imported);
        assert_eq!(rollout.activity_timestamps, expected);
        assert_eq!(rollout.asked.as_deref(), Some("Synthetic prompt"));
    }
}

fn response(role: &str, texts: &[&str]) -> Value {
    json!({"type":"response_item","timestamp":"2026-11-03T06:00:02Z",
        "payload":{"type":"message","role":role,"content":texts.iter().map(|text|
            json!({"type":"input_text","text":text})).collect::<Vec<_>>()}})
}

#[test]
fn response_prompt_fallback_skips_instruction_wrappers_and_uses_first_input_text() {
    let rollout = parse(vec![
        response("user", &["  # AGENTS.md instructions for /synthetic"]),
        response(
            "user",
            &[" <environment_context>synthetic</environment_context>"],
        ),
        response("user", &["  "]),
        response("assistant", &["Synthetic assistant text"]),
        response(
            "user",
            &["\n Build  a synthetic\nwidget. ", "Ignored second block"],
        ),
        response("user", &["Ignored later prompt"]),
    ]);
    assert_eq!(rollout.asked.as_deref(), Some("Build a synthetic widget."));
    assert_eq!(
        parse(vec![response(
            "user",
            &["<wrapper>", "Do not select this block"]
        )])
        .asked,
        None
    );
}

#[test]
fn user_message_has_priority_even_when_later_or_blank() {
    for prompt in ["Synthetic event prompt", ""] {
        let mut message = event("user_message", "", 3);
        message["payload"]["message"] = json!(prompt);
        for records in [
            vec![response("user", &["Synthetic fallback"]), message.clone()],
            vec![message, response("user", &["Synthetic fallback"])],
        ] {
            let rollout = parse(records);
            assert_eq!(rollout.asked.as_deref(), Some(prompt));
            assert_eq!(rollout.last_asked.as_deref(), Some(prompt));
        }
    }
}

#[test]
fn response_prompts_in_imports_stay_excluded() {
    let records = vec![
        event("task_started", "external-import-a", 1),
        response("user", &["Synthetic imported prompt"]),
        event("task_complete", "external-import-a", 3),
    ];
    assert_eq!(parse(records.clone()).asked, None);
    let mut mixed = records;
    mixed.extend([
        event("task_started", "real", 4),
        response("user", &["Synthetic real prompt"]),
    ]);
    assert_eq!(parse(mixed).asked.as_deref(), Some("Synthetic real prompt"));
}

#[test]
fn latest_event_prompt_wins_over_response_fallback_and_imports() {
    let mut first = event("user_message", "", 2);
    first["payload"]["message"] = json!("Synthetic first prompt");
    let mut second = event("user_message", "", 5);
    second["payload"]["message"] = json!("Synthetic\n resumed prompt");
    let rollout = parse(vec![
        event("task_started", "real-a", 1),
        first,
        event("task_complete", "real-a", 3),
        event("task_started", "real-b", 4),
        second,
        event("task_complete", "real-b", 6),
        response("user", &["Synthetic later fallback"]),
        event("task_started", "external-import-a", 7),
        event("user_message", "", 8),
        response("user", &["Synthetic imported fallback"]),
    ]);
    assert_eq!(rollout.asked.as_deref(), Some("Synthetic first prompt"));
    assert_eq!(
        rollout.last_asked.as_deref(),
        Some("Synthetic resumed prompt")
    );
}

#[test]
fn latest_response_fallback_skips_ineligible_and_imported_messages() {
    let rollout = parse(vec![
        response("user", &["Synthetic first fallback"]),
        response(
            "user",
            &["Synthetic\n latest fallback", "Ignored second block"],
        ),
        response("user", &["# AGENTS.md instructions for /synthetic"]),
        response(
            "user",
            &["<environment_context>synthetic</environment_context>"],
        ),
        response("user", &[" "]),
        response("assistant", &["Synthetic assistant text"]),
        event("task_started", "real", 1),
        event("task_complete", "real", 2),
        event("task_started", "external-import-a", 3),
        response("user", &["Synthetic imported fallback"]),
    ]);
    assert_eq!(rollout.asked.as_deref(), Some("Synthetic first fallback"));
    assert_eq!(
        rollout.last_asked.as_deref(),
        Some("Synthetic latest fallback")
    );
}

#[test]
fn real_turn_order_excludes_imports_before_and_between_resumes() {
    let rollout = parse(vec![
        event("task_started", "external-import-a", 1),
        event("task_complete", "external-import-a", 2),
        event("task_started", "first-real", 3),
        event("task_complete", "first-real", 4),
        event("task_started", "external-import-b", 5),
        event("task_started", "second-real", 6),
        event("task_complete", "second-real", 7),
    ]);
    assert_eq!(
        rollout
            .real_turns()
            .map(|turn| (turn.turn_id.as_str(), turn.started_at, turn.completed_at))
            .collect::<Vec<_>>(),
        vec![
            ("first-real", t(3), Some(t(4))),
            ("second-real", t(6), Some(t(7)))
        ]
    );
    // Both readers must expose the same real turn boundaries.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-phase9");
    let discovery = multi_link_codex::discover(&root).unwrap();
    let rollout = discovery
        .rollouts
        .iter()
        .find(|run| run.id.starts_with("96c00004"))
        .unwrap();
    let real: Vec<_> = rollout
        .real_turns()
        .map(|turn| turn.started_at.to_string())
        .collect();
    assert_eq!(
        real,
        ["2026-11-09T03:30:05.000Z", "2026-11-09T03:35:01.000Z"]
    );
    let graph = multi_link_codex::codex_turns(&root.join(&rollout.transcript)).unwrap();
    assert_eq!(
        graph
            .iter()
            .map(|turn| turn.start.to_string())
            .collect::<Vec<_>>(),
        real
    );
}

#[test]
fn matching_abort_closes_only_the_current_turn_and_is_not_completion() {
    let events = vec![
        event("task_started", "one", 1),
        event("turn_aborted", "other", 2),
        event("turn_aborted", "one", 3),
    ];
    let rollout = parse(events.clone());
    assert_eq!(rollout.turns[0].completed_at, None);
    assert_eq!(
        serde_json::to_value(&rollout.turns[0]).unwrap()["aborted_at"],
        json!(t(3))
    );
    assert_eq!(rollout.last_real_complete, None);
    let mut resumed = events;
    resumed.push(event("task_started", "two", 4));
    resumed.push(event("turn_aborted", "one", 5));
    let rollout = parse(resumed);
    assert_eq!(
        rollout.last_activity,
        t(4),
        "an abort of an old turn changes nothing"
    );
    assert_eq!(rollout.last_turn_complete(), Some(false));
    assert_eq!(
        serde_json::to_value(&rollout.turns[1]).unwrap()["aborted_at"],
        Value::Null
    );
}

#[test]
fn h10_skill_preamble_is_skipped_for_event_and_response_prompts() {
    for response_items in [false, true] {
        for real_prompt in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("rollout-synthetic.jsonl");
            let preamble = "  Base directory for this skill: /synthetic/skill";
            let message = |text: &str| {
                if response_items {
                    response("user", &[text])
                } else {
                    json!({"type":"event_msg","timestamp":"2026-11-03T06:00:02Z","payload":{"type":"user_message","message":text}})
                }
            };
            let mut records = vec![
                json!({"type":"session_meta","payload":{"id":"synthetic","cwd":"/synthetic"}}),
                event("task_started", "real", 1),
                message(preamble),
            ];
            if real_prompt {
                records.push(message("Owner question"));
            }
            records.extend([message(preamble), event("task_complete", "real", 3)]);
            fs::write(
                &path,
                records.iter().map(|v| format!("{v}\n")).collect::<String>(),
            )
            .unwrap();
            let rollout = parse_file(temp.path(), &path, &mut Vec::new())
                .unwrap()
                .unwrap();
            let expected = real_prompt.then_some("Owner question");
            assert_eq!(rollout.asked.as_deref(), expected);
            assert_eq!(rollout.last_asked.as_deref(), expected);
            let (_, turns) = multi_link_codex::read_details(&path).unwrap();
            assert_eq!(turns[0].prompt.as_deref(), expected);
        }
    }
}
