//! Shared session rows, completion tracking and the menubar watch loop.
use std::{
    collections::{HashMap, HashSet},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use multi_link_core::{
    RepoMode, graph,
    open::{OpenAction, Resolver},
};
use multi_link_model::{Harness, Match, Session, SessionRow, State, Timestamp};
use multi_link_tui::{Refresh, view};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
struct Rows {
    sections: Vec<Section>,
}
#[derive(Debug, Serialize)]
struct Section {
    name: &'static str,
    rows: Vec<Row>,
}
#[derive(Debug, Serialize)]
struct Row {
    #[serde(skip_serializing_if = "Option::is_none")]
    folded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    depth: Option<usize>,
    status: multi_link_model::Status,
    needs: Option<multi_link_model::Needs>,
    detail: Option<String>,
    status_since: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subagents_running: Option<RunningSubagents>,

    id: String,
    harness: Harness,
    label: String,
    step: Option<String>,
    state: State,
    phrase: String,
    asked: Option<String>,
    said: Option<String>,
    openable: bool,
    opens: Option<&'static str>,
    children: Vec<Child>,
    handoffs: Vec<Handoff>,
}
#[derive(Debug, Serialize)]
struct RunningSubagents {
    count: usize,
    since: Timestamp,
    phrase: String,
}

#[derive(Debug, Serialize)]
struct Child {
    label: String,
    status: multi_link_model::Status,
    needs: Option<multi_link_model::Needs>,
    detail: Option<String>,
    status_since: Option<Timestamp>,

    id: String,
    harness: Harness,
    state: State,
    phrase: String,
    asked: Option<String>,
    said: Option<String>,
    openable: bool,
    opens: Option<&'static str>,
    r#match: &'static str,
}
#[derive(Debug, Serialize)]
struct Handoff {
    step: Option<String>,
    outcome: String,
    candidates: Vec<String>,
}

#[derive(Default)]
struct Details {
    said: Option<String>,
    opens: Option<&'static str>,
}

#[cfg(test)]
pub(crate) mod read_counts {
    use std::cell::Cell;
    thread_local! { static READS: Cell<usize> = const { Cell::new(0) }; }
    pub fn add() {
        READS.with(|n| n.set(n.get() + 1));
    }
    pub fn reset() {
        READS.with(|n| n.set(0));
    }
    pub fn get() -> usize {
        READS.with(Cell::get)
    }
}
/// Read original completion text, before the row/event preview cap.
fn raw_turns(path: &Path) -> io::Result<Vec<multi_link_model::Turn>> {
    #[cfg(test)]
    read_counts::add();
    let reader = multi_link_codex::open_rollout(path)?;
    let mut active: Option<(String, usize)> = None;
    let mut turns: Vec<multi_link_model::Turn> = Vec::new();
    for record in multi_link_model::jsonl::JsonlReader::new(reader, "rollout") {
        let Ok((_, value)) = record? else { continue };
        if value["type"] != "event_msg" {
            continue;
        }
        let payload = &value["payload"];
        if payload["type"] == "turn_aborted"
            && !active
                .as_ref()
                .is_some_and(|(id, _)| payload["turn_id"] == id.as_str())
        {
            continue;
        }
        let at = value["timestamp"]
            .as_str()
            .and_then(|s| Timestamp::parse(s).ok());
        if payload["type"] == "task_started" {
            active = None;
            if let (Some(id), Some(at)) = (payload["turn_id"].as_str(), at)
                && !id.starts_with("external-import")
            {
                active = Some((id.to_owned(), turns.len()));
                turns.push(multi_link_model::Turn {
                    start: at,
                    aborted_at: None,
                    completed_at: None,
                    last_record_at: at,
                    prompt: None,
                    last_agent_message: None,
                });
            }
        } else if let Some((id, index)) = &active {
            let turn = &mut turns[*index];
            if let Some(at) = at {
                turn.last_record_at = turn.last_record_at.max(at);
            }
            // The first one, as in every other label; later ones only steer the turn.
            if turn.prompt.is_none()
                && payload["type"] == "user_message"
                && let Some(prompt) = payload["message"]
                    .as_str()
                    .filter(|text| multi_link_core::completion::prompt_allowed(text))
            {
                turn.prompt = Some(multi_link_model::normalize_prompt(prompt));
            }
            if payload["type"] == "turn_aborted"
                && payload["turn_id"] == id.as_str()
                && at.is_some()
            {
                turn.aborted_at = at;
                active = None;
            } else if payload["type"] == "task_complete" && payload["turn_id"] == id.as_str() {
                turn.completed_at = at;
                turn.last_agent_message = payload["last_agent_message"].as_str().map(str::to_owned);
                active = None;
            }
        }
    }
    Ok(turns)
}

fn details(
    root: &Path,
    sessions: &[Session],
    resolver: &Resolver,
    rows: &Rows,
    turn_cache: &mut TurnCache,
) -> HashMap<String, Details> {
    let visible: HashSet<&str> = rows
        .sections
        .iter()
        .flat_map(|s| &s.rows)
        .flat_map(|r| {
            std::iter::once(r.id.as_str()).chain(r.children.iter().map(|c| c.id.as_str()))
        })
        .collect();
    sessions
        .iter()
        .filter(|s| visible.contains(s.id.as_str()))
        .map(|session| {
            let said = if session.harness == Harness::Codex {
                session
                    .transcript
                    .as_deref()
                    .and_then(|path| turn_cache.said(&root.join(path)))
                    .map(|text| {
                        let mut chars = text.chars();
                        let mut preview: String = chars.by_ref().take(120).collect();
                        if chars.next().is_some() {
                            preview.push('…');
                        }
                        preview
                    })
            } else {
                None
            };
            (
                session.id.clone(),
                Details {
                    said,
                    opens: match resolver.action(session, false) {
                        OpenAction::AppLink { .. } => Some("app"),
                        OpenAction::Jump { .. } => Some("terminal"),
                        _ => None,
                    },
                },
            )
        })
        .collect()
}

fn dashboard_order(a: &&SessionRow, b: &&SessionRow) -> std::cmp::Ordering {
    multi_link_model::rules::dashboard_order(
        (a.status, a.started_at, &a.id),
        (b.status, b.started_at, &b.id),
    )
}

fn project(refresh: &Refresh, repo: &Path, mode: RepoMode) -> Rows {
    // Overview paths were already canonicalised by the scanner. Dashboard callers
    // pass those exact paths; only an external checkout needs a fresh mapping.
    let repo = if refresh
        .overview
        .repos
        .iter()
        .any(|group| Path::new(&group.repo) == repo)
    {
        repo.to_string_lossy().into_owned()
    } else {
        mode.map(repo).repo.to_string_lossy().into_owned()
    };
    let now = refresh.overview.now;
    let offset = view::local_offset(now);
    let mut rows = Rows {
        sections: ["working", "waiting", "recent"]
            .map(|name| Section {
                name,
                rows: Vec::new(),
            })
            .into(),
    };
    let Some(group) = refresh.overview.repos.iter().find(|g| g.repo == repo) else {
        return rows;
    };
    let folded = view::idle_folds(group, now);
    let sessions: Vec<_> = view::sessions(group).collect();
    // Overview already chose the placing parent (T11). Preserve it even when hidden,
    // for the Codex label/step; only visible Claude parents receive nested children.
    let parent = |row: &SessionRow| {
        sessions
            .iter()
            .copied()
            .find(|p| p.children.iter().any(|c| c.id == row.id))
    };
    let nested = |row: &SessionRow| {
        row.harness == Harness::Codex
            && parent(row).is_some_and(|p| {
                p.harness == Harness::Claude && multi_link_model::rules::row_visible(p, now)
            })
    };
    let mut top_level: Vec<_> = sessions
        .iter()
        .copied()
        .filter(|r| multi_link_model::rules::row_visible(r, now) && !nested(r))
        .collect();
    top_level.sort_by(dashboard_order);
    for row in top_level {
        let mut children: Vec<_> = row
            .children
            .iter()
            .filter(|c| multi_link_model::rules::row_visible(c, now) && c.harness == Harness::Codex)
            .collect();
        children.sort_by(dashboard_order);
        let children = children
            .into_iter()
            .map(|child| Child {
                label: view::home_label(group, child),
                status: if multi_link_model::rules::fold_run(child.status) {
                    multi_link_model::Status::Ended
                } else {
                    child.status
                },
                needs: child.needs,
                detail: child.detail.clone(),
                status_since: child.status_since,
                id: child.id.clone(),
                harness: child.harness,
                state: child.state,
                phrase: if child.state_evidence == multi_link_model::StateEvidence::TurnAborted {
                    view::status(child, now, offset)
                } else if multi_link_model::rules::fold_run(child.status) {
                    view::status_phrase(
                        multi_link_model::Status::Ended,
                        child.needs,
                        child.harness,
                        child.status_since,
                        now,
                        offset,
                    )
                } else {
                    view::status(child, now, offset)
                },
                asked: child.asked.clone(),
                said: None,
                openable: false,
                opens: None,
                r#match: match view::placing(child, Some(&row.id)).map(|l| l.r#match) {
                    Some(Match::Exact) => "exact",
                    _ => "likely",
                },
            })
            .collect::<Vec<_>>();
        let mut handoffs: Vec<_> = refresh
            .links
            .links
            .iter()
            .filter(|l| {
                row.harness == Harness::Claude
                    && l.parent == row.id
                    && !l.inherited
                    && matches!(l.r#match, Match::Ambiguous | Match::Unlinked)
            })
            .collect();
        handoffs.sort_by(|a, b| (a.at, &a.invocation).cmp(&(b.at, &b.invocation)));
        let handoffs = handoffs
            .into_iter()
            .map(|link| Handoff {
                step: link.step.clone(),
                outcome: view::outcome(link, &refresh.overview),
                candidates: link.candidates.iter().map(|c| c.id.clone()).collect(),
            })
            .collect();
        let section = match row.state {
            State::Busy => 0,
            State::Waiting | State::Stale => 1,
            _ => 2,
        };
        rows.sections[section].rows.push(Row {
            folded: folded.contains(&row.id).then_some(true),
            started_by: row.started_by.clone(),
            depth: None,
            status: row.status,
            needs: row.needs,
            detail: row.detail.clone(),
            status_since: row.status_since,
            subagents_running: row
                .subagents_running
                .as_ref()
                .map(|running| RunningSubagents {
                    count: running.count,
                    since: running.since,
                    phrase: view::subagent_phrase(running.since, now),
                }),
            id: row.id.clone(),
            harness: row.harness,
            label: view::home_label(group, row),
            step: if row.harness == Harness::Claude {
                row.made.first().cloned()
            } else {
                view::placing(row, parent(row).map(|p| p.id.as_str())).and_then(|l| l.step.clone())
            },
            state: row.state,
            phrase: view::status(row, now, offset),
            asked: row.asked.clone(),
            said: None,
            openable: false,
            opens: None,
            children,
            handoffs,
        });
    }
    let shown: Vec<_> = rows.sections.iter().flat_map(|s| &s.rows).collect();
    let inputs: Vec<_> = shown
        .iter()
        .map(|r| (r.id.as_str(), r.started_by.as_deref()))
        .collect();
    let depths: HashMap<_, _> = multi_link_model::rules::nesting(&inputs)
        .into_iter()
        .map(|(i, depth)| (shown[i].id.clone(), depth))
        .collect();
    for row in rows.sections.iter_mut().flat_map(|s| &mut s.rows) {
        let depth = depths[&row.id];
        row.depth = (depth > 0).then_some(depth);
        if depth == 0 {
            row.started_by = None;
        }
    }
    rows
}

/// Project and enrich the visible rows of one repository.
pub(crate) fn rows(
    refresh: &Refresh,
    repo: &Path,
    mode: RepoMode,
    root: &Path,
    sessions: &[Session],
    resolver: &Resolver,
    cache: &mut TurnCache,
) -> Result<serde_json::Value, WatchError> {
    // All-time sessions carry the scanner's repo map even when the windowed
    // overview has no group for an old session.
    let mode = if sessions
        .iter()
        .any(|session| Path::new(&session.repo) == repo)
    {
        RepoMode::Fixture
    } else {
        mode
    };
    let mut rows = project(refresh, repo, mode);
    enrich(&mut rows, root, sessions, resolver, cache);
    Ok(serde_json::to_value(rows)?)
}

fn enrich(
    rows: &mut Rows,
    root: &Path,
    sessions: &[Session],
    resolver: &Resolver,
    turn_cache: &mut TurnCache,
) {
    let details = details(root, sessions, resolver, rows, turn_cache);
    for row in rows.sections.iter_mut().flat_map(|s| &mut s.rows) {
        if let Some(detail) = details.get(&row.id) {
            row.said = detail.said.clone();
            row.openable = detail.opens.is_some();
            row.opens = detail.opens;
        }
        for child in &mut row.children {
            if let Some(detail) = details.get(&child.id) {
                child.said = detail.said.clone();
                child.openable = detail.opens.is_some();
                child.opens = detail.opens;
            }
        }
    }
}

pub(crate) type WatchError = Box<dyn std::error::Error>;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct DoneRun {
    run: String,
    id: String,
    step: Option<String>,
    said: Option<String>,
    done: bool,
    #[serde(default)]
    parent: Option<String>,
    #[serde(default)]
    repo: String,
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    at: Option<Timestamp>,
    #[serde(default)]
    likely: bool,
    #[serde(default)]
    completed_at: Option<Timestamp>,
}

pub(crate) trait MarkerStore {
    fn claim(&self, run: &str) -> io::Result<bool>;
}

pub(crate) struct FileMarkers(pub(crate) PathBuf);
impl MarkerStore for FileMarkers {
    fn claim(&self, run: &str) -> io::Result<bool> {
        // Invocation ids are filenames, never paths supplied by a transcript.
        if run.is_empty() || run == "." || run == ".." || run.contains(['/', '\\']) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid invocation id",
            ));
        }
        let directory = self.0.join("notified");
        std::fs::create_dir_all(&directory)?;
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(run))
        {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(error),
        }
    }
}

#[derive(Default)]
pub(crate) struct TurnCache {
    entries: HashMap<PathBuf, (TurnStamp, Vec<multi_link_model::Turn>)>,
}
#[derive(PartialEq, Eq)]
struct TurnStamp {
    len: u64,
    modified: SystemTime,
    device: u64,
    inode: u64,
    changed: (i64, i64),
    mode: u32,
    uid: u32,
}
impl TurnCache {
    pub(crate) fn retain_sessions(&mut self, root: &Path, sessions: &[Session]) {
        let live: HashSet<_> = sessions
            .iter()
            .filter(|s| s.harness == Harness::Codex)
            .filter_map(|s| s.transcript.as_deref())
            .map(|path| root.join(path))
            .collect();
        self.entries.retain(|path, _| live.contains(path));
    }

    fn said(&mut self, path: &Path) -> Option<String> {
        graph::said(
            self.get(path)?
                .iter()
                .rev()
                .find(|turn| turn.completed_at.is_some()),
        )
    }

    fn get(&mut self, path: &Path) -> Option<&[multi_link_model::Turn]> {
        self.get_with(path, raw_turns)
    }

    fn get_with(
        &mut self,
        path: &Path,
        read: impl FnOnce(&Path) -> io::Result<Vec<multi_link_model::Turn>>,
    ) -> Option<&[multi_link_model::Turn]> {
        use std::os::unix::fs::MetadataExt;
        let stamp = std::fs::metadata(path).and_then(|m| {
            Ok(TurnStamp {
                len: m.len(),
                modified: m.modified()?,
                device: m.dev(),
                inode: m.ino(),
                changed: (m.ctime(), m.ctime_nsec()),
                mode: m.mode(),
                uid: m.uid(),
            })
        });
        let Ok(stamp) = stamp else {
            self.entries.remove(path);
            return None;
        };
        if !self.entries.get(path).is_some_and(|e| e.0 == stamp) {
            self.entries.remove(path);
            let turns = read(path).ok()?;
            self.entries.insert(path.to_owned(), (stamp, turns));
        }
        self.entries.get(path).map(|entry| entry.1.as_slice())
    }
}

/// Full-refresh links, before row visibility, nesting and time window.
pub(crate) fn done_runs(
    root: &Path,
    repo: &str,
    sessions: &[Session],
    links: &[multi_link_model::Link],
    cache: &mut TurnCache,
) -> Vec<DoneRun> {
    let order =
        |link: &multi_link_model::Link| (link.at, link.invocation.clone(), link.parent.clone());
    let mut owned: Vec<_> = links
        .iter()
        .filter(|link| {
            !link.inherited
                && matches!(link.r#match, Match::Exact | Match::Heuristic)
                && link.child.is_some()
                && sessions
                    .iter()
                    .any(|s| s.id == link.parent && s.harness == Harness::Claude && s.repo == repo)
        })
        .collect();
    owned.sort_by_key(|link| order(link));
    // One hand-off, one alert, also if a copy cannot be told from the original.
    owned.dedup_by(|a, b| a.invocation == b.invocation);
    owned
        .iter()
        .filter_map(|link| {
            let child = link.child.as_deref()?;
            let path = sessions
                .iter()
                .find(|s| s.id == child && s.harness == Harness::Codex)
                .and_then(|s| s.transcript.as_deref());
            let next = owned
                .iter()
                .filter(|other| other.child.as_deref() == Some(child) && order(other) > order(link))
                .map(|other| other.at)
                .min();
            // The graph's G4 window is half-open, selected by turn start, and only
            // task_complete (not session state or silence) supplies completion.
            let turns = path.and_then(|path| cache.get(&root.join(path)));
            let last = turns
                .into_iter()
                .flatten()
                .filter(|turn| turn.start >= link.at && next.is_none_or(|end| turn.start < end))
                .max_by_key(|turn| turn.start);
            let prompt = turns
                .into_iter()
                .flatten()
                .filter(|turn| turn.start >= link.at && next.is_none_or(|end| turn.start < end))
                .find_map(|turn| turn.prompt.clone());
            Some(DoneRun {
                run: link.invocation.clone(),
                id: child.into(),
                step: link.step.clone(),
                parent: Some(link.parent.clone()),
                repo: repo.into(),
                prompt,
                at: Some(link.at),
                likely: link.r#match == Match::Heuristic,
                said: graph::said(last),
                done: last.is_some_and(|turn| turn.completed_at.is_some()),
                completed_at: last.and_then(|turn| turn.completed_at),
            })
        })
        .collect()
}

pub(crate) trait WatchRuntime {
    fn parent(&self) -> u32;
    fn elapsed(&self) -> Duration;
    fn now(&self) -> Result<Timestamp, WatchError>;
    fn wait(&mut self, duration: Duration);
    fn reader_open(&self) -> Option<bool> {
        None
    }
}

pub(crate) struct Runtime {
    pub(crate) start: Instant,
    pub(crate) fixed_now: Option<Timestamp>,
}
impl WatchRuntime for Runtime {
    fn parent(&self) -> u32 {
        #[cfg(unix)]
        {
            std::os::unix::process::parent_id()
        }
        #[cfg(not(unix))]
        {
            // Parent checking is Unix-only; teardown owns the watcher elsewhere.
            0
        }
    }
    fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
    fn now(&self) -> Result<Timestamp, WatchError> {
        self.fixed_now.map_or_else(super::clock_now, Ok)
    }
    fn wait(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// Build separate comparison keys for emission (words included) and pacing.
fn without_times(value: &mut serde_json::Value, phrases: bool) {
    match value {
        serde_json::Value::Object(fields) => {
            fields.remove("now");
            if !phrases {
                fields.remove("phrase");
            }
            for field in fields.values_mut() {
                without_times(field, phrases);
            }
        }
        serde_json::Value::Array(items) => items
            .iter_mut()
            .for_each(|item| without_times(item, phrases)),
        _ => {}
    }
}

#[cfg(test)]
fn watch(
    out: &mut impl Write,
    runtime: &mut impl WatchRuntime,
    parent: u32,
    mut pass: impl FnMut(Timestamp) -> Result<serde_json::Value, WatchError>,
) -> Result<(), WatchError> {
    watch_passes(
        out,
        runtime,
        parent,
        false,
        &FileMarkers(PathBuf::new()),
        |now| Ok((pass(now)?, Vec::new())),
    )
}

fn write_line(out: &mut impl Write, value: &impl Serialize) -> Result<(), WatchError> {
    serde_json::to_writer(&mut *out, value)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

/// Shared report/tick/error transition for all report watchers.
#[derive(Default)]
pub(crate) struct WatchState {
    previous: Option<serde_json::Value>,
    pace_previous: Option<serde_json::Value>,
    unchanged: usize,
}
impl WatchState {
    pub(crate) fn step(&mut self, now: Timestamp, value: serde_json::Value) -> serde_json::Value {
        let mut key = value.clone();
        without_times(&mut key, true);
        let mut pace_key = value.clone();
        without_times(&mut pace_key, false);
        let quiet = self.pace_previous.as_ref() == Some(&pace_key);
        let same = self.previous.as_ref() == Some(&key);
        if quiet && value["running"] != true {
            self.unchanged = self.unchanged.saturating_add(1);
        } else {
            self.unchanged = 0;
        }
        let line = if same {
            serde_json::json!({"v":1,"tick":now})
        } else {
            value
        };
        self.previous = Some(key);
        self.pace_previous = Some(pace_key);
        line
    }

    pub(crate) fn period(&self) -> Duration {
        Duration::from_secs(if self.unchanged >= 10 { 10 } else { 3 })
    }

    fn reader_period(&self, open: Option<bool>) -> Duration {
        if open == Some(false) {
            Duration::from_secs(10)
        } else {
            self.period()
        }
    }

    pub(crate) fn error(&mut self, error: WatchError) -> serde_json::Value {
        self.previous = None;
        self.pace_previous = None;
        self.unchanged = 0;
        serde_json::json!({"v":1,"error":error.to_string()})
    }
}

pub(crate) fn watch_passes(
    out: &mut impl Write,
    runtime: &mut impl WatchRuntime,
    parent: u32,
    notify: bool,
    markers: &impl MarkerStore,
    mut pass: impl FnMut(Timestamp) -> Result<(serde_json::Value, Vec<DoneRun>), WatchError>,
) -> Result<(), WatchError> {
    let mut state = WatchState::default();
    let mut known = HashMap::new();
    // Done before this watcher looked: continuing that Codex session by hand is not news.
    let mut old = std::collections::HashSet::new();
    let mut baseline = None;
    while parent != 1 && runtime.parent() == parent {
        let tick_start = runtime.elapsed();
        let result = runtime
            .now()
            .and_then(|now| pass(now).map(|value| (now, value)));
        if runtime.parent() != parent {
            break;
        }
        match result {
            Ok((now, (value, runs))) => {
                let first_success = baseline.is_none();
                let baseline = *baseline.get_or_insert(now);
                let mut claim_error = None;
                if notify {
                    for run in runs {
                        let key = (run.run.clone(), run.id.clone());
                        let before = known.insert(key.clone(), run.done);
                        if run.done
                            && before.is_none()
                            && (first_success || run.completed_at.is_none_or(|at| at <= baseline))
                        {
                            old.insert(key.clone());
                        }
                        if !run.done
                            || first_success
                            || old.contains(&key)
                            || !(before == Some(false)
                                || (before.is_none()
                                    && run.completed_at.is_some_and(|at| at > baseline)))
                        {
                            continue;
                        }
                        match markers.claim(&run.run) {
                            Ok(true) => {
                                #[derive(Serialize)]
                                struct Event<'a> {
                                    kind: &'static str,
                                    run: &'a str,
                                    id: &'a str,
                                    step: &'a Option<String>,
                                    said: Option<String>,
                                    parent: &'a Option<String>,
                                    #[serde(flatten)]
                                    words: multi_link_core::completion::CompletionWords,
                                }
                                #[derive(Serialize)]
                                struct Line<'a> {
                                    v: u8,
                                    event: Event<'a>,
                                }
                                write_line(
                                    out,
                                    &Line {
                                        v: 1,
                                        event: Event {
                                            kind: "codex_done",
                                            run: &run.run,
                                            id: &run.id,
                                            step: &run.step,
                                            parent: &run.parent,
                                            words: multi_link_core::completion::words(
                                                &run.repo,
                                                run.step.as_deref(),
                                                run.prompt.as_deref(),
                                                run.at,
                                                run.completed_at,
                                                run.likely,
                                                run.said.as_deref(),
                                            ),
                                            said: run
                                                .said
                                                .map(|text| text.chars().take(120).collect()),
                                        },
                                    },
                                )?;
                            }
                            Ok(false) => {}
                            Err(error) => {
                                claim_error = Some(error);
                            }
                        }
                    }
                }
                let line = match claim_error {
                    Some(error) => state.error(error.into()),
                    None => state.step(now, value),
                };
                write_line(out, &line)?;
            }
            Err(error) => {
                write_line(out, &state.error(error))?;
            }
        }
        runtime.wait(
            state
                .reader_period(runtime.reader_open())
                .saturating_sub(runtime.elapsed() - tick_start),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use multi_link_core::{FixtureProcessProbe, Options, Scanner};
    use multi_link_model::Row;
    use std::fs;

    #[test]
    fn idle_pick_ignores_folded_codex_runs_and_retains_deep_working_family() {
        use multi_link_model::Status;
        let mut refresh = fixture();
        let mut base = sample(&refresh);
        base.children.clear();
        base.started_by = None;
        base.status = Status::Idle;
        base.status_since = Some(refresh.overview.now);
        let mut rows: Vec<_> = (0..4)
            .map(|i| {
                let mut r = base.clone();
                r.id = format!("idle-{i}");
                r
            })
            .collect();
        let mut run = base.clone();
        run.id = "folded-run".into();
        run.harness = Harness::Codex;
        rows[3].children = vec![run];
        set_rows(&mut refresh, rows.clone());
        let folded = view::idle_folds(
            refresh
                .overview
                .repos
                .iter()
                .find(|g| g.repo == REPO)
                .unwrap(),
            refresh.overview.now,
        );
        assert_eq!(folded, HashSet::from(["idle-3".to_string()]));
        // C2 must close through two idle ancestors and leave three standalone picks.
        rows[3].started_by = Some("root".into());
        rows[3].children[0].status = Status::Working;
        let mut root = base;
        root.id = "root".into();
        root.children = vec![rows.pop().unwrap()];
        rows.push(root);
        set_rows(&mut refresh, rows);
        let projected = serde_json::to_value(projected(&refresh)).unwrap();
        assert!(
            projected["sections"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|s| s["rows"].as_array().unwrap())
                .all(|r| r.get("folded").is_none())
        );
    }

    #[test]
    fn idle_wire_keeps_all_rows_and_only_marks_extra_idle() {
        let mut refresh = fixture();
        let base = sample(&refresh);
        let rows = (0..8)
            .map(|i| {
                let mut row = base.clone();
                row.id = format!("idle-{i}");
                row.children.clear();
                row.started_by = None;
                row.status = multi_link_model::Status::Idle;
                row.status_since = Some(
                    Timestamp::from_epoch_ms(refresh.overview.now.epoch_ms() - i * 60_000).unwrap(),
                );
                row
            })
            .collect();
        set_rows(&mut refresh, rows);
        let value = serde_json::to_value(projected(&refresh)).unwrap();
        let rows: Vec<_> = value["sections"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["rows"].as_array().unwrap())
            .collect();
        assert_eq!(rows.len(), 8);
        for row in rows {
            let i: usize = row["id"]
                .as_str()
                .unwrap()
                .strip_prefix("idle-")
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(
                row.get("folded"),
                (i >= 3).then_some(&serde_json::Value::Bool(true))
            );
        }
    }

    #[test]
    fn running_subagents_reach_the_wire_only_while_they_run() {
        use multi_link_model::{Status, SubagentsRunning};
        let mut refresh = fixture();
        let mut parent = sample(&refresh);
        parent.children.clear();
        parent.state = State::Idle;
        parent.status = Status::Working;
        let mut child = parent.clone();
        child.id = "nested".into();
        child.started_by = Some(parent.id.clone());
        child.subagents_running = Some(SubagentsRunning {
            count: 4,
            since: refresh.overview.now,
            oldest_activity: Some(refresh.overview.now),
        });
        parent.children = vec![child];
        let now = refresh.overview.now;
        set_rows(&mut refresh, vec![parent]);
        let value = serde_json::to_value(projected(&refresh)).unwrap();
        let rows: Vec<_> = value["sections"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["rows"].as_array().unwrap())
            .collect();
        let row = |id: &str| *rows.iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(
            row("nested")["subagents_running"],
            serde_json::json!({"count":4,"since":now,"phrase":"working · 1 min"})
        );
        assert_eq!(row("nested")["depth"], 1);
        assert!(row(OWNER).get("subagents_running").is_none());
    }

    #[test]
    fn watch_repeats_the_report_when_the_subagent_minute_changes() {
        // Clients word the age from the report clock. While only subagents write,
        // nothing else in the report moves, so a plain tick would freeze it.
        let mut state = WatchState::default();
        let start = Timestamp::parse("2026-12-28T20:00:00Z").unwrap();
        let at = |s: i64| Timestamp::from_epoch_ms(start.epoch_ms() + s * 1000).unwrap();
        let report = |now: Timestamp, running: bool| {
            let mut row = serde_json::json!({"phrase":"working"});
            if running {
                row["subagents_running"] = serde_json::json!({"count":1,"since":start,"phrase":view::subagent_phrase(start, now)});
            }
            serde_json::json!({"now":now,"repos":[{"rows":[row]}]})
        };
        for (seconds, whole) in [
            (0, true),
            (3, false),
            (119, false),
            (120, true),
            (179, false),
            (180, true),
            (3600, true),
            (3720, false),
            (7200, true),
        ] {
            let line = state.step(at(seconds), report(at(seconds), true));
            assert_eq!(line.get("repos").is_some(), whole, "second {seconds}");
        }
        assert!(
            state
                .step(at(7203), report(at(7203), false))
                .get("repos")
                .is_some()
        );
        // Without subagents the age of other phrases still causes no report.
        assert!(
            state
                .step(at(9999), report(at(9999), false))
                .get("tick")
                .is_some()
        );
    }

    #[test]
    fn clock_only_phrase_change_sends_report_without_resetting_quiet_pace() {
        let mut state = WatchState::default();
        let start = Timestamp::parse("2026-12-28T20:00:00Z").unwrap();
        let report = |now, phrase| {
            serde_json::json!({"now":now,"running":false,
            "repos":[{"rows":[{"children":[{"children":[{"phrase":phrase}]}]}]}]})
        };
        state.step(start, report(start, "approve · 2 min"));
        for _ in 0..10 {
            state.step(start, report(start, "approve · 2 min"));
        }
        let later = Timestamp::from_epoch_ms(start.epoch_ms() + 60_000).unwrap();
        let expected = report(later, "approve · 3 min");
        assert_eq!(state.step(later, expected.clone()), expected);
        assert_eq!(state.period(), Duration::from_secs(10));
        assert_eq!(
            state.step(later, report(later, "approve · 3 min")),
            serde_json::json!({"v":1,"tick":later})
        );
    }

    #[test]
    fn reader_pacing_keeps_old_readers_and_checks_closed_work_every_ten_seconds() {
        let mut state = WatchState::default();
        let now = Timestamp::parse("2026-12-28T20:00:00Z").unwrap();
        state.step(now, serde_json::json!({"running":true}));
        assert_eq!(state.reader_period(None), Duration::from_secs(3));
        assert_eq!(state.reader_period(Some(false)), Duration::from_secs(10));
        assert_eq!(state.reader_period(Some(true)), Duration::from_secs(3));
    }

    #[test]
    fn quiet_watch_cadence_resets_on_changes_work_errors_and_recovery() {
        let mut state = WatchState::default();
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let quiet = serde_json::json!({"now":now,"phrase":"one","running":false,"repos":[]});
        state.step(now, quiet.clone());
        assert_eq!(state.period(), Duration::from_secs(3));
        for n in 1..=10 {
            state.step(now, quiet.clone());
            assert_eq!(
                state.period(),
                Duration::from_secs(if n < 10 { 3 } else { 10 })
            );
        }
        let working = serde_json::json!({"running":true,"repos":[]});
        for _ in 0..15 {
            state.step(now, working.clone());
        }
        assert_eq!(state.period(), Duration::from_secs(3));
        for _ in 0..11 {
            state.step(now, quiet.clone());
        }
        assert_eq!(state.period(), Duration::from_secs(10));
        state.error(io::Error::other("test").into());
        assert_eq!(state.period(), Duration::from_secs(3));
        state.step(now, quiet);
        assert_eq!(state.period(), Duration::from_secs(3));
    }

    #[test]
    fn watch_error_resets_previous_report_without_a_clock() {
        let mut state = WatchState::default();
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let report = serde_json::json!({"v":1,"repos":[]});
        assert_eq!(state.step(now, report.clone()), report);
        assert_eq!(
            state.step(now, report.clone()),
            serde_json::json!({"v":1,"tick":now})
        );
        assert_eq!(
            state.error(io::Error::other("scan failed").into()),
            serde_json::json!({"v":1,"error":"scan failed"})
        );
        assert_eq!(state.step(now, report.clone()), report);
    }

    const REPO: &str = "/home/dev/repo-m";
    const OWNER: &str = "14110000-0000-4000-8000-000000001411";

    fn fixture() -> Box<Refresh> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-phase14");
        let options = Options {
            state_dir: super::super::state_dir(&root),
            now: Timestamp::parse("2026-11-10T22:20:00Z").unwrap(),
            since: Some(Duration::from_secs(7200)),
            repo_mode: RepoMode::Fixture,
            probe: &FixtureProcessProbe,
        };
        super::super::tui::refresh_with_live(&mut Scanner::default(), &root, &options, None, false)
            .unwrap()
    }

    fn projected(refresh: &Refresh) -> Rows {
        project(refresh, Path::new(REPO), RepoMode::Fixture)
    }

    fn sample(refresh: &Refresh) -> SessionRow {
        view::sessions(
            refresh
                .overview
                .repos
                .iter()
                .find(|g| g.repo == REPO)
                .unwrap(),
        )
        .find(|r| r.id == OWNER)
        .unwrap()
        .clone()
    }

    fn set_rows(refresh: &mut Refresh, rows: Vec<SessionRow>) {
        refresh
            .overview
            .repos
            .iter_mut()
            .find(|g| g.repo == REPO)
            .unwrap()
            .rows = rows.into_iter().map(Row::Session).collect();
    }

    #[test]
    fn dashboard_rows_and_home_share_quiet_boundaries_and_keep_ancestors() {
        use multi_link_model::Status;
        for (status, age, since_age, expected) in [
            (Status::Idle, 3600, Some(3600), true),
            (Status::Idle, 3601, Some(3601), false),
            (Status::NeedsYou, 10800, Some(10800), true),
            (Status::Working, 10800, None, true),
            (Status::Stuck, 3601, Some(3601), false),
            (Status::Idle, 10800, Some(60), true),
            (Status::Idle, 60, Some(10800), true),
        ] {
            let mut refresh = fixture();
            let now = refresh.overview.now;
            let ago =
                |seconds: i64| Timestamp::from_epoch_ms(now.epoch_ms() - seconds * 1000).unwrap();
            let mut row = sample(&refresh);
            row.status = status;
            row.last_activity = ago(age);
            row.status_since = since_age.map(ago);
            row.children.clear();
            row.activity.clear(); // record-only rows must obey the same rule
            set_rows(&mut refresh, vec![row]);
            let wire = projected(&refresh);
            assert_eq!(
                wire.sections.iter().flat_map(|s| &s.rows).count(),
                usize::from(expected),
                "{status:?}, {age}"
            );
            let home = multi_link_tui::selectable_home(&refresh.overview, &Default::default());
            assert_eq!(
                home.iter().any(|(repo, _)| *repo == REPO),
                expected,
                "home {status:?}, {age}"
            );
        }
        let mut refresh = fixture();
        let mut parent = sample(&refresh);
        let mut child = parent.clone();
        child.id = "visible-child".into();
        child.harness = Harness::Codex;
        child.status = Status::Working;
        child.children.clear();
        parent.status = Status::Idle;
        parent.last_activity =
            Timestamp::from_epoch_ms(refresh.overview.now.epoch_ms() - 10_800_000).unwrap();
        parent.status_since = Some(parent.last_activity);
        parent.children = vec![child];
        set_rows(&mut refresh, vec![parent]);
        let wire = projected(&refresh);
        let rows: Vec<_> = wire.sections.iter().flat_map(|s| &s.rows).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, OWNER);
        assert_eq!(rows[0].children[0].id, "visible-child");
        // Filtering is a projection; history remains complete.
        assert_eq!(
            view::sessions(
                refresh
                    .overview
                    .repos
                    .iter()
                    .find(|g| g.repo == REPO)
                    .unwrap()
            )
            .count(),
            2
        );
    }

    #[test]
    fn started_claude_child_is_its_own_row_in_its_state_section() {
        let mut refresh = fixture();
        let mut parent = sample(&refresh);
        let mut child = parent.clone();
        child.id = "started-claude-child".into();
        child.started_by = Some(parent.id.clone());
        child.state = State::Waiting;
        child.children.clear();
        parent.children = vec![child];
        set_rows(&mut refresh, vec![parent]);
        let rows = projected(&refresh);
        assert_eq!(rows.sections[0].rows.len(), 1);
        assert_eq!(rows.sections[0].rows[0].id, OWNER);
        assert!(rows.sections[0].rows[0].children.is_empty());
        assert_eq!(rows.sections[1].rows.len(), 1);
        assert_eq!(rows.sections[1].rows[0].id, "started-claude-child");
        assert!(rows.sections[2].rows.is_empty());
    }

    #[test]
    fn unlinked_handoff_has_words_and_no_child() {
        let mut refresh = fixture();
        let mut parent = sample(&refresh);
        let mut link = refresh
            .links
            .links
            .iter()
            .find(|l| l.parent == OWNER)
            .unwrap()
            .clone();
        link.r#match = Match::Unlinked;
        link.child = None;
        link.candidates.clear();
        link.step = Some("16.1".into());
        refresh.links.links = vec![link];
        parent.children.clear();
        set_rows(&mut refresh, vec![parent]);
        let rows = projected(&refresh);
        let row = &rows.sections[0].rows[0];
        assert!(row.children.is_empty());
        assert_eq!(row.handoffs.len(), 1);
        assert_eq!(row.handoffs[0].step.as_deref(), Some("16.1"));
        assert_eq!(row.handoffs[0].outcome, "no codex run found");
        assert!(row.handoffs[0].candidates.is_empty());
    }

    #[test]
    fn flat_newest_first_then_id_and_no_imports() {
        let mut refresh = fixture();
        let mut owner = sample(&refresh);
        owner.children.clear();
        let mut newer = owner.clone();
        newer.id = "b-newer".into();
        newer.started_at = refresh.overview.now;
        let mut tied = newer.clone();
        tied.id = "a-tied".into();
        tied.started_by = Some(owner.id.clone());
        newer.children = vec![tied];
        let mut imported = owner.clone();
        imported.id = "imported".into();
        imported.imported = true;
        set_rows(&mut refresh, vec![owner, newer, imported]);
        let rows = projected(&refresh);
        assert_eq!(
            rows.sections[0]
                .rows
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["a-tied", "b-newer", OWNER]
        );
    }

    #[test]
    fn hidden_parent_promotes_codex_but_preserves_placing_step_and_label() {
        let mut refresh = fixture();
        let mut parent = sample(&refresh);
        let child_id = parent.children[0].id.clone();
        parent.imported = true;
        set_rows(&mut refresh, vec![parent]);
        let rows = projected(&refresh);
        let rows: Vec<_> = rows.sections.iter().flat_map(|s| &s.rows).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, child_id);
        assert_eq!(rows[0].step.as_deref(), Some("2.3"));
        assert_eq!(rows[0].label, "step 2.3");
        assert!(rows[0].children.is_empty());
    }

    #[test]
    fn interrupted_nested_codex_keeps_ended_phrase_while_folding() {
        let mut refresh = fixture();
        let now = refresh.overview.now;
        let mut parent = sample(&refresh);
        let child = &mut parent.children[0];
        child.state = State::Finished;
        child.state_evidence = multi_link_model::StateEvidence::TurnAborted;
        child.status = multi_link_model::Status::Ended;
        child.status_since = Some(now);
        // The clock is the reader's own, so the test must not assume a time zone.
        let expected = view::status(child, now, view::local_offset(now));
        assert!(expected.starts_with("ended ") && expected.ends_with('m'));
        set_rows(&mut refresh, vec![parent]);
        let rows = projected(&refresh);
        let child = &rows
            .sections
            .iter()
            .flat_map(|s| &s.rows)
            .next()
            .unwrap()
            .children[0];
        assert_eq!(child.status, multi_link_model::Status::Ended);
        assert_eq!(child.phrase, expected);
    }

    #[test]
    fn rows_labels_and_phrases_equal_public_repo_view_functions() {
        let refresh = fixture();
        for group in &refresh.overview.repos {
            let rows = project(&refresh, Path::new(&group.repo), RepoMode::Fixture);
            let expected: Vec<_> = view::sessions(group)
                .filter(|r| multi_link_model::rules::row_visible(r, refresh.overview.now))
                .collect();
            let actual_count: usize = rows
                .sections
                .iter()
                .flat_map(|s| &s.rows)
                .map(|r| 1 + r.children.len())
                .sum();
            assert_eq!(actual_count, expected.len(), "{}", group.repo);
            for row in rows.sections.iter().flat_map(|s| &s.rows) {
                let source = expected.iter().find(|r| r.id == row.id).unwrap();
                assert_eq!(row.label, view::home_label(group, source));
                assert_eq!(
                    row.phrase,
                    view::status(
                        source,
                        refresh.overview.now,
                        view::local_offset(refresh.overview.now)
                    )
                );
                for child in &row.children {
                    let source = expected.iter().find(|r| r.id == child.id).unwrap();
                    assert_eq!(child.label, view::home_label(group, source));
                    let status = if multi_link_model::rules::fold_run(source.status) {
                        multi_link_model::Status::Ended
                    } else {
                        source.status
                    };
                    assert_eq!(
                        child.phrase,
                        view::status_phrase(
                            status,
                            source.needs,
                            source.harness,
                            source.status_since,
                            refresh.overview.now,
                            view::local_offset(refresh.overview.now)
                        )
                    );
                }
            }
        }
    }

    #[test]
    fn turn_cache_reads_original_said_from_compressed_rollouts() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../fixtures/sessions-phase9/.codex/sessions/2026/11/09/rollout-2026-11-09T09-00-45-91c00001-0000-4000-8000-000091c00001.jsonl.zst"
        );
        assert_eq!(TurnCache::default().said(&path).as_deref(), Some("<text>"));
    }

    #[test]
    fn turn_cache_detects_restored_mtime_rewrites_and_replacement() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("rollout");
        fs::write(&path, "one").unwrap();
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        let reads = std::cell::Cell::new(0);
        let at = Timestamp::parse("2026-12-28T20:00:00Z").unwrap();
        let read = |path: &Path| {
            reads.set(reads.get() + 1);
            Ok(vec![multi_link_model::Turn {
                start: at,
                aborted_at: None,
                completed_at: Some(at),
                last_record_at: at,
                prompt: None,
                last_agent_message: Some(fs::read_to_string(path)?),
            }])
        };
        let mut cache = TurnCache::default();
        assert_eq!(
            cache.get_with(&path, read).unwrap()[0]
                .last_agent_message
                .as_deref(),
            Some("one")
        );
        fs::write(&path, "two").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert_eq!(
            cache.get_with(&path, read).unwrap()[0]
                .last_agent_message
                .as_deref(),
            Some("two")
        );
        let replacement = path.with_extension("new");
        fs::write(&replacement, "tri").unwrap();
        fs::File::options()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        fs::rename(replacement, &path).unwrap();
        assert_eq!(
            cache.get_with(&path, read).unwrap()[0]
                .last_agent_message
                .as_deref(),
            Some("tri")
        );
        cache.get_with(&path, read).unwrap();
        assert_eq!(reads.get(), 3);
    }

    #[test]
    fn turn_cache_shares_parses_and_reads_growth_and_new_mtime() {
        use std::cell::Cell;
        use std::fs::{File, FileTimes, OpenOptions};

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("rollout-synthetic.jsonl");
        fs::write(&path, "first").unwrap();
        let reads = Cell::new(0);
        let at = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let read = |path: &Path| {
            reads.set(reads.get() + 1);
            Ok(vec![multi_link_model::Turn {
                start: at,
                aborted_at: None,
                completed_at: Some(at),
                last_record_at: at,
                prompt: None,
                last_agent_message: Some(fs::read_to_string(path)?),
            }])
        };
        let mut cache = TurnCache::default();
        assert_eq!(
            cache.get_with(&path, read).unwrap()[0]
                .last_agent_message
                .as_deref(),
            Some("first")
        );
        assert_eq!(reads.get(), 1);
        assert_eq!(cache.said(&path).as_deref(), Some("first"));
        assert_eq!(
            graph::said(cache.get(&path).unwrap().last()).as_deref(),
            Some("first")
        );
        assert_eq!(
            cache.get_with(&path, read).unwrap()[0]
                .last_agent_message
                .as_deref(),
            Some("first")
        );
        assert_eq!(reads.get(), 1);

        OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b" second")
            .unwrap();
        assert_eq!(
            cache.get_with(&path, read).unwrap()[0]
                .last_agent_message
                .as_deref(),
            Some("first second")
        );
        assert_eq!(reads.get(), 2);
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        fs::write(&path, "third fourth").unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(FileTimes::new().set_modified(modified + Duration::from_secs(1)))
            .unwrap();
        assert_eq!(
            cache.get_with(&path, read).unwrap()[0]
                .last_agent_message
                .as_deref(),
            Some("third fourth")
        );
        assert_eq!(reads.get(), 3);
        assert_eq!(
            cache.get_with(&path, read).unwrap()[0]
                .last_agent_message
                .as_deref(),
            Some("third fourth")
        );
        assert_eq!(reads.get(), 3);
    }
}

#[cfg(test)]
mod watch_tests {
    use super::*;
    use multi_link_core::{FixtureProcessProbe, Options, Scanner};
    use serde_json::{Value, json};

    struct FakeRuntime {
        tick: u64,
        end: u64,
        initial_parent: u32,
    }
    impl WatchRuntime for FakeRuntime {
        fn parent(&self) -> u32 {
            if self.tick < self.end {
                self.initial_parent
            } else {
                99
            }
        }
        fn elapsed(&self) -> Duration {
            Duration::from_secs(self.tick * 3)
        }
        fn now(&self) -> Result<Timestamp, Box<dyn std::error::Error>> {
            Ok(Timestamp::from_epoch_ms(
                Timestamp::parse("2026-11-10T22:20:00Z").unwrap().epoch_ms()
                    + self.tick as i64 * 3000,
            )
            .unwrap())
        }
        fn wait(&mut self, duration: Duration) {
            assert_eq!(duration, Duration::from_secs(3));
            self.tick += 1;
        }
    }
    #[derive(Default)]
    struct Output {
        bytes: Vec<u8>,
        flushes: usize,
        flushed: std::rc::Rc<std::cell::Cell<usize>>,
    }
    impl io::Write for Output {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            self.flushes += 1;
            self.flushed.set(self.flushes);
            Ok(())
        }
    }
    fn object() -> Value {
        serde_json::from_str(include_str!(
            "../../../fixtures/expected/menubar/multi-repo.json"
        ))
        .unwrap()
    }
    #[test]
    fn watch_loop_scripted_clock_quiet_work_change_error_and_recovery() {
        struct Clock {
            elapsed: Duration,
            waits: Vec<Duration>,
        }
        impl WatchRuntime for Clock {
            fn parent(&self) -> u32 {
                if self.waits.len() < 29 { 42 } else { 99 }
            }
            fn elapsed(&self) -> Duration {
                self.elapsed
            }
            fn now(&self) -> Result<Timestamp, WatchError> {
                Ok(Timestamp::from_epoch_ms(self.elapsed.as_millis() as i64)?)
            }
            fn wait(&mut self, wait: Duration) {
                self.waits.push(wait);
                self.elapsed += wait;
            }
        }
        let mut clock = Clock {
            elapsed: Duration::ZERO,
            waits: vec![],
        };
        let mut output = Vec::new();
        let mut n = 0;
        let state = tempfile::tempdir().unwrap();
        watch_passes(
            &mut output,
            &mut clock,
            42,
            false,
            &FileMarkers(state.path().to_owned()),
            |now| {
                let tick = n;
                n += 1;
                if tick == 26 {
                    return Err(io::Error::other("scripted error").into());
                }
                let report = json!({
                    "v": 1, "now": now, "running": tick == 12 || tick == 13,
                    "repos": [], "phrase": tick.to_string()
                });
                Ok((report, vec![]))
            },
        )
        .unwrap();
        let mut expected = vec![Duration::from_secs(3); 29];
        for n in [10, 11, 24, 25] {
            expected[n] = Duration::from_secs(10);
        }
        assert_eq!(clock.waits, expected);
        let lines: Vec<Value> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines[12]["now"], json!("1970-01-01T00:00:50.000Z"));
        assert_eq!(lines[26]["error"], "scripted error");
        assert_eq!(lines[27]["now"], json!("1970-01-01T00:01:49.000Z"));
    }

    #[test]
    fn watch_all_phrase_changes_are_sent_and_flushed() {
        let mut output = Output::default();
        let mut runtime = FakeRuntime {
            tick: 0,
            end: 13,
            initial_parent: 42,
        };
        let mut passes = 0;
        let flushed = output.flushed.clone();
        watch(&mut output, &mut runtime, 42, |now| {
            assert_eq!(flushed.get(), passes);
            let mut value = object();
            value["now"] = json!(now);
            for repo in value["repos"].as_array_mut().unwrap() {
                for row in repo["rows"].as_array_mut().unwrap() {
                    row["phrase"] = json!(format!("row {passes}"));
                    for child in row["children"].as_array_mut().unwrap() {
                        child["phrase"] = json!(format!("child {passes}"));
                    }
                }
            }
            if passes >= 1 {
                value["repos"][1]["rows"][1]["children"][0]["state"] = json!("waiting");
            }
            passes += 1;
            Ok(value)
        })
        .unwrap();
        let lines: Vec<Value> = String::from_utf8(output.bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            lines.iter().filter(|v| v.get("repos").is_some()).count(),
            13
        );
        assert_eq!(
            lines[0]["repos"][1]["rows"][1]["children"][0]["state"],
            "busy"
        );
        assert_eq!(
            lines[1]["repos"][1]["rows"][1]["children"][0]["state"],
            "waiting"
        );
        assert_eq!(lines.len(), 13);
        assert_eq!(lines[2]["now"], "2026-11-10T22:20:06.000Z");
        assert_eq!(lines[12]["now"], "2026-11-10T22:20:36.000Z");
        for line in &lines {
            assert_eq!(line["v"], 1);
        }
        assert_eq!(output.flushes, 13);
        assert_eq!(passes, 13);
    }
    #[test]
    fn watch_errors_continue_and_unchanged_success_restores_data() {
        let mut output = Output::default();
        let mut runtime = FakeRuntime {
            tick: 0,
            end: 4,
            initial_parent: 42,
        };
        let mut passes = 0;
        watch(&mut output, &mut runtime, 42, |_| {
            passes += 1;
            if passes == 1 || passes == 3 {
                Err(io::Error::other("broken \"pass\"\nretry").into())
            } else {
                Ok(object())
            }
        })
        .unwrap();
        let lines: Vec<Value> = String::from_utf8(output.bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], json!({"v": 1, "error": "broken \"pass\"\nretry"}));
        assert_eq!(lines[1], object());
        assert_eq!(lines[2], lines[0]);
        assert_eq!(lines[3], object());
        assert_eq!(output.flushes, 4);
    }
    #[test]
    fn watch_parent_one_exits_before_clock_or_pass() {
        let mut output = Output::default();
        let mut runtime = FakeRuntime {
            tick: 0,
            end: 5,
            initial_parent: 1,
        };
        watch(&mut output, &mut runtime, 1, |_| {
            panic!("orphan must not refresh")
        })
        .unwrap();
        assert!(output.bytes.is_empty());
        assert_eq!(runtime.tick, 0);
    }
    fn replay(notify: bool, store: &impl MarkerStore) -> String {
        let script: Value = serde_json::from_str(include_str!(
            "../../../fixtures/expected/menubar/watch-script.json"
        ))
        .unwrap();
        let ticks = script["ticks"].as_array().unwrap();
        let mut runtime = FakeRuntime {
            tick: 0,
            end: ticks.len() as u64,
            initial_parent: 42,
        };
        let mut output = Output::default();
        let mut index = 0;
        watch_passes(&mut output, &mut runtime, 42, notify, store, |now| {
            let tick = &ticks[index];
            index += 1;
            assert_eq!(
                Timestamp::parse(tick["now"].as_str().unwrap()).unwrap(),
                now
            );
            if let Some(error) = tick["error"].as_str() {
                return Err(io::Error::other(error).into());
            }
            let report = json!({"v":1,"now":now,"waiting":0,"running":false,"repos":[]});
            Ok((
                report,
                serde_json::from_value(tick["runs"].clone()).unwrap(),
            ))
        })
        .unwrap();
        String::from_utf8(output.bytes).unwrap()
    }

    #[test]
    fn watch_scripts_match_byte_for_byte_with_and_without_notify() {
        let temp = tempfile::tempdir().unwrap();
        let store = FileMarkers(temp.path().to_owned());
        assert_eq!(
            replay(false, &store),
            include_str!("../../../fixtures/expected/menubar/watch-tick.jsonl")
        );
        assert!(!temp.path().join("notified").exists());
        assert_eq!(
            replay(true, &store),
            include_str!("../../../fixtures/expected/menubar/watch-codex-done.jsonl")
        );
        assert_eq!(
            std::fs::read_dir(temp.path().join("notified"))
                .unwrap()
                .count(),
            2
        );
        // Permanent markers suppress a second watcher even after its own baseline.
        assert_eq!(
            replay(true, &store),
            include_str!("../../../fixtures/expected/menubar/watch-tick.jsonl")
        );
    }

    fn transition(store: &impl MarkerStore, out: &mut impl Write) -> Result<(), WatchError> {
        let mut runtime = FakeRuntime {
            tick: 0,
            end: 7,
            initial_parent: 42,
        };
        let mut tick = 0;
        watch_passes(out, &mut runtime, 42, true, store, |_| {
            let current = tick;
            tick += 1;
            if current == 2 {
                return Err(io::Error::other("failed scan").into());
            }
            let runs = if current == 1 || current == 3 {
                vec![]
            } else {
                vec![DoneRun {
                    run: "invocation".into(),
                    id: "child".into(),
                    step: None,
                    said: Some("é".repeat(121)),
                    parent: None,
                    repo: String::new(),
                    prompt: None,
                    at: None,
                    likely: false,
                    done: current >= 4,
                    completed_at: None,
                }]
            };
            Ok((object(), runs))
        })
    }

    #[test]
    fn closed_watch_notifies_short_runs_after_first_success_and_never_on_restart() {
        struct ClosedClock {
            tick: u64,
        }
        impl WatchRuntime for ClosedClock {
            fn parent(&self) -> u32 {
                if self.tick < 5 { 42 } else { 99 }
            }
            fn elapsed(&self) -> Duration {
                Duration::from_secs(self.tick * 10)
            }
            fn now(&self) -> Result<Timestamp, WatchError> {
                Ok(Timestamp::from_epoch_ms(self.tick as i64 * 10_000)?)
            }
            fn wait(&mut self, wait: Duration) {
                assert_eq!(wait, Duration::from_secs(10));
                self.tick += 1;
            }
            fn reader_open(&self) -> Option<bool> {
                Some(false)
            }
        }
        let temp = tempfile::tempdir().unwrap();
        let markers = FileMarkers(temp.path().into());
        let replay = |restart: bool| {
            let mut clock = ClosedClock { tick: 0 };
            let mut output = Vec::new();
            watch_passes(&mut output, &mut clock, 42, true, &markers, |now| {
                // An unsuccessful first pass is not the notification baseline.
                if now.epoch_ms() == 0 { return Err(io::Error::other("scan failed").into()); }
                let runs = if now.epoch_ms() >= 20_000 || restart {
                    vec![serde_json::from_value(serde_json::json!({"run":"short","id":"child",
                        "step":null,"said":"done","done":true,"completed_at":"1970-01-01T00:00:15Z"}))?,
                        serde_json::from_value(serde_json::json!({"run":"old","id":"old-child",
                        "step":null,"said":null,"done":true,"completed_at":"1970-01-01T00:00:05Z"}))?]
                } else { vec![] };
                Ok((serde_json::json!({"now":now,"running":false,"repos":[]}), runs))
            }).unwrap();
            String::from_utf8(output)
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .filter(|line| line.get("event").is_some())
                .collect::<Vec<_>>()
        };
        let events = replay(false);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"]["run"], "short");
        assert!(
            replay(false).is_empty(),
            "permanent marker survives restart"
        );
        assert!(
            replay(true).is_empty(),
            "done at the baseline never notifies"
        );
    }

    /// K11: continuing a run that was already done is not a hand-off finishing.
    #[test]
    fn a_run_done_at_the_baseline_never_alerts_when_it_is_continued() {
        for first_seen in [0, 1] {
            let temp = tempfile::tempdir().unwrap();
            let markers = FileMarkers(temp.path().into());
            let mut runtime = FakeRuntime {
                tick: 0,
                end: 7,
                initial_parent: 42,
            };
            let mut tick = 0;
            let mut out = Vec::new();
            watch_passes(&mut out, &mut runtime, 42, true, &markers, |now| {
                let current = tick;
                tick += 1;
                let runs = if current < first_seen {
                    vec![]
                } else {
                    let done = current != 3;
                    let completed = if current < 3 {
                        Timestamp::from_epoch_ms(-1_000)?
                    } else {
                        now
                    };
                    vec![serde_json::from_value(
                        json!({"run":"old","id":"child","step":null,
                        "said":null,"done":done,"completed_at":done.then_some(completed)}),
                    )?]
                };
                Ok((object(), runs))
            })
            .unwrap();
            assert!(tick > 4, "the continued turn finished too");
            assert!(!String::from_utf8(out).unwrap().contains("codex_done"));
        }
    }

    #[test]
    fn readable_completion_words_table() {
        let start = Timestamp::parse("2026-12-30T10:00:00Z").unwrap();
        let long_body = "word ".repeat(40);
        let long_word = "x".repeat(200);
        let cases = [
            (
                "/work/repo",
                Some("29.11h"),
                None,
                21,
                false,
                Some("Done. More text."),
                "Codex finished · repo".to_owned(),
                "Step 29.11h · 21 min".to_owned(),
                "Done.".to_owned(),
            ),
            (
                "/work/repo",
                None,
                Some("Fix the bug"),
                0,
                false,
                None,
                "Codex finished · repo".into(),
                "“Fix the bug” · under 1 min".into(),
                "".into(),
            ),
            (
                "/work/repo",
                None,
                None,
                65,
                true,
                Some(
                    "# Summary\n```rust\nwrong();\n```\n- **Updated** `PLAN.md` for 29.11h. Next.",
                ),
                "Codex finished · repo".into(),
                "1 h 5 min · likely".into(),
                "Updated PLAN.md for 29.11h.".into(),
            ),
            (
                "/work/repo",
                None,
                Some("Base directory for this skill: /tmp/x"),
                120,
                false,
                Some("> [All done](https://example.test)! Another sentence."),
                "Codex finished · repo".into(),
                "2 h".into(),
                "All done!".into(),
            ),
            (
                "/work/repo",
                None,
                Some("Background (from the session that started this one): x"),
                1,
                false,
                Some("# Only heading"),
                "Codex finished · repo".into(),
                "1 min".into(),
                "Only heading".into(),
            ),
            (
                "/work/abcdefghijklmnopqrstuvwxyz123456789",
                None,
                Some("one two three four five six seven eight nine ten eleven"),
                60,
                false,
                Some(&long_body),
                "Codex finished · abcdefghijklmnopqrstuvwxyz1234…".into(),
                "“one two three four five six seven eight…” · 1 h".into(),
                format!("{}…", "word ".repeat(28).trim_end()),
            ),
            (
                "/work/repo",
                None,
                Some("  "),
                2,
                false,
                Some("Hi\u{0007} there?\nMore."),
                "Codex finished · repo".into(),
                "2 min".into(),
                "Hi there?".into(),
            ),
            (
                "/work/repo",
                None,
                None,
                2,
                false,
                Some("```\nonly code\n```"),
                "Codex finished · repo".into(),
                "2 min".into(),
                "".into(),
            ),
            (
                "/work/repo",
                None,
                None,
                2,
                false,
                Some("**Fixed** `foo_bar.rs` and snake_case. Next."),
                "Codex finished · repo".into(),
                "2 min".into(),
                "Fixed foo_bar.rs and snake_case.".into(),
            ),
            (
                "/work/repo",
                None,
                None,
                2,
                false,
                Some("Fixed three\nthings:\n- the login\n- the logout"),
                "Codex finished · repo".into(),
                "2 min".into(),
                "Fixed three things:".into(),
            ),
            (
                "/work/repo",
                None,
                None,
                2,
                false,
                Some(&long_word),
                "Codex finished · repo".into(),
                "2 min".into(),
                format!("{}…", "x".repeat(139)),
            ),
        ];
        let mut failures = Vec::new();
        for (repo, step, prompt, minutes, likely, said, title, subtitle, body) in cases {
            let temp = tempfile::tempdir().unwrap();
            let mut runtime = FakeRuntime {
                tick: 0,
                end: 2,
                initial_parent: 42,
            };
            let mut output = Vec::new();
            let mut pass = 0;
            watch_passes(&mut output, &mut runtime, 42, true, &FileMarkers(temp.path().into()), |_| {
                pass += 1;
                let run = serde_json::from_value(json!({"run":"j1", "id":"child", "parent":"parent", "repo":repo,
                    "step":step, "prompt":prompt, "likely":likely, "at":start,
                    "said":said, "done":pass == 2,
                    "completed_at":Timestamp::from_epoch_ms(start.epoch_ms() + minutes * 60_000).unwrap()}))?;
                Ok((object(), vec![run]))
            }).unwrap();
            let event = String::from_utf8(output)
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .find_map(|line| line.get("event").cloned())
                .unwrap();
            for (key, expected) in [
                ("title", title),
                ("subtitle", subtitle),
                ("body", body),
                ("parent", "parent".into()),
            ] {
                if event[key] != expected {
                    failures.push(format!("{key}: {:?} != {expected:?}", event[key]));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn disappeared_run_and_failed_scan_keep_state_and_body_is_capped() {
        let temp = tempfile::tempdir().unwrap();
        let mut output = Output::default();
        transition(&FileMarkers(temp.path().into()), &mut output).unwrap();
        let lines: Vec<Value> = std::str::from_utf8(&output.bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let events: Vec<_> = lines.iter().filter(|v| v.get("event").is_some()).collect();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0]["event"],
            json!({"kind":"codex_done","run":"invocation","id":"child","step":null,"said":"é".repeat(120),"parent":null,"title":"Codex finished · ","subtitle":"under 1 min","body":"é".repeat(121)})
        );
    }

    #[test]
    fn simultaneous_watchers_only_one_claims() {
        struct RacingStore {
            files: FileMarkers,
            barrier: std::sync::Arc<std::sync::Barrier>,
        }
        impl MarkerStore for RacingStore {
            fn claim(&self, run: &str) -> io::Result<bool> {
                self.barrier.wait();
                self.files.claim(run)
            }
        }
        let temp = tempfile::tempdir().unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let store = RacingStore {
                    files: FileMarkers(temp.path().into()),
                    barrier: barrier.clone(),
                };
                std::thread::spawn(move || {
                    let mut output = Output::default();
                    transition(&store, &mut output).unwrap();
                    String::from_utf8(output.bytes)
                        .unwrap()
                        .lines()
                        .filter(|line| line.contains("codex_done"))
                        .count()
                })
            })
            .collect();
        assert_eq!(
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .sum::<usize>(),
            1
        );
    }

    #[test]
    fn broken_pipe_after_claim_leaves_tombstone() {
        struct BrokenEvent;
        impl Write for BrokenEvent {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                // serde writes the field name separately; fail inside the event.
                if bytes == b"codex_done" {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let temp = tempfile::tempdir().unwrap();
        let store = FileMarkers(temp.path().into());
        assert!(transition(&store, &mut BrokenEvent).is_err());
        assert!(temp.path().join("notified/invocation").is_file());
        let mut retry = Output::default();
        transition(&store, &mut retry).unwrap();
        assert!(
            !String::from_utf8(retry.bytes)
                .unwrap()
                .contains("codex_done")
        );
    }

    #[test]
    fn completion_prompt_skips_skill_messages_in_raw_turns() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("rollout.jsonl");
        let records = [
            json!({"type":"event_msg","timestamp":"2026-12-30T10:00:00Z","payload":{"type":"task_started","turn_id":"a"}}),
            json!({"type":"event_msg","timestamp":"2026-12-30T10:00:01Z","payload":{"type":"user_message","message":"Fix the bug"}}),
            json!({"type":"event_msg","timestamp":"2026-12-30T10:00:02Z","payload":{"type":"user_message","message":"also be quick"}}),
            json!({"type":"event_msg","timestamp":"2026-12-30T10:00:02Z","payload":{"type":"user_message","message":"Base directory for this skill: /tmp/skill"}}),
            json!({"type":"event_msg","timestamp":"2026-12-30T10:00:03Z","payload":{"type":"user_message","message":"Background (from the session that started this one): context"}}),
        ];
        std::fs::write(
            &path,
            records.iter().map(|r| format!("{r}\n")).collect::<String>(),
        )
        .unwrap();
        assert_eq!(
            raw_turns(&path).unwrap()[0].prompt.as_deref(),
            Some("Fix the bug")
        );
    }

    #[test]
    fn unrelated_abort_does_not_advance_raw_turn_clock() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("rollout.jsonl");
        let at = Timestamp::parse("2026-12-30T10:00:00Z").unwrap();
        std::fs::write(&path, format!("{}\n{}\n",
            json!({"type":"event_msg","timestamp":at,"payload":{"type":"task_started","turn_id":"new"}}),
            json!({"type":"event_msg","timestamp":"2026-12-30T10:09:00Z","payload":{"type":"turn_aborted","turn_id":"old"}})
        )).unwrap();
        let turns = raw_turns(&path).unwrap();
        assert_eq!(turns[0].last_record_at, at);
        assert_eq!(turns[0].aborted_at, None);
    }

    #[test]
    fn full_runs_include_hidden_old_imports_and_use_each_handoff_window() {
        let temp = tempfile::tempdir().unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-phase14");
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let options = Options {
            state_dir: temp.path().into(),
            now,
            since: None,
            repo_mode: RepoMode::Fixture,
            probe: &FixtureProcessProbe,
        };
        let source = Scanner::default()
            .sessions(&fixture, &options)
            .unwrap()
            .report
            .sessions;
        let mut parent = source
            .iter()
            .find(|s| s.harness == Harness::Claude)
            .unwrap()
            .clone();
        parent.id = "parent".into();
        parent.repo = "/repo".into();
        parent.imported = true;
        let mut child = source
            .iter()
            .find(|s| s.harness == Harness::Codex)
            .unwrap()
            .clone();
        child.id = "child".into();
        child.imported = true;
        child.transcript = Some("missing.jsonl".into());
        let sessions = vec![parent, child];
        let make_link = |run, at, matching| {
            serde_json::from_value::<multi_link_model::Link>(json!({
                "step":null,"parent":"parent","invocation":run,"subagent":null,"form":"exec",
                "background":false,"at":at,"checkout":"/repo","match":matching,
                "child":"child","evidence":null,"candidates":[]
            }))
            .unwrap()
        };
        let links = vec![
            make_link("first", "2026-11-09T10:00:00Z", "exact"),
            make_link("second", "2026-11-09T11:00:00Z", "heuristic"),
            make_link("unowned", "2026-11-09T10:30:00Z", "ambiguous"),
        ];
        let mut cache = TurnCache::default();
        let runs = done_runs(temp.path(), "/repo", &sessions, &links, &mut cache);
        assert_eq!(
            runs.iter()
                .map(|r| (r.run.as_str(), r.done))
                .collect::<Vec<_>>(),
            [("first", false), ("second", false)]
        );
        let records = [
            json!({"type":"event_msg","timestamp":"2026-11-09T10:00:00Z","payload":{"type":"task_started","turn_id":"a"}}),
            json!({"type":"event_msg","timestamp":"2026-11-09T10:01:00Z","payload":{"type":"task_complete","turn_id":"a","last_agent_message":"first answer"}}),
            // This later open turn belongs to the first handoff, so it is not done.
            json!({"type":"event_msg","timestamp":"2026-11-09T10:40:00Z","payload":{"type":"task_started","turn_id":"b"}}),
            json!({"type":"event_msg","timestamp":"2026-11-09T11:00:00Z","payload":{"type":"task_started","turn_id":"c"}}),
            json!({"type":"event_msg","timestamp":"2026-11-09T11:01:00Z","payload":{"type":"task_complete","turn_id":"c","last_agent_message":"second\nanswer"}}),
            json!({"type":"event_msg","timestamp":"2026-11-09T11:02:00Z","payload":{"type":"task_started","turn_id":"external-import-x"}}),
        ];
        std::fs::write(
            temp.path().join("missing.jsonl"),
            records.iter().map(|r| format!("{r}\n")).collect::<String>(),
        )
        .unwrap();
        let runs = done_runs(temp.path(), "/repo", &sessions, &links, &mut cache);
        assert_eq!(
            runs.iter()
                .map(|r| (r.run.as_str(), r.done, r.said.as_deref()))
                .collect::<Vec<_>>(),
            [
                ("first", false, None),
                ("second", true, Some("second\nanswer"))
            ]
        );
        assert!(done_runs(temp.path(), "/other", &sessions, &links, &mut cache).is_empty());
        // Changed rollout invalidates the turn cache, including when the child resumes.
        use std::io::Write;
        writeln!(std::fs::OpenOptions::new().append(true).open(temp.path().join("missing.jsonl")).unwrap(), "{}", json!({"type":"event_msg","timestamp":"2026-11-09T11:03:00Z","payload":{"type":"task_started","turn_id":"d"}})).unwrap();
        let runs = done_runs(temp.path(), "/repo", &sessions, &links, &mut cache);
        assert!(!runs[1].done);
        assert_eq!(runs[1].said, None);
        // A matching abort closes the run without a success. A delayed complete
        // must not turn an already aborted turn into a done notification.
        let path = temp.path().join("missing.jsonl");
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        for (kind, at) in [
            ("turn_aborted", "2026-11-09T11:04:00Z"),
            ("task_complete", "2026-11-09T11:05:00Z"),
        ] {
            writeln!(file, "{}", json!({"type":"event_msg","timestamp":at,
                "payload":{"type":kind,"turn_id":"d","reason":"interrupted","last_agent_message":"late success"}})).unwrap();
        }
        let runs = done_runs(temp.path(), "/repo", &sessions, &links, &mut cache);
        assert!(!runs[1].done, "aborted runs never notify done");
        assert_eq!(runs[1].completed_at, None);
    }
}
