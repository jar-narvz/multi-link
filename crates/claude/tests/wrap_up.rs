use std::path::Path;

use multi_link_claude::{ParsedFile, Parser};
use serde_json::{Value, json};

fn parsed(records: &[Value], subagent: bool) -> ParsedFile {
    let mut parser = Parser::new(
        Path::new("/synthetic"),
        Path::new("/synthetic/main.jsonl"),
        subagent,
    );
    for record in records {
        parser.feed(format!("{record}\n").as_bytes()).unwrap();
    }
    parser.result()
}
fn call(input: Value) -> Value {
    json!({"type":"assistant","sessionId":"main","timestamp":"2026-12-30T10:01:00Z",
        "message":{"content":[{"type":"tool_use","id":"w","name":"mcp__ccd_turn__wrap_up","input":input}]}})
}
fn question(records: &[Value], subagent: bool) -> Value {
    serde_json::to_value(parsed(records, subagent)).unwrap()["transcript"]["turn_question"].clone()
}

#[test]
fn blocked_wrap_up_is_retained_and_dated_from_turn_end() {
    let records = [
        call(json!({"blocked":true,"ask":"Which option?"})),
        json!({"type":"assistant","sessionId":"main","timestamp":"2026-12-30T10:02:00Z","message":{"content":[{"type":"text","text":"Waiting."}]}}),
    ];
    assert_eq!(
        question(&records, false),
        json!({"ask":"Which option?","ended_at":"2026-12-30T10:02:00.000Z"})
    );
}

#[test]
fn only_last_well_shaped_blocked_call_in_latest_own_turn_counts() {
    let blocked = call(json!({"blocked":true,"ask":"Which option?"}));
    let empty = json!({"ask":null,"ended_at":null});
    for input in [
        json!({"ask":"Optional?"}),
        json!({"blocked":false,"ask":"Optional?"}),
        json!({"blocked":"true","ask":"Wrong type"}),
        json!({"blocked":true,"ask":42}),
        json!({"blocked":true}),
        json!(null),
    ] {
        assert_eq!(question(&[blocked.clone(), call(input)], false), empty);
    }
    for content in [
        json!("Recap. Next?"),
        json!([{"type":"text","text":"Recap?"}]),
    ] {
        let recap = json!({"type":"assistant","sessionId":"main","message":{"content":content}});
        assert_eq!(question(&[recap], false), empty);
    }
    for later in [
        json!({"type":"user","sessionId":"main","message":{"content":"Next"}}),
        json!({"type":"queue-operation","sessionId":"main","operation":"enqueue","content":"<task-notification>done</task-notification>"}),
    ] {
        assert_eq!(question(&[blocked.clone(), later], false), empty);
    }
    let mut inherited = blocked.clone();
    inherited["sessionId"] = json!("parent");
    assert_eq!(question(&[inherited], false), empty);
    assert_eq!(question(std::slice::from_ref(&blocked), true), empty);
    let mut two_calls = blocked.clone();
    two_calls["message"]["content"]
        .as_array_mut()
        .unwrap()
        .push(call(json!({"blocked":false,"ask":"Optional?"}))["message"]["content"][0].clone());
    assert_eq!(question(&[two_calls], false), empty);
    let result = json!({"type":"user","sessionId":"main","timestamp":"2026-12-30T10:02:00Z","message":{"content":[{"type":"tool_result","tool_use_id":"w","content":"ok"}]}});
    assert_eq!(
        question(&[blocked, result], false),
        json!({"ask":"Which option?","ended_at":"2026-12-30T10:02:00.000Z"})
    );
}

/// K12: an echo or meta record alone is no answer; the assistant going on after it is.
#[test]
fn only_a_real_turn_answers_the_question() {
    let blocked = call(json!({"blocked":true,"ask":"Which option?"}));
    let on = json!({"type":"assistant","sessionId":"main","timestamp":"2026-12-30T10:09:00Z","message":{"content":[{"type":"text","text":"On it."}]}});
    for quiet in [
        json!({"type":"user","sessionId":"main","message":{"content":"<command-name>/model</command-name>"}}),
        json!({"type":"user","sessionId":"main","message":{"content":"<local-command-stdout>Set model</local-command-stdout>"}}),
        json!({"type":"user","sessionId":"main","isMeta":true,"message":{"content":"Caveat"}}),
    ] {
        let kept = question(&[blocked.clone(), quiet.clone()], false);
        assert_eq!(kept["ask"], "Which option?", "{quiet}");
        let answered = question(&[blocked.clone(), quiet, on.clone()], false);
        assert_eq!(answered["ask"], json!(null));
    }
    // The turn's own closing text is no answer.
    assert_eq!(question(&[blocked, on], false)["ask"], "Which option?");
}

#[test]
fn old_parsed_cache_without_question_fact_cannot_deserialize() {
    let mut old = serde_json::to_value(parsed(&[], false)).unwrap();
    old["transcript"]
        .as_object_mut()
        .unwrap()
        .remove("turn_question");
    assert!(serde_json::from_value::<ParsedFile>(old).is_err());
}
