//! Resolve observed child ids before considering bounded heuristic candidates.

use std::{
    collections::{HashMap, HashSet},
    io,
    path::Path,
};

use multi_link_claude::Invocation;
use multi_link_codex::Rollout;
use multi_link_model::{Candidate, InvocationForm, Link, LinkEvidence, Match, Timestamp};

use crate::RepoMode;

#[cfg(test)]
pub(crate) mod resolve_counts {
    std::thread_local! {
        pub static CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
}

pub(crate) fn resolve(
    root: &Path,
    mode: RepoMode,
    invocations: &[Invocation],
    rollouts: &[Rollout],
    hooks: &crate::hook::Records,
    read_output: &mut impl FnMut(&Path) -> Option<String>,
) -> io::Result<(Vec<Link>, usize)> {
    #[cfg(test)]
    resolve_counts::CALLS.set(resolve_counts::CALLS.get() + 1);
    let mut links = Vec::new();
    let mut hook_conflicts = 0;
    let mut found = Vec::with_capacity(invocations.len());
    for invocation in invocations {
        let exact = exact_evidence(root, mode, invocation, read_output)?;
        let children: HashSet<_> = hooks
            .records
            .iter()
            .filter(|record| {
                record.session_id == invocation.parent
                    && record.tool_use_id.as_deref() == Some(invocation.invocation.as_str())
            })
            .filter_map(|record| record.child.as_ref())
            .collect();
        found.push((exact, children));
    }
    let owners = run_owners(invocations, &found, rollouts);
    for (invocation, (mut exact, children)) in invocations.iter().zip(found) {
        // A log can be written again: what it says now may be another hand-off's run.
        if let Some((id, LinkEvidence::RedirectFile)) = &exact
            && !owners.owns(invocation, id)
        {
            exact = None;
        }
        if children.len() > 1 {
            hook_conflicts += 1;
        } else if let Some(child) = children.into_iter().next() {
            if let Some((id, _)) = &exact {
                if id != child {
                    hook_conflicts += 1;
                }
            } else {
                exact = Some((child.clone(), LinkEvidence::Hook));
            }
        }
        links.push(Link {
            step: invocation.step.clone(),
            parent: invocation.parent.clone(),
            invocation: invocation.invocation.clone(),
            subagent: invocation.subagent.clone(),
            inherited: invocation.inherited,
            form: invocation.form,
            background: invocation.background,
            at: invocation.at,
            checkout: invocation.checkout.clone(),
            launch_dir: invocation.launch_dir.clone(),
            r#match: if exact.is_some() {
                Match::Exact
            } else {
                Match::Unlinked
            },
            child: exact.as_ref().map(|(id, _)| id.clone()),
            evidence: exact.map(|(_, evidence)| evidence),
            candidates: Vec::new(),
        });
    }
    let claimed: HashSet<_> = links
        .iter()
        .filter(|link| link.form != InvocationForm::Resume)
        .filter_map(|link| link.child.clone())
        .collect();
    for (link, invocation) in links.iter_mut().zip(invocations) {
        if link.r#match == Match::Exact || invocation.dir_moved {
            continue;
        }
        // An id-less resume is recognised only for exec resume --last. It
        // searches later real turns even in runs claimed by an exact launch.
        let resume_last =
            invocation.form == InvocationForm::Resume && invocation.resume_id.is_none();
        link.candidates = rollouts
            .iter()
            .filter(|child| {
                child.cwd
                    == invocation
                        .launch_dir
                        .as_deref()
                        .unwrap_or(&invocation.checkout)
            })
            .filter_map(|child| {
                let gap_ms = if resume_last {
                    child
                        .real_turns()
                        .skip(1)
                        .map(|turn| gap_ms(turn.started_at, invocation.at))
                        .filter(|gap| (0..=10_000).contains(gap))
                        .min()?
                } else {
                    if claimed.contains(&child.id) {
                        return None;
                    }
                    let gap = gap_ms(child.started_at, invocation.at);
                    if !(0..=60_000).contains(&gap) {
                        return None;
                    }
                    gap
                };
                Some(Candidate {
                    id: child.id.clone(),
                    gap_ms,
                })
            })
            .collect();
        link.candidates
            .sort_by(|a, b| (a.gap_ms, &a.id).cmp(&(b.gap_ms, &b.id)));
    }
    // K1 compares only original choices. Keep the smallest gap per launch folder/run;
    // ties (including a hand-off's own gap) never remove a candidate.
    let mut choices = HashMap::new();
    for (link, invocation) in links.iter().zip(invocations) {
        if creation_competitor(link, invocation)
            && let Some(candidate) = nearest(&link.candidates)
        {
            choices
                .entry((
                    link.launch_dir.as_ref().unwrap_or(&link.checkout).clone(),
                    candidate.id.clone(),
                ))
                .and_modify(|gap: &mut i64| *gap = (*gap).min(candidate.gap_ms))
                .or_insert(candidate.gap_ms);
        }
    }
    for (link, invocation) in links.iter_mut().zip(invocations) {
        if link.r#match == Match::Exact || invocation.dir_moved {
            continue;
        }
        let original_count = link.candidates.len();
        let creation = creation_competitor(link, invocation);
        if creation {
            link.candidates.retain(|candidate| {
                choices
                    .get(&(
                        link.launch_dir.as_ref().unwrap_or(&link.checkout).clone(),
                        candidate.id.clone(),
                    ))
                    .is_none_or(|gap| *gap >= candidate.gap_ms)
            });
        }
        let chosen = if creation {
            nearest(&link.candidates)
        } else {
            // R7 remains single-candidate only; K2 never resolves resume turns.
            match link.candidates.as_slice() {
                [candidate] => Some(candidate),
                _ => None,
            }
        };
        if let Some(candidate) = chosen {
            link.child = Some(candidate.id.clone());
            link.r#match = Match::Heuristic;
            link.evidence = if !creation {
                Some(LinkEvidence::ResumeTurn)
            } else if original_count > 1 {
                Some(LinkEvidence::NearestRun)
            } else {
                None
            };
        } else {
            link.r#match = if link.candidates.is_empty() {
                Match::Unlinked
            } else {
                Match::Ambiguous
            };
        }
    }
    links.sort_by(|a, b| (a.at, &a.invocation).cmp(&(b.at, &b.invocation)));
    Ok((links, hook_conflicts))
}

type Found<'a> = (Option<(String, LinkEvidence)>, HashSet<&'a String>);

/// Which hand-off a run named in a redirect log belongs to.
struct RunOwners<'a> {
    runs: HashMap<&'a str, &'a Rollout>,
    /// Latest creating hand-off that names each run, by time then invocation.
    latest: HashMap<String, (Timestamp, &'a str)>,
}

/// A run cannot start before its hand-off (5 s of clock slack). It can start long after: `at`
/// is the tool call, which may wait for a permission or run tests first (196 s seen here).
fn may_start(start: Timestamp, handoff: Timestamp) -> bool {
    gap_ms(start, handoff) >= -5_000
}

fn run_owners<'a>(
    invocations: &'a [Invocation],
    found: &[Found<'_>],
    rollouts: &'a [Rollout],
) -> RunOwners<'a> {
    let runs: HashMap<&str, &Rollout> = rollouts.iter().map(|run| (run.id.as_str(), run)).collect();
    let mut latest: HashMap<String, (Timestamp, &str)> = HashMap::new();
    for (invocation, (exact, hook)) in invocations.iter().zip(found) {
        if invocation.form == InvocationForm::Resume {
            continue;
        }
        let ids = exact.iter().map(|(id, _)| id).chain(hook.iter().copied());
        for id in ids {
            if runs
                .get(id.as_str())
                .is_some_and(|run| !may_start(run.started_at, invocation.at))
            {
                continue;
            }
            let own = (invocation.at, invocation.invocation.as_str());
            let entry = latest.entry(id.clone()).or_insert(own);
            *entry = own.max(*entry);
        }
    }
    RunOwners { runs, latest }
}

impl RunOwners<'_> {
    fn owns(&self, invocation: &Invocation, id: &str) -> bool {
        if invocation.form == InvocationForm::Resume {
            // The resumed run worked again after it; a stale log names one that did not.
            return self.runs.get(id).is_none_or(|run| {
                run.real_turns()
                    .skip(1)
                    .any(|turn| may_start(turn.started_at, invocation.at))
            });
        }
        // A fork's copy of the hand-off shares its invocation, so it never competes.
        self.latest.get(id) == Some(&(invocation.at, invocation.invocation.as_str()))
    }
}

fn creation_competitor(link: &Link, invocation: &Invocation) -> bool {
    link.r#match != Match::Exact
        && !invocation.dir_moved
        && invocation.resume_id.is_none()
        && invocation.form != InvocationForm::Resume
}

/// Candidates are sorted by gap, then id. K2's margins are inclusive.
fn nearest(candidates: &[Candidate]) -> Option<&Candidate> {
    match candidates {
        [candidate] => Some(candidate),
        [first, rest @ ..] if first.gap_ms <= 5_000 && rest.iter().all(|c| c.gap_ms >= 10_000) => {
            Some(first)
        }
        _ => None,
    }
}

fn gap_ms(later: Timestamp, earlier: Timestamp) -> i64 {
    later.epoch_ms() - earlier.epoch_ms()
}

fn exact_evidence(
    root: &Path,
    mode: RepoMode,
    invocation: &Invocation,
    read_output: &mut impl FnMut(&Path) -> Option<String>,
) -> io::Result<Option<(String, LinkEvidence)>> {
    if let Some(id) = &invocation.resume_id {
        return Ok(Some((id.clone(), LinkEvidence::ResumeArg)));
    }
    let text = invocation.result_text.as_deref().unwrap_or_default();
    if let Some(id) = session_id(text) {
        return Ok(Some((id, LinkEvidence::Stdout)));
    }
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("[codex] Thread ready (")
            && let Some((id, _)) = rest.split_once(')')
            && uuid_shaped(id)
        {
            return Ok(Some((id.to_owned(), LinkEvidence::ThreadReady)));
        }
    }
    for line in text.lines() {
        let Some(named) = line.trim().strip_prefix("Output is being written to: ") else {
            continue;
        };
        let named = Path::new(named.trim());
        if named
            .extension()
            .is_none_or(|extension| extension != "output")
        {
            continue;
        }
        let path = match mode {
            RepoMode::Real => named.to_path_buf(),
            RepoMode::Fixture => {
                let Some(name) = named.file_name() else {
                    continue;
                };
                root.join("task-output").join(name)
            }
        };
        let Some(output) = read_output(&path) else {
            continue;
        };
        if let Some(id) = session_id(&output) {
            return Ok(Some((id, LinkEvidence::TaskOutput)));
        }
    }
    if let Some(launch) = multi_link_claude::recognise(&invocation.command)
        && let Ok(Some(id)) = launch.redirect_child(
            Path::new(&invocation.checkout),
            (mode == RepoMode::Fixture).then_some(root),
        )
    {
        return Ok(Some((id, LinkEvidence::RedirectFile)));
    }
    Ok(None)
}

fn session_id(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let id = line.trim().strip_prefix("session id: ")?.trim();
        uuid_shaped(id).then(|| id.to_owned())
    })
}

fn uuid_shaped(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gap_matches_text_round_trip_at_epoch_and_millisecond_boundaries() {
        for (later, earlier, expected) in [
            (0, 1, -1),
            (0, 0, 0),
            (1_000, 999, 1),
            (999, 1_000, -1),
            (1, -1, 2),
            (0, -1, 1),
            (-1, -1_000, 999),
            (-1_000, -999, -1),
            (-2_208_988_800_001, -2_208_988_801_000, 999),
        ] {
            let later = stamp(later);
            let earlier = stamp(earlier);
            let instant = |stamp: Timestamp| {
                time::OffsetDateTime::parse(
                    &stamp.to_string(),
                    &time::format_description::well_known::Rfc3339,
                )
                .unwrap()
            };
            let old = (instant(later) - instant(earlier)).whole_milliseconds() as i64;
            assert_eq!(old, expected);
            assert_eq!(gap_ms(later, earlier), old);
        }
    }

    fn stamp(ms: i64) -> Timestamp {
        Timestamp::from_epoch_ms(ms).unwrap()
    }

    fn launch(id: &str, ms: i64) -> Invocation {
        Invocation {
            step: None,
            parent: id.into(),
            invocation: id.into(),
            subagent: None,
            inherited: false,
            form: InvocationForm::Exec,
            background: false,
            at: stamp(ms),
            checkout: "/repo".into(),
            command: "codex exec x".into(),
            resume_id: None,
            dir_moved: false,
            launch_dir: None,
            result_text: None,
        }
    }

    fn run(id: &str, ms: i64) -> Rollout {
        Rollout {
            originator: None,
            id: id.into(),
            transcript: String::new(),
            cwd: "/repo".into(),
            branch: None,
            started_at: stamp(ms),
            last_activity: stamp(ms),
            turns: vec![],
            activity_timestamps: vec![],
            asked: None,
            last_asked: None,
            imported: false,
            last_real_complete: None,
        }
    }

    fn resolve_calls(calls: &[Invocation], runs: &[Rollout]) -> Vec<Link> {
        resolve(
            Path::new("/unused"),
            RepoMode::Fixture,
            calls,
            runs,
            &crate::hook::Records::default(),
            &mut |_| None,
        )
        .unwrap()
        .0
    }

    #[test]
    fn a_reused_log_belongs_to_the_hand_off_that_wrote_it_last() {
        const RUN: &str = "11111111-1111-4111-8111-111111111111";
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("tmp")).unwrap();
        std::fs::write(
            root.path().join("tmp/run.log"),
            format!("session id: {RUN}\n"),
        )
        .unwrap();
        let log = |id: &str, ms: i64| Invocation {
            command: "codex exec x > /tmp/run.log".into(),
            ..launch(id, ms)
        };
        let links = |calls: &[Invocation], runs: &[Rollout]| {
            let (links, _) = resolve(
                root.path(),
                RepoMode::Fixture,
                calls,
                runs,
                &crate::hook::Records::default(),
                &mut |_| None,
            )
            .unwrap();
            links
                .into_iter()
                .map(|link| (link.r#match, link.child))
                .collect::<Vec<_>>()
        };
        let exact = (Match::Exact, Some(RUN.to_owned()));
        let none = (Match::Unlinked, None);
        // The first run is matched by time instead, never to the second one's id.
        let two = [log("a", 0), log("b", 360_000)];
        assert_eq!(
            links(&two, &[run("first", 1_000), run(RUN, 361_000)]),
            [(Match::Heuristic, Some("first".into())), exact.clone()]
        );
        // The later hand-off never ran: the log still holds the first one's run.
        assert_eq!(
            links(&two, &[run(RUN, 1_000)]),
            [exact.clone(), none.clone()]
        );
        // Without its rollout, the last writer keeps the id.
        assert_eq!(links(&two, &[]), [none.clone(), exact.clone()]);
        for (start, expected) in [
            (-5_001, &none),
            (-5_000, &exact),
            (196_000, &exact),
            (1_140_000, &exact),
        ] {
            assert_eq!(
                &links(&[log("a", 0)], &[run(RUN, start)])[0],
                expected,
                "{start}"
            );
        }
        // A fork's copy is the same hand-off, not a later one.
        let copy = Invocation {
            parent: "fork".into(),
            inherited: true,
            ..log("a", 0)
        };
        assert_eq!(
            links(&[log("a", 0), copy], &[run(RUN, 1_000)]),
            [exact.clone(), exact.clone()]
        );
        // A resume needs a later turn of the run its log names.
        let resume = Invocation {
            form: InvocationForm::Resume,
            command: "codex exec resume --last x > /tmp/run.log".into(),
            ..launch("r", 9_000_000)
        };
        let turn = |ms: i64| multi_link_codex::Turn {
            turn_id: format!("t{ms}"),
            started_at: stamp(ms),
            completed_at: None,
            aborted_at: None,
        };
        let worked = |times: &[i64]| Rollout {
            turns: times.iter().map(|ms| turn(*ms)).collect(),
            ..run(RUN, 0)
        };
        assert_eq!(
            links(std::slice::from_ref(&resume), &[worked(&[0, 9_001_000])]),
            [exact]
        );
        assert_eq!(links(&[resume], &[worked(&[0, 5_000])]), [none]);
    }

    #[test]
    fn nearest_run_boundaries_and_original_candidate_evidence() {
        for (first, second, chosen) in [
            (4999, 10000, true),
            (5000, 10000, true),
            (5001, 10001, false),
            (1000, 9999, false),
            (1000, 10001, true),
            (1000, 7000, false),
            (6000, 30000, false),
            (0, 0, false),
        ] {
            let links = resolve_calls(&[launch("a", 0)], &[run("r", first), run("s", second)]);
            let link = &links[0];
            assert_eq!(
                link.candidates,
                vec![
                    Candidate {
                        id: "r".into(),
                        gap_ms: first
                    },
                    Candidate {
                        id: "s".into(),
                        gap_ms: second
                    }
                ]
            );
            assert_eq!(
                link.r#match,
                if chosen {
                    Match::Heuristic
                } else {
                    Match::Ambiguous
                }
            );
            assert_eq!(link.child.as_deref(), chosen.then_some("r"));
            assert_eq!(
                serde_json::to_value(link.evidence).unwrap(),
                if chosen {
                    json!("nearest_run")
                } else {
                    json!(null)
                }
            );
        }
        let links = resolve_calls(&[launch("a", 0)], &[run("r", 1000)]);
        assert_eq!(links[0].r#match, Match::Heuristic);
        assert_eq!(links[0].evidence, None);
        let links = resolve_calls(&[launch("a", 0)], &[]);
        assert_eq!(links[0].r#match, Match::Unlinked);
        assert_eq!(links[0].evidence, None);
    }

    #[test]
    fn competitors_use_original_choices_once_independent_of_order() {
        // B originally chooses nothing, C chooses t. B then chooses s, but
        // that new choice must not remove s from A through a second pass.
        let calls = [launch("a", 0), launch("b", 20000), launch("c", 25000)];
        let runs = [run("r", 1000), run("s", 21000), run("t", 26000)];
        let links = resolve_calls(&calls, &runs);
        assert_eq!(
            links[0]
                .candidates
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["r", "s"]
        );
        assert_eq!(links[0].child.as_deref(), Some("r"));
        assert_eq!(links[1].child.as_deref(), Some("s"));
        assert_eq!(links[2].child.as_deref(), Some("t"));
        assert_eq!(
            resolve_calls(
                &[calls[2].clone(), calls[0].clone(), calls[1].clone()],
                &runs
            ),
            links
        );
        // Without C, ambiguous B chooses nothing and removes neither s nor t.
        let links = resolve_calls(&calls[..2], &runs);
        assert_eq!(links[0].candidates.len(), 3);
        assert_eq!(links[1].r#match, Match::Ambiguous);
        assert_eq!(links[1].child, None);
        // B chooses a different run: even a smaller gap to t cannot remove t.
        let links = resolve_calls(
            &calls[..2],
            &[run("r", 1000), run("s", 21000), run("t", 50000)],
        );
        assert_eq!(
            links[0]
                .candidates
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["r", "t"]
        );
    }

    #[test]
    fn competitors_keep_equal_gaps_and_ignore_other_checkouts_moves_and_resumes() {
        for runs in [vec![run("r", 1000)], vec![run("r", 1000), run("s", 30000)]] {
            let links = resolve_calls(&[launch("a", 0), launch("b", 0)], &runs);
            assert_eq!(links[0].child.as_deref(), Some("r"));
            assert_eq!(links[1].child.as_deref(), Some("r"));
            assert_eq!(links[0].candidates, links[1].candidates);
        }
        for kind in ["checkout", "move", "resume"] {
            let mut other = launch("b", 20000);
            match kind {
                "checkout" => other.checkout = "/other".into(),
                "move" => other.dir_moved = true,
                _ => other.form = InvocationForm::Resume,
            }
            let links = resolve_calls(&[launch("a", 0), other], &[run("r", 21000)]);
            assert_eq!(links[0].child.as_deref(), Some("r"), "{kind}");
            assert_eq!(links[0].evidence, None);
        }
        let links = resolve_calls(&[launch("a", 0), launch("b", 20000)], &[run("r", 21000)]);
        assert_eq!(links[0].r#match, Match::Unlinked);
        assert!(links[0].candidates.is_empty());
        assert_eq!(links[0].child, None);
        assert_eq!(links[0].evidence, None);
        assert_eq!(links[1].child.as_deref(), Some("r"));
        assert_eq!(links[1].evidence, None);
    }
    #[test]
    fn resume_turns_do_not_use_nearest_run_margins_or_creation_competition() {
        let mut resume = launch("resume", 0);
        resume.form = InvocationForm::Resume;
        resume.command = "codex exec resume --last x".into();
        let mut runs = [run("r", 1000), run("s", 30000)];
        for (run, gap) in runs.iter_mut().zip([1000, 10000]) {
            run.turns = vec![
                multi_link_codex::Turn {
                    turn_id: "first".into(),
                    started_at: stamp(-60000),
                    aborted_at: None,
                    completed_at: None,
                },
                multi_link_codex::Turn {
                    turn_id: "later".into(),
                    started_at: stamp(gap),
                    aborted_at: None,
                    completed_at: None,
                },
            ];
        }
        let links = resolve_calls(&[resume, launch("launch", 500)], &runs);
        let resumed = &links[0];
        assert_eq!(resumed.r#match, Match::Ambiguous);
        assert_eq!(resumed.child, None);
        assert_eq!(resumed.evidence, None);
        assert_eq!(
            resumed
                .candidates
                .iter()
                .map(|c| c.gap_ms)
                .collect::<Vec<_>>(),
            vec![1000, 10000]
        );
        assert_eq!(links[1].child.as_deref(), Some("r"));
    }
}
