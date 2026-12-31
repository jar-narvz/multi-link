//! Read-only discovery of Claude transcripts and live-session records.

mod app_record;
mod invocation;

pub use app_record::{
    AppRecord, AppRecordRead, AppRecordScan, app_record_paths, read_app_record, scan_app_records,
};
pub use invocation::{Invocation, Launch, invocations, recognise};

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use multi_link_model::{SkipReason, Skipped, Timestamp, jsonl::JsonlReader};
use serde_json::Value;

/// Paths and skipped entries are sorted by root-relative path (then line).
#[derive(Debug, Default)]
pub struct ClaudeScan {
    pub transcripts: Vec<Transcript>,
    pub records: Vec<SessionRecord>,
    /// Omitted session-record files, as sorted root-relative paths (no line number).
    pub bad_records: Vec<String>,
    /// Desktop-app session records (8.4c). Filled by the core scanner, which caches them
    /// per file; `scan` leaves it empty.
    pub app_records: Vec<AppRecord>,
    pub skipped: Vec<Skipped>,
}

/// Metadata comes only from known records in the main transcript, in file order.
/// Missing or wrongly typed metadata remains None; discovery is still exposed
/// so consumers can re-read even an empty or partially written transcript.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Transcript {
    pub pending: Vec<PendingTool>,
    pub id: String,
    pub transcript: String,
    pub cwd: Option<String>,
    pub branch: Option<String>,
    pub title: Option<String>,
    pub started_at: Option<Timestamp>,
    pub last_activity: Option<Timestamp>,
    pub subagents: Vec<String>,
    pub subagent_files: Vec<SubagentFile>,
    /// Latest own finish record per subagent id (S2 of Step 29.11f), any status. A
    /// subagent's own file never says it ended; undocumented, observed 2026-12-30.
    pub finished_subagents: std::collections::BTreeMap<String, Timestamp>,
    /// Latest own record of a restart per subagent id.
    pub resumed_subagents: std::collections::BTreeMap<String, Timestamp>,
    /// Start of each command this session put in the background, by task id. Its end is a
    /// finish record like a subagent's (K15 of Step 29.11k; undocumented). Boxed
    /// like `turn_question`.
    pub background_commands: Box<std::collections::BTreeMap<String, Timestamp>>,
    /// Earliest own user or assistant record.
    pub first_message_at: Option<Timestamp>,
    pub activity_timestamps: Vec<Timestamp>,
    pub asked: Option<String>,
    pub last_asked: Option<String>,
    /// Last own main-record entrypoint, retained internally for reopening.
    pub entrypoint: Option<String>,
    /// An own cost-state follows every own main-transcript turn, in file order.
    pub clean_exit: bool,
    /// Latest timestamp of any own main-transcript turn; excludes meta and local echoes.
    pub last_turn_at: Option<Timestamp>,
    /// Required in parsed caches: absence must invalidate an older parse. Boxed to
    /// keep the scanner's per-file job small.
    pub turn_question: Box<TurnQuestion>,
}

/// The last wrap-up call of the latest own main turn, if it explicitly asks for help.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TurnQuestion {
    pub ask: Option<String>,
    pub ended_at: Option<Timestamp>,
    /// A command echo or meta record came after the question. It starts a turn only if
    /// the assistant then goes on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    echoed: bool,
}

impl TurnQuestion {
    fn record(&mut self, value: &Value, at: Option<Timestamp>) {
        let content = &value["message"]["content"];
        let tool_result = content.as_array().is_some_and(|blocks| {
            !blocks.is_empty() && blocks.iter().all(|b| b["type"] == "tool_result")
        });
        let prompt = value["type"] == "user" && !tool_result;
        if (prompt && is_turn(value))
            || (value["type"] == "queue-operation" && value["operation"] == "enqueue")
            || (value["type"] == "assistant" && self.echoed)
        {
            *self = Self::default();
        } else if prompt {
            self.echoed = true;
        }
        if value["type"] == "assistant"
            && let Some(blocks) = content.as_array()
        {
            for block in blocks {
                if block["type"] == "tool_use"
                    && block["name"]
                        .as_str()
                        .is_some_and(|name| name.ends_with("ccd_turn__wrap_up"))
                {
                    self.ask = (block["input"]["blocked"] == true)
                        .then(|| block["input"]["ask"].as_str())
                        .flatten()
                        .filter(|ask| !ask.trim().is_empty())
                        .map(str::to_owned);
                    self.ended_at = None;
                }
            }
        }
        if self.ask.is_some()
            && (value["type"] == "assistant" || tool_result || value["type"] == "cost-state")
        {
            self.ended_at = self.ended_at.max(at);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SubagentFile {
    pub id: String,
    /// Relative to the scan root, just like Transcript::transcript.
    pub transcript: String,
    /// First owned message and latest owned record. Inherited fork history is excluded,
    /// and so are the context attachments copied in with the parent's older times.
    pub first_activity: Option<Timestamp>,
    pub last_activity: Option<Timestamp>,
}

impl Transcript {
    /// Attach one parsed subagent file. A subagent can start others, so its file also
    /// holds finish records.
    pub fn add_subagent(&mut self, id: &str, file: Transcript) {
        self.subagents.push(id.to_owned());
        self.subagent_files.push(SubagentFile {
            id: id.to_owned(),
            transcript: file.transcript,
            first_activity: file.first_message_at,
            last_activity: file.activity_timestamps.iter().max().copied(),
        });
        self.activity_timestamps.extend(file.activity_timestamps);
        for (agent, at) in file.finished_subagents {
            self.finish_subagent(agent, at);
        }
        for (agent, at) in file.resumed_subagents {
            self.resume_subagent(agent, at);
        }
    }

    fn resume_subagent(&mut self, agent: String, at: Timestamp) {
        let latest = self.resumed_subagents.entry(agent).or_insert(at);
        *latest = at.max(*latest);
    }

    fn finish_subagent(&mut self, agent: String, at: Timestamp) {
        let latest = self.finished_subagents.entry(agent).or_insert(at);
        *latest = at.max(*latest);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    pub waiting_for: Option<String>,
    pub pid: u32,
    pub proc_start: String,
    pub session_id: String,
    pub cwd: String,
    /// Preserved verbatim, including statuses introduced by future versions.
    pub status: String,
    pub status_updated_at: Timestamp,
    pub started_at: Timestamp,
    pub updated_at: Timestamp,
    pub record: String,
    /// `hostSessionId` (desktop app id, `local_…`) verbatim; None when absent or not a string.
    pub host_session_id: Option<String>,
}

/// Scan the home-shaped root. Missing discovery directories are empty.
/// Transcripts missing at open time are omitted; other transcript and directory
/// I/O errors propagate. Unreadable, invalid, or incomplete session-record JSON
/// files are omitted and listed in `bad_records` (they have no line number).
pub fn scan(root: &Path) -> io::Result<ClaudeScan> {
    let mut scan = ClaudeScan::default();
    for project in children(&root.join(".claude/projects"))? {
        if !project.is_dir() {
            continue;
        }
        for path in children(&project)? {
            if !path.is_file() || path.extension().is_none_or(|ext| ext != "jsonl") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let parsed = match parse_file(root, &path, false) {
                Ok(parsed) => parsed,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            let mut transcript = parsed.transcript;
            scan.skipped.extend(parsed.skipped);
            for subagent_path in children(&project.join(id).join("subagents"))? {
                if !subagent_path.is_file()
                    || subagent_path.extension().is_none_or(|ext| ext != "jsonl")
                {
                    continue;
                }
                let Some(agent_id) = subagent_path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .and_then(|stem| stem.strip_prefix("agent-"))
                    .filter(|id| !id.is_empty())
                else {
                    continue;
                };
                let parsed = match parse_file(root, &subagent_path, true) {
                    Ok(parsed) => parsed,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                };
                scan.skipped.extend(parsed.skipped);
                transcript.add_subagent(agent_id, parsed.transcript);
            }
            transcript.subagents.sort();
            scan.transcripts.push(transcript);
        }
    }
    for path in children(&root.join(".claude/sessions"))? {
        if path.extension().is_some_and(|ext| ext == "json") {
            if let Some(record) = read_session_record(root, &path) {
                scan.records.push(record);
            } else {
                scan.bad_records.push(relative_path(root, &path));
            }
        }
    }
    scan.transcripts
        .sort_by(|a, b| a.transcript.cmp(&b.transcript));
    scan.records.sort_by(|a, b| a.record.cmp(&b.record));
    scan.bad_records.sort();
    scan.skipped
        .sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    Ok(scan)
}

fn children(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut paths = entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}

fn relative_path(root: &Path, path: &Path) -> String {
    // All callers discover paths by joining beneath root.
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn known_type(kind: &str) -> bool {
    matches!(
        kind,
        "agent-name"
            | "api-request"
            | "api-request-blob"
            | "api-request-shape"
            | "assistant"
            | "atis-latch"
            | "attachment"
            | "cost-state"
            | "custom-title"
            | "file-history-delta"
            | "file-history-snapshot"
            | "last-prompt"
            | "mode"
            | "queue-operation"
            | "system"
            | "user"
    )
}

pub fn read_session_record(root: &Path, path: &Path) -> Option<SessionRecord> {
    // Opening a pipe would wait for a writer forever.
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let value: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let string = |key: &str| value.get(key)?.as_str().map(str::to_owned);
    let timestamp = |key: &str| Timestamp::from_epoch_ms(value.get(key)?.as_i64()?).ok();
    Some(SessionRecord {
        waiting_for: string("waitingFor"),
        pid: value.get("pid")?.as_u64()?.try_into().ok()?,
        proc_start: string("procStart")?,
        session_id: string("sessionId")?,
        cwd: string("cwd")?,
        status: string("status")?,
        status_updated_at: timestamp("statusUpdatedAt")?,
        started_at: timestamp("startedAt")?,
        updated_at: timestamp("updatedAt")?,
        record: relative_path(root, path),
        host_session_id: string("hostSessionId"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_folder_records(records: &[Value]) -> ParsedFile {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("main.jsonl");
        let content: String = records.iter().map(|record| format!("{record}\n")).collect();
        fs::write(&path, content).unwrap();
        parse_file(root.path(), &path, false).unwrap()
    }

    #[test]
    fn clean_exit_uses_own_main_record_order_and_last_entrypoint() {
        use serde_json::json;
        let user = json!({"type":"user", "message":{"content":"work"}, "entrypoint":"cli"});
        let exit = json!({"type":"cost-state"});
        for (tail, finished) in [
            (json!({"type":"assistant"}), false),
            (
                json!({"type":"user", "message":{"content":"new work"}}),
                false,
            ),
            (
                json!({"type":"user", "message":{"content":[{"type":"tool_result"}]}}),
                false,
            ),
            (
                json!({"type":"user", "isMeta":true, "message":{"content":"meta"}}),
                true,
            ),
            (
                json!({"type":"assistant", "sessionId":"other", "entrypoint":"sdk-cli"}),
                true,
            ),
        ] {
            let parsed = parse_folder_records(&[user.clone(), exit.clone(), tail]);
            assert_eq!(parsed.transcript.clean_exit, finished);
            assert_eq!(parsed.transcript.entrypoint.as_deref(), Some("cli"));
        }
        let future = parse_folder_records(&[
            user.clone(),
            exit.clone(),
            json!({"type":"future", "entrypoint":"sdk-cli"}),
        ]);
        assert_eq!(future.transcript.entrypoint.as_deref(), Some("sdk-cli"));
        assert!(future.transcript.clean_exit);
        for prefix in [
            "<command-name>",
            "<command-message>",
            "<command-args>",
            "<local-command-stdout>",
            "<local-command-stderr>",
            "<local-command-caveat>",
        ] {
            for content in [
                json!(format!("  {prefix}exit")),
                json!([{"type":"text","text":format!("  {prefix}exit")}]),
            ] {
                let parsed = parse_folder_records(&[
                    user.clone(),
                    exit.clone(),
                    json!({"type":"user", "message":{"content":content}}),
                ]);
                assert!(parsed.transcript.clean_exit, "{prefix}");
            }
        }
        let inherited_exit = parse_folder_records(&[
            user.clone(),
            json!({"type":"cost-state", "sessionId":"other"}),
        ]);
        assert!(!inherited_exit.transcript.clean_exit);
        let parsed = parse_folder_records(&[
            user,
            json!({"type":"assistant", "entrypoint":"claude-desktop"}),
            exit,
        ]);
        assert!(parsed.transcript.clean_exit);
        assert_eq!(
            parsed.transcript.entrypoint.as_deref(),
            Some("claude-desktop")
        );
    }

    #[test]
    fn session_folder_ignores_outside_moves_and_keeps_descendants() {
        use serde_json::json;

        let home = json!({"type": "user", "cwd": "/r/repo", "gitBranch": "main"});
        let outside = json!({"type": "assistant", "cwd": "/r/notes", "gitBranch": "HEAD"});
        let worktree = json!({"type": "assistant", "cwd": "/r/repo/.claude/worktrees/step", "gitBranch": "step"});
        for (name, records, cwd, branch) in [
            (
                "outside then worktree",
                vec![home.clone(), outside.clone(), worktree.clone()],
                "/r/repo/.claude/worktrees/step",
                "step",
            ),
            (
                "outside only",
                vec![home.clone(), outside.clone()],
                "/r/repo",
                "main",
            ),
            (
                "sibling prefix",
                vec![
                    home.clone(),
                    json!({"type": "assistant", "cwd": "/r/repo-other", "gitBranch": "other"}),
                ],
                "/r/repo",
                "main",
            ),
            (
                "branch without cwd",
                vec![
                    home.clone(),
                    json!({"type": "assistant", "gitBranch": "updated"}),
                    outside.clone(),
                ],
                "/r/repo",
                "updated",
            ),
            (
                "delayed first cwd",
                vec![
                    json!({"type": "user", "gitBranch": "early"}),
                    home.clone(),
                    outside.clone(),
                ],
                "/r/repo",
                "main",
            ),
            (
                "return to home",
                vec![home.clone(), worktree, home.clone()],
                "/r/repo",
                "main",
            ),
            (
                "outside after worktree",
                vec![
                    home.clone(),
                    json!({"type": "assistant", "cwd": "/r/repo/wt", "gitBranch": "wt"}),
                    outside,
                ],
                "/r/repo/wt",
                "wt",
            ),
        ] {
            let parsed = parse_folder_records(&records);
            assert_eq!(parsed.transcript.cwd.as_deref(), Some(cwd), "{name}");
            assert_eq!(parsed.transcript.branch.as_deref(), Some(branch), "{name}");
        }
    }

    #[test]
    fn inherited_folders_do_not_set_the_own_session_home() {
        use serde_json::json;

        for own_id in [Some("main"), None] {
            let mut own = json!({"type": "user", "cwd": "/r/repo", "gitBranch": "main"});
            if let Some(id) = own_id {
                own["sessionId"] = json!(id);
            }
            let parsed = parse_folder_records(&[
                json!({"type": "user", "sessionId": "earlier", "cwd": "/r/old", "gitBranch": "old"}),
                json!({"type": "assistant", "sessionId": "main", "gitBranch": "before-home"}),
                json!({"type": "assistant", "sessionId": "earlier", "cwd": "/r/other", "gitBranch": "other"}),
                own,
                json!({"type": "assistant", "sessionId": "main", "cwd": "/r/notes", "gitBranch": "HEAD"}),
            ]);
            assert_eq!(parsed.transcript.cwd.as_deref(), Some("/r/repo"));
            assert_eq!(parsed.transcript.branch.as_deref(), Some("main"));
        }
    }

    #[test]
    fn inherited_only_file_keeps_newest_folder_and_branch() {
        use serde_json::json;

        let parsed = parse_folder_records(&[
            json!({"type": "user", "sessionId": "earlier", "cwd": "/r/old", "gitBranch": "old"}),
            json!({"type": "assistant", "sessionId": "earlier", "cwd": "/r/new", "gitBranch": "new"}),
            json!({"type": "assistant", "sessionId": "earlier", "gitBranch": "latest"}),
        ]);
        assert_eq!(parsed.transcript.cwd.as_deref(), Some("/r/new"));
        assert_eq!(parsed.transcript.branch.as_deref(), Some("latest"));
    }

    #[test]
    fn outside_handoff_keeps_its_record_checkout() {
        use serde_json::json;

        let parsed = parse_folder_records(&[
            json!({"type": "user", "cwd": "/r/repo", "gitBranch": "main"}),
            json!({"type": "assistant", "cwd": "/r/notes", "gitBranch": "HEAD",
            "timestamp": "2026-11-08T01:00:00Z", "message": {"content": [
                {"type": "tool_use", "id": "handoff", "name": "Bash",
                    "input": {"command": "codex exec 'check'"}}
            ]}}),
        ]);
        assert_eq!(parsed.transcript.cwd.as_deref(), Some("/r/repo"));
        assert_eq!(parsed.transcript.branch.as_deref(), Some("main"));
        assert_eq!(parsed.invocations.len(), 1);
        assert_eq!(parsed.invocations[0].checkout, "/r/notes");
    }

    #[test]
    fn parse_file_reports_missing_at_open_but_reads_empty_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("x.jsonl");
        fs::write(&path, "").unwrap();
        assert!(path.is_file());
        // Deterministically model deletion after discovery, before open.
        fs::remove_file(&path).unwrap();
        assert_eq!(
            parse_file(root.path(), &path, false).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );

        fs::write(&path, "").unwrap();
        let parsed = parse_file(root.path(), &path, false).unwrap();
        assert_eq!(parsed.transcript.id, "x");
        assert_eq!(parsed.transcript.cwd, None);
        assert_eq!(parsed.transcript.last_activity, None);
        assert!(parsed.skipped.is_empty());
        assert!(parsed.invocations.is_empty());
        assert_eq!(parsed.latest_timestamp, None);
    }
}

/// One independently cacheable transcript. Subagent discovery belongs to the caller.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ParsedFile {
    pub transcript: Transcript,
    pub skipped: Vec<Skipped>,
    pub invocations: Vec<Invocation>,
    /// Includes unknown record types, which can clear hook waiting.
    pub latest_timestamp: Option<Timestamp>,
}

/// Incremental JSONL state. Results are snapshots; unfinished bytes remain pending.
#[derive(serde::Serialize)]
pub struct Parser {
    transcript: Transcript,
    skipped: Vec<Skipped>,
    latest_timestamp: Option<Timestamp>,
    home_folder: Option<PathBuf>,
    call_owners: std::collections::HashMap<String, (Option<String>, Option<String>)>,
    calls: invocation::CallState,
    subagent: bool,
    activity_id: String,
    pending: Vec<u8>,
    line: usize,
}
impl Parser {
    /// Logical retained-state size, used for the scanner's bounded LRU budget.
    /// Actual heap use additionally includes collection capacity and allocation overhead.
    pub fn state_bytes(&self) -> usize {
        struct Counter(usize);
        impl std::io::Write for Counter {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0 = self.0.saturating_add(bytes.len());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut count = Counter(0);
        if serde_json::to_writer(&mut count, self).is_err() {
            return usize::MAX;
        }
        count
            .0
            .saturating_add(self.pending.capacity().saturating_sub(self.pending.len()))
    }
    pub fn new(root: &Path, path: &Path, subagent: bool) -> Self {
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        let transcript = Transcript {
            pending: Vec::new(),
            id: id.to_owned(),
            transcript: relative_path(root, path),
            cwd: None,
            branch: None,
            title: None,
            started_at: None,
            last_activity: None,
            subagents: Vec::new(),
            subagent_files: Vec::new(),
            finished_subagents: Default::default(),
            resumed_subagents: Default::default(),
            background_commands: Default::default(),
            first_message_at: None,
            activity_timestamps: Vec::new(),
            asked: None,
            last_asked: None,
            entrypoint: None,
            clean_exit: false,
            last_turn_at: None,
            turn_question: Box::default(),
        };
        let activity_id = if subagent {
            path.parent()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                .unwrap_or_default()
        } else {
            &id
        };

        Self {
            transcript,
            activity_id: activity_id.to_owned(),
            subagent,
            skipped: Vec::new(),
            latest_timestamp: None,
            home_folder: None,
            call_owners: Default::default(),
            calls: Default::default(),
            pending: Vec::new(),
            line: 0,
        }
    }
    pub fn feed(&mut self, bytes: &[u8]) -> io::Result<()> {
        let previous = self.pending.len();
        self.pending.extend_from_slice(bytes);
        let Some(end) = bytes.iter().rposition(|b| *b == b'\n') else {
            return Ok(());
        };
        let complete = previous + end + 1;
        let mut reader = JsonlReader::new(
            std::io::Cursor::new(&self.pending[..complete]),
            &self.transcript.transcript,
        );
        let Self {
            transcript,
            skipped,
            latest_timestamp,
            home_folder,
            call_owners,
            calls,
            subagent,
            activity_id,
            ..
        } = self;
        let subagent = *subagent;
        let id = transcript.id.clone();
        for item in &mut reader {
            let (line, value) = match item? {
                Ok((line, value)) => (line + self.line, value),
                Err(mut skip) => {
                    skip.line += self.line;
                    skipped.push(skip);
                    continue;
                }
            };
            calls.record(&value, &id, subagent);
            if subagent
                && value["type"] == "assistant"
                && let Some(blocks) = value.pointer("/message/content").and_then(Value::as_array)
            {
                for block in blocks {
                    if block["type"] == "tool_use"
                        && let Some(id) = block["id"].as_str()
                    {
                        call_owners.entry(id.to_owned()).or_insert_with(|| {
                            (
                                value["sessionId"].as_str().map(str::to_owned),
                                value["agentId"].as_str().map(str::to_owned),
                            )
                        });
                    }
                }
            }
            let at = value
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(|s| Timestamp::parse(s).ok());
            *latest_timestamp = (*latest_timestamp).max(at);
            let own_record = value["sessionId"]
                .as_str()
                .is_none_or(|id| id == activity_id.as_str());
            if !subagent && own_record {
                transcript.turn_question.record(&value, at);
            }
            if own_record {
                transcript.activity_timestamps.extend(at);
                if let (Some(at), Some(agent)) = (at, finished_subagent(&value)) {
                    transcript.finish_subagent(agent.to_owned(), at);
                } else if let (Some(at), "user", Some(agent)) = (
                    at,
                    value["type"].as_str().unwrap_or_default(),
                    value["toolUseResult"]["resumedAgentId"].as_str(),
                ) {
                    transcript.resume_subagent(agent.to_owned(), at);
                } else if let (false, Some(at), "user", Some(task)) = (
                    subagent,
                    at,
                    value["type"].as_str().unwrap_or_default(),
                    value["toolUseResult"]["backgroundTaskId"].as_str(),
                ) {
                    transcript
                        .background_commands
                        .entry(task.to_owned())
                        .or_insert(at);
                }
                if let Some(at) = at
                    && matches!(value["type"].as_str(), Some("user" | "assistant"))
                {
                    let first = transcript.first_message_at.get_or_insert(at);
                    *first = at.min(*first);
                    // An interrupted foreground subagent gets no finish record that
                    // names it; only its own file says so.
                    if subagent
                        && interrupted(&value)
                        && let Some(agent) = id.strip_prefix("agent-")
                    {
                        transcript.finish_subagent(agent.to_owned(), at);
                    }
                }
            }
            if !subagent
                && own_record
                && let Some(blocks) = value.pointer("/message/content").and_then(Value::as_array)
            {
                for block in blocks {
                    if value["type"] == "assistant"
                        && block["type"] == "tool_use"
                        && let (Some(id), Some(name)) =
                            (block["id"].as_str(), block["name"].as_str())
                    {
                        transcript.pending.retain(|tool| tool.id != id);
                        transcript.pending.push(PendingTool {
                            id: id.to_owned(),
                            name: name.to_owned(),
                            input: block["input"].clone(),
                        });
                    } else if value["type"] == "user"
                        && block["type"] == "tool_result"
                        && let Some(id) = block["tool_use_id"].as_str()
                    {
                        transcript.pending.retain(|tool| tool.id != id);
                    }
                }
            }

            if !subagent
                && own_record
                && let Some(entrypoint) = value["entrypoint"].as_str()
            {
                transcript.entrypoint = Some(entrypoint.to_owned());
            }
            if !subagent
                && value["type"] == "custom-title"
                && value["sessionId"].as_str() == Some(id.as_str())
                && let Some(title) = value["customTitle"].as_str()
            {
                let title: String = title.chars().filter(|c| !c.is_control()).collect();
                let title = title.trim();
                if !title.is_empty() {
                    transcript.title = Some(title.to_owned());
                }
            }
            if !subagent
                && value["type"] == "user"
                && value["sessionId"].as_str() == Some(id.as_str())
                && let Some(prompt) = prompt(&value["message"]["content"])
            {
                transcript.asked.get_or_insert_with(|| prompt.clone());
                if value["isMeta"] != true
                    && value["isCompactSummary"] != true
                    && !prompt.starts_with("[Request interrupted by user")
                {
                    transcript.last_asked = Some(prompt);
                }
            }
            if !value
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(known_type)
            {
                skipped.push(Skipped {
                    file: transcript.transcript.clone(),
                    line,
                    reason: SkipReason::UnknownType,
                });
                continue;
            }
            if !subagent && own_record {
                if value["type"] == "cost-state" {
                    transcript.clean_exit = true;
                } else if is_turn(&value) {
                    transcript.clean_exit = false;
                    transcript.last_turn_at = transcript.last_turn_at.max(at);
                }
            }
            // R8: inherited records update metadata freely until an own record sets home.
            // Path::starts_with compares whole components without filesystem access.
            let counts = if let Some(cwd) = value.get("cwd").and_then(Value::as_str) {
                if own_record && home_folder.is_none() {
                    *home_folder = Some(PathBuf::from(cwd));
                }
                let counts = home_folder
                    .as_ref()
                    .is_none_or(|home| Path::new(cwd).starts_with(home));
                if counts {
                    transcript.cwd = Some(cwd.to_owned());
                }
                counts
            } else {
                true
            };
            if counts && let Some(branch) = value.get("gitBranch").and_then(Value::as_str) {
                transcript.branch = Some(branch.to_owned());
            }
            if let Some(at) = at {
                transcript.started_at.get_or_insert(at);
                transcript.last_activity = Some(at);
            }
        }
        self.line += self.pending[..complete]
            .iter()
            .filter(|b| **b == b'\n')
            .count();
        self.pending.drain(..complete);
        if self.pending.capacity() > 65536 && self.pending.len() < self.pending.capacity() / 2 {
            self.pending.shrink_to_fit();
        }
        Ok(())
    }
    pub fn result(&self) -> ParsedFile {
        let mut calls = self.calls.result();
        if self.subagent {
            calls.retain_mut(|call| {
                let Some((Some(parent), agent)) = self.call_owners.get(&call.invocation) else {
                    return false;
                };
                call.parent = parent.clone();
                call.inherited = *parent != self.activity_id;
                call.subagent = agent.clone();
                true
            });
        }
        calls.sort_by(|a, b| {
            (&a.at, &a.parent, &a.invocation).cmp(&(&b.at, &b.parent, &b.invocation))
        });
        ParsedFile {
            transcript: self.transcript.clone(),
            skipped: self.skipped.clone(),
            invocations: calls,
            latest_timestamp: self.latest_timestamp,
        }
    }
}

pub fn parse_file(root: &Path, path: &Path, subagent: bool) -> io::Result<ParsedFile> {
    use std::io::Read;
    let mut parser = Parser::new(root, path, subagent);
    let mut file = fs::File::open(path)?;
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        parser.feed(&buffer[..n])?;
    }
    Ok(parser.result())
}

/// The id a record reports as finished. Only the harness's own record shapes count, never
/// text that merely contains the tags. Background shell commands use the same
/// notifications; their ids match no subagent file.
fn finished_subagent(value: &Value) -> Option<&str> {
    match value["type"].as_str()? {
        // Taking a notice off the queue later is not a second finish.
        "queue-operation" if value["operation"] == "enqueue" => notified_task(
            value["content"]
                .as_str()?
                .trim_start()
                .strip_prefix(NOTIFICATION)?,
        ),
        "user" => {
            let result = &value["toolUseResult"];
            if let (Some(agent), Some(status)) =
                (result["agentId"].as_str(), result["status"].as_str())
            {
                return (status != "async_launched").then_some(agent);
            }
            // TaskStop's answer. A refused stop has no such shape.
            if let (Some(task), Some(_)) =
                (result["task_id"].as_str(), result["task_type"].as_str())
                && result["message"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("Successfully stopped"))
            {
                return Some(task);
            }
            // TaskOutput's answer about a command that ended.
            if let (Some(task), Some("completed" | "failed" | "killed" | "stopped")) = (
                result["task"]["task_id"].as_str(),
                result["task"]["status"].as_str(),
            ) {
                return Some(task);
            }
            if result["inlineHandback"].is_object() {
                return result["pin"]["id"].as_str();
            }
            if value["origin"]["kind"] != "task-notification" {
                return None;
            }
            let content = &value["message"]["content"];
            let text = content.as_str().or_else(|| {
                content
                    .as_array()?
                    .iter()
                    .find(|block| block["type"] == "text")?["text"]
                    .as_str()
            })?;
            notified_task(text.split_once(NOTIFICATION)?.1)
        }
        _ => None,
    }
}

fn interrupted(value: &Value) -> bool {
    let content = &value["message"]["content"];
    value["type"] == "user"
        && content
            .as_str()
            .or_else(|| content.pointer("/0/text")?.as_str())
            .is_some_and(|text| text.starts_with("[Request interrupted by user"))
}

const NOTIFICATION: &str = "<task-notification>";

/// Read the notification's leading elements in order. A status inside its free text
/// (an event has no status of its own) is not a finish.
fn notified_task(mut text: &str) -> Option<&str> {
    let mut task = None;
    loop {
        let (tag, rest) = text.trim_start().strip_prefix('<')?.split_once('>')?;
        let (body, next) = rest.split_once(&format!("</{tag}>"))?;
        match tag {
            "task-id" => task = Some(body.trim()).filter(|id| !id.is_empty()),
            "status" => return task,
            "summary" | "event" | "result" => return None,
            _ => {}
        }
        text = next;
    }
}

/// R2/R5: local command echoes and meta messages do not resume a session.
pub fn is_turn(value: &Value) -> bool {
    if value["type"] == "assistant" {
        return true;
    }
    if value["type"] != "user" || value["isMeta"] == true {
        return false;
    }
    let content = &value["message"]["content"];
    let text = content
        .as_str()
        .or_else(|| {
            content
                .as_array()?
                .iter()
                .find(|block| block["type"] == "text")?["text"]
                .as_str()
        })
        .unwrap_or_default()
        .trim_start();
    ![
        "<command-name>",
        "<command-message>",
        "<command-args>",
        "<local-command-stdout>",
        "<local-command-stderr>",
        "<local-command-caveat>",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
}

fn prompt(content: &Value) -> Option<String> {
    let text = if let Some(blocks) = content.as_array() {
        if blocks.iter().any(|b| b["type"] == "tool_result") {
            return None;
        }
        blocks.iter().find(|b| b["type"] == "text")?["text"].as_str()?
    } else {
        content.as_str()?
    };
    let mut text = text.trim_start();
    while let Some(reminder) = text.strip_prefix("<system-reminder>") {
        let (_, rest) = reminder.split_once("</system-reminder>")?;
        text = rest.trim_start();
    }
    if text.is_empty()
        || text.starts_with('<')
        || text.starts_with("Base directory for this skill:")
    {
        return None;
    }
    Some(multi_link_model::normalize_prompt(text))
}

/// Owned, deduplicated calls from a main transcript and its subagent files.
/// Ownership follows W1: absent sessionId is accepted, a different id is not.
/// No call content is retained beyond G6's fixed labels and edit basenames.
pub fn calls(root: &Path, transcript: &Transcript) -> io::Result<multi_link_model::Calls> {
    use multi_link_model::{Call, CallKind, Calls, classify_bash, edit_label};
    let mut report = Calls::default();
    let mut seen = std::collections::HashSet::new();
    let mut results = std::collections::HashMap::new();
    let files = std::iter::once(transcript.transcript.as_str()).chain(
        transcript
            .subagent_files
            .iter()
            .map(|s| s.transcript.as_str()),
    );
    for (index, file) in files.enumerate() {
        let reader = match JsonlReader::from_path(root.join(file), file) {
            Ok(reader) => reader,
            Err(error) if index > 0 && error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for record in reader {
            let (line, value) = match record? {
                Ok(record) => record,
                Err(skip) => {
                    report.skipped.push(skip);
                    continue;
                }
            };
            if value["sessionId"]
                .as_str()
                .is_some_and(|id| id != transcript.id)
            {
                continue;
            }
            let Some(record_type) = value["type"].as_str().filter(|kind| known_type(kind)) else {
                report.skipped.push(Skipped {
                    file: file.to_owned(),
                    line,
                    reason: SkipReason::UnknownType,
                });
                continue;
            };
            let Some(blocks) = value["message"]["content"].as_array() else {
                continue;
            };
            for block in blocks {
                if record_type == "user"
                    && block["type"] == "tool_result"
                    && let Some(id) = block["tool_use_id"].as_str()
                {
                    results
                        .entry(id.to_owned())
                        .or_insert_with(|| block["is_error"].as_bool().map(|error| !error));
                }
                if record_type != "assistant" || block["type"] != "tool_use" {
                    continue;
                }
                let (Some(id), Some(name), Some(at)) = (
                    block["id"].as_str(),
                    block["name"].as_str(),
                    value["timestamp"]
                        .as_str()
                        .and_then(|s| Timestamp::parse(s).ok()),
                ) else {
                    report.skipped.push(Skipped {
                        file: file.to_owned(),
                        line,
                        reason: SkipReason::UnknownType,
                    });
                    continue;
                };
                if name.starts_with("mcp__ccd_") || !seen.insert(id.to_owned()) {
                    continue;
                }
                let input = &block["input"];
                let (kind, label) = match name {
                    "Read" | "Grep" | "Glob" => (CallKind::Read, None),
                    "Edit" | "Write" | "NotebookEdit" => (
                        CallKind::Edit,
                        input["file_path"]
                            .as_str()
                            .or_else(|| input["notebook_path"].as_str())
                            .and_then(edit_label),
                    ),
                    "Bash" => {
                        let command = input["command"].as_str().unwrap_or_default();
                        if recognise(command).is_some() {
                            (CallKind::Handoff, Some("▸ codex exec".to_owned()))
                        } else {
                            classify_bash(command)
                        }
                    }
                    _ => (CallKind::Run, None),
                };
                report.calls.push(Call {
                    id: id.to_owned(),
                    at,
                    kind,
                    label,
                    ok: None,
                });
            }
        }
    }
    for call in &mut report.calls {
        call.ok = results.get(&call.id).copied().flatten();
    }
    report.calls.sort_by_key(|call| call.at);
    Ok(report)
}

/// Unanswered own main-transcript tool calls in file order.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PendingTool {
    pub id: String,
    pub name: String,
    pub input: Value,
}
