//! All-repository session reports and completion notifications.
use crate::rows::{
    self, DoneRun, FileMarkers, MarkerStore, Runtime, TurnCache, WatchError, WatchRuntime,
};
use clap::Args;
use multi_link_core::{
    FixtureProcessProbe, Options, ProcessProbe, RealProcessProbe, RepoMode, Scanner,
};
use multi_link_model::{Session, Timestamp};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashSet},
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Args)]
pub struct MenubarArgs {
    /// Print the menu-bar report as JSON.
    #[arg(long, required = true)]
    json: bool,
    /// Stream changes and checked ticks every 3 seconds (10 seconds when quiet).
    #[arg(long)]
    watch: bool,
    /// Emit at-most-once Codex completion events (watch mode only).
    #[arg(long, requires = "watch")]
    notify: bool,
    /// Home-shaped root; enables fixture mode.
    #[arg(long)]
    root: Option<PathBuf>,
    #[arg(long)]
    now: Option<Timestamp>,
}

#[derive(Default, Serialize)]
struct Statuses {
    needs_you: usize,
    your_turn: usize,
    working: usize,
    stuck: usize,
    idle: usize,
}
#[derive(Serialize)]
struct Report {
    v: u8,
    now: Timestamp,
    waiting: usize,
    statuses: Statuses,
    running: bool,
    repos: Vec<Repo>,
}
#[derive(Serialize)]
struct Repo {
    status: multi_link_model::Status,
    statuses: Statuses,
    repo: String,
    name: String,
    tier: &'static str,
    last_activity: Timestamp,
    step: Option<Step>,
    rows: Vec<Value>,
}
#[derive(Serialize)]
struct Step {
    id: String,
    title: Option<String>,
    more: usize,
}

fn project(
    refresh: &multi_link_tui::Refresh,
    sessions: &[Session],
    root: &Path,
    mode: RepoMode,
    resolver: &multi_link_core::open::Resolver,
    cache: &mut TurnCache,
) -> Result<Report, WatchError> {
    let repos = refresh
        .overview
        .repos
        .iter()
        .filter(|group| {
            multi_link_tui::view::sessions(group)
                .any(|row| multi_link_model::rules::row_visible(row, refresh.overview.now))
        })
        .map(|group| group.repo.as_str())
        .collect();
    project_with_repos(refresh.overview.now, sessions, repos, |repo| {
        rows::rows(
            refresh,
            Path::new(repo),
            mode,
            root,
            sessions,
            resolver,
            cache,
        )
    })
}

#[cfg(test)]
fn project_with_rows(
    now: Timestamp,
    sessions: &[Session],
    rows_for: impl FnMut(&str) -> Result<Value, WatchError>,
) -> Result<Report, WatchError> {
    let repos = sessions
        .iter()
        .filter(|s| {
            !s.imported
                && multi_link_model::rules::visible(s.status, s.last_activity, s.status_since, now)
        })
        .map(|s| s.repo.as_str())
        .collect();
    project_with_repos(now, sessions, repos, rows_for)
}

fn project_with_repos(
    now: Timestamp,
    sessions: &[Session],
    repos: BTreeSet<&str>,
    mut rows_for: impl FnMut(&str) -> Result<Value, WatchError>,
) -> Result<Report, WatchError> {
    let mut report = Report {
        v: 1,
        now,
        waiting: 0,
        statuses: Statuses::default(),
        running: false,
        repos: Vec::new(),
    };
    for repo in repos {
        let projected = rows_for(repo)?;
        let mut rows = Vec::new();
        let mut statuses = Statuses::default();
        let mut box_inputs = Vec::new();
        let mut steps = Vec::new();
        let mut shown = HashSet::new();
        let mut waiting = false;
        let mut busy = false;
        for section in projected["sections"].as_array().unwrap() {
            for row in section["rows"].as_array().unwrap() {
                let mut flattened = json!({"section": section["name"]});
                for (key, value) in row.as_object().unwrap() {
                    flattened[key] = value.clone();
                }
                if matches!(row["state"].as_str(), Some("busy" | "waiting" | "stale"))
                    && let Some(step) = row["step"].as_str()
                    && !steps.iter().any(|s| s == step)
                {
                    steps.push(step.to_owned());
                }
                for item in std::iter::once(row).chain(row["children"].as_array().unwrap()) {
                    shown.insert(item["id"].as_str().unwrap());
                    if let Some(session) = sessions
                        .iter()
                        .find(|s| item["id"].as_str() == Some(s.id.as_str()))
                    {
                        box_inputs.push((
                            session.status,
                            session.last_activity,
                            item["id"] != row["id"] && item["harness"] == "codex",
                        ));
                        // Repos rank by the shown status, which can outrank the state.
                        waiting |= session.status == multi_link_model::Status::NeedsYou;
                        busy |= session.status == multi_link_model::Status::Working;
                    }
                    waiting |= item["state"] == "waiting";
                    busy |= item["state"] == "busy";
                    report.running |= item["state"] == "busy";
                    if item["harness"] == "claude"
                        && matches!(item["state"].as_str(), Some("waiting" | "stale"))
                    {
                        report.waiting += 1;
                    }
                }
                rows.push(flattened);
            }
        }
        if rows.is_empty() {
            continue;
        }
        // Section names remain wire facts; presentation order spans those sections.
        // A row counts as its most urgent drawn member: a Codex run nested in it takes part
        // unless it is folded, as in the terminal, where runs are rows of the same family.
        let order = |row: &Value| {
            let children = row["children"].as_array().into_iter().flatten();
            std::iter::once(row)
                .chain(children.filter(|c| c["status"] != "ended"))
                .filter_map(|item| {
                    sessions
                        .iter()
                        .find(|s| item["id"].as_str() == Some(s.id.as_str()))
                })
                .min_by(|a, b| {
                    multi_link_model::rules::dashboard_order(
                        (a.status, a.started_at, &a.id),
                        (b.status, b.started_at, &b.id),
                    )
                })
        };
        rows.sort_by(|a, b| match (order(a), order(b)) {
            (Some(a), Some(b)) => multi_link_model::rules::dashboard_order(
                (a.status, a.started_at, &a.id),
                (b.status, b.started_at, &b.id),
            ),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a["id"].as_str().cmp(&b["id"].as_str()),
        });
        let inputs: Vec<_> = rows
            .iter()
            .map(|r| (r["id"].as_str().unwrap(), r["started_by"].as_str()))
            .collect();
        rows = multi_link_model::rules::nesting(&inputs)
            .into_iter()
            .map(|(i, _)| rows[i].clone())
            .collect();
        let last_activity = sessions
            .iter()
            .filter(|s| shown.contains(s.id.as_str()))
            .map(|s| s.last_activity)
            .max()
            .unwrap();
        let step = steps.first().map(|id| {
            let title = std::fs::read_to_string(Path::new(repo).join("PLAN.md"))
                .ok()
                .and_then(|text| multi_link_plan::parse_plan(&text))
                .and_then(|steps| steps.into_iter().find(|s| &s.id == id))
                .map(|s| s.title);
            Step {
                id: id.clone(),
                title,
                more: steps.len() - 1,
            }
        });
        let box_rows = multi_link_model::rules::box_rows(box_inputs);
        for (status, _) in &box_rows {
            for counts in [&mut report.statuses, &mut statuses] {
                match status {
                    multi_link_model::Status::NeedsYou => counts.needs_you += 1,
                    multi_link_model::Status::YourTurn => counts.your_turn += 1,
                    multi_link_model::Status::Working => counts.working += 1,
                    multi_link_model::Status::Stuck => counts.stuck += 1,
                    multi_link_model::Status::Idle => counts.idle += 1,
                    _ => {}
                }
            }
        }
        let status = multi_link_model::rules::box_status(box_rows, now);
        report.repos.push(Repo {
            status,
            statuses,
            repo: repo.into(),
            name: Path::new(repo)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            tier: if waiting {
                "waiting"
            } else if busy {
                "busy"
            } else {
                "other"
            },
            last_activity,
            step,
            rows,
        });
    }
    use multi_link_model::Status;
    let rank = |repo: &Repo| match (repo.tier, repo.status) {
        ("waiting", _) => 0,
        ("busy", _) => 1,
        // Nothing left to follow up: last, as on the terminal's home.
        (_, Status::Ended | Status::Unknown) => 3,
        _ => 2,
    };
    report.repos.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| b.last_activity.cmp(&a.last_activity))
            .then_with(|| a.repo.cmp(&b.repo))
    });
    Ok(report)
}

const WINDOW: Duration = Duration::from_secs(2 * 60 * 60);

fn in_window(session: &Session, now: Timestamp) -> bool {
    session.last_activity.epoch_ms() >= now.epoch_ms() - WINDOW.as_millis() as i64
}

fn completion_repos(sessions: &[Session], now: Timestamp) -> BTreeSet<&str> {
    // A recently active session may still complete a hand-off. Keep imported
    // sessions here: notification tracking is independent of row visibility.
    sessions
        .iter()
        .filter(|s| in_window(s, now))
        .map(|s| s.repo.as_str())
        .collect()
}

/// Run the shared watcher with permanent completion markers.
fn watch(
    out: &mut impl io::Write,
    runtime: &mut impl WatchRuntime,
    parent: u32,
    notify: bool,
    markers: &impl MarkerStore,
    pass: impl FnMut(Timestamp) -> Result<(Value, Vec<DoneRun>), WatchError>,
) -> Result<(), WatchError> {
    rows::watch_passes(out, runtime, parent, notify, markers, pass)
}

pub fn run(args: MenubarArgs) -> Result<(), WatchError> {
    let runtime = Runtime {
        start: Instant::now(),
        fixed_now: args.now,
    };
    let parent = runtime.parent();
    if args.watch && parent == 1 {
        return Ok(());
    }
    let mut source = MenubarSource::new(args.root)?;
    let markers = FileMarkers(super::state_dir(&source.root));
    let mut pass = |now| source.pass(now, args.notify);
    let mut out = io::stdout().lock();
    if args.watch {
        let mut reader = ReaderRuntime::new(runtime);
        watch(&mut out, &mut reader, parent, args.notify, &markers, pass)
    } else {
        super::json(&mut out, &pass(runtime.now()?)?.0)?;
        Ok(())
    }
}

/// Optional bounded line protocol. EOF is deliberately ignored: older apps and
/// terminal invocations keep the original parent-lifetime behavior.
struct ReaderRuntime {
    clock: Runtime,
    messages: std::sync::mpsc::Receiver<bool>,
    open: Option<bool>,
}
impl ReaderRuntime {
    fn new(clock: Runtime) -> Self {
        use std::io::{IsTerminal, Read};
        let (send, messages) = std::sync::mpsc::channel();
        if io::stdin().is_terminal() {
            return Self {
                clock,
                messages,
                open: None,
            };
        }
        std::thread::spawn(move || {
            let mut line = Vec::new();
            let mut overflow = false;
            for byte in io::stdin().lock().bytes() {
                let Ok(byte) = byte else {
                    break;
                };
                if byte == b'\n' {
                    if !overflow {
                        let open = match line.as_slice() {
                            b"popover open" => Some(true),
                            b"popover closed" => Some(false),
                            _ => None,
                        };
                        if let Some(open) = open
                            && send.send(open).is_err()
                        {
                            break;
                        }
                    }
                    line.clear();
                    overflow = false;
                } else if line.len() < 64 {
                    line.push(byte);
                } else {
                    overflow = true;
                }
            }
        });
        Self {
            clock,
            messages,
            open: None,
        }
    }
}
impl WatchRuntime for ReaderRuntime {
    fn parent(&self) -> u32 {
        self.clock.parent()
    }
    fn elapsed(&self) -> Duration {
        self.clock.elapsed()
    }
    fn now(&self) -> Result<Timestamp, WatchError> {
        self.clock.now()
    }
    fn reader_open(&self) -> Option<bool> {
        self.open
    }
    fn wait(&mut self, duration: Duration) {
        match self.messages.recv_timeout(duration) {
            Ok(open) => {
                self.open = Some(open);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => self.clock.wait(duration),
        }
    }
}

/// Warm all-repository scan source, shared by the menu-bar and web watchers.
pub(crate) struct MenubarSource {
    root: PathBuf,
    mode: RepoMode,
    scanner: Scanner,
    cache: TurnCache,
    real_probe: RealProcessProbe,
    previous: Option<CachedReport>,
    sessions: Vec<Session>,
    #[cfg(test)]
    rebuilds: usize,
}
struct CachedReport {
    fingerprint: ([u64; 2], (i64, i32)),
    report: Value,
    runs: Vec<DoneRun>,
    deadline: i64,
    notify: bool,
}

impl MenubarSource {
    pub(crate) fn new(root: Option<PathBuf>) -> Result<Self, WatchError> {
        let (root, mode) = match root {
            Some(root) => (root, RepoMode::Fixture),
            None => (super::home()?, RepoMode::Real),
        };
        Ok(Self {
            root,
            mode,
            scanner: Scanner::default(),
            cache: TurnCache::default(),
            real_probe: RealProcessProbe::default(),
            previous: None,
            sessions: Vec::new(),
            #[cfg(test)]
            rebuilds: 0,
        })
    }
    pub(crate) fn pass(
        &mut self,
        now: Timestamp,
        notify: bool,
    ) -> Result<(Value, Vec<DoneRun>), WatchError> {
        let probe = self.real_probe.clone();
        match self.mode {
            RepoMode::Fixture => self.pass_with_probe(now, notify, &FixtureProcessProbe),
            RepoMode::Real => self.pass_with_probe(now, notify, &probe),
        }
    }

    fn pass_with_probe(
        &mut self,
        now: Timestamp,
        notify: bool,
        probe: &dyn ProcessProbe,
    ) -> Result<(Value, Vec<DoneRun>), WatchError> {
        let options = Options {
            state_dir: super::state_dir(&self.root),
            now,
            since: Some(WINDOW),
            repo_mode: self.mode,
            probe,
        };
        let fingerprint = self
            .scanner
            .watch_fingerprint(&self.root, &options, &self.sessions)
            .map(|key| {
                (
                    key,
                    watch_clock(now, multi_link_tui::view::local_offset(now).whole_seconds()),
                )
            });
        let previous = self.previous.take();
        if let Some(CachedReport {
            fingerprint: key,
            mut report,
            runs,
            deadline,
            notify: was_notify,
        }) = previous
            && fingerprint.as_ref() == Some(&key)
            && now.epoch_ms()
                >= report["now"]
                    .as_str()
                    .and_then(|s| Timestamp::parse(s).ok())
                    .unwrap()
                    .epoch_ms()
            && now.epoch_ms() < deadline
            && notify == was_notify
        {
            report["now"] = json!(now);
            self.previous = Some(CachedReport {
                fingerprint: key,
                report: report.clone(),
                runs: runs.clone(),
                deadline,
                notify,
            });
            self.scanner.end_watch_sample();
            return Ok((report, runs));
        }
        #[cfg(test)]
        {
            self.rebuilds += 1;
        }
        let (refresh, sessions, links) =
            super::tui::refresh_parts(&mut self.scanner, &self.root, &options, None, false)?;
        let sessions = sessions.report.sessions;
        self.cache.retain_sessions(&self.root, &sessions);
        let resolver = self.scanner.open_resolver(&self.root)?;
        let report = project(
            &refresh,
            &sessions,
            &self.root,
            self.mode,
            &resolver,
            &mut self.cache,
        )?;
        let mut runs = Vec::new();
        if notify {
            for repo in completion_repos(&sessions, now) {
                runs.extend(rows::done_runs(
                    &self.root,
                    repo,
                    &sessions,
                    &links.report.links,
                    &mut self.cache,
                ));
            }
        }
        let report = serde_json::to_value(report)?;
        let deadline = report_deadline(&sessions, now).min(self.scanner.watch_deadline(now));
        self.scanner.end_watch_sample();
        // Reads happen after this sample. A later change or a newly discovered
        // dependency changes the next key and forces another rebuild.
        if let Some(key) = fingerprint {
            self.previous = Some(CachedReport {
                fingerprint: key,
                report: report.clone(),
                runs: runs.clone(),
                deadline,
                notify,
            });
        }
        self.sessions = sessions;
        Ok((report, runs))
    }
}

// Local day and effective offset affect row date/clock labels independently
// of relative minute deadlines. Sample each check, including fixed --now runs.
fn watch_clock(now: Timestamp, offset: i32) -> (i64, i32) {
    (
        (now.epoch_ms().div_euclid(1000) + i64::from(offset)).div_euclid(86400),
        offset,
    )
}

/// Time is an input even when bytes are unchanged. Reassemble at the next
/// relative minute, activity/window/status limit, or future timestamp, whichever
/// comes first. Strict limits change one millisecond after equality.
fn report_deadline(sessions: &[Session], now: Timestamp) -> i64 {
    let now = now.epoch_ms();
    let mut next = now + 60_000;
    for session in sessions {
        let running = session.subagents_running.as_ref();
        // Every other silence limit is later: the next rebuild finds the next one.
        if let Some(quiet) = running.and_then(|r| r.oldest_activity) {
            let over = quiet.epoch_ms() + multi_link_model::rules::SUBAGENT_SILENT_MS;
            for boundary in [over, over + 1] {
                if boundary > now {
                    next = next.min(boundary);
                }
            }
        }
        if let Some(since) = session.background_since {
            let over = since.epoch_ms() + multi_link_model::rules::BACKGROUND_MAX_MS + 1;
            if over > now {
                next = next.min(over);
            }
        }
        for at in [
            Some(session.last_activity),
            session.status_since,
            session.state_since,
            Some(session.started_at),
            running.map(|r| r.since),
        ]
        .into_iter()
        .flatten()
        .chain(
            session
                .activity
                .iter()
                .flat_map(|burst| [burst.from, burst.to]),
        ) {
            let at = at.epoch_ms();
            let minute = at + ((now - at).max(0) / 60_000 + 1) * 60_000;
            if minute > now {
                next = next.min(minute);
            }
            for limit in [
                0,
                300_000,
                multi_link_model::rules::IDLE_AFTER_MS,
                3_600_000,
                7_200_000,
                86_400_000,
            ] {
                for boundary in [at + limit, at + limit + 1] {
                    if boundary > now {
                        next = next.min(boundary);
                    }
                }
            }
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use multi_link_model::State;

    fn copy_watch_fixture(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            if entry.path().is_dir() {
                copy_watch_fixture(&entry.path(), &to.join(entry.file_name()));
            } else {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }

    fn assert_fresh(source: &mut MenubarSource, root: &Path, now: Timestamp) -> Value {
        let actual = source.pass(now, true).unwrap();
        let expected = MenubarSource::new(Some(root.into()))
            .unwrap()
            .pass(now, true)
            .unwrap();
        assert_eq!(actual, expected);
        actual.0
    }

    #[test]
    fn changed_claude_tick_keeps_unchanged_codex_turn_text_cached() {
        use std::{fs, io::Write};
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join(".claude/projects/test");
        let rollouts = root.path().join(".codex/sessions");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&rollouts).unwrap();
        let path = project.join("a.jsonl");
        fs::write(
            &path,
            b"{\"type\":\"user\",\"cwd\":\"/synthetic\",\"timestamp\":\"2026-12-28T20:00:00Z\"}\n",
        )
        .unwrap();
        for i in 0..3 {
            fs::write(rollouts.join(format!("rollout-{i}.jsonl")),format!("{{\"type\":\"session_meta\",\"timestamp\":\"2026-12-28T20:00:00Z\",\"payload\":{{\"id\":\"codex-{i}\",\"cwd\":\"/synthetic\"}}}}\n")).unwrap();
        }
        let now = Timestamp::parse("2026-12-28T20:00:30Z").unwrap();
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        rows::read_counts::reset();
        for _ in 0..3 {
            source.pass(now, false).unwrap();
        }
        assert!(rows::read_counts::get() > 0);
        rows::read_counts::reset();
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"{}\n")
            .unwrap();
        let actual = source.pass(now, false).unwrap();
        assert_eq!(rows::read_counts::get(), 0);
        assert_eq!(
            actual,
            MenubarSource::new(Some(root.path().into()))
                .unwrap()
                .pass(now, false)
                .unwrap()
        );
    }

    #[test]
    fn watch_keeps_pre_rebuild_key_and_rechecks_new_dependencies_and_mid_read_change() {
        use std::{cell::Cell, fs, io::Write};
        struct Alive(Cell<usize>);
        impl ProcessProbe for Alive {
            fn probe(&self, _: u32, _: &str) -> multi_link_core::Liveness {
                multi_link_core::Liveness::Alive
            }
            fn batch(&self, r: &[(u32, &str)]) -> Vec<multi_link_core::Liveness> {
                self.0.set(self.0.get() + 1);
                vec![multi_link_core::Liveness::Alive; r.len()]
            }
        }
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join(".claude/projects/test");
        fs::create_dir_all(&project).unwrap();
        let path = project.join("a.jsonl");
        fs::write(
            &path,
            b"{\"type\":\"user\",\"cwd\":\"/synthetic\",\"timestamp\":\"2026-12-28T20:00:00Z\"}\n",
        )
        .unwrap();
        let records = root.path().join(".claude/sessions");
        fs::create_dir_all(&records).unwrap();
        fs::write(records.join("42.json"),r#"{"pid":42,"sessionId":"a","cwd":"/synthetic","procStart":"start","startedAt":1798488000000,"status":"busy","updatedAt":1798488000000,"statusUpdatedAt":1798488000000}"#).unwrap();
        let folder = root.path().join("repos/synthetic");
        fs::create_dir_all(&folder).unwrap();
        let fifo = folder.join("PLAN.md");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        let target = path.clone();
        let plan = fifo.clone();
        let writer = std::thread::spawn(move || {
            // Open completes only when overview reads PLAN, after session parsing.
            let mut output = fs::OpenOptions::new().write(true).open(plan).unwrap();
            fs::OpenOptions::new().append(true).open(target).unwrap().write_all(b"{\"type\":\"custom-title\",\"sessionId\":\"a\",\"customTitle\":\"during rebuild\"}\n").unwrap();
            output.write_all(b"### Step 1.1 - Synthetic\n").unwrap();
        });
        let probe = Alive(Cell::new(0));
        let now = Timestamp::parse("2026-12-28T20:00:30Z").unwrap();
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        source.pass_with_probe(now, false, &probe).unwrap();
        writer.join().unwrap();
        assert!(
            source
                .sessions
                .iter()
                .find(|s| s.id == "a")
                .unwrap()
                .title
                .is_none()
        );
        assert!(
            source.previous.is_some(),
            "store the key from before assembly"
        );
        fs::remove_file(&fifo).unwrap();
        fs::write(&fifo, b"### Step 1.1 - Synthetic\n").unwrap();
        let old = source.rebuilds;
        source.pass_with_probe(now, false, &probe).unwrap();
        assert_eq!(source.rebuilds, old + 1);
        assert_eq!(
            source
                .sessions
                .iter()
                .find(|s| s.id == "a")
                .unwrap()
                .title
                .as_deref(),
            Some("during rebuild")
        );
        let old = source.rebuilds;
        probe.0.set(0);
        source.pass_with_probe(now, false, &probe).unwrap();
        assert_eq!(source.rebuilds, old);
        assert_eq!(probe.0.get(), 1);
        fs::write(project.join("new.jsonl"),b"{\"type\":\"user\",\"cwd\":\"/new-dependency\",\"timestamp\":\"2026-12-28T20:00:00Z\"}\n").unwrap();
        source.pass_with_probe(now, false, &probe).unwrap();
        let old = source.rebuilds;
        source.pass_with_probe(now, false, &probe).unwrap();
        assert_eq!(source.rebuilds, old + 1);
        source.pass_with_probe(now, false, &probe).unwrap();
        assert_eq!(source.rebuilds, old + 1);
    }

    #[test]
    #[ignore = "synthetic real-mode changed-tick profiler; run explicitly with --release --nocapture"]
    fn profile_real_changed_tick() {
        use std::{fs, io::Write, time::Instant};
        struct Alive;
        impl ProcessProbe for Alive {
            fn probe(&self, _: u32, _: &str) -> multi_link_core::Liveness {
                multi_link_core::Liveness::Alive
            }
        }
        let home = tempfile::tempdir().unwrap();
        let claude_dir = home.path().join(".claude/projects/test");
        let records = home.path().join(".claude/sessions");
        let rollouts = home.path().join(".codex/sessions");
        for path in [&claude_dir, &records, &rollouts] {
            fs::create_dir_all(path).unwrap();
        }
        let now = Timestamp::parse("2026-12-28T20:00:30Z").unwrap();
        for i in 0..6 {
            let repo = home.path().join(format!("repo-{i}"));
            fs::create_dir(&repo).unwrap();
            assert!(
                std::process::Command::new("git")
                    .env("HOME", home.path())
                    .args(["init", "-q", "-b", "main"])
                    .arg(&repo)
                    .status()
                    .unwrap()
                    .success()
            );
            fs::write(
                claude_dir.join(format!("claude-{i}.jsonl")),
                format!(
                    "{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-12-28T20:00:00Z\"}}\n",
                    serde_json::to_string(&repo).unwrap()
                ),
            )
            .unwrap();
            fs::write(records.join(format!("{}.json",i+42)),serde_json::json!({"pid":i+42,"sessionId":format!("claude-{i}"),"cwd":repo,"procStart":"synthetic","startedAt":1798488000000_i64,"status":"busy","updatedAt":1798488000000_i64,"statusUpdatedAt":1798488000000_i64}).to_string()).unwrap();
            for j in 0..200 {
                fs::write(rollouts.join(format!("rollout-{i}-{j}.jsonl")),format!("{{\"type\":\"session_meta\",\"timestamp\":\"2026-12-28T20:00:00Z\",\"payload\":{{\"id\":\"codex-{i}-{j}\",\"cwd\":{}}}}}\n",serde_json::to_string(&repo).unwrap())).unwrap();
            }
        }
        let mut source = MenubarSource::new(Some(home.path().into())).unwrap();
        source.mode = RepoMode::Real;
        for _ in 0..4 {
            source.pass_with_probe(now, false, &Alive).unwrap();
        }
        let active = claude_dir.join("claude-0.jsonl");
        fs::OpenOptions::new()
            .append(true)
            .open(&active)
            .unwrap()
            .write_all(b"{}\n")
            .unwrap();
        source.pass_with_probe(now, false, &Alive).unwrap(); // seed resumable state before profiling
        fs::OpenOptions::new()
            .append(true)
            .open(&active)
            .unwrap()
            .write_all(b"{}\n")
            .unwrap();
        let options = Options {
            state_dir: super::super::state_dir(home.path()),
            now,
            since: Some(WINDOW),
            repo_mode: RepoMode::Real,
            probe: &Alive,
        };
        let start = Instant::now();
        let pre = source
            .scanner
            .watch_fingerprint(home.path(), &options, &source.sessions);
        let fingerprint_ms = start.elapsed().as_secs_f64() * 1000.0;
        let stage = Instant::now();
        let (refresh, sessions, _) = super::super::tui::refresh_parts(
            &mut source.scanner,
            home.path(),
            &options,
            None,
            false,
        )
        .unwrap();
        let rebuild_ms = stage.elapsed().as_secs_f64() * 1000.0;
        let sessions = sessions.report.sessions;
        source.cache.retain_sessions(home.path(), &sessions);
        let stage = Instant::now();
        let resolver = source.scanner.open_resolver(home.path()).unwrap();
        let resolver_ms = stage.elapsed().as_secs_f64() * 1000.0;
        let stage = Instant::now();
        rows::read_counts::reset();
        let report = project(
            &refresh,
            &sessions,
            home.path(),
            RepoMode::Real,
            &resolver,
            &mut source.cache,
        )
        .unwrap();
        let projection_ms = stage.elapsed().as_secs_f64() * 1000.0;
        let turn_reads = rows::read_counts::get();
        let stage = Instant::now();
        let report = serde_json::to_value(report).unwrap();
        let json_ms = stage.elapsed().as_secs_f64() * 1000.0;
        let stage = Instant::now();
        let post_ms = stage.elapsed().as_secs_f64() * 1000.0;
        source.scanner.end_watch_sample();
        let total_ms = start.elapsed().as_secs_f64() * 1000.0;
        assert!(pre.is_some());
        let fresh = source.pass_with_probe(now, false, &Alive).unwrap().0;
        assert_eq!(report, fresh);
        println!(
            "PROFILE real=true transcripts=1206 repos=6 fingerprint_ms={fingerprint_ms:.3} rebuild_ms={rebuild_ms:.3} resolver_ms={resolver_ms:.3} projection_ms={projection_ms:.3} turn_reads={turn_reads} json_ms={json_ms:.3} post_ms={post_ms:.3} total_ms={total_ms:.3}"
        );
    }

    #[test]
    fn real_watch_reuses_report_with_missing_cwd_and_include() {
        use std::fs;
        let home = tempfile::tempdir().unwrap();
        let repo = home.path().join("repo");
        fs::create_dir(&repo).unwrap();
        assert!(
            std::process::Command::new("git")
                .env("HOME", home.path())
                .args(["init", "-q", "-b", "worktree-x"])
                .arg(&repo)
                .status()
                .unwrap()
                .success()
        );
        use std::io::Write;
        fs::OpenOptions::new()
            .append(true)
            .open(repo.join(".git/config"))
            .unwrap()
            .write_all(b"[include]\npath = external\n[branch \"worktree-x\"]\nremote = origin\n")
            .unwrap();
        let project = home.path().join(".claude/projects/test");
        fs::create_dir_all(&project).unwrap();
        let missing = home.path().join("deleted");
        for (id, cwd) in [("a", &repo), ("b", &missing)] {
            fs::write(
                project.join(format!("{id}.jsonl")),
                format!(
                    "{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-12-28T20:00:00Z\"}}\n",
                    serde_json::to_string(cwd).unwrap()
                ),
            )
            .unwrap();
        }
        let now = Timestamp::parse("2026-12-28T20:00:30Z").unwrap();
        let mut source = MenubarSource::new(Some(home.path().into())).unwrap();
        source.mode = RepoMode::Real;
        for _ in 0..2 {
            source
                .pass_with_probe(now, false, &FixtureProcessProbe)
                .unwrap();
        }
        let stable = source.rebuilds;
        for _ in 0..3 {
            source
                .pass_with_probe(now, false, &FixtureProcessProbe)
                .unwrap();
            assert_eq!(source.rebuilds, stable);
        }
        for path in [repo.join(".git/HEAD"), repo.join(".git/config")] {
            fs::OpenOptions::new()
                .append(true)
                .open(path)
                .unwrap()
                .write_all(b"\n")
                .unwrap();
            let old = source.rebuilds;
            source
                .pass_with_probe(now, false, &FixtureProcessProbe)
                .unwrap();
            assert_eq!(source.rebuilds, old + 1);
        }
        fs::create_dir(missing).unwrap();
        let old = source.rebuilds;
        source
            .pass_with_probe(now, false, &FixtureProcessProbe)
            .unwrap();
        assert_eq!(source.rebuilds, old + 1);
    }

    #[test]
    fn watch_clock_changes_at_midnight_and_timezone_change() {
        let before = Timestamp::parse("2026-12-28T23:59:59Z").unwrap();
        let after = Timestamp::parse("2026-12-29T00:00:01Z").unwrap();
        assert_ne!(watch_clock(before, 0), watch_clock(after, 0));
        assert_ne!(watch_clock(before, 0), watch_clock(before, 3600));
        // Test midnight in the effective local zone, even without TZ=UTC.
        let offset = i64::from(multi_link_tui::view::local_offset(before).whole_seconds());
        let before = Timestamp::from_epoch_ms(before.epoch_ms() - offset * 1000).unwrap();
        let after = Timestamp::from_epoch_ms(before.epoch_ms() + 2000).unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        source.pass(before, false).unwrap();
        source.pass(before, false).unwrap();
        let rebuilds = source.rebuilds;
        source.pass(after, false).unwrap();
        assert_eq!(source.rebuilds, rebuilds + 1);
    }

    #[test]
    fn started_family_wire_and_app_record_change_rebuild_report() {
        let root = tempfile::tempdir().unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-started");
        copy_watch_fixture(&fixture, root.path());
        let now = Timestamp::parse("2026-11-08T09:55:00Z").unwrap();
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        let (report, _) = source.pass(now, false).unwrap();
        let rows: Vec<_> = report["repos"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|repo| repo["rows"].as_array().unwrap())
            .collect();
        let child = rows
            .iter()
            .find(|row| row["id"] == "84c00002-0000-4000-8000-000000008402")
            .unwrap();
        assert_eq!(child["depth"], 1);
        assert_eq!(child["started_by"], "84c00001-0000-4000-8000-000000008401");
        let grandchild = rows
            .iter()
            .find(|row| row["id"] == "84c00004-0000-4000-8000-000000008404")
            .unwrap();
        assert_eq!(grandchild["depth"], 2);
        let family = report["repos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|repo| repo["repo"] == "/home/dev/repo-k")
            .unwrap()["rows"]
            .as_array()
            .unwrap();
        assert_eq!(
            family
                .iter()
                .take(4)
                .map(|row| row["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [
                "84c00001-0000-4000-8000-000000008401",
                "84c00002-0000-4000-8000-000000008402",
                "84c00004-0000-4000-8000-000000008404",
                "84c00003-0000-4000-8000-000000008403",
            ]
        );
        for row in &rows {
            if row.get("depth").is_none() {
                assert!(row.get("started_by").is_none());
            }
        }
        source.pass(now, false).unwrap();
        source.pass(now, false).unwrap();
        let rebuilds = source.rebuilds;
        let directory = root
            .path()
            .join("Library/Application Support/Claude/claude-code-sessions");
        fn change(dir: &Path) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    change(&path);
                } else if let Ok(text) = std::fs::read_to_string(&path) {
                    let mut value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                    if value["cliSessionId"] == "84c00002-0000-4000-8000-000000008402" {
                        value.as_object_mut().unwrap().remove("spawnedFrom");
                        std::fs::write(path, value.to_string()).unwrap();
                    }
                }
            }
        }
        change(&directory);
        let (changed, _) = source.pass(now, false).unwrap();
        assert_eq!(source.rebuilds, rebuilds + 1);
        let child = changed["repos"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|repo| repo["rows"].as_array().unwrap())
            .find(|row| row["id"] == "84c00002-0000-4000-8000-000000008402")
            .unwrap();
        assert!(child.get("depth").is_none());
        assert!(child.get("started_by").is_none());
        source.pass(now, false).unwrap();
        assert_eq!(source.rebuilds, rebuilds + 1);
    }

    #[test]
    fn fingerprint_changes_follow_files_records_hooks_plans_outputs_and_app_metadata() {
        use std::fs;
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-phase8");
        copy_watch_fixture(&fixture, root.path());
        fn relocate(path: &Path, home: &Path) {
            for entry in std::fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    relocate(&path, home);
                } else if let Ok(text) = std::fs::read_to_string(&path) {
                    std::fs::write(&path, text.replace("/home/dev", home.to_str().unwrap()))
                        .unwrap();
                }
            }
        }
        relocate(root.path(), root.path());
        let now = Timestamp::parse("2026-11-06T18:00:00Z").unwrap();
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        assert_fresh(&mut source, root.path(), now);
        assert_fresh(&mut source, root.path(), now);
        let project = root.path().join(".claude/projects/-home-dev-repo-g");
        let path = project.join("81010000-0000-4000-8000-000000008101.jsonl");
        let original = fs::read(&path).unwrap();
        let mut mutations = vec![
            (path.clone(), original.clone()),
            (root.path().join(".claude/sessions/42.json"), br#"{"pid":42,"sessionId":"81010000-0000-4000-8000-000000008101","cwd":"/home/dev/repo-g","procStart":"synthetic","startedAt":1793988000000,"status":"waiting","updatedAt":1793988000000,"statusUpdatedAt":1793988000000}"#.to_vec()),
            (root.path().join(".multi-link/hook/81010000-0000-4000-8000-000000008101.jsonl"), b"{\"v\":1,\"session_id\":\"81010000-0000-4000-8000-000000008101\",\"event\":\"Stop\",\"at\":\"2026-11-06T17:59:00Z\"}\n".to_vec()),
            (root.path().join("repos/repo-g/PLAN.md"), "### Step 1.1 — Changed title\n- Verify: `true`\n".as_bytes().to_vec()),
            (root.path().join("repos/repo-g/PROGRESS.md"), "### 2026-11-06 — Step 1.1: Changed progress — Test\n".as_bytes().to_vec()),
            (root.path().join("Library/Application Support/Claude/claude-code-sessions/a/b/local_test.json"), br#"{"cliSessionId":"81010000-0000-4000-8000-000000008101","sessionId":"local_test"}"#.to_vec()),
            (root.path().join("task-output/new.output"), b"session id: 81010000-0000-4000-8000-000000008101\n".to_vec()),
            (project.join("new.jsonl"), b"{\"type\":\"user\",\"cwd\":\"/new-session\",\"timestamp\":\"2026-11-06T17:59:00Z\"}\n".to_vec()),
        ];
        // Append, truncate, same-size in-place rewrite with a restored mtime,
        // then delete. Every result is compared to an independent fresh source.
        fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"{\"type\":\"custom-title\",\"sessionId\":\"81010000-0000-4000-8000-000000008101\",\"customTitle\":\"appended\"}\n").unwrap();
        assert_fresh(&mut source, root.path(), now);
        fs::write(
            &path,
            &original[..original.iter().position(|b| *b == b'\n').unwrap() + 1],
        )
        .unwrap();
        assert_fresh(&mut source, root.path(), now);
        for (path, bytes) in mutations.drain(..) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            assert_fresh(&mut source, root.path(), now);
            assert_fresh(&mut source, root.path(), now);
        }
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        let text = String::from_utf8(original)
            .unwrap()
            .replace("Carry on", "Go ahead");
        fs::write(&path, text).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert_fresh(&mut source, root.path(), now);
        fs::remove_file(&path).unwrap();
        assert_fresh(&mut source, root.path(), now);
    }

    #[test]
    fn fingerprint_process_exit_and_probe_recovery_match_fresh_scan() {
        use multi_link_core::Liveness;
        use std::cell::Cell;
        struct Probe(Cell<Liveness>);
        impl ProcessProbe for Probe {
            fn probe(&self, _: u32, _: &str) -> Liveness {
                self.0.get()
            }
        }
        let root = tempfile::tempdir().unwrap();
        let records = root.path().join(".claude/sessions");
        std::fs::create_dir_all(&records).unwrap();
        std::fs::write(records.join("42.json"), br#"{"pid":42,"sessionId":"synthetic","cwd":"/synthetic","procStart":"synthetic","startedAt":1798488000000,"status":"busy","updatedAt":1798488000000,"statusUpdatedAt":1798488000000}"#).unwrap();
        let now = Timestamp::parse("2026-12-28T20:00:00Z").unwrap();
        let probe = Probe(Cell::new(Liveness::Alive));
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        for live in [
            Liveness::Alive,
            Liveness::Alive,
            Liveness::Gone,
            Liveness::Unavailable,
            Liveness::Alive,
        ] {
            probe.0.set(live);
            let actual = source.pass_with_probe(now, false, &probe).unwrap();
            let fresh = MenubarSource::new(Some(root.path().into()))
                .unwrap()
                .pass_with_probe(now, false, &probe)
                .unwrap();
            assert_eq!(actual, fresh);
            assert_eq!(actual.0["running"], live != Liveness::Gone);
        }
    }

    #[test]
    fn cached_report_repicks_idle_without_file_changes() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join(".codex/sessions");
        std::fs::create_dir_all(&project).unwrap();
        let start = Timestamp::parse("2026-12-28T20:00:00Z").unwrap();
        for i in 0..4 {
            let at = Timestamp::from_epoch_ms(start.epoch_ms() + i * 60_000).unwrap();
            let records = [
                json!({"type":"session_meta","timestamp":at,"payload":{"id":format!("idle-{i}"),"cwd":"/synthetic","originator":"codex_exec"}}),
                json!({"type":"event_msg","timestamp":at,"payload":{"type":"task_started","turn_id":"turn"}}),
                json!({"type":"event_msg","timestamp":at,"payload":{"type":"task_complete","turn_id":"turn"}}),
            ];
            std::fs::write(
                project.join(format!("rollout-{i}.jsonl")),
                records.iter().map(|r| format!("{r}\n")).collect::<String>(),
            )
            .unwrap();
        }
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        for (seconds, folded) in [
            (1080, vec![]),
            (1081, vec!["idle-0"]),
            (1082, vec!["idle-0"]),
            (3601, vec![]),
        ] {
            let now = Timestamp::from_epoch_ms(start.epoch_ms() + seconds * 1000).unwrap();
            let actual = source.pass(now, false).unwrap();
            let fresh = MenubarSource::new(Some(root.path().into()))
                .unwrap()
                .pass(now, false)
                .unwrap();
            assert_eq!(actual, fresh);
            let rows = actual.0["repos"][0]["rows"].as_array().unwrap();
            assert_eq!(
                rows.iter()
                    .filter(|r| r["folded"] == true)
                    .map(|r| r["id"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                folded
            );
            assert_eq!(rows.len(), if seconds == 3601 { 3 } else { 4 });
        }
    }

    #[test]
    fn unchanged_watch_reuses_report_but_refreshes_minutes_and_limits() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join(".codex/sessions");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("rollout-test.jsonl"), concat!(
            "{\"type\":\"session_meta\",\"timestamp\":\"2026-12-28T20:00:00Z\",\"payload\":{\"id\":\"test\",\"cwd\":\"/synthetic\",\"originator\":\"codex_exec\"}}\n",
            "{\"type\":\"event_msg\",\"timestamp\":\"2026-12-28T20:00:00Z\",\"payload\":{\"type\":\"task_started\",\"turn_id\":\"turn\"}}\n",
            "{\"type\":\"event_msg\",\"timestamp\":\"2026-12-28T20:00:00Z\",\"payload\":{\"type\":\"task_complete\",\"turn_id\":\"turn\"}}\n"
        )).unwrap();
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        for seconds in [0, 1, 3, 59, 60, 900, 901, 3600, 3601] {
            let now = Timestamp::from_epoch_ms(
                Timestamp::parse("2026-12-28T20:00:00Z").unwrap().epoch_ms() + seconds * 1000,
            )
            .unwrap();
            let actual = source.pass(now, true).unwrap();
            let expected = MenubarSource::new(Some(root.path().into()))
                .unwrap()
                .pass(now, true)
                .unwrap();
            assert_eq!(actual, expected, "second {seconds}");
            if seconds == 3 {
                assert_eq!(source.rebuilds, 2, "unchanged checks must reuse the report");
            }
            if seconds == 900 {
                assert_eq!(actual.0["statuses"]["your_turn"], 1);
            }
            if seconds == 901 {
                assert_eq!(actual.0["statuses"]["idle"], 1);
            }
            if seconds == 3600 {
                assert_eq!(actual.0["repos"].as_array().unwrap().len(), 1);
            }
            if seconds == 3601 {
                assert_eq!(actual.0["repos"], json!([]));
            }
        }
    }

    #[test]
    fn cached_family_crosses_descendant_idle_and_hide_limits_without_file_changes() {
        struct Alive;
        impl ProcessProbe for Alive {
            fn probe(&self, _: u32, _: &str) -> multi_link_core::Liveness {
                multi_link_core::Liveness::Alive
            }
        }
        let root = tempfile::tempdir().unwrap();
        let parent = "aaaaaaaa-0000-4000-8000-000000000001";
        let child = "aaaaaaaa-0000-4000-8000-000000000002";
        let project = root.path().join(".claude/projects/synthetic");
        let records = root.path().join(".claude/sessions");
        let app = root
            .path()
            .join("Library/Application Support/Claude/claude-code-sessions/a/b");
        for dir in [&project, &records, &app] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let at = |s| Timestamp::parse(s).unwrap();
        let start = at("2026-12-28T20:00:00Z");
        let finish = at("2026-12-28T20:20:00Z");
        for (id, pid, clock, status) in [(parent, 41, start, "idle"), (child, 42, finish, "busy")] {
            std::fs::write(project.join(format!("{id}.jsonl")), format!("{}\n", json!({"type":"user","sessionId":id,"cwd":"/synthetic","timestamp":clock,"message":{"role":"user","content":"Synthetic prompt"}}))).unwrap();
            std::fs::write(records.join(format!("{pid}.json")), json!({"pid":pid,"sessionId":id,"cwd":"/synthetic","procStart":"synthetic","startedAt":start.epoch_ms(),"status":status,"updatedAt":clock.epoch_ms(),"statusUpdatedAt":clock.epoch_ms()}).to_string()).unwrap();
        }
        std::fs::write(
            app.join("local_parent.json"),
            json!({"sessionId":"local_parent","cliSessionId":parent,"cwd":"/synthetic"})
                .to_string(),
        )
        .unwrap();
        std::fs::write(app.join("local_child.json"), json!({"sessionId":"local_child","cliSessionId":child,"cwd":"/synthetic","spawnedFrom":{"sessionId":"local_parent"}}).to_string()).unwrap();
        let status = |report: &Value| {
            report["repos"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|r| r["rows"].as_array().unwrap())
                .find(|r| r["id"] == parent)
                .map(|r| r["status"].as_str().unwrap().to_owned())
        };
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        let (working, _) = source.pass_with_probe(finish, false, &Alive).unwrap();
        assert_eq!(status(&working).as_deref(), Some("your_turn"));
        let file = records.join("42.json");
        let mut record: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        record["status"] = json!("idle");
        std::fs::write(file, record.to_string()).unwrap();
        for (elapsed, expected) in [
            (0, Some("your_turn")),
            (900_000, Some("your_turn")),
            (900_001, Some("idle")),
            (3_600_000, Some("idle")),
            (3_600_001, None),
        ] {
            let now = Timestamp::from_epoch_ms(finish.epoch_ms() + elapsed).unwrap();
            let (report, _) = source.pass_with_probe(now, false, &Alive).unwrap();
            assert_eq!(status(&report).as_deref(), expected, "elapsed {elapsed}");
            let fresh = MenubarSource::new(Some(root.path().into()))
                .unwrap()
                .pass_with_probe(now, false, &Alive)
                .unwrap();
            assert_eq!(report, fresh.0);
        }
    }

    #[test]
    fn cached_report_follows_subagent_starts_finishes_and_silence() {
        use std::{fs, io::Write};
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join(".claude/projects/synthetic");
        let agents = project.join("main/subagents");
        let records = root.path().join(".claude/sessions");
        for dir in [&agents, &records] {
            fs::create_dir_all(dir).unwrap();
        }
        let start = Timestamp::parse("2026-12-28T20:00:00Z").unwrap();
        let at = |ms: i64| Timestamp::from_epoch_ms(start.epoch_ms() + ms).unwrap();
        let append = |path: PathBuf, record: Value| {
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            writeln!(file, "{record}").unwrap();
        };
        let main = project.join("main.jsonl");
        append(
            main.clone(),
            json!({"type":"user","sessionId":"main","cwd":"/synthetic","timestamp":start,"message":{"content":"Synthetic"}}),
        );
        fs::write(records.join("7.json"), json!({"pid":7,"sessionId":"main","cwd":"/synthetic","procStart":"synthetic","startedAt":start.epoch_ms(),"status":"idle","updatedAt":start.epoch_ms(),"statusUpdatedAt":start.epoch_ms()}).to_string()).unwrap();
        let mut source = MenubarSource::new(Some(root.path().into())).unwrap();
        // Status, count and box of the one session, always equal to a fresh scan.
        let mut check = |ms: i64, status: &str, count: Option<usize>| {
            let report = assert_fresh(&mut source, root.path(), at(ms));
            let repo = &report["repos"][0];
            let row = &repo["rows"][0];
            assert_eq!(row["status"], status, "{ms}");
            assert_eq!(repo["status"], status, "{ms}");
            assert_eq!(report["statuses"][status], 1, "{ms}");
            assert_eq!(row["state"], "idle");
            assert_eq!(
                row.get("subagents_running").map(|r| r["count"].clone()),
                count.map(Value::from),
                "{ms}"
            );
        };
        check(1_000, "your_turn", None);
        for (id, ms) in [("a", 2_000), ("b", 5_000), ("c", 5_000), ("d", 5_000)] {
            append(
                agents.join(format!("agent-{id}.jsonl")),
                json!({"type":"assistant","sessionId":"main","timestamp":at(ms)}),
            );
        }
        check(5_000, "working", Some(4));
        let finish = |id: &str, ms: i64| json!({"type":"queue-operation","operation":"enqueue","sessionId":"main","timestamp":at(ms),"content":format!("<task-notification><task-id>{id}</task-id><status>completed</status>")});
        append(main.clone(), finish("a", 6_000));
        check(6_000, "working", Some(3));
        append(main.clone(), finish("b", 7_000));
        append(
            agents.join("agent-c.jsonl"),
            json!({"type":"assistant","sessionId":"main","timestamp":at(9_000)}),
        );
        check(9_000, "working", Some(2));
        // No file changes from here: only the clock crosses each silence limit.
        check(3_600_000, "working", Some(2));
        check(3_605_000, "working", Some(2));
        check(3_605_001, "working", Some(1));
        check(3_609_000, "working", Some(1));
        let hidden = assert_fresh(&mut source, root.path(), at(3_609_001));
        assert_eq!(hidden["repos"], json!([]));
    }

    #[test]
    fn silence_and_age_of_subagents_bound_the_cached_report() {
        use multi_link_model::{SubagentsRunning, rules::SUBAGENT_SILENT_MS};
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let ago = |ms: i64| Timestamp::from_epoch_ms(now.epoch_ms() - ms).unwrap();
        let mut session = candidate_sessions().remove(0);
        // Nothing else of this session changes within the next minute.
        for clock in [&mut session.last_activity, &mut session.started_at] {
            *clock = ago(30 * 86_400_000);
        }
        session.status_since = None;
        session.state_since = None;
        session.activity.clear();
        let deadline = |session: &Session| {
            report_deadline(std::slice::from_ref(session), now) - now.epoch_ms()
        };
        assert_eq!(deadline(&session), 60_000);
        session.subagents_running = Some(SubagentsRunning {
            count: 2,
            since: ago(10 * 3_600_000),
            oldest_activity: Some(ago(SUBAGENT_SILENT_MS - 5_000)),
        });
        assert_eq!(deadline(&session), 5_000);
        session.subagents_running = Some(SubagentsRunning {
            count: 2,
            since: ago(119_000),
            oldest_activity: Some(now),
        });
        assert_eq!(deadline(&session), 1_000);
        // K15: time alone ends a background command.
        session.subagents_running = None;
        session.background_since = Some(ago(multi_link_model::rules::BACKGROUND_MAX_MS - 5_000));
        assert_eq!(deadline(&session), 5_001);
    }

    #[test]
    fn menu_web_repo_projection_shares_visibility_boundaries_without_activity() {
        use multi_link_model::Status;
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        for (status, age, since_age, expected) in [
            (Status::Idle, 3600, Some(3600), 1),
            (Status::Idle, 3601, Some(3601), 0),
            (Status::NeedsYou, 10800, Some(10800), 1),
            (Status::Working, 10800, None, 1),
            (Status::Idle, 10800, Some(60), 1),
            (Status::Idle, 60, Some(10800), 1),
        ] {
            let mut session = candidate_sessions().remove(0);
            session.repo = "/synthetic".into();
            session.status = status;
            let ago =
                |seconds: i64| Timestamp::from_epoch_ms(now.epoch_ms() - seconds * 1000).unwrap();
            session.last_activity = Timestamp::from_epoch_ms(now.epoch_ms() - age * 1000).unwrap();
            session.status_since = since_age.map(ago);
            session.activity.clear();
            let row_status = serde_json::to_value(status).unwrap();
            let id = session.id.clone();
            let report = project_with_rows(now, &[session], |_| {
                Ok(json!({"sections":[{"name":"recent","rows":[
                    {"id":id,"harness":"claude","state":"idle","status":row_status,"children":[]}
                ]}]}))
            })
            .unwrap();
            assert_eq!(report.repos.len(), expected, "{status:?}, {age}");
        }
    }

    #[test]
    fn repo_wire_owner_uses_top_rows_and_exposes_counts() {
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let mut sessions = candidate_sessions();
        sessions.truncate(2);
        for (i, s) in sessions.iter_mut().enumerate() {
            s.repo = "/repo".into();
            s.id = format!("row-{i}");
            s.last_activity = Timestamp::from_epoch_ms(now.epoch_ms() - 60_000).unwrap();
            s.status = if i == 0 {
                multi_link_model::Status::NeedsYou
            } else {
                multi_link_model::Status::Working
            };
        }
        let report = project_with_rows(now, &sessions, |_| Ok(json!({"sections":[{"name":"working","rows":[
            {"id":"row-0","harness":"claude","state":"waiting","status":"needs_you","children":[]},
            {"id":"row-1","harness":"claude","state":"busy","status":"working","children":[]}
        ]}]}))).unwrap();
        let wire = serde_json::to_value(report).unwrap();
        assert_eq!(wire["repos"][0]["status"], "working");
        assert_eq!(
            wire["repos"][0]["statuses"],
            json!({"needs_you":1,"your_turn":0,"working":1,"stuck":0,"idle":0})
        );
        assert_eq!(wire["statuses"]["needs_you"], 1);
    }

    #[test]
    fn nested_runs_own_box_and_counts_until_folded() {
        use multi_link_model::Status;
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        for (status, expected, count) in [
            (Status::Working, "working", 1),
            (Status::NeedsYou, "needs_you", 1),
            (Status::YourTurn, "your_turn", 2),
            (Status::Ended, "your_turn", 1),
        ] {
            let mut sessions = candidate_sessions();
            sessions.truncate(2);
            for (i, s) in sessions.iter_mut().enumerate() {
                s.repo = "/repo".into();
                s.id = format!("row-{i}");
                s.status = if i == 0 { Status::YourTurn } else { status };
                s.last_activity = Timestamp::from_epoch_ms(now.epoch_ms() - 60_000).unwrap();
            }
            let report = project_with_rows(now, &sessions, |_| Ok(json!({"sections":[{"name":"recent","rows":[
                {"id":"row-0","harness":"claude","state":"idle","status":"your_turn","children":[
                    {"id":"row-1","harness":"codex","state":"unknown","status":status}
                ]}
            ]}]}))).unwrap();
            let wire = serde_json::to_value(report).unwrap();
            assert_eq!(wire["repos"][0]["status"], expected);
            assert_eq!(wire["statuses"][expected], count);
            assert_eq!(wire["repos"][0]["rows"][0]["status"], "your_turn");
        }
    }

    #[test]
    fn shared_pass_matches_legacy_report_and_notifications_cold_and_warm() {
        for (fixture, at) in [
            ("sessions-phase8", "2026-11-06T18:00:00Z"),
            ("sessions-phase14", "2026-11-10T22:20:00Z"),
            ("sessions-phase29", "2026-12-12T20:10:00Z"),
        ] {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures")
                .join(fixture);
            let mut new = MenubarSource::new(Some(root.clone())).unwrap();
            let mut old = Scanner::default();
            let mut cache = TurnCache::default();
            for seconds in [0, 3, 6] {
                let now = Timestamp::from_epoch_ms(
                    Timestamp::parse(at).unwrap().epoch_ms() + seconds * 1000,
                )
                .unwrap();
                let opts = Options {
                    state_dir: PathBuf::new(),
                    now,
                    since: Some(WINDOW),
                    repo_mode: RepoMode::Fixture,
                    probe: &FixtureProcessProbe,
                };
                let refresh =
                    super::super::tui::legacy_refresh(&mut old, &root, &opts, None, false).unwrap();
                let all = Options {
                    since: None,
                    state_dir: PathBuf::new(),
                    ..opts
                };
                let (sessions, links) = old.refresh(&root, &all).unwrap();
                let resolver = old.open_resolver(&root).unwrap();
                let expected = project(
                    &refresh,
                    &sessions.report.sessions,
                    &root,
                    RepoMode::Fixture,
                    &resolver,
                    &mut cache,
                )
                .unwrap();
                let mut runs = Vec::new();
                for repo in completion_repos(&sessions.report.sessions, now) {
                    runs.extend(rows::done_runs(
                        &root,
                        repo,
                        &sessions.report.sessions,
                        &links.report.links,
                        &mut cache,
                    ));
                }
                let (actual, actual_runs) = new.pass(now, true).unwrap();
                assert_eq!(
                    actual,
                    serde_json::to_value(expected).unwrap(),
                    "{fixture}, tick {seconds}"
                );
                assert_eq!(actual_runs, runs);
            }
        }
    }

    #[test]
    fn h3_wire_sorts_across_sections_without_changing_section_names() {
        use multi_link_model::Status;
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let base = candidate_sessions().remove(0);
        let sessions: Vec<_> = [
            ("work-old", Status::Working),
            ("need", Status::NeedsYou),
            ("work-new", Status::Working),
            ("stuck", Status::Stuck),
            ("done", Status::YourTurn),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (id, status))| {
            let mut s = base.clone();
            s.id = id.into();
            s.repo = "/synthetic".into();
            s.status = status;
            s.last_activity = now;
            s.started_at =
                Timestamp::from_epoch_ms(now.epoch_ms() - (10 - i as i64) * 60_000).unwrap();
            s
        })
        .collect();
        let report = project_with_rows(now, &sessions, |_| Ok(json!({"sections":[
            {"name":"working","rows":[{"id":"work-old","children":[]},{"id":"work-new","children":[]}]},
            {"name":"waiting","rows":[{"id":"need","children":[]},{"id":"stuck","children":[]}]},
            {"name":"recent","rows":[{"id":"done","children":[]}]}
        ]}))).unwrap();
        let rows = &report.repos[0].rows;
        assert_eq!(
            rows.iter()
                .map(|r| r["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["need", "work-new", "work-old", "stuck", "done"]
        );
        assert_eq!(rows[0]["section"], "waiting");
        assert_eq!(rows[1]["section"], "working");
    }

    #[test]
    fn h3_a_done_session_with_a_working_codex_run_sorts_as_working() {
        use multi_link_model::Status;
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let base = candidate_sessions().remove(0);
        let sessions: Vec<_> = [
            ("owner", Status::YourTurn, 30),
            ("run", Status::Working, 29),
            ("newer", Status::YourTurn, 5),
            ("newer-run", Status::YourTurn, 1),
        ]
        .into_iter()
        .map(|(id, status, ago)| {
            let mut s = base.clone();
            s.id = id.into();
            s.repo = "/synthetic".into();
            s.status = status;
            s.last_activity = now;
            s.started_at = Timestamp::from_epoch_ms(now.epoch_ms() - ago * 60_000).unwrap();
            s
        })
        .collect();
        let report = project_with_rows(now, &sessions, |_| {
            Ok(json!({"sections":[{"name":"recent","rows":[
                {"id":"newer","harness":"claude","children":[{"id":"newer-run","harness":"codex","status":"ended"}]},
                {"id":"owner","harness":"claude","children":[{"id":"run","harness":"codex","status":"working"}]}
            ]}]}))
        })
        .unwrap();
        let ids: Vec<_> = report.repos[0]
            .rows
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["owner", "newer"]);
    }

    fn candidate_sessions() -> Vec<Session> {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-phase14");
        let options = Options {
            state_dir: PathBuf::new(),
            now: Timestamp::parse("2026-11-10T22:20:00Z").unwrap(),
            since: None,
            repo_mode: RepoMode::Fixture,
            probe: &FixtureProcessProbe,
        };
        let template = Scanner::default()
            .sessions(&fixture, &options)
            .unwrap()
            .report
            .sessions
            .remove(0);
        [
            (
                "/old-finished",
                "2026-11-10T20:19:59.999Z",
                State::Finished,
                false,
            ),
            ("/old-busy", "2026-11-10T20:19:59.999Z", State::Busy, false),
            ("/boundary", "2026-11-10T20:20:00Z", State::Finished, false),
            ("/waiting", "2026-11-09T22:20:00Z", State::Waiting, false),
            ("/stale", "2026-11-09T22:20:00Z", State::Stale, false),
            ("/imported", "2026-11-10T22:19:00Z", State::Busy, true),
            ("/recent", "2026-11-10T22:19:00Z", State::Busy, false),
            ("/recent", "2026-11-09T22:20:00Z", State::Finished, false),
        ]
        .into_iter()
        .map(|(repo, at, state, imported)| {
            let mut session = template.clone();
            session.repo = repo.into();
            session.last_activity = Timestamp::parse(at).unwrap();
            session.state = state;
            session.status = match state {
                State::Busy => multi_link_model::Status::Working,
                State::Waiting => multi_link_model::Status::NeedsYou,
                State::Stale => multi_link_model::Status::Stuck,
                _ => multi_link_model::Status::Ended,
            };
            session.status_since = Some(session.last_activity);
            session.imported = imported;
            session
        })
        .collect()
    }

    #[test]
    fn a_repo_that_stopped_to_ask_is_listed_before_a_working_one() {
        use multi_link_model::Status;
        let now = Timestamp::parse("2026-11-10T22:20:00Z").unwrap();
        let base = candidate_sessions().remove(0);
        let make = |repo: &str, status| {
            let mut s = base.clone();
            s.id = repo.into();
            s.repo = repo.into();
            s.state = State::Idle;
            s.status = status;
            s.last_activity = now;
            s
        };
        let mut asked = make("/asked", Status::NeedsYou);
        asked.last_activity = Timestamp::from_epoch_ms(now.epoch_ms() - 600_000).unwrap();
        // Older than the ended one, and still listed before it.
        let mut quiet = make("/idle", Status::Idle);
        quiet.last_activity = Timestamp::from_epoch_ms(now.epoch_ms() - 1_800_000).unwrap();
        let sessions = [
            make("/ended", Status::Ended),
            make("/works", Status::Working),
            asked,
            make("/done", Status::YourTurn),
            quiet,
        ];
        let report = project_with_rows(now, &sessions, |repo| {
            Ok(json!({"sections":[{"name":"recent","rows":[
                {"id":repo,"harness":"claude","state":"idle","children":[]}]}]}))
        })
        .unwrap();
        let order: Vec<_> = report
            .repos
            .iter()
            .map(|r| (r.repo.as_str(), r.tier))
            .collect();
        assert_eq!(
            order,
            [
                ("/asked", "waiting"),
                ("/works", "busy"),
                ("/done", "other"),
                ("/idle", "other"),
                ("/ended", "other")
            ]
        );
        assert_eq!(report.waiting, 0, "the legacy count keeps its meaning");
    }

    #[test]
    fn projection_never_builds_rows_for_old_finished_or_imported_only_repos() {
        let sessions = candidate_sessions();
        let mut calls = Vec::new();
        let report = project_with_rows(
            Timestamp::parse("2026-11-10T22:20:00Z").unwrap(),
            &sessions,
            |repo| {
                calls.push(repo.to_owned());
                Ok(json!({"sections": []}))
            },
        )
        .unwrap();
        assert_eq!(calls, ["/old-busy", "/recent", "/waiting"]);
        assert!(report.repos.is_empty());
    }

    #[test]
    fn completion_scans_only_repos_with_activity_in_the_window() {
        let sessions = candidate_sessions();
        assert_eq!(
            completion_repos(&sessions, Timestamp::parse("2026-11-10T22:20:00Z").unwrap())
                .into_iter()
                .collect::<Vec<_>>(),
            ["/boundary", "/imported", "/recent"]
        );
    }

    struct ScriptClock {
        tick: usize,
        end: usize,
    }
    impl WatchRuntime for ScriptClock {
        fn parent(&self) -> u32 {
            if self.tick < self.end { 42 } else { 99 }
        }
        fn elapsed(&self) -> Duration {
            Duration::from_secs(self.tick as u64 * 3)
        }
        fn now(&self) -> Result<Timestamp, WatchError> {
            Ok(Timestamp::from_epoch_ms(
                Timestamp::parse("2026-11-10T22:20:00Z")?.epoch_ms() + self.tick as i64 * 3000,
            )?)
        }
        fn wait(&mut self, duration: Duration) {
            assert_eq!(duration, Duration::from_secs(3));
            self.tick += 1;
        }
    }

    fn replay(markers: &impl MarkerStore) -> String {
        let script: Value = serde_json::from_str(include_str!(
            "../../../fixtures/expected/menubar/watch-script.json"
        ))
        .unwrap();
        let ticks = script["ticks"].as_array().unwrap();
        let mut runtime = ScriptClock {
            tick: 0,
            end: ticks.len(),
        };
        let mut index = 0;
        let mut output = Vec::new();
        let pass = |now| {
            let tick = &ticks[index];
            index += 1;
            assert_eq!(
                Timestamp::parse(tick["now"].as_str().unwrap()).unwrap(),
                now
            );
            if let Some(error) = tick["error"].as_str() {
                return Err(io::Error::other(error).into());
            }
            Ok((
                json!({"v":1,"now":now,"waiting":0,"running":false,"repos":[]}),
                serde_json::from_value(tick["runs"].clone()).unwrap(),
            ))
        };
        watch(&mut output, &mut runtime, 42, true, markers, pass).unwrap();
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn menubar_watcher_replays_claudes_script_byte_for_byte() {
        let temp = tempfile::tempdir().unwrap();
        let markers = FileMarkers(temp.path().into());
        assert_eq!(
            replay(&markers),
            include_str!("../../../fixtures/expected/menubar/watch-codex-done.jsonl")
        );
        assert_eq!(
            std::fs::read_dir(temp.path().join("notified"))
                .unwrap()
                .count(),
            2
        );
    }
}
