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
                    waiting |= item["state"] == "waiting";
                    busy |= item["state"] == "busy";
                    report.running |= item["state"] == "busy";
                    if item["harness"] == "claude"
                        && matches!(item["state"].as_str(), Some("waiting" | "stale"))
                    {
                        report.waiting += 1;
                    }
                }
                for counts in [&mut report.statuses, &mut statuses] {
                    match row["status"].as_str() {
                        Some("needs_you") => counts.needs_you += 1,
                        Some("your_turn") => counts.your_turn += 1,
                        Some("working") => counts.working += 1,
                        Some("stuck") => counts.stuck += 1,
                        Some("idle") => counts.idle += 1,
                        _ => {}
                    }
                }
                rows.push(flattened);
            }
        }
        if rows.is_empty() {
            continue;
        }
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
        let status = multi_link_model::rules::box_status(
            rows.iter()
                .filter_map(|row| {
                    sessions
                        .iter()
                        .find(|s| row["id"].as_str() == Some(s.id.as_str()))
                })
                .map(|s| (s.status, s.last_activity)),
            now,
        );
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
    let rank = |tier| match tier {
        "waiting" => 0,
        "busy" => 1,
        _ => 2,
    };
    report.repos.sort_by(|a, b| {
        rank(a.tier)
            .cmp(&rank(b.tier))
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
    let mut runtime = Runtime {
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
        watch(&mut out, &mut runtime, parent, args.notify, &markers, pass)
    } else {
        super::json(&mut out, &pass(runtime.now()?)?.0)?;
        Ok(())
    }
}

/// Warm all-repository scan source, shared by the menu-bar and web watchers.
pub(crate) struct MenubarSource {
    root: PathBuf,
    mode: RepoMode,
    scanner: Scanner,
    cache: TurnCache,
    real_probe: RealProcessProbe,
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
        })
    }
    pub(crate) fn pass(
        &mut self,
        now: Timestamp,
        notify: bool,
    ) -> Result<(Value, Vec<DoneRun>), WatchError> {
        let probe: &dyn ProcessProbe = match self.mode {
            RepoMode::Fixture => &FixtureProcessProbe,
            RepoMode::Real => &self.real_probe,
        };
        let options = Options {
            state_dir: super::state_dir(&self.root),
            now,
            since: Some(WINDOW),
            repo_mode: self.mode,
            probe,
        };
        let (refresh, sessions, links) =
            super::tui::refresh_parts(&mut self.scanner, &self.root, &options, None, false)?;
        let sessions = sessions.report.sessions;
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
        Ok((serde_json::to_value(report)?, runs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use multi_link_model::State;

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
