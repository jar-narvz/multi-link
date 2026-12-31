use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use multi_link_core::{FixtureProcessProbe, Options, RepoMode, links_report};
use multi_link_model::{
    Candidate, InvocationForm, Link, LinkEvidence, LinksReport, Match, Timestamp,
};
use serde_json::{Value, json};

const A: &str = "00000000-0000-4000-8000-000000000001";
const B: &str = "00000000-0000-4000-8000-000000000002";
const C: &str = "00000000-0000-4000-8000-000000000003";
const RECENT: &str = "2026-10-29T23:00:00Z";
const OLD: &str = "2026-10-29T20:00:00Z";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}
fn expected(name: &str) -> LinksReport {
    serde_json::from_slice(&fs::read(fixtures().join("expected").join(name)).unwrap()).unwrap()
}
fn options(since: Option<Duration>) -> Options<'static> {
    Options {
        state_dir: PathBuf::new(),
        now: Timestamp::parse("2026-10-29T23:15:00Z").unwrap(),
        since,
        repo_mode: RepoMode::Fixture,
        probe: &FixtureProcessProbe,
    }
}
fn report(root: &Path) -> LinksReport {
    links_report(root, &options(None)).unwrap().report
}
fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let path = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &path);
        } else {
            fs::copy(entry.path(), path).unwrap();
        }
    }
}
fn hide_session_lines(value: &mut Value) {
    match value {
        Value::String(text) => {
            *text = text
                .split('\n')
                .map(|line| {
                    if line.trim().starts_with("session id: ") {
                        "<stdout>"
                    } else {
                        line
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        Value::Array(values) => values.iter_mut().for_each(hide_session_lines),
        Value::Object(values) => values.values_mut().for_each(hide_session_lines),
        _ => {}
    }
}
fn hide_ambiguous_results(directory: &Path) {
    for entry in fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            hide_ambiguous_results(&entry.path());
        } else if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with("11bf1b58-") || name.starts_with("f4d83303-"))
        {
            let text = fs::read_to_string(entry.path()).unwrap();
            let mut result = String::new();
            for line in text.lines() {
                let mut value: Value = serde_json::from_str(line).unwrap();
                hide_session_lines(&mut value);
                result.push_str(&value.to_string());
                result.push('\n');
            }
            fs::write(entry.path(), result).unwrap();
        }
    }
}

#[test]
fn fixture_report_equals_answer_key() {
    assert_eq!(report(&fixtures().join("sessions")), expected("links.json"));
}

#[test]
fn ambiguous_variant_equals_answer_key() {
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join("sessions"), temp.path());
    hide_ambiguous_results(&temp.path().join(".claude/projects"));
    assert_eq!(report(temp.path()), expected("links-amb-hidden.json"));
}

#[test]
fn missing_background_output_falls_back_to_heuristic() {
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join("sessions"), temp.path());
    fs::remove_file(temp.path().join("task-output/be01y5dv6.output")).unwrap();
    let mut expected = expected("links.json");
    let link = expected
        .links
        .iter_mut()
        .find(|link| link.parent.starts_with("07c80c2e"))
        .unwrap();
    link.r#match = Match::Heuristic;
    link.evidence = None;
    link.candidates = vec![Candidate {
        id: "01a189e3-f419-79a1-b801-38f3fecd7480".into(),
        gap_ms: 474,
    }];
    assert_eq!(report(temp.path()), expected);
}

fn call(root: &Path, parent: &str, at: &str, command: &str, result: &str) {
    let records = [
        json!({"type":"assistant", "sessionId":parent, "cwd":"/repo", "timestamp":at,
            "message":{"content":[{"type":"tool_use", "name":"Bash", "id":parent,
                "input":{"command":command}}]}}),
        json!({"type":"user", "sessionId":parent, "cwd":"/repo", "timestamp":at,
            "message":{"content":[{"type":"tool_result", "tool_use_id":parent, "content":result}]}}),
    ];
    write(
        root,
        &format!(".claude/projects/project/{parent}.jsonl"),
        &records
            .iter()
            .map(|value| format!("{value}\n"))
            .collect::<String>(),
    );
}
fn child(root: &Path, id: &str, at: &str, cwd: &str) {
    let record = json!({"type":"session_meta", "timestamp":at,
        "payload":{"id":id, "cwd":cwd, "timestamp":at}});
    write(
        root,
        &format!(".codex/sessions/rollout-{id}.jsonl"),
        &format!("{record}\n"),
    );
}
fn link(
    parent: &str,
    at: &str,
    form: InvocationForm,
    child: Option<&str>,
    evidence: Option<LinkEvidence>,
    candidates: Vec<Candidate>,
) -> Link {
    Link {
        step: None,
        parent: parent.into(),
        invocation: parent.into(),
        subagent: None,
        inherited: false,
        form,
        background: false,
        at: Timestamp::parse(at).unwrap(),
        checkout: "/repo".into(),
        launch_dir: None,
        r#match: if evidence == Some(LinkEvidence::NearestRun)
            || evidence == Some(LinkEvidence::ResumeTurn)
        {
            Match::Heuristic
        } else if evidence.is_some() {
            Match::Exact
        } else {
            match candidates.len() {
                0 => Match::Unlinked,
                1 => Match::Heuristic,
                _ => Match::Ambiguous,
            }
        },
        child: child.map(str::to_owned),
        evidence,
        candidates,
    }
}
fn candidate(id: &str, gap_ms: i64) -> Candidate {
    Candidate {
        id: id.into(),
        gap_ms,
    }
}

#[test]
fn moved_launch_directory_disables_heuristic_but_preserves_exact() {
    for command in [
        "cd x && codex exec x",
        "codex exec -C x x",
        "codex exec --cd x x",
    ] {
        let temp = tempfile::tempdir().unwrap();
        call(temp.path(), "parent", RECENT, command, "");
        child(temp.path(), A, RECENT, "/repo");
        assert_eq!(
            report(temp.path()),
            LinksReport {
                links: vec![link(
                    "parent",
                    RECENT,
                    InvocationForm::Exec,
                    None,
                    None,
                    vec![]
                )],
                unparented: vec![A.into()],
            }
        );
        call(
            temp.path(),
            "parent",
            RECENT,
            command,
            &format!("session id: {A}"),
        );
        assert_eq!(
            report(temp.path()),
            LinksReport {
                links: vec![link(
                    "parent",
                    RECENT,
                    InvocationForm::Exec,
                    Some(A),
                    Some(LinkEvidence::Stdout),
                    vec![]
                )],
                unparented: vec![],
            }
        );
    }
}

#[test]
fn resume_does_not_claim_child_from_earlier_exec() {
    let temp = tempfile::tempdir().unwrap();
    call(temp.path(), "exec", RECENT, "codex exec x", "");
    call(
        temp.path(),
        "resume",
        "2026-10-29T23:01:00Z",
        &format!("codex resume {A}"),
        "",
    );
    child(temp.path(), A, "2026-10-29T23:00:01Z", "/repo");
    assert_eq!(
        report(temp.path()),
        LinksReport {
            links: vec![
                link(
                    "exec",
                    RECENT,
                    InvocationForm::Exec,
                    Some(A),
                    None,
                    vec![candidate(A, 1000)]
                ),
                link(
                    "resume",
                    "2026-10-29T23:01:00Z",
                    InvocationForm::Resume,
                    Some(A),
                    Some(LinkEvidence::ResumeArg),
                    vec![]
                ),
            ],
            unparented: vec![],
        }
    );
}

#[test]
fn heuristic_window_is_inclusive_and_checkout_is_an_exact_string() {
    let temp = tempfile::tempdir().unwrap();
    call(temp.path(), "parent", RECENT, "codex exec x", "");
    for (id, at, cwd) in [
        (A, RECENT, "/repo"),
        (B, "2026-10-29T23:01:00Z", "/repo"),
        (C, "2026-10-29T23:00:00Z", "/repo/"),
        ("before", "2026-10-29T22:59:59.999Z", "/repo"),
        ("after", "2026-10-29T23:01:00.001Z", "/repo"),
    ] {
        child(temp.path(), id, at, cwd);
    }
    assert_eq!(
        report(temp.path()),
        LinksReport {
            links: vec![link(
                "parent",
                RECENT,
                InvocationForm::Exec,
                Some(A),
                Some(LinkEvidence::NearestRun),
                vec![candidate(A, 0), candidate(B, 60_000)]
            )],
            unparented: vec![B.into(), C.into(), "after".into(), "before".into()],
        }
    );
}

#[test]
fn since_lists_links_when_either_endpoint_is_visible_and_only_visible_unparented() {
    for (parent_at, child_at) in [(OLD, RECENT), (RECENT, OLD)] {
        let temp = tempfile::tempdir().unwrap();
        call(
            temp.path(),
            "parent",
            parent_at,
            "codex exec x",
            &format!("session id: {A}"),
        );
        child(temp.path(), A, child_at, "/repo");
        child(temp.path(), B, OLD, "/repo");
        child(temp.path(), C, RECENT, "/repo");
        assert_eq!(
            links_report(temp.path(), &options(Some(Duration::from_secs(3600))))
                .unwrap()
                .report,
            LinksReport {
                links: vec![link(
                    "parent",
                    parent_at,
                    InvocationForm::Exec,
                    Some(A),
                    Some(LinkEvidence::Stdout),
                    vec![]
                )],
                unparented: vec![C.into()],
            }
        );
    }
}

#[test]
fn old_exact_link_excludes_child_from_recent_heuristic_even_when_hidden() {
    let temp = tempfile::tempdir().unwrap();
    call(
        temp.path(),
        "old",
        OLD,
        "codex exec x",
        &format!("session id: {A}"),
    );
    call(temp.path(), "recent", RECENT, "codex exec x", "");
    // A recent start can have an old last_activity: the output window uses activity,
    // while matching uses the session_meta start. Keep both endpoints of the exact link hidden.
    child(temp.path(), A, RECENT, "/repo");
    let path = temp
        .path()
        .join(format!(".codex/sessions/rollout-{A}.jsonl"));
    let mut text = fs::read_to_string(&path).unwrap();
    text.push_str(&format!(
        "{}\n",
        json!({"type":"event_msg", "timestamp":OLD, "payload":{}})
    ));
    fs::write(path, text).unwrap();
    assert_eq!(
        links_report(temp.path(), &options(Some(Duration::from_secs(3600))))
            .unwrap()
            .report,
        LinksReport {
            links: vec![link(
                "recent",
                RECENT,
                InvocationForm::Exec,
                None,
                None,
                vec![]
            )],
            unparented: vec![]
        }
    );
}

#[test]
fn directory_task_output_falls_back_like_missing_output_in_real_mode() {
    let temp = tempfile::tempdir().unwrap();
    let output_path = temp.path().join("named.output");
    call(
        temp.path(),
        "parent",
        RECENT,
        "codex exec x",
        &format!("Output is being written to: {}", output_path.display()),
    );
    child(temp.path(), A, "2026-10-29T23:00:01Z", "/repo");
    let mut opts = options(None);
    opts.repo_mode = RepoMode::Real;
    let missing = links_report(temp.path(), &opts).unwrap().report;
    fs::create_dir(&output_path).unwrap();
    let directory = links_report(temp.path(), &opts).unwrap().report;
    assert_eq!(directory, missing);
    assert_eq!(
        directory,
        LinksReport {
            links: vec![link(
                "parent",
                RECENT,
                InvocationForm::Exec,
                Some(A),
                None,
                vec![candidate(A, 1000)]
            )],
            unparented: vec![],
        }
    );
}

#[test]
fn exact_evidence_precedence_and_real_task_path() {
    let temp = tempfile::tempdir().unwrap();
    let output_path = temp.path().join("named.output");
    fs::write(&output_path, format!("session id: {C}\n")).unwrap();
    let task = format!("Output is being written to: {}", output_path.display());
    let ready = format!("[codex] Turn ready ({A})\n[codex] Thread ready ({B})\n{task}");
    for (command, result, id, evidence, form) in [
        (
            format!("codex resume {A}"),
            format!("session id: {C}\n{ready}"),
            A,
            LinkEvidence::ResumeArg,
            InvocationForm::Resume,
        ),
        (
            "codex exec x".into(),
            format!("session id: {A}\n{ready}"),
            A,
            LinkEvidence::Stdout,
            InvocationForm::Exec,
        ),
        (
            "codex exec x".into(),
            ready,
            B,
            LinkEvidence::ThreadReady,
            InvocationForm::Exec,
        ),
        (
            "codex exec x".into(),
            task,
            C,
            LinkEvidence::TaskOutput,
            InvocationForm::Exec,
        ),
    ] {
        call(temp.path(), "parent", RECENT, &command, &result);
        let mut opts = options(None);
        opts.repo_mode = RepoMode::Real;
        assert_eq!(
            links_report(temp.path(), &opts).unwrap().report,
            LinksReport {
                links: vec![link(
                    "parent",
                    RECENT,
                    form,
                    Some(id),
                    Some(evidence),
                    vec![]
                )],
                unparented: vec![],
            }
        );
    }
}

#[test]
fn tagged_variant_equals_answer_key() {
    let temp = tempfile::tempdir().unwrap();
    copy_tree(&fixtures().join("sessions"), temp.path());
    let projects = temp.path().join(".claude/projects");
    let path = fs::read_dir(projects)
        .unwrap()
        .flat_map(|project| fs::read_dir(project.unwrap().path()).unwrap())
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bb792d9c-")
        })
        .unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let mut changed = 0;
    let rewritten: String = text.lines().map(|line| {
        let mut value: Value = serde_json::from_str(line).unwrap();
        if value["type"] == "assistant" {
            for block in value["message"]["content"].as_array_mut().unwrap() {
                if block["type"] == "tool_use" && block["id"] == "toolu_01EGmZWsd8PbTTNmjK67yApw" {
                    assert_eq!(block["input"]["command"], json!(r#"codex exec -s workspace-write --skip-git-repo-check "CASE-exec: <prompt>" | tail -n 1"#));
                    block["input"]["command"] = json!(r#"codex exec -s workspace-write --skip-git-repo-check "Read AGENTS.md, then do Step 1.2 in PLAN.md. CASE-exec: <prompt>" | tail -n 1"#);
                    changed += 1;
                }
            }
        }
        format!("{value}\n")
    }).collect();
    assert_eq!(changed, 1);
    fs::write(path, rewritten).unwrap();
    assert_eq!(report(temp.path()), expected("links-tagged.json"));
}

#[test]
fn tags_are_preserved_for_every_match_kind() {
    for (children, result, match_kind) in [
        (vec![], String::new(), Match::Unlinked),
        (vec![A], String::new(), Match::Heuristic),
        (vec![A, B], String::new(), Match::Ambiguous),
        (vec![A], format!("session id: {A}"), Match::Exact),
    ] {
        let temp = tempfile::tempdir().unwrap();
        call(
            temp.path(),
            "parent",
            RECENT,
            "codex exec 'Step 2.3'",
            &result,
        );
        for id in children {
            child(temp.path(), id, RECENT, "/repo");
        }
        let actual = report(temp.path());
        assert_eq!(actual.links[0].r#match, match_kind);
        assert_eq!(actual.links[0].step.as_deref(), Some("2.3"));
    }
}

fn hook_handoffs(root: &Path, parent: &str, children: &[Option<&str>]) {
    let records: String = children
        .iter()
        .map(|child| {
            format!(
                "{}\n",
                json!({
                    "v":1, "kind":"handoff", "at":RECENT, "session_id":parent,
                    "agent_id":null, "event":"PostToolUse", "tool_use_id":parent,
                    "cwd":"/repo", "child":child,
                    "child_evidence":child.map(|_| "stdout"), "notification_type":null,
                })
            )
        })
        .collect();
    write(root, &format!(".multi-link/hook/{parent}.jsonl"), &records);
}

#[test]
fn hook_child_conflicts_are_counted_once_per_invocation() {
    for (stdout, children, expected_child, expected_evidence, conflicts) in [
        ("", vec![Some(B), Some(C)], None, None, 1),
        ("", vec![None], None, None, 0),
        (
            "",
            vec![None, Some(B), Some(B)],
            Some(B),
            Some(LinkEvidence::Hook),
            0,
        ),
        (B, vec![Some(B)], Some(B), Some(LinkEvidence::Stdout), 0),
        (B, vec![Some(C)], Some(B), Some(LinkEvidence::Stdout), 1),
        (
            B,
            vec![Some(B), Some(C)],
            Some(B),
            Some(LinkEvidence::Stdout),
            1,
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let result = if stdout.is_empty() {
            String::new()
        } else {
            format!("session id: {stdout}")
        };
        call(temp.path(), A, RECENT, "codex exec 'x'", &result);
        hook_handoffs(temp.path(), A, &children);
        // No rollout is needed: only an observed non-null child supplies exact evidence.
        let output = links_report(temp.path(), &options(None)).unwrap();
        assert_eq!(output.hook_conflicts, conflicts);
        assert_eq!(
            output.report.links,
            vec![link(
                A,
                RECENT,
                InvocationForm::Exec,
                expected_child,
                expected_evidence,
                vec![]
            )]
        );
    }
}

#[test]
fn hook_exact_claims_child_before_heuristics_except_for_resume() {
    for resume in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let command = if resume {
            format!("codex exec resume {B} 'x'")
        } else {
            "codex exec 'x'".into()
        };
        call(temp.path(), A, RECENT, &command, "");
        call(temp.path(), C, RECENT, "codex exec 'x'", "");
        child(temp.path(), B, RECENT, "/repo");
        hook_handoffs(temp.path(), A, &[Some(B)]);
        let output = links_report(temp.path(), &options(None)).unwrap();
        assert_eq!(output.hook_conflicts, 0);
        let first = output.report.links.iter().find(|l| l.parent == A).unwrap();
        assert_eq!(
            first.evidence,
            Some(if resume {
                LinkEvidence::ResumeArg
            } else {
                LinkEvidence::Hook
            })
        );
        let other = output.report.links.iter().find(|l| l.parent == C).unwrap();
        assert_eq!(
            other.r#match,
            if resume {
                Match::Heuristic
            } else {
                Match::Unlinked
            }
        );
        assert_eq!(other.child.as_deref(), resume.then_some(B));
        assert_eq!(
            other.candidates,
            if resume {
                vec![Candidate {
                    id: B.into(),
                    gap_ms: 0,
                }]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn hook_join_requires_both_parent_and_tool_use_id() {
    let temp = tempfile::tempdir().unwrap();
    call(temp.path(), A, RECENT, "codex exec 'x'", "");
    hook_handoffs(temp.path(), C, &[Some(B)]);
    let file = temp.path().join(format!(".multi-link/hook/{C}.jsonl"));
    let mut value: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    value["tool_use_id"] = json!(A);
    fs::write(file, format!("{value}\n")).unwrap();
    hook_handoffs(temp.path(), A, &[Some(B)]);
    let file = temp.path().join(format!(".multi-link/hook/{A}.jsonl"));
    value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    value["tool_use_id"] = json!(C);
    fs::write(file, format!("{value}\n")).unwrap();
    let output = links_report(temp.path(), &options(None)).unwrap();
    assert_eq!(output.hook_conflicts, 0);
    assert_eq!(
        output.report.links,
        vec![link(A, RECENT, InvocationForm::Exec, None, None, vec![])]
    );
}

#[test]
fn heredoc_subshell_handoff_links_by_time_and_keeps_directory_guard() {
    for (prefix, matched) in [("", true), ("cd other && ", false)] {
        let temp = tempfile::tempdir().unwrap();
        call(
            temp.path(),
            "parent",
            RECENT,
            &format!(
                "cat <<'BRIEF' > brief.txt\nSynthetic brief: don't lose the \"sample\".\nBRIEF\n({prefix}nohup codex exec --sandbox workspace-write \"$(cat brief.txt)\" < /dev/null > /dev/null 2>&1 &)"
            ),
            "",
        );
        child(temp.path(), A, RECENT, "/repo");
        assert_eq!(
            report(temp.path()),
            LinksReport {
                links: vec![link(
                    "parent",
                    RECENT,
                    InvocationForm::Exec,
                    matched.then_some(A),
                    None,
                    if matched {
                        vec![candidate(A, 0)]
                    } else {
                        vec![]
                    }
                )],
                unparented: if matched { vec![] } else { vec![A.into()] },
            }
        );
    }
}

#[test]
fn phase9_redirect_cases_match_claudes_keys() {
    let root = fixtures().join("sessions-phase9");
    let mut opts = options(None);
    opts.now = Timestamp::parse("2026-11-09T12:00:00Z").unwrap();
    let actual = links_report(&root, &opts).unwrap().report;
    let key: Value =
        serde_json::from_slice(&fs::read(fixtures().join("expected/phase9/links.json")).unwrap())
            .unwrap();
    let actual = serde_json::to_value(actual).unwrap();
    let select = |v: &Value| {
        v["links"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|link| link["parent"].as_str().unwrap().starts_with("93"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(select(&actual), select(&key));
    assert_eq!(select(&actual).len(), 14);
}

#[test]
fn redirect_safe_reads_refuse_fifo_escape_and_oversized_logs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("tmp")).unwrap();
    fs::create_dir_all(root.join("home/repo")).unwrap();
    let path = root.join("tmp/run.log");
    call(root, C, RECENT, "codex exec x >> /tmp/run.log", "");
    let read = || report(root).links[0].child.clone();
    fs::write(&path, format!("session id: {A}\n")).unwrap();
    assert_eq!(read().as_deref(), Some(A));
    let header = format!("session id: {A}\n");
    fs::write(
        &path,
        format!("{header}{}", "x".repeat(65536 - header.len())),
    )
    .unwrap();
    assert_eq!(read().as_deref(), Some(A), "exactly 64 KiB is allowed");
    for text in [
        format!("session id: {A}\nsession id: {A}\n"),
        format!("session id: {A}\nsession id: invalid\n"),
        format!("session id: {A}\n{}", "x".repeat(65536)),
    ] {
        fs::write(&path, text).unwrap();
        assert_eq!(read(), None);
    }
    fs::remove_file(&path).unwrap();
    fs::write(root.join("home/private.log"), format!("session id: {A}\n")).unwrap();
    std::os::unix::fs::symlink(root.join("home/private.log"), &path).unwrap();
    assert_eq!(read(), None);
    fs::remove_file(&path).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let (send, receive) = std::sync::mpsc::channel();
    let root = root.to_owned();
    std::thread::spawn(move || {
        send.send(report(&root).links[0].child.clone()).unwrap();
    });
    assert_eq!(
        receive
            .recv_timeout(Duration::from_secs(1))
            .expect("FIFO must not block"),
        None
    );
}

#[test]
fn oversized_redirect_reads_truncating_prefix_but_refuses_append() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("tmp")).unwrap();
    fs::write(
        tmp.path().join("tmp/run.log"),
        format!("session id: {A}\n{}\nsession id: {B}\n", "x".repeat(65536)),
    )
    .unwrap();
    for (operator, child, evidence) in [
        (">", Some(A), Some(LinkEvidence::RedirectFile)),
        ("1>", Some(A), Some(LinkEvidence::RedirectFile)),
        ("&>", Some(A), Some(LinkEvidence::RedirectFile)),
        (">|", Some(A), Some(LinkEvidence::RedirectFile)),
        (">>", None, None),
        ("&>>", None, None),
    ] {
        call(
            tmp.path(),
            C,
            RECENT,
            &format!("codex exec x {operator} /tmp/run.log"),
            "",
        );
        let actual = report(tmp.path());
        assert_eq!(actual.links[0].child.as_deref(), child, "{operator}");
        assert_eq!(actual.links[0].evidence, evidence, "{operator}");
    }
}

fn add_turns(root: &Path, id: &str, turns: &[(&str, &str)]) {
    let path = root.join(format!(".codex/sessions/rollout-{id}.jsonl"));
    let mut text = fs::read_to_string(&path).unwrap();
    for (turn_id, at) in turns {
        let record = json!({"type":"event_msg", "timestamp":at,
            "payload":{"type":"task_started", "turn_id":turn_id}});
        text.push_str(&format!("{record}\n"));
    }
    fs::write(path, text).unwrap();
}

#[test]
fn resume_last_matches_only_later_real_turns_in_ten_second_window() {
    for (at, cwd, turns, want_gap) in [
        (
            "2026-10-29T23:00:00Z",
            "/repo",
            vec![("first", OLD), ("next", "2026-10-29T22:59:59.999Z")],
            None,
        ),
        (
            RECENT,
            "/repo",
            vec![("first", OLD), ("next", RECENT)],
            Some(0),
        ),
        (
            RECENT,
            "/repo",
            vec![("first", OLD), ("next", "2026-10-29T23:00:10Z")],
            Some(10_000),
        ),
        (
            RECENT,
            "/repo",
            vec![("first", OLD), ("next", "2026-10-29T23:00:10.001Z")],
            None,
        ),
        (
            RECENT,
            "/other",
            vec![("first", OLD), ("next", RECENT)],
            None,
        ),
        (
            RECENT,
            "/repo",
            vec![("external-import-a", RECENT), ("external-import-b", RECENT)],
            None,
        ),
        (
            RECENT,
            "/repo",
            vec![("external-import-a", OLD), ("first-real", RECENT)],
            None,
        ),
        (
            RECENT,
            "/repo",
            vec![
                ("external-import-a", OLD),
                ("first-real", OLD),
                ("later-real", RECENT),
            ],
            Some(0),
        ),
        (RECENT, "/repo", vec![], None),
    ] {
        let temp = tempfile::tempdir().unwrap();
        call(temp.path(), "resume", at, "codex exec resume --last x", "");
        // Creation itself is in the window: it must never be a fallback candidate.
        child(temp.path(), A, RECENT, cwd);
        add_turns(temp.path(), A, &turns);
        let result = report(temp.path());
        let actual = serde_json::to_value(&result.links[0]).unwrap();
        assert_eq!(actual["form"], "resume");
        assert_eq!(
            actual["match"],
            if want_gap.is_some() {
                "heuristic"
            } else {
                "unlinked"
            },
            "{turns:?}"
        );
        assert_eq!(
            actual["evidence"],
            if want_gap.is_some() {
                json!("resume_turn")
            } else {
                Value::Null
            }
        );
        assert_eq!(
            actual["candidates"],
            want_gap.map_or(json!([]), |gap| json!([{"id":A,"gap_ms":gap}]))
        );
        assert_eq!(
            actual["child"],
            if want_gap.is_some() {
                json!(A)
            } else {
                Value::Null
            }
        );
    }
}

#[test]
fn resume_last_deduplicates_runs_ignores_launch_claims_and_preserves_ambiguity() {
    let temp = tempfile::tempdir().unwrap();
    call(
        temp.path(),
        "launch",
        OLD,
        "codex exec x",
        &format!("session id: {A}"),
    );
    call(
        temp.path(),
        "resume",
        RECENT,
        "codex exec resume --last x",
        "",
    );
    child(temp.path(), A, OLD, "/repo");
    add_turns(
        temp.path(),
        A,
        &[
            ("first", OLD),
            ("second", "2026-10-29T23:00:01Z"),
            ("third", "2026-10-29T23:00:02Z"),
        ],
    );
    let result = report(temp.path());
    assert_eq!(result.links[1].r#match, Match::Heuristic);
    assert_eq!(result.links[1].child.as_deref(), Some(A));
    assert_eq!(
        result.links[1].candidates,
        vec![Candidate {
            id: A.into(),
            gap_ms: 1000
        }]
    );
    child(temp.path(), B, OLD, "/repo");
    add_turns(
        temp.path(),
        B,
        &[("first", OLD), ("second", "2026-10-29T23:00:03Z")],
    );
    let result = report(temp.path());
    let actual = &result.links[1];
    assert_eq!(actual.r#match, Match::Ambiguous);
    assert_eq!(actual.child, None);
    assert_eq!(actual.evidence, None);
    assert_eq!(
        actual.candidates,
        vec![
            Candidate {
                id: A.into(),
                gap_ms: 1000
            },
            Candidate {
                id: B.into(),
                gap_ms: 3000
            }
        ]
    );
    assert_eq!(result.unparented, vec![B.to_owned()]);
}

#[test]
fn resume_last_observed_id_wins_and_directory_move_suppresses_timing() {
    for (command, result_text, want_match, want_child) in [
        (
            "codex exec resume --last x".to_owned(),
            format!("session id: {B}"),
            Match::Exact,
            Some(B),
        ),
        (
            format!("codex exec resume {B} x"),
            String::new(),
            Match::Exact,
            Some(B),
        ),
        (
            "cd /other; codex exec resume --last x".to_owned(),
            String::new(),
            Match::Unlinked,
            None,
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        call(temp.path(), "resume", RECENT, &command, &result_text);
        child(temp.path(), A, OLD, "/repo");
        add_turns(temp.path(), A, &[("first", OLD), ("second", RECENT)]);
        let result = report(temp.path());
        assert_eq!(result.links[0].r#match, want_match);
        assert_eq!(result.links[0].child.as_deref(), want_child);
        assert!(result.links[0].candidates.is_empty());
        if command.contains(B) {
            assert_eq!(result.links[0].evidence, Some(LinkEvidence::ResumeArg));
        }
    }
}

#[test]
fn command_local_variable_redirect_links_exactly_and_rechecks_file() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("tmp")).unwrap();
    let path = tmp.path().join("tmp/run.log");
    call(
        tmp.path(),
        C,
        RECENT,
        "export S=/tmp; codex exec x > \"${S}/run.log\"",
        "",
    );
    fs::write(&path, format!("session id: {A}\n")).unwrap();
    let link = &report(tmp.path()).links[0];
    assert_eq!(link.child.as_deref(), Some(A));
    assert_eq!(link.r#match, Match::Exact);
    assert_eq!(link.evidence, Some(LinkEvidence::RedirectFile));
    fs::write(&path, format!("session id: {B}\n")).unwrap();
    assert_eq!(report(tmp.path()).links[0].child.as_deref(), Some(B));
}

fn inherited(parent: &str, at: &str) -> String {
    format!(
        "{}\n",
        json!({"type":"assistant","sessionId":parent,"cwd":"/repo","timestamp":at,"message":{"content":[
            {"type":"tool_use","id":"shared","name":"Bash","input":{"command":"codex exec x"}}]}})
    )
}

/// K10: a fork's copy of the history lists the hand-off but never takes the run.
#[test]
fn a_fork_never_takes_the_original_sessions_run() {
    let run = "11111111-1111-4111-8111-111111111111";
    for (original, fork) in [("aaaa", "bbbb"), ("bbbb", "aaaa")] {
        let root = tempfile::tempdir().unwrap();
        let line = inherited(original, "2026-12-30T10:00:00Z");
        write(
            root.path(),
            &format!(".claude/projects/p/{original}.jsonl"),
            &line,
        );
        let own = json!({"type":"user","sessionId":fork,"cwd":"/repo","timestamp":"2026-12-30T10:05:00Z","message":{"content":"go"}});
        write(
            root.path(),
            &format!(".claude/projects/p/{fork}.jsonl"),
            &format!("{line}{own}\n"),
        );
        child(root.path(), run, "2026-12-30T10:00:01Z", "/repo");
        let options = options(None);
        let links = report(root.path()).links;
        assert_eq!(links.len(), 2, "both stay listed");
        for link in &links {
            assert_eq!(link.inherited, link.parent == fork);
        }
        let overview = multi_link_core::Scanner::default()
            .overview(root.path(), &options, &mut |repo| {
                serde_json::from_value(
                    json!({"repo":repo,"convention":"missing","latest_logged_step":null,"steps":[]}),
                )
                .unwrap()
            })
            .unwrap()
            .report;
        let rows = serde_json::to_value(&overview).unwrap();
        let parent_of = |rows: &serde_json::Value| {
            rows["repos"][0]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["children"].as_array().is_some_and(|c| !c.is_empty()))
                .map(|row| row["id"].as_str().unwrap().to_owned())
        };
        assert_eq!(parent_of(&rows).as_deref(), Some(original));
    }
}
