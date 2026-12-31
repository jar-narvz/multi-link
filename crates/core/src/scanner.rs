//! Stateful, read-only refreshes. Only parsed data is cached; state and windows
//! are recomputed on every pass.
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::SystemTime,
};

use multi_link_claude::{AppRecordRead, ClaudeScan, ParsedFile, SessionRecord};
use multi_link_codex::{Discovery, ReadFailure, Rollout};
use multi_link_model::{HookSummary, OverviewReport, RepoSteps, Skipped, Timestamp};

#[path = "scan_cache.rs"]
mod disk;

use crate::{LinksOutput, Liveness, Options, ProcessProbe, RepoMode, SessionsOutput};

/// First-load progress shared with the UI. A handle represents one generation;
/// attach a fresh handle for another load. The worker calls `finish` only after
/// sending its first complete report (including the all-time pass).
#[derive(Clone, Default)]
pub struct LoadProgress(Arc<ProgressState>);

#[derive(Default)]
struct ProgressState {
    phase: AtomicUsize,
    total: AtomicUsize,
    done: AtomicUsize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadSnapshot {
    pub phase: &'static str,
    pub files_total: usize,
    pub files_done: usize,
}

impl LoadProgress {
    pub fn snapshot(&self) -> LoadSnapshot {
        // Publishing the phase releases the final total; it never changes again.
        let phase = self.0.phase.load(Ordering::Acquire);
        if phase == 0 {
            return LoadSnapshot {
                phase: "listing",
                files_total: 0,
                files_done: 0,
            };
        }
        LoadSnapshot {
            phase: ["listing", "reading", "linking", "done"][phase],
            files_total: self.0.total.load(Ordering::Acquire),
            files_done: self.0.done.load(Ordering::Acquire),
        }
    }

    pub fn finish(&self) {
        self.0.phase.store(3, Ordering::Release);
    }
}

/// Reuse this refresh's batch results during session assembly.
#[derive(Clone)]
struct BatchProcessProbe {
    results: HashMap<(u32, String), Liveness>,
}

impl ProcessProbe for BatchProcessProbe {
    fn probe(&self, pid: u32, proc_start: &str) -> Liveness {
        self.results
            .get(&(pid, proc_start.to_owned()))
            .copied()
            .unwrap_or(Liveness::Unavailable)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ParseStats {
    pub files: usize,
    /// Bytes fed to parsers; excludes metadata and sample-validation I/O.
    pub bytes: u64,
}

/// File identity includes change time, so restored mtimes cannot hide rewrites.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Stamp {
    len: u64,
    modified: SystemTime,
    inode: u64,
    device: u64,
    changed: (i64, i64),
    mode: u32,
}

// Each harness retains at most eight recently grown transcripts, with a total
// 32 MiB budget for serialized parser state plus samples (collection overhead is
// additional). There is no transcript-size limit. Large discardable records need
// not occupy retained state. Over-budget states are returned but not retained.
const RESUME_SLOTS: usize = 8;
const RESUME_BUDGET: usize = 32 * 1024 * 1024;
const SAMPLE_HEAD: u64 = 4096;
const SAMPLE_TAIL: u64 = 65536;
struct Resume<P> {
    path: PathBuf,
    stamp: Stamp,
    samples: Samples,
    parser: P,
    weight: usize,
}
struct ResumeCache<P> {
    entries: std::collections::VecDeque<Resume<P>>,
    weight: usize,
}
impl<P> Default for ResumeCache<P> {
    fn default() -> Self {
        Self {
            entries: Default::default(),
            weight: 0,
        }
    }
}
impl<P> ResumeCache<P> {
    fn take(&mut self, path: &Path) -> Option<Resume<P>> {
        let index = self.entries.iter().position(|r| r.path == path)?;
        let entry = self.entries.remove(index)?;
        self.weight -= entry.weight;
        Some(entry)
    }
    fn prune(&mut self) {
        self.entries.retain(|r| r.path.exists());
        self.weight = self.entries.iter().map(|r| r.weight).sum();
    }
}
#[derive(PartialEq, Eq)]
struct Samples {
    head: Vec<u8>,
    tail: Vec<u8>,
}
impl Samples {
    fn read(file: &mut fs::File, len: u64) -> io::Result<Self> {
        use std::io::{Read, Seek, SeekFrom};
        let mut head = vec![0; len.min(SAMPLE_HEAD) as usize];
        file.seek(SeekFrom::Start(0))?;
        file.read_exact(&mut head)?;
        let tail_len = len.min(SAMPLE_TAIL);
        let mut tail = vec![0; tail_len as usize];
        file.seek(SeekFrom::Start(len - tail_len))?;
        file.read_exact(&mut tail)?;
        Ok(Self { head, tail })
    }
    fn bytes(&self) -> usize {
        self.head.len() + self.tail.len()
    }
}
trait TranscriptParser {
    fn feed(&mut self, bytes: &[u8]) -> io::Result<()>;
    fn state_bytes(&self) -> usize;
}
impl TranscriptParser for multi_link_claude::Parser {
    fn feed(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.feed(bytes)
    }
    fn state_bytes(&self) -> usize {
        self.state_bytes()
    }
}
impl TranscriptParser for multi_link_codex::Parser {
    fn feed(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.feed(bytes)
    }
    fn state_bytes(&self) -> usize {
        self.state_bytes()
    }
}

/// Append-only heuristic: compare the first 4 KiB and the last 64 KiB before
/// the old end, plus device/inode and growth. An in-place middle edit outside
/// both samples combined with growth is missed until restart.
fn resume_read<P: TranscriptParser>(
    saved: &mut ResumeCache<P>,
    path: &Path,
    new: impl FnOnce() -> P,
) -> io::Result<(P, Option<ResumeWitness>, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    let previous = saved.take(path);
    let mut file = fs::File::open(path)?;
    let stamp = Stamp::from_metadata(&file.metadata()?)?;
    let mut reused = 0;
    let mut parser = None;
    if let Some(old) = previous
        && stamp.device == old.stamp.device
        && stamp.inode == old.stamp.inode
        && stamp.len > old.stamp.len
        && Samples::read(&mut file, old.stamp.len)? == old.samples
    {
        reused = old.stamp.len;
        parser = Some(old.parser);
    }
    file.seek(SeekFrom::Start(reused))?;
    let mut parser = parser.unwrap_or_else(new);
    let mut remaining = stamp.len - reused;
    let mut buffer = [0; 65536];
    while remaining > 0 {
        let n = remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..n])?;
        parser.feed(&buffer[..n])?;
        remaining -= n as u64;
    }
    let samples = Samples::read(&mut file, stamp.len)?;
    // Growth during this read is normal. Keep exactly the original end and
    // stamp; the next tick must see and parse any later bytes.
    for after in [Stamp::from_metadata(&file.metadata()?)?, Stamp::read(path)?] {
        if after.device != stamp.device || after.inode != stamp.inode || after.len < stamp.len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "transcript identity or length changed",
            ));
        }
    }
    Ok((parser, Some(ResumeWitness { stamp, samples }), reused))
}
struct ResumeWitness {
    stamp: Stamp,
    samples: Samples,
}
fn save_resume<P: TranscriptParser>(
    saved: &mut ResumeCache<P>,
    path: &Path,
    parser: P,
    witness: Option<ResumeWitness>,
) {
    let Some(w) = witness else {
        return;
    };
    let weight = parser.state_bytes().saturating_add(w.samples.bytes());
    if weight > RESUME_BUDGET {
        return;
    }
    while saved.entries.len() >= RESUME_SLOTS || saved.weight + weight > RESUME_BUDGET {
        let old = saved.entries.pop_front().unwrap();
        saved.weight -= old.weight;
    }
    saved.weight += weight;
    saved.entries.push_back(Resume {
        path: path.to_owned(),
        stamp: w.stamp,
        samples: w.samples,
        parser,
        weight,
    });
}

struct Cache<T>(HashMap<PathBuf, (Stamp, T)>);

impl<T> Default for Cache<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl Stamp {
    fn read(path: &Path) -> io::Result<Self> {
        Self::from_metadata(&fs::metadata(path)?)
    }
    fn from_metadata(meta: &fs::Metadata) -> io::Result<Self> {
        Ok(Self {
            len: meta.len(),
            modified: meta.modified()?,
            inode: meta.ino(),
            device: meta.dev(),
            changed: (meta.ctime(), meta.ctime_nsec()),
            mode: meta.mode(),
        })
    }
}

impl<T: Clone> Cache<T> {
    fn read(
        &mut self,
        path: &Path,
        stats: &mut ParseStats,
        parse: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        let meta = match fs::metadata(path) {
            Ok(meta) => meta,
            Err(error) => {
                self.0.remove(path);
                return Err(error);
            }
        };
        let stamp = Stamp {
            len: meta.len(),
            modified: meta.modified()?,
            inode: meta.ino(),
            device: meta.dev(),
            changed: (meta.ctime(), meta.ctime_nsec()),
            mode: meta.mode(),
        };
        if let Some((old, value)) = self.0.get(path)
            && old == &stamp
        {
            return Ok(value.clone());
        }
        // Invalidate first: a failed parse must never leave a reusable old value.
        self.0.remove(path);
        stats.files += 1;
        stats.bytes += stamp.len;
        let value = parse()?;
        self.0.insert(path.to_owned(), (stamp, value.clone()));
        Ok(value)
    }

    fn read_transcript<P: TranscriptParser>(
        &mut self,
        path: &Path,
        stats: &mut ParseStats,
        saved: &mut ResumeCache<P>,
        new: impl FnOnce() -> P,
        result: impl FnOnce(&P) -> T,
        full: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        let stamp = Stamp::read(path).inspect_err(|_| {
            self.0.remove(path);
            saved.take(path);
        })?;
        if let Some((old, value)) = self.0.get(path)
            && old == &stamp
        {
            return Ok(value.clone());
        }
        self.0.remove(path);
        stats.files += 1;
        match resume_read(saved, path, new) {
            Ok((parser, Some(witness), reused)) => {
                stats.bytes += witness.stamp.len - reused;
                let value = result(&parser);
                // Only the captured, parsed end is cached, even if the file grew.
                self.0
                    .insert(path.to_owned(), (witness.stamp.clone(), value.clone()));
                save_resume(saved, path, parser, Some(witness));
                Ok(value)
            }
            _ => {
                // Shrink, replace, short read or a speculative I/O failure uses
                // exactly one legacy full parse. No new report error path or
                // reusable stamp can escape from the failed incremental read.
                stats.bytes += stamp.len;
                full()
            }
        }
    }

    fn prune(&mut self) {
        self.0.retain(|path, _| path.exists());
    }
}

/// One refresh's full result: the overview plus the sessions and links it was
/// built from (their diagnostics and reports, for the CLI and the timeline).
#[derive(Debug)]
pub struct OverviewOutput {
    pub report: OverviewReport,
    pub sessions: SessionsOutput,
    pub links: LinksOutput,
}

/// Own one scanner per refresh worker. Changing roots clears all caches.
/// Statistics describe the most recent sessions/links call. Diagnostics are
/// separate from the stable JSON reports (including hook-directory failures).
#[derive(Default)]
pub struct Scanner {
    root: Option<PathBuf>,
    disk: Option<disk::DiskCache>,
    directories: HashMap<PathBuf, io::Result<Vec<PathBuf>>>,
    rollout_manifest: Option<io::Result<AppManifest>>,
    app_manifest: Option<AppManifest>,
    resolver_scan: Option<ClaudeScan>,
    pass: Option<Pass>,
    // Last assembled states decide whether opening needs a process snapshot.
    open_context: Option<(RepoMode, bool)>,
    parse_threads: Option<usize>,
    progress: Option<LoadProgress>,
    #[cfg(test)]
    after_prefill: Option<fn(&Path)>,
    #[cfg(test)]
    reverse_parses: bool,
    #[cfg(test)]
    completed_parses: Vec<PathBuf>,
    pub(crate) live_cache: crate::live::CallCache,
    #[cfg(test)]
    pub(crate) live_reads: Vec<String>,
    claude: Cache<ParsedFile>,
    claude_resume: ResumeCache<multi_link_claude::Parser>,
    codex_resume: ResumeCache<multi_link_codex::Parser>,
    records: Cache<Option<SessionRecord>>,
    app_records: Cache<AppRecordRead>,
    codex: Cache<(Option<Rollout>, Vec<Skipped>)>,
    hooks: Cache<crate::hook::Records>,
    hook_summary: HookSummary,
    outputs: Cache<String>,
    output_paths: HashSet<PathBuf>,
    watch_git: Option<[u64; 2]>,
    watch_probe: Option<BatchProcessProbe>,
    watch_parses: ParseStats,
    repos: HashMap<String, crate::RepoPaths>,
    pub stats: ParseStats,
    pub diagnostics: Vec<String>,
    /// Files the last `claude_transcripts` call had to parse (cache misses); None until it runs.
    #[cfg(test)]
    graph_parsed: Option<usize>,
}

type ClaudeInputs = (
    ClaudeScan,
    Vec<multi_link_claude::Invocation>,
    HashMap<String, Option<Timestamp>>,
    // App-record directories that exist but could not be listed.
    Vec<ReadFailure>,
);

/// Paths found, and folders that could not be listed.
type AppManifest = (Vec<PathBuf>, Vec<(String, io::Error)>);

struct Inputs {
    claude: ClaudeScan,
    codex: Discovery,
    hooks: crate::hook::Records,
    waiting: HashSet<String>,
    invocations: Vec<multi_link_claude::Invocation>,
}

// io::Error is not Clone; preserve OS codes as well as custom diagnostics.
fn copy_error(error: &io::Error) -> io::Error {
    error.raw_os_error().map_or_else(
        || io::Error::new(error.kind(), error.to_string()),
        io::Error::from_raw_os_error,
    )
}

fn copy_claude(scan: &ClaudeScan) -> ClaudeScan {
    ClaudeScan {
        transcripts: scan.transcripts.clone(),
        records: scan.records.clone(),
        bad_records: scan.bad_records.clone(),
        app_records: scan.app_records.clone(),
        skipped: scan.skipped.clone(),
    }
}

impl Inputs {
    fn copy(&self) -> Self {
        Self {
            claude: copy_claude(&self.claude),
            codex: Discovery {
                rollouts: self.codex.rollouts.clone(),
                skipped: self.codex.skipped.clone(),
                unreadable: self
                    .codex
                    .unreadable
                    .iter()
                    .map(|r| ReadFailure {
                        file: r.file.clone(),
                        error: copy_error(&r.error),
                    })
                    .collect(),
            },
            hooks: self.hooks.clone(),
            waiting: self.waiting.clone(),
            invocations: self.invocations.clone(),
        }
    }
}

struct Pass {
    root: PathBuf,
    state_dir: PathBuf,
    now: Timestamp,
    mode: RepoMode,
    inputs: Inputs,
    probe: BatchProcessProbe,
}

impl Pass {
    fn matches(&self, root: &Path, options: &Options<'_>) -> bool {
        self.root == root
            && self.now == options.now
            && self.mode == options.repo_mode
            && self.state_dir == options.state_dir
    }
}

enum ParseJob {
    AppRecord(PathBuf, Stamp),
    Claude(PathBuf, Stamp, bool),
    Codex(PathBuf, Stamp),
}

impl ParseJob {
    fn parse(&self, root: &Path) -> io::Result<ParsedJob> {
        match self {
            Self::AppRecord(path, stamp) => multi_link_claude::read_app_record(path)
                .map(|read| ParsedJob::AppRecord(path.clone(), stamp.clone(), read)),
            Self::Claude(path, stamp, subagent) => {
                multi_link_claude::parse_file(root, path, *subagent)
                    .map(|parsed| ParsedJob::Claude(path.clone(), stamp.clone(), parsed))
            }
            Self::Codex(path, stamp) => {
                let mut skipped = Vec::new();
                multi_link_codex::parse_file(root, path, &mut skipped).map(|rollout| {
                    ParsedJob::Codex(path.clone(), stamp.clone(), (rollout, skipped))
                })
            }
        }
    }
}

enum ParsedJob {
    AppRecord(PathBuf, Stamp, AppRecordRead),
    Claude(PathBuf, Stamp, ParsedFile),
    Codex(PathBuf, Stamp, (Option<Rollout>, Vec<Skipped>)),
}

impl Scanner {
    fn adopt_root(&mut self, root: &Path) {
        if self.root.as_deref() != Some(root) {
            *self = Self {
                root: Some(root.to_owned()),
                parse_threads: self.parse_threads,
                progress: self.progress.clone(),
                #[cfg(test)]
                after_prefill: self.after_prefill,
                #[cfg(test)]
                reverse_parses: self.reverse_parses,
                ..Default::default()
            };
        }
    }

    // Refresh the small record cache using metadata already read for this key.
    // New/changed pid identities join the one liveness batch before assembly.
    fn watch_records(&mut self, root: &Path, files: &mut Vec<[u64; 2]>) -> Option<()> {
        let directory = root.join(".claude/sessions");
        let kind = watch_file(&directory, files)?;
        if !kind.dir {
            if !kind.exists {
                self.records.0.clear();
            }
            return if kind.exists { None } else { Some(()) };
        }
        let mut present = HashSet::new();
        for entry in fs::read_dir(&directory).ok()? {
            let path = entry.ok()?.path();
            let kind = watch_file(&path, files)?;
            if !extension(&path, "json") {
                continue;
            }
            let Some(stamp) = kind.stamp else {
                self.records.0.remove(&path);
                continue;
            };
            if !self
                .records
                .0
                .get(&path)
                .is_some_and(|(old, _)| old == &stamp)
            {
                let record = multi_link_claude::read_session_record(root, &path);
                self.watch_parses.files += 1;
                self.watch_parses.bytes += stamp.len;
                self.records.0.insert(path.clone(), (stamp, record));
            }
            present.insert(path);
        }
        self.records.0.retain(|path, _| present.contains(path));
        Some(())
    }

    /// A conservative identity of all dashboard sources, including missing files.
    /// Errors other than absence disable reuse, so a recovery cannot stay hidden.
    pub fn watch_fingerprint(
        &mut self,
        root: &Path,
        options: &Options<'_>,
        sessions: &[multi_link_model::Session],
    ) -> Option<[u64; 2]> {
        self.adopt_root(root);
        self.watch_probe = None;
        self.watch_parses = ParseStats::default();
        self.watch_fingerprint_inner(root, options, sessions)
    }

    pub fn end_watch_sample(&mut self) {
        self.watch_probe = None;
    }

    fn watch_fingerprint_inner(
        &mut self,
        root: &Path,
        options: &Options<'_>,
        sessions: &[multi_link_model::Session],
    ) -> Option<[u64; 2]> {
        let mut files = Vec::new();
        // The effective offset is checked by the UI source too; record system
        // timezone changes even when today's offset happens to stay the same.
        files.push(watch_hash(&("timezone", std::env::var_os("TZ"))));
        watch_file(Path::new("/etc/localtime"), &mut files)?;
        watch_tree(&root.join(".claude/projects"), 3, true, &mut files)?;
        self.watch_records(root, &mut files)?;
        watch_tree(&root.join(".codex/sessions"), usize::MAX, false, &mut files)?;
        watch_tree(
            &root.join("Library/Application Support/Claude/claude-code-sessions"),
            2,
            true,
            &mut files,
        )?;
        let state = if options.repo_mode == RepoMode::Fixture {
            root.join(".multi-link")
        } else {
            options.state_dir.clone()
        };
        watch_tree(&state.join("hook"), 0, false, &mut files)?;
        for path in &self.output_paths {
            watch_file(path, &mut files)?;
        }
        let repos: HashSet<_> = sessions.iter().map(|s| s.repo.as_str()).collect();
        for repo in repos {
            for name in ["PLAN.md", "PROGRESS.md"] {
                watch_file(&Path::new(repo).join(name), &mut files)?;
                if let Some(folder) = crate::overview::plan_folder(root, options.repo_mode, repo)
                    && folder != Path::new(repo)
                {
                    watch_file(&folder.join(name), &mut files)?;
                }
            }
        }
        let mut git = Vec::new();
        if options.repo_mode == RepoMode::Real {
            let mut cwds: HashSet<_> = sessions.iter().map(|s| s.cwd.as_str()).collect();
            cwds.extend(self.repos.keys().map(String::as_str));
            let mut ancestors = HashSet::new();
            for cwd in cwds {
                watch_cwd_with_ancestors(Path::new(cwd), &mut git, &mut ancestors)?;
            }
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| root.to_owned());
            let xdg = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            for config in [
                root.join(".gitconfig"),
                root.join(".config/git/config"),
                home.join(".gitconfig"),
                xdg.join("git/config"),
                PathBuf::from("/etc/gitconfig"),
                PathBuf::from("/opt/homebrew/etc/gitconfig"),
                PathBuf::from("/usr/local/etc/gitconfig"),
            ]
            .into_iter()
            .collect::<HashSet<_>>()
            {
                watch_config(&config, &mut git)?;
            }
        }
        let git_key = watch_key(&mut git);
        if self.watch_git != Some(git_key) {
            crate::repo::invalidate_place_cache(
                self.repos
                    .values()
                    .filter_map(|r| r.checkout.to_str())
                    .chain(sessions.iter().map(|s| s.checkout.as_str())),
            );
            self.repos.clear();
            self.watch_git = Some(git_key);
        }
        files.extend(git);
        let requests: Vec<_> = self
            .records
            .0
            .values()
            .filter_map(|(_, r)| r.as_ref())
            .map(|r| (r.pid, r.proc_start.as_str()))
            .collect();
        let live = options.probe.batch(&requests);
        self.watch_probe = Some(BatchProcessProbe {
            results: requests
                .iter()
                .zip(&live)
                .map(|((pid, start), live)| ((*pid, (*start).to_owned()), *live))
                .collect(),
        });
        for (request, live) in requests.iter().zip(live) {
            let state = match live {
                Liveness::Alive => 0_u8,
                Liveness::Gone => 1,
                Liveness::Unavailable => 2,
            };
            files.push(watch_hash(&("live", request, state)));
        }
        Some(watch_key(&mut files))
    }

    /// Clock boundaries not represented by the visible rows (notably hook expiry).
    pub fn watch_deadline(&self, now: Timestamp) -> i64 {
        let mut next = now.epoch_ms() + 60_000;
        for (_, records) in self.hooks.0.values() {
            for record in &records.records {
                let deadline = record.at.epoch_ms() + 86_400_001;
                if deadline > now.epoch_ms() {
                    next = next.min(deadline);
                }
            }
        }
        next
    }

    /// Override the worker count for deterministic equivalence tests.
    #[doc(hidden)]
    pub fn with_parse_threads(n: usize) -> Self {
        Self {
            parse_threads: Some(n.max(1)),
            ..Self::default()
        }
    }

    pub fn set_progress(&mut self, progress: LoadProgress) {
        self.progress = Some(progress);
    }

    /// Share one discovery and liveness sample with every assembly in a UI tick.
    /// Windows may differ inside the closure; a subsequent call starts fresh.
    pub fn in_pass<T>(
        &mut self,
        root: &Path,
        options: &Options<'_>,
        run: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<T> {
        let inputs = self.read(root, options)?;
        let probe = self.batch_probe(options, &inputs);
        let previous = self.pass.replace(Pass {
            root: root.to_owned(),
            state_dir: options.state_dir.clone(),
            now: options.now,
            mode: options.repo_mode,
            inputs,
            probe,
        });
        let result = run(self);
        self.pass = previous;
        result
    }

    fn batch_probe(&self, options: &Options<'_>, inputs: &Inputs) -> BatchProcessProbe {
        if let Some(pass) = &self.pass
            && self
                .root
                .as_deref()
                .is_some_and(|root| pass.matches(root, options))
        {
            return pass.probe.clone();
        }
        if let Some(sample) = &self.watch_probe {
            return sample.clone();
        }
        let requests: Vec<_> = inputs
            .claude
            .records
            .iter()
            .map(|r| (r.pid, r.proc_start.as_str()))
            .collect();
        BatchProcessProbe {
            results: requests
                .iter()
                .zip(options.probe.batch(&requests))
                .map(|((pid, start), live)| ((*pid, (*start).to_owned()), live))
                .collect(),
        }
    }

    // A generation keeps successful listings and failures alike. Readers retain
    // their own error policies without enumerating a directory a second time.
    fn children(&mut self, path: &Path) -> io::Result<Vec<PathBuf>> {
        self.directories
            .entry(path.to_owned())
            .or_insert_with(|| children(path))
            .as_ref()
            .map(Clone::clone)
            .map_err(copy_error)
    }

    fn children_or_report(
        &mut self,
        root: &Path,
        path: &Path,
        failures: &mut Vec<(String, io::Error)>,
    ) -> Vec<PathBuf> {
        self.children(path).unwrap_or_else(|error| {
            failures.push((relative(root, path), error));
            Vec::new()
        })
    }

    fn rollout_paths(&mut self, root: &Path) -> io::Result<AppManifest> {
        if self.rollout_manifest.is_none() {
            self.rollout_manifest = Some(rollout_paths(root));
        }
        match self.rollout_manifest.as_ref().unwrap() {
            Ok((paths, failures)) => Ok((
                paths.clone(),
                failures
                    .iter()
                    .map(|(p, e)| (p.clone(), copy_error(e)))
                    .collect(),
            )),
            Err(error) => Err(copy_error(error)),
        }
    }

    fn app_paths(&mut self, root: &Path) -> AppManifest {
        let (paths, failures) = self
            .app_manifest
            .get_or_insert_with(|| app_record_paths(root));
        (
            paths.clone(),
            failures
                .iter()
                .map(|(p, e)| (p.clone(), copy_error(e)))
                .collect(),
        )
    }

    fn parse_jobs(&mut self, root: &Path) -> Vec<ParseJob> {
        let mut jobs = Vec::new();
        for project in self
            .children(&root.join(".claude/projects"))
            .unwrap_or_default()
        {
            if !project.is_dir() {
                continue;
            }
            for path in self.children(&project).unwrap_or_default() {
                if !path.is_file() || !extension(&path, "jsonl") {
                    continue;
                }
                let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let subs = self
                    .children(&project.join(id).join("subagents"))
                    .unwrap_or_default();
                for (path, subagent) in std::iter::once((path, false)).chain(
                    subs.into_iter()
                        .filter(|p| {
                            p.is_file()
                                && extension(p, "jsonl")
                                && p.file_stem()
                                    .and_then(|s| s.to_str())
                                    .and_then(|s| s.strip_prefix("agent-"))
                                    .is_some_and(|s| !s.is_empty())
                        })
                        .map(|p| (p, true)),
                ) {
                    if let Ok(stamp) = Stamp::read(&path) {
                        if self
                            .claude
                            .0
                            .get(&path)
                            .is_some_and(|(old, _)| old == &stamp)
                        {
                            continue;
                        }
                        if self.claude.0.contains_key(&path) {
                            continue;
                        }
                        jobs.push(ParseJob::Claude(path, stamp, subagent));
                    }
                }
            }
        }
        for path in self.rollout_paths(root).unwrap_or_default().0 {
            if let Ok(stamp) = Stamp::read(&path) {
                if self
                    .codex
                    .0
                    .get(&path)
                    .is_some_and(|(old, _)| old == &stamp)
                {
                    continue;
                }
                if self.codex.0.contains_key(&path) {
                    continue;
                }
                jobs.push(ParseJob::Codex(path, stamp));
            }
        }
        // Listing failures are deliberately left to the existing serial reader.
        let (app_paths, _) = self.app_paths(root);
        for path in app_paths {
            if let Ok(stamp) = Stamp::read(&path) {
                if self
                    .app_records
                    .0
                    .get(&path)
                    .is_some_and(|(old, _)| old == &stamp)
                {
                    continue;
                }
                self.app_records.0.remove(&path);
                jobs.push(ParseJob::AppRecord(path, stamp));
            }
        }
        jobs
    }

    // Parsing is speculative: serial assembly uses the same manifest and remains
    // authoritative for errors, ordering, and files that change during a parse.
    fn prefill(&mut self, root: &Path) {
        let jobs = self.parse_jobs(root);
        let progress = self
            .progress
            .as_ref()
            .filter(|p| p.0.phase.load(Ordering::Acquire) == 0);
        if let Some(p) = progress {
            p.0.total.store(jobs.len(), Ordering::Release);
            p.0.phase
                .store(if jobs.is_empty() { 2 } else { 1 }, Ordering::Release);
        }
        #[cfg(test)]
        let jobs = {
            let mut jobs = jobs;
            if self.reverse_parses {
                jobs.reverse();
            }
            jobs
        };
        let next = AtomicUsize::new(0);
        let results = Mutex::new(Vec::new());
        let threads = self
            .parse_threads
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from));
        std::thread::scope(|scope| {
            for _ in 0..threads.min(jobs.len()) {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(index) else {
                            break;
                        };
                        let result = job.parse(root);
                        // Failed speculative reads discard partial diagnostics and are
                        // retried by the serial loop, with its existing error policy.
                        if let Ok(result) = result {
                            results.lock().unwrap().push(result);
                        }
                        if let Some(p) = progress {
                            p.0.done.fetch_add(1, Ordering::Release);
                        }
                    }
                });
            }
        });
        for result in results.into_inner().unwrap() {
            let (path, bytes) = match result {
                ParsedJob::AppRecord(path, stamp, value) => {
                    let bytes = stamp.len;
                    self.app_records.0.insert(path.clone(), (stamp, value));
                    (path, bytes)
                }
                ParsedJob::Claude(path, stamp, value) => {
                    let bytes = stamp.len;
                    self.claude.0.insert(path.clone(), (stamp, value));
                    (path, bytes)
                }
                ParsedJob::Codex(path, stamp, value) => {
                    let bytes = stamp.len;
                    self.codex.0.insert(path.clone(), (stamp, value));
                    (path, bytes)
                }
            };
            #[cfg(test)]
            self.completed_parses.push(path.clone());
            let _ = path;
            self.stats.files += 1;
            self.stats.bytes += bytes;
        }
        if let Some(p) = progress {
            p.0.phase.store(2, Ordering::Release);
        }
    }

    fn read(&mut self, root: &Path, options: &Options<'_>) -> io::Result<Inputs> {
        if let Some(pass) = &self.pass
            && pass.matches(root, options)
        {
            return Ok(pass.inputs.copy());
        }
        self.adopt_root(root);
        self.directories.clear();
        self.rollout_manifest = None;
        self.app_manifest = None;
        self.resolver_scan = None;
        self.stats = std::mem::take(&mut self.watch_parses);
        self.diagnostics.clear();
        self.claude_resume.prune();
        self.codex_resume.prune();
        self.claude.prune();
        self.records.prune();
        self.app_records.prune();
        self.codex.prune();
        self.hooks.prune();
        self.outputs.prune();
        if options.repo_mode == RepoMode::Real
            && self
                .disk
                .as_ref()
                .is_none_or(|disk| !disk.matches(&options.state_dir))
        {
            self.disk = Some(disk::DiskCache::new(root, &options.state_dir));
            let jobs = self.parse_jobs(root);
            for job in jobs {
                match job {
                    ParseJob::Claude(path, stamp, _) => {
                        if let Some(value) =
                            self.disk.as_mut().unwrap().load(&path, &stamp, "claude")
                        {
                            self.claude.0.insert(path, (stamp, value));
                        }
                    }
                    ParseJob::Codex(path, stamp) => {
                        if let Some(value) =
                            self.disk.as_mut().unwrap().load(&path, &stamp, "codex")
                        {
                            self.codex.0.insert(path, (stamp, value));
                        }
                    }
                    ParseJob::AppRecord(path, stamp) => {
                        if let Some(value) = self.disk.as_mut().unwrap().load(&path, &stamp, "app")
                        {
                            self.app_records.0.insert(path, (stamp, value));
                        }
                    }
                }
            }
        }
        self.prefill(root);
        #[cfg(test)]
        if let Some(hook) = self.after_prefill {
            hook(root);
        }
        let (claude, invocations, latest, app_unreadable) = self.read_claude(root)?;
        self.resolver_scan = Some(copy_claude(&claude));
        let mut codex = self.read_codex(root)?;
        codex.unreadable.extend(app_unreadable);
        let hooks = self.read_hooks(root, options, &mut codex);
        self.hook_summary = hooks.summary();
        let waiting = claude
            .transcripts
            .iter()
            .filter_map(|transcript| {
                let timestamp = latest.get(&transcript.transcript).copied().flatten();
                let hook = hooks
                    .records
                    .iter()
                    .filter(|r| r.session_id == transcript.id)
                    .max_by_key(|r| (r.at, r.line))?;
                // Recheck age each scan: parsed hooks can stay cached while time advances.
                (hook.waiting
                    && timestamp.is_none_or(|at| at < hook.at)
                    && crate::state::within_window(
                        options.now,
                        hook.at,
                        std::time::Duration::from_secs(24 * 60 * 60),
                    ))
                .then(|| transcript.transcript.clone())
            })
            .collect();
        if self.stats.files > 0
            && options.repo_mode == RepoMode::Real
            && let Some(disk) = &mut self.disk
        {
            disk.save(&self.claude, &self.codex, &self.app_records);
        }
        Ok(Inputs {
            claude,
            codex,
            hooks,
            waiting,
            invocations,
        })
    }

    fn read_claude(&mut self, root: &Path) -> io::Result<ClaudeInputs> {
        let mut claude = ClaudeScan::default();
        let mut invocations = Vec::new();
        let mut latest: HashMap<String, Option<Timestamp>> = HashMap::new();
        // One damaged path costs only itself. The source folders stay errors: an empty
        // report would hide that nothing could be read.
        let mut failures = Vec::new();
        for project in self.children(&root.join(".claude/projects"))? {
            if !project.is_dir() {
                continue;
            }
            for path in self.children_or_report(root, &project, &mut failures) {
                if !path.is_file() || !extension(&path, "jsonl") {
                    continue;
                }
                let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let parsed = self.claude.read_transcript(
                    &path,
                    &mut self.stats,
                    &mut self.claude_resume,
                    || multi_link_claude::Parser::new(root, &path, false),
                    multi_link_claude::Parser::result,
                    || multi_link_claude::parse_file(root, &path, false),
                );
                let parsed = match parsed {
                    Ok(parsed) => parsed,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => {
                        failures.push((relative(root, &path), error));
                        continue;
                    }
                };
                let mut transcript = parsed.transcript;
                let mut timestamp = parsed.latest_timestamp;
                claude.skipped.extend(parsed.skipped);
                invocations.extend(parsed.invocations);
                let folder = project.join(id).join("subagents");
                for subpath in self.children_or_report(root, &folder, &mut failures) {
                    if !subpath.is_file() || !extension(&subpath, "jsonl") {
                        continue;
                    }
                    let Some(agent) = subpath
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .and_then(|s| s.strip_prefix("agent-"))
                        .filter(|s| !s.is_empty())
                    else {
                        continue;
                    };
                    let parsed = self.claude.read_transcript(
                        &subpath,
                        &mut self.stats,
                        &mut self.claude_resume,
                        || multi_link_claude::Parser::new(root, &subpath, true),
                        multi_link_claude::Parser::result,
                        || multi_link_claude::parse_file(root, &subpath, true),
                    );
                    let parsed = match parsed {
                        Ok(parsed) => parsed,
                        Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                        Err(error) => {
                            failures.push((relative(root, &subpath), error));
                            continue;
                        }
                    };
                    transcript.add_subagent(agent, parsed.transcript);
                    timestamp = timestamp.max(parsed.latest_timestamp);
                    claude.skipped.extend(parsed.skipped);
                    invocations.extend(parsed.invocations);
                }
                transcript.subagents.sort();
                latest.insert(transcript.transcript.clone(), timestamp);
                claude.transcripts.push(transcript);
            }
        }
        for path in self.children(&root.join(".claude/sessions"))? {
            if !extension(&path, "json") {
                continue;
            }
            match self.records.read(&path, &mut self.stats, || {
                Ok(multi_link_claude::read_session_record(root, &path))
            }) {
                Ok(Some(record)) => claude.records.push(record),
                _ => claude.bad_records.push(relative(root, &path)),
            }
        }
        // Desktop-app records (8.4c S1): cached per file like the reads above. An
        // absent directory is silent; a directory that cannot be listed is unreadable.
        let (app_paths, app_failures) = self.app_paths(root);
        let app_unreadable = failures
            .into_iter()
            .chain(app_failures)
            .map(|(file, error)| ReadFailure { file, error })
            .collect();
        for path in app_paths {
            let read = match self.app_records.read(&path, &mut self.stats, || {
                multi_link_claude::read_app_record(&path)
            }) {
                Ok(read) => read,
                // Deleted between listing and reading: nothing to report.
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(_) => AppRecordRead::Bad,
            };
            match read {
                AppRecordRead::Record(record) => claude.app_records.push(record),
                AppRecordRead::Ignored => {}
                AppRecordRead::Bad => claude.bad_records.push(relative(root, &path)),
            }
        }
        claude
            .transcripts
            .sort_by(|a, b| a.transcript.cmp(&b.transcript));
        claude.records.sort_by(|a, b| a.record.cmp(&b.record));
        claude.bad_records.sort();
        invocations.sort_by(|a, b| {
            (a.at, &a.parent, &a.invocation).cmp(&(b.at, &b.parent, &b.invocation))
        });
        Ok((claude, invocations, latest, app_unreadable))
    }

    /// Every Claude transcript, built from the file-key cache `read_claude`
    /// uses, in the shape `multi_link_claude::scan` returns (G11). The graph
    /// reads these only for their calls, so `stats` and `diagnostics` are left
    /// as the refresh set them.
    pub(crate) fn claude_transcripts(
        &mut self,
        root: &Path,
    ) -> io::Result<Vec<multi_link_claude::Transcript>> {
        let stats = self.stats;
        let diagnostics = self.diagnostics.clone();
        let result = self.read_claude(root);
        #[cfg(test)]
        {
            self.graph_parsed = Some(self.stats.files - stats.files);
        }
        self.stats = stats;
        self.diagnostics = diagnostics;
        result.map(|(claude, ..)| claude.transcripts)
    }

    fn read_codex(&mut self, root: &Path) -> io::Result<Discovery> {
        let (paths, failures) = self.rollout_paths(root)?;
        let mut codex = Discovery::default();
        codex.unreadable.extend(
            failures
                .into_iter()
                .map(|(file, error)| ReadFailure { file, error }),
        );
        for path in paths {
            // Preserve partial skips even when a rollout read fails.
            let mut skipped = Vec::new();
            let parsed = if path.extension().is_some_and(|e| e == "zst") {
                self.codex.read(&path, &mut self.stats, || {
                    let rollout = multi_link_codex::parse_file(root, &path, &mut skipped)?;
                    Ok((rollout, skipped.clone()))
                })
            } else {
                self.codex.read_transcript(
                    &path,
                    &mut self.stats,
                    &mut self.codex_resume,
                    || multi_link_codex::Parser::new(root, &path),
                    multi_link_codex::Parser::result,
                    || {
                        let rollout = multi_link_codex::parse_file(root, &path, &mut skipped)?;
                        Ok((rollout, skipped.clone()))
                    },
                )
            };
            match parsed {
                Ok((rollout, skips)) => {
                    codex.rollouts.extend(rollout);
                    codex.skipped.extend(skips);
                }
                Err(error) => {
                    codex.skipped.extend(skipped);
                    codex.unreadable.push(ReadFailure {
                        file: relative(root, &path),
                        error,
                    });
                }
            }
        }
        codex.prefer_plain();
        Ok(codex)
    }

    fn read_hooks(
        &mut self,
        root: &Path,
        options: &Options<'_>,
        codex: &mut Discovery,
    ) -> crate::hook::Records {
        let state = match options.repo_mode {
            RepoMode::Fixture => root.join(".multi-link"),
            RepoMode::Real => options.state_dir.clone(),
        };
        let mut hooks = crate::hook::Records::default();
        match self.children(&state.join("hook")) {
            Ok(paths) => {
                for path in paths {
                    // Like the old reader: regular files only, symlinks skipped.
                    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
                        || !extension(&path, "jsonl")
                        || !path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .is_some_and(crate::hook::uuid)
                    {
                        continue;
                    }
                    match self.hooks.read(&path, &mut self.stats, || {
                        crate::hook::parse_file(root, &path)
                    }) {
                        Ok(parsed) => {
                            hooks.records.extend(parsed.records);
                            hooks.skipped.extend(parsed.skipped);
                        }
                        Err(error) => {
                            self.diagnostics.push(format!("hook read: {error}"));
                            codex.unreadable.push(ReadFailure {
                                file: relative(root, &path),
                                error,
                            });
                        }
                    }
                }
            }
            Err(error) => {
                self.diagnostics.push(format!("hook directory: {error}"));
                codex.unreadable.push(ReadFailure {
                    file: relative(root, &state.join("hook")),
                    error,
                });
            }
        }
        hooks
    }

    fn assemble(&mut self, options: &Options<'_>, inputs: Inputs) -> io::Result<SessionsOutput> {
        let probe = self.batch_probe(options, &inputs);
        let batched = Options {
            state_dir: options.state_dir.clone(),
            now: options.now,
            since: options.since,
            repo_mode: options.repo_mode,
            probe: &probe,
        };
        let mut output = crate::sessions::assemble(
            &batched,
            inputs.claude,
            inputs.codex,
            inputs.hooks,
            &inputs.waiting,
        )?;
        for session in &mut output.report.sessions {
            // Fixture mode keeps repo = checkout = cwd (set by assembly).
            if options.repo_mode == RepoMode::Real {
                let paths = self
                    .repos
                    .entry(session.cwd.clone())
                    .or_insert_with(|| options.repo_mode.map(Path::new(&session.cwd)));
                session.repo = paths.repo.to_string_lossy().into_owned();
                session.checkout = paths.checkout.to_string_lossy().into_owned();
            }
        }
        self.open_context = Some((
            options.repo_mode,
            output
                .report
                .sessions
                .iter()
                .any(crate::open::Resolver::needs_snapshot),
        ));
        Ok(output)
    }

    /// Resolve reopening metadata through the same file-key cache as sessions.
    pub fn open_resolver(&mut self, root: &Path) -> io::Result<crate::open::Resolver> {
        match self.open_context.as_ref().map(|(mode, _)| *mode) {
            Some(RepoMode::Real) => {
                self.open_resolver_with_snapshot(root, &crate::RealProcessProbe::default())
            }
            _ => self.open_resolver_with_snapshot(
                root,
                &crate::probe::FixtureSnapshotProbe {
                    root: root.to_owned(),
                },
            ),
        }
    }

    /// Injectable snapshot seam. Call after a sessions/refresh pass on the same root;
    /// constructing a resolver alone still supports the legacy metadata decisions.
    pub fn open_resolver_with_snapshot(
        &mut self,
        root: &Path,
        probe: &dyn crate::probe::SnapshotProbe,
    ) -> io::Result<crate::open::Resolver> {
        let claude = if self.root.as_deref() == Some(root) {
            match &self.resolver_scan {
                Some(scan) => copy_claude(scan),
                None => self.read_claude(root)?.0,
            }
        } else {
            self.directories.clear();
            self.app_manifest = None;
            self.read_claude(root)?.0
        };
        let mut resolver = crate::open::Resolver::new(claude);
        if self.root.as_deref() == Some(root) && self.open_context.is_some_and(|(_, needed)| needed)
        {
            resolver.set_snapshot(probe.snapshot());
        }
        Ok(resolver)
    }

    pub fn sessions(&mut self, root: &Path, options: &Options<'_>) -> io::Result<SessionsOutput> {
        self.refresh(root, options).map(|(sessions, _)| sessions)
    }

    pub fn links(&mut self, root: &Path, options: &Options<'_>) -> io::Result<LinksOutput> {
        self.refresh(root, options).map(|(_, links)| links)
    }

    /// One full refresh: one discovery pass and one batch liveness probe.
    pub fn refresh(
        &mut self,
        root: &Path,
        options: &Options<'_>,
    ) -> io::Result<(SessionsOutput, LinksOutput)> {
        let inputs = self.read(root, options)?;
        self.refresh_inputs(root, options, inputs)
    }

    fn refresh_inputs(
        &mut self,
        root: &Path,
        options: &Options<'_>,
        inputs: Inputs,
    ) -> io::Result<(SessionsOutput, LinksOutput)> {
        let (links, conflicts) = self.resolve_links(root, options, &inputs)?;
        self.assemble_links(options, inputs, links, conflicts)
    }

    fn resolve_links(
        &mut self,
        root: &Path,
        options: &Options<'_>,
        inputs: &Inputs,
    ) -> io::Result<(Vec<multi_link_model::Link>, usize)> {
        crate::link::resolve(
            root,
            options.repo_mode,
            &inputs.invocations,
            &inputs.codex.rollouts,
            &inputs.hooks,
            &mut |path| {
                self.output_paths.insert(path.to_owned());
                self.outputs
                    .read(path, &mut self.stats, || {
                        if !fs::metadata(path)?.is_file() {
                            return Err(io::Error::other("not a regular file"));
                        }
                        fs::read_to_string(path)
                    })
                    .ok()
            },
        )
    }

    fn assemble_links(
        &mut self,
        options: &Options<'_>,
        inputs: Inputs,
        links: Vec<multi_link_model::Link>,
        conflicts: usize,
    ) -> io::Result<(SessionsOutput, LinksOutput)> {
        let mut sessions = self.assemble(options, inputs)?;
        let links = crate::links::assemble(&sessions, links, conflicts)?;
        crate::sessions::apply_ages(&mut sessions.report, &links.report);
        Ok((sessions, links))
    }

    /// Share discovery and resolved links between window and all-time assemblies.
    pub fn overview_all(
        &mut self,
        root: &Path,
        options: &Options<'_>,
        plans: &mut dyn FnMut(&Path) -> RepoSteps,
    ) -> io::Result<(OverviewOutput, SessionsOutput, LinksOutput)> {
        let inputs = self.read(root, options)?;
        let probe = self.batch_probe(options, &inputs);
        let window = Options {
            state_dir: options.state_dir.clone(),
            probe: &probe,
            ..*options
        };
        let all = Options {
            since: None,
            state_dir: options.state_dir.clone(),
            ..window
        };
        let (links, conflicts) = self.resolve_links(root, options, &inputs)?;
        let (window_sessions, window_links) =
            self.assemble_links(&window, inputs.copy(), links.clone(), conflicts)?;
        let mut report = crate::overview::build(
            root,
            options.repo_mode,
            &window_sessions.report,
            &window_links.report,
            plans,
        );
        report.hook = self.hook_summary.clone();
        let overview = OverviewOutput {
            report,
            sessions: window_sessions,
            links: window_links,
        };
        let (sessions, links) = self.assemble_links(&all, inputs, links, conflicts)?;
        Ok((overview, sessions, links))
    }

    /// One `refresh` plus the overview built from it. `plans` reads a plan
    /// folder with the `steps` rules (the CLI passes the plan crate's parser).
    pub fn overview(
        &mut self,
        root: &Path,
        options: &Options<'_>,
        plans: &mut dyn FnMut(&Path) -> RepoSteps,
    ) -> io::Result<OverviewOutput> {
        let (sessions, links) = self.refresh(root, options)?;
        let mut report = crate::overview::build(
            root,
            options.repo_mode,
            &sessions.report,
            &links.report,
            plans,
        );
        report.hook = self.hook_summary.clone();
        Ok(OverviewOutput {
            report,
            sessions,
            links,
        })
    }
}

fn extension(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|s| s == ext)
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

// Process-local, independently keyed hashes avoid formatting a String per file.
// Both independent 64-bit results must collide for a false cache hit. Inputs are
// local non-adversarial metadata; a 128-bit accidental collision is negligible.
// This is disposable in-memory reuse, not a persistent identity or security check.
fn watch_hash(value: &impl std::hash::Hash) -> [u64; 2] {
    use std::{collections::hash_map::RandomState, hash::BuildHasher, sync::OnceLock};
    static SEEDS: OnceLock<[RandomState; 2]> = OnceLock::new();
    let seeds = SEEDS.get_or_init(|| [RandomState::new(), RandomState::new()]);
    [seeds[0].hash_one(value), seeds[1].hash_one(value)]
}
fn watch_key(records: &mut Vec<[u64; 2]>) -> [u64; 2] {
    records.sort_unstable();
    records.dedup();
    watch_hash(records)
}
fn watch_config(path: &Path, files: &mut Vec<[u64; 2]>) -> Option<()> {
    watch_git_file(path, files);
    Some(())
}
fn watch_git_file(path: &Path, files: &mut Vec<[u64; 2]>) -> Option<WatchKind> {
    let kind = watch_metadata(path, files, true);
    if kind.is_none() {
        files.push(watch_hash(&("git-unavailable", path)));
    }
    kind
}
#[cfg(test)]
fn watch_cwd(cwd: &Path, files: &mut Vec<[u64; 2]>) -> Option<()> {
    watch_cwd_with_ancestors(cwd, files, &mut HashSet::new())
}
fn watch_cwd_with_ancestors(
    cwd: &Path,
    files: &mut Vec<[u64; 2]>,
    ancestors: &mut HashSet<PathBuf>,
) -> Option<()> {
    let canonical = cwd.canonicalize();
    files.push(watch_hash(&(
        "canonical",
        cwd,
        canonical.as_ref().map_err(|e| (e.kind(), e.raw_os_error())),
    )));
    files.push(watch_hash(&(
        "cwd",
        cwd,
        fs::metadata(cwd)
            .map(|m| (m.dev(), m.ino(), m.mode()))
            .map_err(|e| (e.kind(), e.raw_os_error())),
    )));
    for base in std::iter::once(cwd).chain(canonical.as_deref().ok()) {
        for parent in base.ancestors() {
            if !ancestors.insert(parent.to_path_buf()) {
                continue;
            }
            let dot = parent.join(".git");
            let kind = watch_git_file(&dot, files);
            let redirected = if kind.is_some_and(|kind| kind.file) {
                match fs::read_to_string(&dot) {
                    Ok(text) => {
                        let Some(gitdir) = text.trim().strip_prefix("gitdir: ") else {
                            continue;
                        };
                        Some(parent.join(gitdir))
                    }
                    Err(_) => continue,
                }
            } else {
                None
            };
            let directory = redirected.as_deref().unwrap_or(&dot);
            if redirected.is_some() {
                watch_git_file(directory, files);
            }
            for name in ["HEAD", "commondir", "config", "config.worktree"] {
                watch_git_file(&directory.join(name), files);
            }
            if let Ok(common) = fs::read_to_string(directory.join("commondir")) {
                let common = directory.join(common.trim());
                watch_git_file(&common, files);
                for name in ["HEAD", "config", "config.worktree"] {
                    watch_git_file(&common.join(name), files);
                }
            }
        }
    }
    Some(())
}
#[derive(Clone, Default)]
struct WatchKind {
    dir: bool,
    link: bool,
    exists: bool,
    file: bool,
    stamp: Option<Stamp>,
}

fn watch_file(path: &Path, files: &mut Vec<[u64; 2]>) -> Option<WatchKind> {
    watch_metadata(path, files, false)
}
fn watch_metadata(path: &Path, files: &mut Vec<[u64; 2]>, git: bool) -> Option<WatchKind> {
    #[cfg(test)]
    crate::repo::test_counts::with(|c| c.watch_lstat += 1);
    let link = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            files.push(watch_hash(&("missing", path)));
            return Some(WatchKind::default());
        }
        // A folder that lists but cannot be entered; its own stamp shows a change.
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            files.push(watch_hash(&("denied", path)));
            return Some(WatchKind {
                exists: true,
                ..WatchKind::default()
            });
        }
        Err(_) => return None,
    };
    watch_stamp(path, &link, git, false, files);
    let symlink = link.file_type().is_symlink();
    if !symlink {
        return Some(WatchKind {
            dir: link.is_dir(),
            link: false,
            exists: true,
            file: link.is_file(),
            stamp: Stamp::from_metadata(&link).ok(),
        });
    }
    #[cfg(test)]
    crate::repo::test_counts::with(|c| c.watch_stat += 1);
    match fs::metadata(path) {
        Ok(target) => {
            watch_stamp(path, &target, git, true, files);
            Some(WatchKind {
                dir: target.is_dir(),
                link: true,
                exists: true,
                file: target.is_file(),
                stamp: Stamp::from_metadata(&target).ok(),
            })
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            files.push(watch_hash(&("missing-target", path)));
            Some(WatchKind {
                link: true,
                ..Default::default()
            })
        }
        Err(_) => None,
    }
}
fn watch_stamp(path: &Path, m: &fs::Metadata, git: bool, target: bool, files: &mut Vec<[u64; 2]>) {
    if git && m.is_dir() {
        // .git (including linked/common dirs) may change on every git write.
        // Track identity only; HEAD/config/commondir retain their full stamps.
        files.push(watch_hash(&(
            "git-directory",
            path,
            target,
            m.dev(),
            m.ino(),
            m.mode() & 0o170000,
        )));
    } else {
        files.push(watch_hash(&(
            "stamp",
            path,
            target,
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
            m.mode(),
            m.uid(),
        )));
    }
}
fn watch_tree(path: &Path, depth: usize, symlinks: bool, files: &mut Vec<[u64; 2]>) -> Option<()> {
    let kind = watch_file(path, files)?;
    watch_children(path, depth, symlinks, kind, files)
}
fn watch_children(
    path: &Path,
    depth: usize,
    symlinks: bool,
    kind: WatchKind,
    files: &mut Vec<[u64; 2]>,
) -> Option<()> {
    if !kind.dir {
        return if kind.exists { None } else { Some(()) };
    }
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        // Its stamp above changes when the permission does; do not rebuild every tick.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            files.push(watch_hash(&("denied", path)));
            return Some(());
        }
        Err(_) => return None,
    };
    for entry in entries {
        let path = entry.ok()?.path();
        let kind = watch_file(&path, files)?;
        if depth > 0 && kind.dir && (!kind.link || symlinks) {
            watch_children(&path, depth.saturating_sub(1), symlinks, kind, files)?;
        }
    }
    Some(())
}

fn read_directory(path: &Path) -> io::Result<fs::ReadDir> {
    #[cfg(test)]
    crate::repo::test_counts::with(|c| *c.directories.entry(path.to_owned()).or_default() += 1);
    fs::read_dir(path)
}

// Same discovery policies as the harness readers: no Codex symlinks, plain
// rollouts win before parsing, and desktop listing failures stay diagnostics.
// A folder below the source folder that cannot be listed costs only itself.
fn rollout_paths(root: &Path) -> io::Result<AppManifest> {
    fn collect(
        root: &Path,
        directory: &Path,
        paths: &mut Vec<PathBuf>,
        failures: &mut Vec<(String, io::Error)>,
    ) -> io::Result<()> {
        let entries = match read_directory(directory) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            if kind.is_dir() {
                let path = entry.path();
                if let Err(error) = collect(root, &path, paths, failures) {
                    failures.push((relative(root, &path), error));
                }
            } else if kind.is_file()
                && entry.file_name().to_str().is_some_and(|name| {
                    name.starts_with("rollout-")
                        && (name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
                })
            {
                paths.push(entry.path());
            }
        }
        Ok(())
    }
    let mut paths = Vec::new();
    let mut failures = Vec::new();
    collect(
        root,
        &root.join(".codex/sessions"),
        &mut paths,
        &mut failures,
    )?;
    let plain: HashSet<_> = paths
        .iter()
        .filter(|p| extension(p, "jsonl"))
        .cloned()
        .collect();
    paths.retain(|p| !extension(p, "zst") || !plain.contains(&p.with_extension("")));
    paths.sort();
    Ok((paths, failures))
}

fn app_record_paths(root: &Path) -> AppManifest {
    fn list(
        root: &Path,
        directory: &Path,
        failures: &mut Vec<(String, io::Error)>,
    ) -> Vec<PathBuf> {
        let entries = match read_directory(directory) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
            Err(e) => {
                failures.push((relative(root, directory), e));
                return Vec::new();
            }
        };
        let mut paths: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        paths.sort();
        paths
    }
    let mut paths = Vec::new();
    let mut failures = Vec::new();
    for first in list(
        root,
        &root.join("Library/Application Support/Claude/claude-code-sessions"),
        &mut failures,
    ) {
        if !first.is_dir() {
            continue;
        }
        for second in list(root, &first, &mut failures) {
            if !second.is_dir() {
                continue;
            }
            for path in list(root, &second, &mut failures) {
                if extension(&path, "json")
                    && path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.starts_with("local_"))
                    && path.is_file()
                {
                    paths.push(path);
                }
            }
        }
    }
    paths.sort();
    (paths, failures)
}

fn children(path: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match read_directory(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut paths = entries
        .map(|e| e.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FixtureProcessProbe, Liveness, ProcessProbe};
    use std::{cell::Cell, io::Write, time::Duration};

    struct TestParser {
        bytes: usize,
        during_read: Option<Box<dyn FnOnce()>>,
    }
    impl TranscriptParser for TestParser {
        fn state_bytes(&self) -> usize {
            self.bytes
        }
        fn feed(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.bytes += bytes.len();
            if let Some(change) = self.during_read.take() {
                change();
            }
            Ok(())
        }
    }
    #[test]
    fn resume_cache_limits_entries_and_total_state_and_keeps_parsed_stamp() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("source");
        fs::write(&path, b"old\n").unwrap();
        let target = path.clone();
        let mut saved = ResumeCache::default();
        let mut cache = Cache::<usize>::default();
        let mut stats = ParseStats::default();
        let value = cache
            .read_transcript(
                &path,
                &mut stats,
                &mut saved,
                || TestParser {
                    bytes: 0,
                    during_read: Some(Box::new(move || {
                        fs::OpenOptions::new()
                            .append(true)
                            .open(target)
                            .unwrap()
                            .write_all(b"new\n")
                            .unwrap();
                    })),
                },
                |parser| parser.bytes,
                || panic!("ordinary append must not fall back"),
            )
            .unwrap();
        assert_eq!(value, 4);
        assert_eq!(cache.0[&path].0.len, 4);
        let value = cache
            .read_transcript(
                &path,
                &mut stats,
                &mut saved,
                || TestParser {
                    bytes: 0,
                    during_read: None,
                },
                |parser| parser.bytes,
                || panic!("ordinary append must resume"),
            )
            .unwrap();
        assert_eq!(value, 8);
        assert_eq!(cache.0[&path].0.len, 8);
        assert_eq!(stats.bytes, 8);
        for i in 0..10 {
            let candidate = root.path().join(format!("file-{i}"));
            let stamp = Stamp::read(&path).unwrap();
            save_resume(
                &mut saved,
                &candidate,
                TestParser {
                    bytes: 5 * 1024 * 1024,
                    during_read: None,
                },
                Some(ResumeWitness {
                    stamp,
                    samples: Samples {
                        head: vec![],
                        tail: vec![],
                    },
                }),
            );
            assert!(saved.entries.len() <= RESUME_SLOTS);
            assert!(saved.weight <= RESUME_BUDGET);
        }
        assert!(saved.entries.front().unwrap().path.ends_with("file-4"));
        let mut small = ResumeCache::default();
        for i in 0..10 {
            save_resume(
                &mut small,
                &root.path().join(format!("small-{i}")),
                TestParser {
                    bytes: 1,
                    during_read: None,
                },
                Some(ResumeWitness {
                    stamp: Stamp::read(&path).unwrap(),
                    samples: Samples {
                        head: vec![],
                        tail: vec![],
                    },
                }),
            );
        }
        assert_eq!(small.entries.len(), 8);
        assert!(small.entries.front().unwrap().path.ends_with("small-2"));
    }

    #[test]
    fn resume_races_fall_back_once_without_caching_an_unparsed_stamp() {
        for mutation in 0..3 {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join("transcript");
            fs::write(&path, vec![b' '; 128 * 1024]).unwrap();
            let target = path.clone();
            let mut saved = ResumeCache::default();
            let mut cache = Cache::<usize>::default();
            let mut stats = ParseStats::default();
            let full_reads = Cell::new(0);
            let result = cache
                .read_transcript(
                    &path,
                    &mut stats,
                    &mut saved,
                    || TestParser {
                        bytes: 0,
                        during_read: Some(Box::new(move || {
                            if mutation == 1 {
                                let replacement = target.with_extension("new");
                                fs::write(&replacement, b"{}\n").unwrap();
                                fs::rename(replacement, target).unwrap();
                            } else {
                                fs::write(target, b"{}\n").unwrap();
                            }
                        })),
                    },
                    |parser| parser.bytes,
                    || {
                        full_reads.set(full_reads.get() + 1);
                        multi_link_claude::parse_file(root.path(), &path, false)?;
                        Ok(fs::metadata(&path)?.len() as usize)
                    },
                )
                .unwrap();
            assert_eq!(result, 3);
            assert_eq!(full_reads.get(), 1);
            assert!(!cache.0.contains_key(&path));
        }
    }

    #[test]
    fn append_during_resume_read_keeps_exact_parsed_end() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("transcript");
        fs::write(&path, b"old\n").unwrap();
        let target = path.clone();
        let mut saved = ResumeCache::default();
        let (parser, witness, reused) = resume_read(&mut saved, &path, || TestParser {
            bytes: 0,
            during_read: Some(Box::new(move || {
                fs::OpenOptions::new()
                    .append(true)
                    .open(target)
                    .unwrap()
                    .write_all(b"new\n")
                    .unwrap();
            })),
        })
        .unwrap();
        assert_eq!(parser.bytes, 4);
        assert_eq!(reused, 0);
        assert_eq!(witness.as_ref().unwrap().stamp.len, 4);
        save_resume(&mut saved, &path, parser, witness);
        let (parser, witness, reused) = resume_read(&mut saved, &path, || TestParser {
            bytes: 0,
            during_read: None,
        })
        .unwrap();
        assert_eq!(parser.bytes, 8);
        assert_eq!(reused, 4);
        assert_eq!(witness.unwrap().stamp.len, 8);
    }
    #[test]
    fn resume_witness_is_sampled_and_large_files_are_supported() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("transcript");
        fs::write(&path, vec![b'x'; 256 * 1024]).unwrap();
        let mut saved = ResumeCache::default();
        let (_, witness, _) = resume_read(&mut saved, &path, || TestParser {
            bytes: 0,
            during_read: None,
        })
        .unwrap();
        assert!(witness.unwrap().samples.bytes() <= 4096 + 65536);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(40 * 1024 * 1024)
            .unwrap();
        let (parser, witness, _) = resume_read(&mut saved, &path, || TestParser {
            bytes: 0,
            during_read: None,
        })
        .unwrap();
        assert_eq!(parser.bytes, 40 * 1024 * 1024);
        assert!(witness.is_some());
    }
    #[test]
    fn two_alternating_grown_transcripts_each_parse_only_suffixes() {
        for codex in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let project = synthetic(root.path());
            let paths = if codex {
                let dir = root.path().join(".codex/sessions");
                fs::create_dir_all(&dir).unwrap();
                let paths = [dir.join("rollout-a.jsonl"), dir.join("rollout-b.jsonl")];
                for path in &paths {
                    fs::write(path, b"{}\n").unwrap();
                }
                paths
            } else {
                [project.join("a.jsonl"), project.join("b.jsonl")]
            };
            let mut scanner = Scanner::default();
            let opts = options(&FixtureProcessProbe);
            scanner.sessions(root.path(), &opts).unwrap();
            for round in 0..3 {
                for path in &paths {
                    fs::OpenOptions::new()
                        .append(true)
                        .open(path)
                        .unwrap()
                        .write_all(b"{}\n")
                        .unwrap();
                    scanner.sessions(root.path(), &opts).unwrap();
                    if round > 0 {
                        assert_eq!(scanner.stats.bytes, 3, "codex={codex} path={path:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn changed_record_adds_pid_without_a_second_liveness_batch() {
        struct Alive(Cell<usize>);
        impl ProcessProbe for Alive {
            fn probe(&self, _: u32, _: &str) -> Liveness {
                Liveness::Alive
            }
            fn batch(&self, r: &[(u32, &str)]) -> Vec<Liveness> {
                self.0.set(self.0.get() + 1);
                vec![Liveness::Alive; r.len()]
            }
        }
        let home = tempfile::tempdir().unwrap();
        synthetic(home.path());
        let records = home.path().join(".claude/sessions");
        fs::create_dir_all(&records).unwrap();
        let write = |pid: u32, id: &str| {
            fs::write(records.join(format!("{pid}.json")),format!("{{\"pid\":{pid},\"sessionId\":\"{id}\",\"cwd\":\"/synthetic\",\"procStart\":\"start\",\"startedAt\":1793315700000,\"status\":\"busy\",\"updatedAt\":1793315700000,\"statusUpdatedAt\":1793315700000}}")).unwrap()
        };
        write(42, "a");
        let probe = Alive(Cell::new(0));
        let opts = options(&probe);
        let mut scanner = Scanner::default();
        let sessions = scanner
            .sessions(home.path(), &opts)
            .unwrap()
            .report
            .sessions;
        write(43, "b");
        probe.0.set(0);
        scanner
            .watch_fingerprint(home.path(), &opts, &sessions)
            .unwrap();
        let report = scanner
            .in_pass(home.path(), &opts, |s| s.sessions(home.path(), &opts))
            .unwrap()
            .report;
        assert_eq!(
            report.sessions.iter().find(|s| s.id == "b").unwrap().state,
            multi_link_model::State::Busy
        );
        assert_eq!(probe.0.get(), 1);
    }

    #[test]
    fn fingerprint_uses_one_liveness_batch_and_snapshot_only_in_rebuild() {
        struct Alive(Cell<usize>);
        impl ProcessProbe for Alive {
            fn probe(&self, _: u32, _: &str) -> Liveness {
                Liveness::Alive
            }
            fn batch(&self, requests: &[(u32, &str)]) -> Vec<Liveness> {
                self.0.set(self.0.get() + 1);
                vec![Liveness::Alive; requests.len()]
            }
        }
        let home = tempfile::tempdir().unwrap();
        synthetic(home.path());
        let records = home.path().join(".claude/sessions");
        fs::create_dir_all(&records).unwrap();
        fs::write(records.join("42.json"),r#"{"pid":42,"sessionId":"a","cwd":"/synthetic","procStart":"start","startedAt":1793315700000,"status":"busy","updatedAt":1793315700000,"statusUpdatedAt":1793315700000}"#).unwrap();
        let probe = Alive(Cell::new(0));
        let mut opts = options(&probe);
        opts.repo_mode = RepoMode::Real;
        let state = tempfile::tempdir().unwrap();
        opts.state_dir = state.path().into();
        let mut scanner = Scanner::default();
        let sessions = scanner
            .sessions(home.path(), &opts)
            .unwrap()
            .report
            .sessions;
        crate::repo::test_counts::reset();
        probe.0.set(0);
        let key = scanner
            .watch_fingerprint(home.path(), &opts, &sessions)
            .unwrap();
        assert_eq!(probe.0.get(), 1);
        crate::repo::test_counts::with(|c| assert_eq!(c.snapshot, 0));
        scanner.end_watch_sample();
        probe.0.set(0);
        assert_eq!(
            scanner
                .watch_fingerprint(home.path(), &opts, &sessions)
                .unwrap(),
            key
        );
        assert_eq!(probe.0.get(), 1);
        crate::repo::test_counts::with(|c| assert_eq!(c.snapshot, 0));
        scanner
            .in_pass(home.path(), &opts, |s| {
                s.sessions(home.path(), &opts)?;
                Ok(())
            })
            .unwrap();
        scanner.open_resolver(home.path()).unwrap();
        assert_eq!(probe.0.get(), 1);
        crate::repo::test_counts::with(|c| assert_eq!(c.snapshot, 1));
    }

    #[test]
    fn fingerprint_metadata_uses_lstat_and_follows_only_symlinks() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("plain");
        fs::write(&file, "one").unwrap();
        crate::repo::test_counts::reset();
        let mut stamps = Vec::new();
        watch_file(&file, &mut stamps).unwrap();
        crate::repo::test_counts::with(|c| {
            assert_eq!(c.watch_lstat, 1);
            assert_eq!(c.watch_stat, 0);
        });
        let link = root.path().join("link");
        symlink(&file, &link).unwrap();
        crate::repo::test_counts::reset();
        watch_file(&link, &mut Vec::new()).unwrap();
        crate::repo::test_counts::with(|c| {
            assert_eq!(c.watch_lstat, 1);
            assert_eq!(c.watch_stat, 1);
        });
        let mut before = Vec::new();
        watch_file(&link, &mut before).unwrap();
        fs::write(&file, "two").unwrap();
        let mut after = Vec::new();
        watch_file(&link, &mut after).unwrap();
        assert_ne!(before, after);
        crate::repo::test_counts::reset();
        let mut records = Vec::new();
        watch_tree(root.path(), 0, true, &mut records).unwrap();
        crate::repo::test_counts::with(|c| {
            assert_eq!(c.watch_lstat, 3);
            assert_eq!(c.watch_stat, 1);
        });
        let key = watch_key(&mut records);
        assert_eq!(std::mem::size_of_val(&key), 16);
        records.reverse();
        assert_eq!(watch_key(&mut records), key);
    }

    #[test]
    fn git_directory_activity_preserves_maps_but_head_edit_invalidates() {
        let root = tempfile::tempdir().unwrap();
        let project = synthetic(root.path());
        let repo = root.path().join("repo");
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q", "-b", "main"])
                .arg(&repo)
                .status()
                .unwrap()
                .success()
        );
        fs::write(
            project.join("a.jsonl"),
            format!(
                "{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-10-29T23:15:00Z\"}}\n",
                serde_json::to_string(&repo).unwrap()
            ),
        )
        .unwrap();
        let state = tempfile::tempdir().unwrap();
        let mut opts = options(&FixtureProcessProbe);
        opts.repo_mode = RepoMode::Real;
        opts.state_dir = state.path().into();
        let mut scanner = Scanner::default();
        let sessions = scanner
            .sessions(root.path(), &opts)
            .unwrap()
            .report
            .sessions;
        let key = scanner
            .watch_fingerprint(root.path(), &opts, &sessions)
            .unwrap();
        scanner.sessions(root.path(), &opts).unwrap();
        scanner.end_watch_sample();
        fs::write(repo.join(".git/index.lock"), "git activity").unwrap();
        crate::repo::test_counts::reset();
        assert_eq!(
            scanner
                .watch_fingerprint(root.path(), &opts, &sessions)
                .unwrap(),
            key
        );
        scanner.sessions(root.path(), &opts).unwrap();
        crate::repo::test_counts::with(|c| assert_eq!(c.git, 0));
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/changed\n").unwrap();
        assert_ne!(
            scanner
                .watch_fingerprint(root.path(), &opts, &sessions)
                .unwrap(),
            key
        );
        scanner.sessions(root.path(), &opts).unwrap();
        crate::repo::test_counts::with(|c| assert!(c.git > 0));
    }

    #[test]
    fn watch_rebuild_shares_liveness_sample_and_rechecks_afterwards() {
        struct Count(Cell<usize>);
        impl ProcessProbe for Count {
            fn probe(&self, _: u32, _: &str) -> Liveness {
                Liveness::Alive
            }
            fn batch(&self, requests: &[(u32, &str)]) -> Vec<Liveness> {
                self.0.set(self.0.get() + 1);
                vec![Liveness::Alive; requests.len()]
            }
        }
        let root = tempfile::tempdir().unwrap();
        synthetic(root.path());
        let records = root.path().join(".claude/sessions");
        fs::create_dir_all(&records).unwrap();
        fs::write(records.join("42.json"), r#"{"pid":42,"sessionId":"a","cwd":"/synthetic","procStart":"start","startedAt":1793315700000,"status":"busy","updatedAt":1793315700000,"statusUpdatedAt":1793315700000}"#).unwrap();
        let probe = Count(Cell::new(0));
        let opts = options(&probe);
        let mut scanner = Scanner::default();
        let sessions = scanner
            .sessions(root.path(), &opts)
            .unwrap()
            .report
            .sessions;
        probe.0.set(0);
        let before = scanner
            .watch_fingerprint(root.path(), &opts, &sessions)
            .unwrap();
        assert_eq!(probe.0.get(), 1);
        scanner
            .in_pass(root.path(), &opts, |scanner| {
                scanner.sessions(root.path(), &opts)?;
                Ok(())
            })
            .unwrap();
        assert_eq!(probe.0.get(), 1);
        assert_eq!(
            scanner
                .watch_fingerprint(root.path(), &opts, &sessions)
                .unwrap(),
            before
        );
        assert_eq!(probe.0.get(), 2);
        scanner.end_watch_sample();
        scanner.sessions(root.path(), &opts).unwrap();
        assert_eq!(probe.0.get(), 3);
    }

    #[test]
    fn real_watch_deleted_cwd_and_included_config_stabilize_without_git_children() {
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
        let config = repo.join(".git/config");
        fs::OpenOptions::new()
            .append(true)
            .open(&config)
            .unwrap()
            .write_all(b"[branch \"worktree-x\"]\n remote = origin\n[include]\n path = external\n")
            .unwrap();
        fs::write(repo.join(".git/external"), "[user]\n name = Synthetic\n").unwrap();
        fs::write(
            home.path().join(".gitconfig"),
            "[include]\n path = external\n",
        )
        .unwrap();
        let missing = home.path().join("deleted");
        let project = synthetic(home.path());
        for (id, cwd) in [("a", &repo), ("b", &missing)] {
            fs::write(
                project.join(format!("{id}.jsonl")),
                format!(
                    "{{\"type\":\"user\",\"cwd\":{},\"timestamp\":\"2026-10-29T23:15:00Z\"}}\n",
                    serde_json::to_string(cwd).unwrap()
                ),
            )
            .unwrap();
        }
        fs::remove_file(project.join("c.jsonl")).unwrap();
        let state = tempfile::tempdir().unwrap();
        let mut opts = options(&FixtureProcessProbe);
        opts.repo_mode = RepoMode::Real;
        opts.state_dir = state.path().into();
        let mut scanner = Scanner::default();
        let mut sessions = Vec::new();
        let mut key = None;
        let mut rebuilds = 0;
        let mut pass = |scanner: &mut Scanner| {
            let before = scanner.watch_fingerprint(home.path(), &opts, &sessions);
            assert!(before.is_some());
            if before != key {
                sessions = scanner
                    .sessions(home.path(), &opts)
                    .unwrap()
                    .report
                    .sessions;
                rebuilds += 1;
                let after = scanner.watch_fingerprint(home.path(), &opts, &sessions);
                key = if before == after { after } else { None };
            }
            scanner.end_watch_sample();
            rebuilds
        };
        for _ in 0..2 {
            pass(&mut scanner);
        }
        crate::repo::test_counts::reset();
        let stable = pass(&mut scanner);
        assert_eq!(pass(&mut scanner), stable);
        assert_eq!(crate::repo::test_counts::with(|c| c.git), 0);
        let mut previous = stable;
        for change in 0..3 {
            match change {
                0 => fs::write(repo.join(".git/HEAD"), "ref: refs/heads/changed\n").unwrap(),
                1 => fs::OpenOptions::new()
                    .append(true)
                    .open(&config)
                    .unwrap()
                    .write_all(b"# changed\n")
                    .unwrap(),
                _ => fs::create_dir(&missing).unwrap(),
            }
            assert!(pass(&mut scanner) > previous);
            previous = pass(&mut scanner);
        }
    }

    #[test]
    fn git_config_stamps_ignore_uncertain_syntax() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        for text in [
            "[include]\npath=other",
            "[ includeIf \"gitdir:repo/\" ]\npath=other",
            "[extensions]\nworktreeConfig=true",
            "[core]\nfoo=\\\nbar",
        ] {
            fs::write(&config, text).unwrap();
            assert!(watch_config(&config, &mut Vec::new()).is_some(), "{text}");
        }
        fs::write(&config, "[core]\nrepositoryformatversion = 0\n").unwrap();
        assert!(watch_config(&config, &mut Vec::new()).is_some());
        fs::write(&config, [0xff]).unwrap();
        assert!(watch_config(&config, &mut Vec::new()).is_some());
    }
    #[test]
    fn git_boundaries_follow_canonical_symlink_ancestors() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let real = root.path().join("real");
        fs::create_dir_all(real.join("repo/sub")).unwrap();
        fs::create_dir_all(real.join("repo/.git")).unwrap();
        symlink(real.join("repo/sub"), root.path().join("alias")).unwrap();
        let cwd = root.path().join("alias");
        let mut before = Vec::new();
        watch_cwd(&cwd, &mut before).unwrap();
        fs::write(
            real.join("repo/.git/config"),
            "[core]\nrepositoryformatversion=0\n",
        )
        .unwrap();
        let mut after = Vec::new();
        watch_cwd(&cwd, &mut after).unwrap();
        assert_ne!(before, after);
        fs::write(real.join("repo/.git/config"), "[include]\npath=external\n").unwrap();
        assert!(watch_cwd(&cwd, &mut Vec::new()).is_some());
    }

    #[test]
    fn transcript_resume_scanner_append_truncate_replace_and_sample_rewrites() {
        let root = tempfile::tempdir().unwrap();
        let project = synthetic(root.path());
        let claude = project.join("a.jsonl");
        let codex = root.path().join(".codex/sessions/rollout-a.jsonl");
        fs::create_dir_all(codex.parent().unwrap()).unwrap();
        fs::write(&codex, "{\"type\":\"session_meta\",\"timestamp\":\"2026-10-29T23:15:00Z\",\"payload\":{\"id\":\"codex\",\"cwd\":\"/synthetic\"}}\n").unwrap();
        let opts = options(&FixtureProcessProbe);
        let mut scanner = Scanner::default();
        let check = |scanner: &mut Scanner| {
            let got = scanner.sessions(root.path(), &opts).unwrap();
            let fresh = Scanner::default().sessions(root.path(), &opts).unwrap();
            assert_eq!(
                serde_json::to_value(got.report).unwrap(),
                serde_json::to_value(fresh.report).unwrap()
            );
        };
        check(&mut scanner);
        let append = b"{\"type\":\"future\",\"text\":\"append\"}\n";
        for _ in 0..2 {
            for path in [&claude, &codex] {
                fs::OpenOptions::new()
                    .append(true)
                    .open(path)
                    .unwrap()
                    .write_all(append)
                    .unwrap();
            }
            check(&mut scanner);
        }
        assert_eq!(scanner.stats.bytes, (2 * append.len()) as u64);
        assert!(scanner.claude_resume.weight <= RESUME_BUDGET);
        assert!(scanner.codex_resume.weight <= RESUME_BUDGET);
        let unicode = "{\"type\":\"future\",\"text\":\"é🦀\"}\n".as_bytes();
        let split = unicode.iter().position(|b| *b >= 128).unwrap() + 1;
        for part in [&unicode[..split], &unicode[split..]] {
            for path in [&claude, &codex] {
                fs::OpenOptions::new()
                    .append(true)
                    .open(path)
                    .unwrap()
                    .write_all(part)
                    .unwrap();
            }
            check(&mut scanner);
        }
        // Same-length rewrite must reset parser state even with mtime restored.
        for path in [&claude, &codex] {
            let modified = fs::metadata(path).unwrap().modified().unwrap();
            let mut bytes = fs::read(path).unwrap();
            let i = bytes.iter().position(|b| *b == b'a').unwrap();
            bytes[i] = b'z';
            fs::write(path, bytes).unwrap();
            fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(modified)
                .unwrap();
            check(&mut scanner);
        }
        for path in [&claude, &codex] {
            fs::write(path, b"{}\n").unwrap();
            check(&mut scanner);
            let replacement = path.with_extension("replacement");
            fs::write(&replacement, append).unwrap();
            fs::rename(replacement, path).unwrap();
            check(&mut scanner);
            // Each edit lies in one sample and outside the other.
            for offset in [10, 190000] {
                let mut bytes = vec![b' '; 200000];
                bytes.push(b'\n');
                fs::write(path, &bytes).unwrap();
                check(&mut scanner);
                bytes[offset] = b'x';
                bytes.extend_from_slice(append);
                fs::write(path, &bytes).unwrap();
                check(&mut scanner);
                assert_eq!(scanner.stats.bytes, bytes.len() as u64);
            }
        }
    }

    #[test]
    fn cache_revalidates_same_length_rewrite_with_restored_mtime() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("file");
        fs::write(&path, "old").unwrap();
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        let mut cache = Cache::<String>::default();
        let mut stats = ParseStats::default();
        assert_eq!(
            cache
                .read(&path, &mut stats, || fs::read_to_string(&path))
                .unwrap(),
            "old"
        );
        fs::write(&path, "new").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert_eq!(
            cache
                .read(&path, &mut stats, || fs::read_to_string(&path))
                .unwrap(),
            "new"
        );
    }

    #[test]
    fn disk_cache_reuses_parses_and_preserves_reports() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        copy_tree(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-phase8"),
            root.path(),
        );
        let mut opts = options(&FixtureProcessProbe);
        opts.repo_mode = RepoMode::Real;
        opts.state_dir = state.path().to_owned();
        let mut first = Scanner::default();
        let (expected, links) = first.refresh(root.path(), &opts).unwrap();
        assert!(!first.completed_parses.is_empty());
        let mut second = Scanner::default();
        let (actual, cached_links) = second.refresh(root.path(), &opts).unwrap();
        assert!(
            second.completed_parses.is_empty(),
            "cold scanner should reuse disk parses"
        );
        assert_eq!(
            serde_json::to_value(actual.report).unwrap(),
            serde_json::to_value(expected.report).unwrap()
        );
        assert_eq!(
            serde_json::to_value(cached_links.report).unwrap(),
            serde_json::to_value(links.report).unwrap()
        );
        let before = fs::metadata(state.path().join("scan-cache-v1"))
            .unwrap()
            .modified()
            .unwrap();
        second.refresh(root.path(), &opts).unwrap();
        assert_eq!(
            fs::metadata(state.path().join("scan-cache-v1"))
                .unwrap()
                .modified()
                .unwrap(),
            before
        );
    }

    #[test]
    fn disk_cache_fixture_opt_out_and_state_switch_use_only_selected_temp_state() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let project = root.path().join(".claude/projects/test");
        fs::create_dir_all(&project).unwrap();
        let transcript = project.join("test.jsonl");
        fs::write(&transcript, "{}\n").unwrap();
        let mut opts = options(&FixtureProcessProbe);
        opts.repo_mode = RepoMode::Real;
        opts.state_dir = state.path().to_owned();
        let mut scanner = Scanner::default();
        scanner.refresh(root.path(), &opts).unwrap();
        let before = fs::read_dir(state.path().join("scan-cache-v1"))
            .unwrap()
            .count();
        // Existing valid disk data must not be loaded by a fixture-mode scanner.
        opts.repo_mode = RepoMode::Fixture;
        let mut fixture = Scanner::default();
        fixture.refresh(root.path(), &opts).unwrap();
        assert!(fixture.disk.is_none());
        assert_eq!(fixture.completed_parses, vec![transcript.clone()]);
        assert_eq!(
            fs::read_dir(state.path().join("scan-cache-v1"))
                .unwrap()
                .count(),
            before
        );
        opts.repo_mode = RepoMode::Real;
        opts.state_dir = other.path().to_owned();
        fs::write(&transcript, "{}\n{}\n").unwrap();
        scanner.refresh(root.path(), &opts).unwrap();
        assert!(
            other.path().join("scan-cache-v1").is_dir(),
            "a changed state folder must replace the old disk target"
        );
    }

    fn options(probe: &dyn ProcessProbe) -> Options<'_> {
        Options {
            state_dir: PathBuf::new(),
            now: Timestamp::parse("2026-10-29T23:15:00Z").unwrap(),
            since: None,
            repo_mode: RepoMode::Fixture,
            probe,
        }
    }

    fn copy_tree(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    fn synthetic(root: &Path) -> PathBuf {
        let project = root.join(".claude/projects/test");
        fs::create_dir_all(&project).unwrap();
        for id in ["a", "b", "c"] {
            fs::write(project.join(format!("{id}.jsonl")),
                "{\"type\":\"user\",\"cwd\":\"/synthetic\",\"timestamp\":\"2026-10-29T23:15:00Z\"}\n").unwrap();
        }
        project
    }

    // Differential oracle: the pre-29.6 multi-pass call sequence stays available.
    #[test]
    fn manifest_discovery_matches_harness_readers() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let codex = root.path().join(".codex/sessions/2026/10");
        fs::create_dir_all(&codex).unwrap();
        for name in [
            "rollout-a.jsonl",
            "rollout-a.jsonl.zst",
            "rollout-b.jsonl.zst",
            "ignored.jsonl",
        ] {
            fs::write(codex.join(name), "").unwrap();
        }
        symlink(&codex, root.path().join(".codex/sessions/link")).unwrap();
        symlink(
            codex.join("rollout-a.jsonl"),
            codex.join("rollout-link.jsonl"),
        )
        .unwrap();
        assert_eq!(
            rollout_paths(root.path()).unwrap().0,
            multi_link_codex::rollout_paths(&root.path().join(".codex/sessions")).unwrap()
        );
        let app = root
            .path()
            .join("Library/Application Support/Claude/claude-code-sessions/a/b");
        fs::create_dir_all(&app).unwrap();
        for name in [
            "local_a.json",
            "local_b.json",
            "ignored.json",
            "local_c.jsonl",
        ] {
            fs::write(app.join(name), "{}").unwrap();
        }
        symlink(app.join("local_a.json"), app.join("local_link.json")).unwrap();
        let (actual, failures) = app_record_paths(root.path());
        let (expected, expected_failures) = multi_link_claude::app_record_paths(root.path());
        assert_eq!(actual, expected);
        assert!(failures.is_empty());
        assert!(expected_failures.is_empty());
    }

    #[test]
    fn shared_pass_resolves_once_and_matches_fresh_window_all_links_and_resolver() {
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        for (fixture, now) in [
            ("sessions-phase8", "2026-11-06T18:00:00Z"),
            ("sessions-phase14", "2026-11-10T22:20:00Z"),
            ("sessions-phase29", "2026-12-12T20:10:00Z"),
        ] {
            let root = fixtures.join(fixture);
            let mut opts = options(&FixtureProcessProbe);
            opts.now = Timestamp::parse(now).unwrap();
            for minutes in [1, 30, 120] {
                opts.since = Some(Duration::from_secs(minutes * 60));
                let plans = |_: &Path| RepoSteps {
                    repo: String::new(),
                    convention: multi_link_model::Convention::Missing,
                    latest_logged_step: None,
                    steps: Vec::new(),
                };
                let mut old = Scanner::default();
                let expected = old.overview(&root, &opts, &mut { plans }).unwrap();
                let all = Options {
                    since: None,
                    state_dir: PathBuf::new(),
                    ..opts
                };
                let mut fresh_all = Scanner::default();
                let (sessions, links) = fresh_all.refresh(&root, &all).unwrap();
                let resolver = fresh_all.open_resolver(&root).unwrap();
                let mut new = Scanner::default();
                crate::link::resolve_counts::CALLS.set(0);
                let (actual, actual_sessions, actual_links) =
                    new.overview_all(&root, &opts, &mut { plans }).unwrap();
                assert_eq!(crate::link::resolve_counts::CALLS.get(), 1);
                assert_eq!(new.output_paths, fresh_all.output_paths);
                assert_eq!(new.stats, fresh_all.stats);
                assert_eq!(actual.links.hook_conflicts, expected.links.hook_conflicts);
                assert_eq!(actual_links.hook_conflicts, links.hook_conflicts);
                if minutes == 1 {
                    assert!(
                        actual.sessions.report.sessions.len()
                            < actual_sessions.report.sessions.len()
                    );
                }
                let actual_resolver = new.open_resolver(&root).unwrap();
                assert_eq!(
                    serde_json::to_value(&actual.report).unwrap(),
                    serde_json::to_value(&expected.report).unwrap()
                );
                assert_eq!(
                    serde_json::to_value(&actual.sessions.report).unwrap(),
                    serde_json::to_value(&expected.sessions.report).unwrap()
                );
                assert_eq!(
                    serde_json::to_value(&actual.links.report).unwrap(),
                    serde_json::to_value(&expected.links.report).unwrap()
                );
                assert_eq!(
                    serde_json::to_value(&actual_sessions.report).unwrap(),
                    serde_json::to_value(&sessions.report).unwrap()
                );
                assert_eq!(
                    serde_json::to_value(&actual_links.report).unwrap(),
                    serde_json::to_value(&links.report).unwrap()
                );
                for session in &sessions.report.sessions {
                    for fork in [false, true] {
                        assert_eq!(
                            actual_resolver.action(session, fork),
                            resolver.action(session, fork)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn shared_window_clips_crossing_burst_and_drops_only_window_parent_link() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join(".claude/projects/test");
        fs::create_dir_all(&project).unwrap();
        for (id, times) in [
            ("parent", vec!["2026-10-29T20:00:00Z"]),
            (
                "child",
                vec![
                    "2026-10-29T23:04:59Z",
                    "2026-10-29T23:05:01Z",
                    "2026-10-29T23:06:00Z",
                ],
            ),
        ] {
            let text = times
                .into_iter()
                .map(|at| {
                    format!("{{\"type\":\"user\",\"cwd\":\"/synthetic\",\"timestamp\":\"{at}\"}}\n")
                })
                .collect::<String>();
            fs::write(project.join(format!("{id}.jsonl")), text).unwrap();
        }
        let app = root
            .path()
            .join("Library/Application Support/Claude/claude-code-sessions/a/b");
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("local_parent.json"),
            r#"{"cliSessionId":"parent","sessionId":"local_parent"}"#,
        )
        .unwrap();
        fs::write(app.join("local_child.json"), r#"{"cliSessionId":"child","sessionId":"local_child","spawnedFrom":{"sessionId":"local_parent"}}"#).unwrap();
        let opts = Options {
            since: Some(Duration::from_secs(600)),
            ..options(&FixtureProcessProbe)
        };
        let mut scanner = Scanner::default();
        let (window, all, _) = scanner
            .overview_all(root.path(), &opts, &mut |_| RepoSteps {
                repo: String::new(),
                convention: multi_link_model::Convention::Missing,
                latest_logged_step: None,
                steps: Vec::new(),
            })
            .unwrap();
        assert_eq!(window.sessions.report.sessions.len(), 1);
        let child = &window.sessions.report.sessions[0];
        assert_eq!(child.id, "child");
        assert_eq!(child.started_by, None);
        assert_eq!(
            child.activity,
            [multi_link_model::Activity {
                from: Timestamp::parse("2026-10-29T23:05:00Z").unwrap(),
                to: Timestamp::parse("2026-10-29T23:06:00Z").unwrap(),
            }]
        );
        assert_eq!(all.report.sessions.len(), 2);
        let child = all
            .report
            .sessions
            .iter()
            .find(|s| s.id == "child")
            .unwrap();
        assert_eq!(child.started_by.as_deref(), Some("parent"));
        assert_eq!(
            child.activity[0].from,
            Timestamp::parse("2026-10-29T23:04:59Z").unwrap()
        );
        let mut legacy = Scanner::default();
        assert_eq!(
            window.sessions.report,
            legacy.sessions(root.path(), &opts).unwrap().report
        );
        assert_eq!(
            all.report,
            legacy
                .sessions(
                    root.path(),
                    &Options {
                        since: None,
                        state_dir: PathBuf::new(),
                        ..opts
                    }
                )
                .unwrap()
                .report
        );
    }

    #[test]
    fn graph_and_live_assemblies_share_the_tick_manifest_and_liveness() {
        let root = tempfile::tempdir().unwrap();
        synthetic(root.path());
        struct Count(std::cell::Cell<usize>);
        impl ProcessProbe for Count {
            fn probe(&self, _: u32, _: &str) -> Liveness {
                panic!("batch only")
            }
            fn batch(&self, requests: &[(u32, &str)]) -> Vec<Liveness> {
                self.0.set(self.0.get() + 1);
                vec![Liveness::Unavailable; requests.len()]
            }
        }
        let probe = Count(std::cell::Cell::new(0));
        let opts = options(&probe);
        let mut scanner = Scanner::default();
        crate::repo::test_counts::reset();
        scanner
            .in_pass(root.path(), &opts, |scanner| {
                scanner.refresh(root.path(), &opts)?;
                scanner.live(root.path(), &opts)?;
                scanner.graph(root.path(), &opts, "/synthetic", "1.1", &mut |_| {
                    RepoSteps {
                        repo: String::new(),
                        convention: multi_link_model::Convention::Missing,
                        latest_logged_step: None,
                        steps: Vec::new(),
                    }
                })?;
                Ok(())
            })
            .unwrap();
        assert_eq!(probe.0.get(), 1);
        crate::repo::test_counts::with(|c| assert!(c.directories.values().all(|n| *n == 1)));
        // The next tick must rediscover new files, even without a root change.
        fs::write(root.path().join(".claude/projects/test/new.jsonl"), "{}").unwrap();
        scanner
            .in_pass(root.path(), &opts, |scanner| {
                scanner.sessions(root.path(), &opts).map(|_| ())
            })
            .unwrap();
        assert_eq!(probe.0.get(), 2);
        assert!(scanner.claude.0.keys().any(|p| p.ends_with("new.jsonl")));
    }

    #[test]
    fn warm_shared_pass_counts_directory_enumerations_and_real_children() {
        let root = tempfile::tempdir().unwrap();
        let project = synthetic(root.path());
        let codex = root.path().join(".codex/sessions/2026/10");
        fs::create_dir_all(&codex).unwrap();
        fs::write(codex.join("rollout-empty.jsonl"), "").unwrap();
        let app = root
            .path()
            .join("Library/Application Support/Claude/claude-code-sessions/a/b");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("local_a.json"), r#"{"cliSessionId":"a"}"#).unwrap();
        let records = root.path().join(".claude/sessions");
        fs::create_dir_all(&records).unwrap();
        fs::write(records.join("42.json"), r#"{"pid":42,"sessionId":"a","cwd":"/synthetic","startedAt":1793315700000,"procStart":"Thu Oct 29 23:15:00 2026","status":"busy","updatedAt":1793315700000,"statusUpdatedAt":1793315700000}"#).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let binary = root.path().join("ps");
        fs::write(&binary, "#!/bin/sh\ncase \"$*\" in\n  *pid=,lstart=*) echo '42 Thu Oct 29 23:15:00 2026';;\n  *) echo 'PID PPID STARTED TT COMM';;\nesac\n").unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        let probe = crate::RealProcessProbe::new(binary);
        let opts = Options {
            repo_mode: RepoMode::Real,
            ..options(&probe)
        };
        let mut scanner = Scanner::default();
        let mut plans = |_: &Path| RepoSteps {
            repo: String::new(),
            convention: multi_link_model::Convention::Missing,
            latest_logged_step: None,
            steps: Vec::new(),
        };
        scanner
            .overview_all(root.path(), &opts, &mut plans)
            .unwrap();
        scanner
            .open_resolver_with_snapshot(root.path(), &probe)
            .unwrap();
        crate::repo::test_counts::reset();
        scanner
            .overview_all(root.path(), &opts, &mut plans)
            .unwrap();
        scanner
            .open_resolver_with_snapshot(root.path(), &probe)
            .unwrap();
        crate::repo::test_counts::with(|counts| {
            assert_eq!(counts.directories[&root.path().join(".claude/projects")], 1);
            assert_eq!(counts.directories[&project], 1);
            assert!(
                counts.directories.values().all(|count| *count == 1),
                "{:?}",
                counts.directories
            );
            assert_eq!(counts.directories[&codex], 1);
            assert_eq!(counts.directories[&app], 1);
            assert_eq!(counts.git, 0);
            assert_eq!(counts.liveness, 1);
            assert_eq!(counts.snapshot, 1);
        });
    }

    #[test]
    fn app_record_prefill_caches_all_read_kinds_and_counts_each_miss_once() {
        let root = tempfile::tempdir().unwrap();
        let directory = root
            .path()
            .join("Library/Application Support/Claude/claude-code-sessions/a/b");
        fs::create_dir_all(&directory).unwrap();
        let records = [
            ("local_good.json", r#"{"cliSessionId":"synthetic-session"}"#),
            ("local_ignored.json", r#"{"cliSessionId":null}"#),
            ("local_bad.json", "not JSON"),
        ];
        for (name, text) in records {
            fs::write(directory.join(name), text).unwrap();
        }
        let progress = LoadProgress::default();
        let mut scanner = Scanner::with_parse_threads(4);
        scanner.set_progress(progress.clone());
        scanner.prefill(root.path());
        assert_eq!(
            scanner.stats,
            ParseStats {
                files: 3,
                bytes: 65,
            }
        );
        assert_eq!(scanner.app_records.0.len(), 3);
        assert!(matches!(
            scanner.app_records.0[&directory.join("local_good.json")].1,
            AppRecordRead::Record(_)
        ));
        assert_eq!(
            scanner.app_records.0[&directory.join("local_ignored.json")].1,
            AppRecordRead::Ignored
        );
        assert_eq!(
            scanner.app_records.0[&directory.join("local_bad.json")].1,
            AppRecordRead::Bad
        );
        assert_eq!(
            progress.snapshot(),
            LoadSnapshot {
                phase: "linking",
                files_total: 3,
                files_done: 3
            }
        );
        let (claude, _, _, failures) = scanner.read_claude(root.path()).unwrap();
        assert!(failures.is_empty());
        assert_eq!(claude.app_records.len(), 1);
        assert_eq!(claude.app_records[0].cli_session_id, "synthetic-session");
        assert_eq!(
            claude.bad_records,
            ["Library/Application Support/Claude/claude-code-sessions/a/b/local_bad.json"]
        );
        assert_eq!(
            scanner.stats.files, 3,
            "serial assembly must use the prefetched cache"
        );
        scanner.stats = ParseStats::default();
        scanner.prefill(root.path());
        scanner.read_claude(root.path()).unwrap();
        assert_eq!(scanner.stats, ParseStats::default());
        assert_eq!(
            progress.snapshot(),
            LoadSnapshot {
                phase: "linking",
                files_total: 3,
                files_done: 3
            }
        );
    }

    #[test]
    fn listing_snapshot_hides_counts_until_publication() {
        let progress = LoadProgress::default();
        // A snapshot can load the old listing phase just before the publisher
        // stores its total. It must not expose a half-published generation.
        progress.0.total.store(3, Ordering::Release);
        assert_eq!(
            progress.snapshot(),
            LoadSnapshot {
                phase: "listing",
                files_total: 0,
                files_done: 0
            }
        );
        progress.0.phase.store(1, Ordering::Release);
        assert_eq!(
            progress.snapshot(),
            LoadSnapshot {
                phase: "reading",
                files_total: 3,
                files_done: 0
            }
        );
    }

    #[test]
    fn reverse_completion_keeps_serial_assembly_order() {
        let root = tempfile::tempdir().unwrap();
        let project = synthetic(root.path());
        let mut forward = Scanner::with_parse_threads(1);
        let mut reverse = Scanner::with_parse_threads(1);
        reverse.reverse_parses = true;
        let opts = options(&FixtureProcessProbe);
        let (a, al) = forward.refresh(root.path(), &opts).unwrap();
        let (b, bl) = reverse.refresh(root.path(), &opts).unwrap();
        assert_eq!(
            reverse.completed_parses,
            ["c", "b", "a"].map(|id| project.join(format!("{id}.jsonl")))
        );
        assert_eq!(
            serde_json::to_vec(&a.report).unwrap(),
            serde_json::to_vec(&b.report).unwrap()
        );
        assert_eq!(
            serde_json::to_vec(&al.report).unwrap(),
            serde_json::to_vec(&bl.report).unwrap()
        );
        assert_eq!(forward.stats, reverse.stats);
    }

    #[test]
    fn changes_between_prefill_and_serial_are_revalidated() {
        fn change(root: &Path) {
            let project = root.join(".claude/projects/test");
            fs::OpenOptions::new()
                .append(true)
                .open(project.join("a.jsonl"))
                .unwrap()
                .write_all(b"{\"type\":\"future\"}\n")
                .unwrap();
            // Equal length and mtime, new inode: the old cache must not win.
            let old = project.join("b.jsonl");
            let replacement = project.join("new");
            let bytes = fs::read(&old).unwrap();
            fs::write(
                &replacement,
                String::from_utf8(bytes)
                    .unwrap()
                    .replace("/synthetic", "/different"),
            )
            .unwrap();
            fs::File::options()
                .write(true)
                .open(&replacement)
                .unwrap()
                .set_modified(fs::metadata(&old).unwrap().modified().unwrap())
                .unwrap();
            fs::rename(replacement, old).unwrap();
            fs::remove_file(project.join("c.jsonl")).unwrap();
        }
        let root = tempfile::tempdir().unwrap();
        synthetic(root.path());
        let mut scanner = Scanner::with_parse_threads(4);
        scanner.after_prefill = Some(change);
        let opts = options(&FixtureProcessProbe);
        let (actual, links) = scanner.refresh(root.path(), &opts).unwrap();
        assert_eq!(actual.report.sessions.len(), 2);
        assert_eq!(actual.report.skipped.len(), 1);
        assert!(actual.report.sessions.iter().any(|s| s.cwd == "/different"));
        let mut serial = Scanner::default();
        // Exercise the original serial readers directly against the new bytes.
        let (claude, invocations, _, _) = serial.read_claude(root.path()).unwrap();
        let codex = serial.read_codex(root.path()).unwrap();
        let expected = serial
            .assemble(
                &opts,
                Inputs {
                    claude,
                    codex,
                    hooks: Default::default(),
                    waiting: Default::default(),
                    invocations,
                },
            )
            .unwrap();
        assert_eq!(
            serde_json::to_vec(&actual.report).unwrap(),
            serde_json::to_vec(&expected.report).unwrap()
        );
        assert!(links.report.links.is_empty());
        scanner.after_prefill = None;
        scanner.refresh(root.path(), &opts).unwrap();
        assert_eq!(scanner.stats.files, 0);
    }

    #[test]
    fn failed_parallel_read_drops_stale_cache_and_reports_once() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(".codex/sessions");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rollout-test.jsonl");
        fs::write(&path, "not json\n").unwrap();
        let opts = options(&FixtureProcessProbe);
        let mut scanner = Scanner::default();
        let (first, _) = scanner.refresh(root.path(), &opts).unwrap();
        assert_eq!(first.report.skipped.len(), 1);
        assert!(!scanner.codex.0.is_empty());
        fs::write(&path, "not json again\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o0)).unwrap();
        let (actual, links) = scanner.refresh(root.path(), &opts).unwrap();
        let mut serial = Scanner::default();
        let expected = serial.read_codex(root.path()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            expected.unreadable.len(),
            1,
            "test requires permission-denied reads"
        );
        assert_eq!(actual.unreadable.len(), 1);
        assert_eq!(links.unreadable.len(), 1);
        assert_eq!(actual.unreadable[0].file, expected.unreadable[0].file);
        assert_eq!(
            actual.unreadable[0].error.to_string(),
            expected.unreadable[0].error.to_string()
        );
        assert!(actual.report.skipped.is_empty());
        assert!(scanner.codex.0.is_empty());
        scanner.refresh(root.path(), &opts).unwrap();
        assert_eq!(scanner.stats.files, 1);
    }

    #[test]
    fn warm_graph_parses_no_claude_file_again() {
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let root = tempfile::tempdir().unwrap();
        copy_tree(&fixtures.join("sessions-phase8"), root.path());
        let mut options = options(&FixtureProcessProbe);
        options.now = Timestamp::parse("2026-11-06T18:00:00Z").unwrap();
        let mut scanner = Scanner::default();
        let graph = |scanner: &mut Scanner| {
            scanner
                .graph(
                    root.path(),
                    &options,
                    "/home/dev/repo-g",
                    "1.3",
                    &mut |_| RepoSteps {
                        repo: String::new(),
                        convention: multi_link_model::Convention::Missing,
                        latest_logged_step: None,
                        steps: Vec::new(),
                    },
                )
                .unwrap()
        };
        // `graph_parsed` is Some only when the graph went through `claude_transcripts` (the
        // cached path); a fresh `multi_link_claude::scan` would leave it None.
        let first = graph(&mut scanner);
        assert!(!first.parts.is_empty());
        // The refresh inside `graph` already cached every file.
        assert_eq!(scanner.graph_parsed, Some(0));
        scanner.graph_parsed = None;
        let second = graph(&mut scanner);
        assert_eq!(first, second);
        assert_eq!(
            scanner.graph_parsed,
            Some(0),
            "a warm graph reads transcripts from the cache"
        );
        // The counter counts real cache misses: touch exactly one transcript and read again
        // without a refresh in between. A full parse would count every transcript.
        let transcript = root
            .path()
            .join(".claude/projects/-home-dev-repo-g/81010000-0000-4000-8000-000000008101.jsonl");
        fs::File::options()
            .write(true)
            .open(&transcript)
            .unwrap()
            .set_modified(std::time::SystemTime::now() + Duration::from_secs(60))
            .unwrap();
        scanner.graph_parsed = None;
        let transcripts = scanner.claude_transcripts(root.path()).unwrap();
        assert!(transcripts.len() > 1);
        assert_eq!(scanner.graph_parsed, Some(1));
    }

    #[test]
    fn cache_detects_append_truncate_mtime_replacement_and_deletion() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("file");
        fs::write(&path, "one").unwrap();
        let mut cache = Cache::<String>::default();
        let mut stats = ParseStats::default();
        let mut read = |stats: &mut ParseStats| {
            cache
                .read(&path, stats, || fs::read_to_string(&path))
                .unwrap()
        };
        assert_eq!(read(&mut stats), "one");
        assert_eq!(read(&mut stats), "one");
        assert_eq!(stats, ParseStats { files: 1, bytes: 3 });
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"two")
            .unwrap();
        assert_eq!(read(&mut stats), "onetwo");
        assert_eq!(stats, ParseStats { files: 2, bytes: 9 });
        fs::write(&path, "x").unwrap();
        assert_eq!(read(&mut stats), "x");
        assert_eq!(
            stats,
            ParseStats {
                files: 3,
                bytes: 10
            }
        );
        fs::write(&path, "y").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(42))
            .unwrap();
        assert_eq!(read(&mut stats), "y");
        assert_eq!(
            stats,
            ParseStats {
                files: 4,
                bytes: 11
            }
        );
        // Equal length AND mtime: only the new inode can invalidate this entry.
        let replacement = temp.path().join("replacement");
        fs::write(&replacement, "z").unwrap();
        fs::File::options()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_modified(fs::metadata(&path).unwrap().modified().unwrap())
            .unwrap();
        assert_ne!(
            fs::metadata(&path).unwrap().ino(),
            fs::metadata(&replacement).unwrap().ino()
        );
        fs::rename(replacement, &path).unwrap();
        assert_eq!(read(&mut stats), "z");
        assert_eq!(
            stats,
            ParseStats {
                files: 5,
                bytes: 12
            }
        );
        fs::remove_file(&path).unwrap();
        assert_eq!(
            cache
                .read(&path, &mut stats, || unreachable!())
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        assert!(cache.0.is_empty());
    }

    #[test]
    fn warm_refresh_caches_every_file_kind_and_recomputes_state() {
        struct Batch(Cell<usize>);
        impl ProcessProbe for Batch {
            fn probe(&self, _: u32, _: &str) -> Liveness {
                panic!("must batch");
            }
            fn batch(&self, requests: &[(u32, &str)]) -> Vec<Liveness> {
                self.0.set(self.0.get() + 1);
                vec![Liveness::Unavailable; requests.len()]
            }
        }
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let root = tempfile::tempdir().unwrap();
        copy_tree(&fixtures.join("sessions"), root.path());
        copy_tree(&fixtures.join("hook"), root.path());
        fs::remove_file(root.path().join("task-output/be01y5dv6.output")).unwrap();
        let probe = Batch(Cell::new(0));
        let mut scanner = Scanner::default();
        let options = options(&probe);
        for pass in 1..=2 {
            let (sessions, links) = scanner.refresh(root.path(), &options).unwrap();
            for (name, actual) in [
                ("sessions", serde_json::to_value(&sessions.report).unwrap()),
                ("links", serde_json::to_value(&links.report).unwrap()),
            ] {
                let expected: serde_json::Value = serde_json::from_slice(
                    &fs::read(fixtures.join(format!("expected/hook/{name}.json"))).unwrap(),
                )
                .unwrap();
                assert_eq!(actual, expected);
            }
            assert_eq!(probe.0.get(), pass);
            if pass == 1 {
                assert!(scanner.stats.files > 0);
                assert!(!scanner.claude.0.is_empty());
                assert!(!scanner.records.0.is_empty());
                assert!(!scanner.codex.0.is_empty());
                assert!(!scanner.hooks.0.is_empty());
            } else {
                assert_eq!(scanner.stats, ParseStats::default());
            }
        }
        // A single changed transcript invalidates only its entry, including
        // unknown timestamps used for waiting, without re-parsing the others.
        let path = scanner.claude.0.keys().min().unwrap().clone();
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"{\"type\":\"future\",\"timestamp\":\"2026-10-30T23:15:00Z\"}\n")
            .unwrap();
        scanner.refresh(root.path(), &options).unwrap();
        assert_eq!(scanner.stats.files, 1);
        assert_eq!(probe.0.get(), 3);

        let mut later = options;
        later.now = Timestamp::parse("2026-10-30T23:15:00Z").unwrap();
        later.since = Some(Duration::from_secs(1));
        let (sessions, _) = scanner.refresh(root.path(), &later).unwrap();
        assert_eq!(scanner.stats.files, 0);
        assert!(sessions.report.sessions.len() < 27);
        assert_eq!(probe.0.get(), 4);
    }

    #[test]
    fn task_output_is_cached_but_changes_and_removal_update_links() {
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions");
        let root = tempfile::tempdir().unwrap();
        copy_tree(&fixtures, root.path());
        let mut scanner = Scanner::default();
        let options = options(&FixtureProcessProbe);
        let (_, first) = scanner.refresh(root.path(), &options).unwrap();
        assert_eq!(scanner.outputs.0.len(), 1);
        let path = root.path().join("task-output/be01y5dv6.output");
        scanner.refresh(root.path(), &options).unwrap();
        assert_eq!(scanner.stats.files, 0);
        fs::write(&path, "session id: aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa\n").unwrap();
        let (_, changed) = scanner.refresh(root.path(), &options).unwrap();
        assert_eq!(scanner.stats.files, 1);
        let find_bg = |report: LinksOutput| {
            report
                .report
                .links
                .into_iter()
                .find(|l| l.parent.starts_with("07c80c2e"))
                .unwrap()
        };
        assert_eq!(
            find_bg(changed).child.as_deref(),
            Some("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa")
        );
        fs::remove_file(&path).unwrap();
        let (_, removed) = scanner.refresh(root.path(), &options).unwrap();
        assert!(scanner.outputs.0.is_empty());
        assert_ne!(find_bg(first).evidence, find_bg(removed).evidence);
    }

    #[test]
    fn hook_directory_errors_are_diagnostics_and_can_recover() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join(".multi-link")).unwrap();
        let hooks = root.path().join(".multi-link/hook");
        fs::write(&hooks, "not a directory").unwrap();
        let mut scanner = Scanner::default();
        let options = options(&FixtureProcessProbe);
        let (sessions, links) = scanner.refresh(root.path(), &options).unwrap();
        assert!(sessions.report.sessions.is_empty());
        assert!(links.report.links.is_empty());
        assert_eq!(sessions.unreadable.len(), 1);
        assert_eq!(sessions.unreadable[0].file, ".multi-link/hook");
        assert_eq!(links.unreadable.len(), 1);
        assert_eq!(scanner.diagnostics.len(), 1);
        assert!(scanner.diagnostics[0].starts_with("hook directory: "));
        fs::remove_file(&hooks).unwrap();
        fs::create_dir(&hooks).unwrap();
        scanner.refresh(root.path(), &options).unwrap();
        assert!(scanner.diagnostics.is_empty());
    }

    #[test]
    fn symlinked_hook_files_are_skipped() {
        let root = tempfile::tempdir().unwrap();
        let hooks = root.path().join(".multi-link/hook");
        fs::create_dir_all(&hooks).unwrap();
        let target = root.path().join("elsewhere.jsonl");
        fs::write(&target, "not json\n").unwrap();
        std::os::unix::fs::symlink(
            &target,
            hooks.join("01a18ba2-f020-7000-8000-000000000000.jsonl"),
        )
        .unwrap();
        let mut scanner = Scanner::default();
        scanner
            .refresh(root.path(), &options(&FixtureProcessProbe))
            .unwrap();
        assert!(scanner.hooks.0.is_empty());
        assert_eq!(scanner.stats.files, 0);
    }

    #[test]
    fn git_mapping_only_sees_listed_cwds_and_is_memoised() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join(".claude/projects/test");
        fs::create_dir_all(&project).unwrap();
        for (id, cwd, at) in [
            ("old", "/synthetic/old", "2026-10-28T00:00:00Z"),
            ("new", "/synthetic/new", "2026-10-29T23:15:00Z"),
        ] {
            fs::write(
                project.join(format!("{id}.jsonl")),
                format!("{{\"type\":\"user\",\"cwd\":\"{cwd}\",\"timestamp\":\"{at}\"}}\n"),
            )
            .unwrap();
        }
        let mut options = options(&FixtureProcessProbe);
        options.repo_mode = RepoMode::Real;
        options.since = Some(Duration::from_secs(1));
        let mut scanner = Scanner::default();
        scanner.sessions(root.path(), &options).unwrap();
        assert_eq!(scanner.repos.len(), 1);
        assert!(scanner.repos.contains_key("/synthetic/new"));
        // A memoised result is reused even if git cannot reproduce it.
        scanner.repos.get_mut("/synthetic/new").unwrap().repo = PathBuf::from("/memoised");
        let sessions = scanner.sessions(root.path(), &options).unwrap();
        assert_eq!(sessions.report.sessions[0].repo, "/memoised");
        assert_eq!(scanner.stats.files, 0);
    }
}
