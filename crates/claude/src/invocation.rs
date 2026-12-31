//! Narrow launch recognition and safe redirect evidence reads.
//! Transcript result text is preserved for the linker.

use std::{
    collections::{HashMap, HashSet},
    io,
    path::Path,
};

use multi_link_model::{InvocationForm, Timestamp, jsonl::JsonlReader};
use serde_json::Value;

use crate::ClaudeScan;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub step: Option<String>,
    pub form: InvocationForm,
    pub resume_id: Option<String>,
    pub dir_moved: bool,
    pub launch_dir: Option<String>,
    pub stdout_redirect: Option<String>,
    pub stdout_append: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Invocation {
    pub step: Option<String>,
    pub parent: String,
    pub invocation: String,
    pub subagent: Option<String>,
    /// Copied from another session by a fork: not this session's own hand-off.
    pub inherited: bool,
    pub form: InvocationForm,
    pub background: bool,
    pub at: Timestamp,
    pub checkout: String,
    pub command: String,
    pub resume_id: Option<String>,
    pub dir_moved: bool,
    pub launch_dir: Option<String>,
    pub result_text: Option<String>,
}

/// Recognise the first launch segment using the Phase 1 grammar, not a shell
/// interpreter. Only the explicitly supported wrappers are removed; nothing expands.
pub fn recognise(command: &str) -> Option<Launch> {
    recognise_in(command, ".")
}

// The transcript cwd is the starting folder; the public recogniser needs only
// directory certainty and redirect metadata, so it uses a relative base.
fn recognise_in(command: &str, checkout: &str) -> Option<Launch> {
    let mut folder = Some(checkout.to_owned());
    let mut cd_depth = None;
    let mut redirect_dir_moved = false;
    let mut assignments = Assignments::default();
    for segment in segments(command) {
        assignments.follow(&segment);
        let offset = wrapper_offset(&segment.tokens);
        let tokens = &segment.tokens[offset..];
        let segment_moves = matches!(
            tokens.first().map(|word| word.text.as_str()),
            Some("cd" | "pushd")
        ) || segment
            .tokens
            .iter()
            .any(|word| !word.quoted_or_escaped && matches!(word.text.as_str(), "cd" | "pushd"));
        // A single & is tracked for C1 boundaries, but does not introduce a
        // supported launch segment in the existing recognition grammar.
        let words: Vec<_> = if segment.before == "&" {
            Vec::new()
        } else {
            tokens.iter().map(|word| word.text.as_str()).collect()
        };
        if help_only(tokens) {
            redirect_dir_moved |= segment_moves;
            continue;
        }
        // R7's id-less --last form belongs only to exec resume. Interactive
        // resume still needs an explicit UUID, including after C3 options.
        let selected_resume = resume_options(tokens)
            .and_then(resume_selection)
            .filter(|id| id.is_some() || words.get(1) == Some(&"exec"));
        let (form, resume_id) = match words.as_slice() {
            ["codex", "exec", "resume", id, ..] | ["codex", "resume", id, ..]
                if uuid_shaped(id) =>
            {
                (InvocationForm::Resume, Some((*id).to_owned()))
            }
            ["codex", "exec", ..] | ["codex", "resume", ..] if selected_resume.is_some() => {
                (InvocationForm::Resume, selected_resume.flatten())
            }
            ["codex", "exec", ..] => (InvocationForm::Exec, None),
            ["node", path, "task", ..] if path.ends_with("codex-companion.mjs") => {
                (InvocationForm::Plugin, None)
            }
            _ => {
                if let Some(target) = literal_cd(&segment) {
                    folder = if target.starts_with('/') {
                        Some(normalise_folder(target))
                    } else {
                        folder.map(|base| normalise_folder(&format!("{base}/{target}")))
                    };
                    cd_depth = Some(segment.depth);
                } else if tokens.first().is_some_and(|word| {
                    matches!(word.text.as_str(), "cd" | "pushd" | "popd")
                        || (cd_depth.is_some()
                            && matches!(
                                word.text.as_str(),
                                "eval" | "source" | "." | "exec" | "builtin" | "command"
                            ))
                }) {
                    folder = None;
                }
                if segment.after == ")" && cd_depth.is_some_and(|depth| segment.depth <= depth) {
                    folder = None;
                }
                redirect_dir_moved |= segment_moves;
                continue;
            }
        };
        redirect_dir_moved |= segment.after_subshell;
        let changes_directory = words.first() == Some(&"codex") && changes_directory(tokens);
        return Some(Launch {
            step: multi_link_plan::step_tag(&command[segment.span]),
            form,
            resume_id,
            dir_moved: folder.is_none() || changes_directory,
            launch_dir: folder.filter(|folder| !changes_directory && folder != checkout),
            stdout_redirect: redirect_target(
                tokens,
                redirect_dir_moved,
                &assignments,
                segment.depth,
            ),
            stdout_append: tokens
                .iter()
                .any(|word| word.redirect && matches!(word.text.as_str(), ">>" | "&>>")),
        });
    }
    None
}

/// C1 deliberately accepts a small literal path alphabet, without expansion.
fn literal_cd(segment: &Segment) -> Option<&str> {
    let [cd, target] = segment.tokens.as_slice() else {
        return None;
    };
    let path = target.text.as_str();
    (cd.text == "cd"
        && matches!(segment.before, "" | ";" | "\n" | "&&" | "(")
        && matches!(segment.after, ";" | "\n" | "&&")
        && !target.redirect
        && (path.starts_with('/')
            || path.starts_with("./")
            || path.starts_with("../")
            || matches!(path, "." | ".."))
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/+@%:,=- ".contains(&b)))
    .then_some(path)
}

/// Lexical only: never consult the filesystem or resolve symlinks.
fn normalise_folder(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|part| *part != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            _ => parts.push(part),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

/// Only literal, unambiguous stdout targets can supply evidence. Descriptor
/// duplication (2>&1) does not redirect stdout; all other stdout operators count.
fn redirect_target(
    tokens: &[Word],
    dir_moved: bool,
    assignments: &Assignments,
    depth: usize,
) -> Option<String> {
    let redirects: Vec<_> = tokens
        .iter()
        .enumerate()
        .filter(|(_, w)| w.redirect && !w.text.starts_with('2'))
        .collect();
    let [(index, operator)] = redirects.as_slice() else {
        return None;
    };
    if !matches!(
        operator.text.as_str(),
        ">" | ">>" | "1>" | "&>" | "&>>" | ">|"
    ) {
        return None;
    }
    let target = tokens.get(index + 1)?;
    let text = expand_target(target, assignments, depth)?;
    if target.redirect
        || text.is_empty()
        || text.contains(['`', '*', '?', '[', ']', '~', '<', '>'])
        || (dir_moved && !Path::new(&text).is_absolute())
    {
        return None;
    }
    Some(text)
}

/// Variables a command gives itself. A value is kept only while it is certain:
/// a wrong one would make a wrong link look exact.
#[derive(Default)]
struct Assignments {
    /// The value, and whether its assignment only ran after `&&`.
    values: HashMap<String, Option<(String, bool)>>,
    /// The command has a shape this rule does not follow; nothing expands.
    refused: bool,
    in_comment: bool,
    /// A `codex` or `node` segment ended in `&`; reaching another one refuses.
    background_launch: bool,
}

impl Assignments {
    fn get(&self, name: &str) -> Option<&str> {
        let (value, _) = self.values.get(name)?.as_ref()?;
        (!self.refused).then_some(value)
    }

    // A tiny command-local dataflow rule, never a shell or an environment lookup.
    fn follow(&mut self, segment: &Segment) {
        let ends_line = matches!(segment.after, "\n" | "");
        if self.in_comment {
            self.refused |= segment.tokens.iter().any(Word::hides_text);
            self.in_comment = !ends_line;
            return;
        }
        let tokens = &segment.tokens;
        let words = match tokens.iter().position(Word::starts_comment) {
            Some(at) => {
                self.refused |= tokens[at..].iter().any(Word::hides_text);
                self.in_comment = !ends_line;
                &tokens[..at]
            }
            None => tokens,
        };
        let command = &words[wrapper_offset(words)..];
        let launch = matches!(
            command.first().map(|word| word.text.as_str()),
            Some("codex" | "node")
        );
        // Groups, functions, `((`, background lists and a line ending in an operator. The
        // launch's own `&` changes nothing before it.
        self.refused |= segment.braces
            || segment.after_expanding_heredoc
            || self.background_launch
            || (segment.after == "&" && !launch)
            || (words.is_empty() && matches!(segment.before, "(" | "&&" | "||" | "|"))
            || words.iter().any(Word::assigns_inside);
        // `check && S=/x; codex ...`: past the `;` the assignment may never have run.
        if matches!(segment.before, ";" | "\n" | "||") {
            for value in self.values.values_mut() {
                if value.as_ref().is_some_and(|(_, conditional)| *conditional) {
                    *value = None;
                }
            }
        }
        if launch {
            // Only the hand-off itself is exempt: a list before it ran in a subshell.
            self.background_launch = segment.after == "&";
            return;
        }
        let assignment = match words {
            [word] if word.assignment => Some(word),
            [export, word] if export.text == "export" && word.assignment => Some(word),
            _ => None,
        };
        for word in words {
            // `{N}>file` puts a number in N.
            self.refused |= word.text.contains('`')
                || word
                    .text
                    .strip_prefix('{')
                    .and_then(|text| text.strip_suffix('}'))
                    .is_some_and(variable_name);
            let Some((name, value)) = word.text.split_once('=') else {
                continue;
            };
            let target = name.strip_suffix('+').unwrap_or(name);
            let target = target.split('[').next().unwrap_or(target);
            if !variable_name(target) {
                continue;
            }
            self.refused |= shell_owned(target);
            let literal = target == name
                && assignment.is_some_and(|candidate| std::ptr::eq(candidate, word))
                && segment.depth == 0
                && matches!(segment.before, "" | ";" | "\n" | "&&")
                && matches!(segment.after, ";" | "\n" | "&&")
                && !value.contains(['$', '`', '~', '*', '?', '[', ']', '{', '}', '<', '>']);
            let first = !self.values.contains_key(target);
            self.values.insert(
                target.into(),
                (first && literal).then(|| (value.to_owned(), segment.before == "&&")),
            );
        }
        let command: Vec<_> = words
            .iter()
            .skip_while(|word| word.assignment || matches!(word.text.as_str(), "!" | "time"))
            .collect();
        self.refused |= !keeps_variables(&command);
    }
}

/// Names the shell itself sets or that change how it reads a path. Giving one a
/// value is rare enough to refuse the whole command.
fn shell_owned(name: &str) -> bool {
    const OWNED: &str = " _ PWD OLDPWD RANDOM SRANDOM SECONDS EPOCHSECONDS EPOCHREALTIME LINENO REPLY IFS \
        UID EUID GID EGID PPID USERNAME BASHPID BASH_COMMAND BASH_SUBSHELL FUNCNAME GROUPS DIRSTACK SHLVL \
        HISTCMD HISTSIZE HISTCHARS SAVEHIST OPTIND OPTARG OPTERR LINES COLUMNS KEYTIMEOUT TTYIDLE MATCH MBEGIN \
        MEND PS1 PROMPT ARGC ERRNO \
        argv status pipestatus path cdpath fpath manpath mailpath module_path fignore psvar prompt histchars \
        match mbegin mend options commands functions aliases parameters modules words widgets keymaps history \
        jobstates jobtexts jobdirs nameddirs userdirs usergroups dirstack funcstack signals ";
    OWNED.contains(&format!(" {name} "))
}

/// An allow list: these commands leave this shell's variables alone. Everything
/// else (`read`, `source`, `if`, `trap`, `$cmd`, a function) could change one.
fn keeps_variables(command: &[&Word]) -> bool {
    let [first, rest @ ..] = command else {
        return true;
    };
    if first.redirect || !first.dollars.is_empty() {
        return false;
    }
    match first.text.as_str() {
        "export" => rest.iter().all(|word| word.assignment),
        // `wait -p NAME` stores a process id.
        "wait" => rest
            .iter()
            .all(|word| word.dollars.is_empty() && !word.text.contains('p')),
        "command" => rest
            .first()
            .is_some_and(|word| matches!(word.text.as_str(), "-v" | "-V")),
        "set" => rest
            .iter()
            .all(|word| word.dollars.is_empty() && !word.text.contains('A')),
        "printf" => rest
            .first()
            .is_some_and(|word| word.dollars.is_empty() && !word.text.starts_with('-')),
        "cd" | "echo" | "pwd" | "test" | "[" | "true" | "false" | ":" | "sleep" | "mkdir"
        | "rm" | "cp" | "mv" | "ln" | "touch" | "chmod" | "cat" | "tee" | "head" | "tail"
        | "wc" | "ls" | "find" | "grep" | "rg" | "sed" | "awk" | "sort" | "uniq" | "cut" | "tr"
        | "diff" | "date" | "which" | "basename" | "dirname" | "mktemp" | "jq" | "git" | "gh"
        | "python" | "python3" | "node" | "npm" | "npx" | "pnpm" | "yarn" | "bun" | "uv"
        | "cargo" | "rustup" | "go" | "make" | "swift" | "bash" | "sh" | "zsh" | "env"
        | "nohup" | "timeout" | "kill" | "pkill" | "ps" | "pgrep" | "lsof" | "curl" | "codex"
        | "claude" | "exit" => true,
        path => path.contains('/'),
    }
}

fn variable_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn expand_target(word: &Word, values: &Assignments, depth: usize) -> Option<String> {
    let mut out = String::new();
    let mut offset = 0;
    while offset < word.text.len() {
        let rest = &word.text[offset..];
        let ch = rest.chars().next()?;
        if ch != '$' || !word.dollars.iter().any(|(position, _)| *position == offset) {
            out.push(ch);
            offset += ch.len_utf8();
            continue;
        }
        if depth != 0 {
            return None;
        }
        let (name, used) = if let Some(braced) = rest.strip_prefix("${") {
            let end = braced.find('}')?;
            (&braced[..end], end + 3)
        } else {
            let end = rest[1..]
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .map_or(rest.len(), |i| i + 1);
            (&rest[1..end], end)
        };
        // `$S'x'` names S, and `$\S` or `${S'x'}` is no plain variable.
        let split = word
            .breaks
            .iter()
            .find(|at| **at > offset && **at < offset + used);
        let (name, used) = match split {
            Some(_) if rest.starts_with("${") => return None,
            Some(at) => (&rest[1..at - offset], at - offset),
            None => (name, used),
        };
        // zsh reads `$S:h` as a modifier.
        if !variable_name(name) || word.text[offset + used..].starts_with(':') {
            return None;
        }
        let value = values.get(name)?;
        // Unquoted expansion would split whitespace; do not guess the filename.
        if !word
            .dollars
            .iter()
            .any(|(position, quoted)| *position == offset && *quoted)
            && value.chars().any(char::is_whitespace)
        {
            return None;
        }
        out.push_str(value);
        offset += used;
    }
    Some(out)
}

impl Launch {
    /// Read redirect evidence directly each time (never through a path cache).
    /// Fixture roots replace absolute paths and do not consult the environment.
    /// NotFound may be retried; other errors refuse the file without polling.
    pub fn redirect_child(
        &self,
        cwd: &Path,
        fixture_root: Option<&Path>,
    ) -> io::Result<Option<String>> {
        let Some(target) = self.stdout_redirect.as_deref() else {
            return Ok(None);
        };
        let target = Path::new(target);
        let (cwd, path, mut allowed) = if let Some(root) = fixture_root {
            let cwd = root.join(cwd.strip_prefix("/").unwrap_or(cwd));
            let path = if target.is_absolute() {
                root.join(target.strip_prefix("/").map_err(io::Error::other)?)
            } else {
                cwd.join(target)
            };
            (cwd, path, vec![root.join("tmp"), root.join("private/tmp")])
        } else {
            let path = if target.is_absolute() {
                target.to_owned()
            } else {
                cwd.join(target)
            };
            let mut allowed = vec![
                std::path::PathBuf::from("/tmp"),
                std::path::PathBuf::from("/private/tmp"),
            ];
            if let Some(temp) = std::env::var_os("TMPDIR") {
                let temp = std::path::PathBuf::from(temp);
                if temp.is_absolute() {
                    allowed.push(temp);
                }
            }
            (cwd.to_owned(), path, allowed)
        };
        allowed.push(cwd);
        let text = read_redirect(&path, &allowed, self.stdout_append)?;
        let mut lines = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("session id:"));
        let Some(id) = lines.next() else {
            return Ok(None);
        };
        let id = id.trim();
        if lines.next().is_some() || !uuid_shaped(id) {
            return Ok(None);
        }
        Ok(Some(id.to_ascii_lowercase()))
    }
}

fn read_redirect(path: &Path, allowed: &[std::path::PathBuf], append: bool) -> io::Result<String> {
    use std::{
        fs::OpenOptions,
        io::Read,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    let allowed: Vec<_> = allowed
        .iter()
        .filter_map(|base| base.canonicalize().ok())
        .collect();
    // Refuse known outside paths before open: opening a device can itself have
    // side effects. This precheck does not replace descriptor validation below.
    let canonical = path.canonicalize()?;
    if !allowed.iter().any(|base| canonical.starts_with(base)) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "redirect outside allowed roots",
        ));
    }
    #[cfg(target_os = "macos")]
    const O_NONBLOCK: i32 = 4;
    #[cfg(not(target_os = "macos"))]
    const O_NONBLOCK: i32 = 0x800;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(path)?;
    // metadata() is fstat on this opened descriptor, not a path-based stat.
    // Append logs may hide another run beyond the cap; truncating redirects
    // hold one run, so their first 64 KiB can still supply evidence.
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 || (append && metadata.len() > 64 * 1024) {
        return Err(io::Error::other("unsafe redirect file"));
    }
    let canonical = opened_path(&file).ok_or_else(|| io::Error::other("no opened file path"))?;
    if !allowed.iter().any(|base| canonical.starts_with(base)) {
        return Err(io::Error::other("unsafe redirect file"));
    }
    let mut bytes = Vec::new();
    (&file).take(64 * 1024).read_to_end(&mut bytes)?;
    let metadata = file.metadata()?;
    if metadata.nlink() != 1 || (append && metadata.len() > 64 * 1024) {
        return Err(io::Error::other("unsafe redirect file"));
    }
    String::from_utf8(bytes).map_err(io::Error::other)
}

// Resolve the opened object, so replacing a pathname cannot redirect validation
// to a different object from the one whose contents we read.
fn opened_path(file: &std::fs::File) -> Option<std::path::PathBuf> {
    use std::os::fd::AsRawFd;
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        unsafe extern "C" {
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        let mut buffer = [0u8; 1024];
        // SAFETY: F_GETPATH (50) writes at most MAXPATHLEN (1024) bytes into
        // this live buffer; the descriptor is owned by file for the call.
        if unsafe { fcntl(file.as_raw_fd(), 50, buffer.as_mut_ptr()) } == -1 {
            return None;
        }
        let end = buffer.iter().position(|b| *b == 0)?;
        Some(Path::new(std::ffi::OsStr::from_bytes(&buffer[..end])).to_owned())
    }
    #[cfg(not(target_os = "macos"))]
    {
        std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
    }
}

/// Help is an option only before the prompt/id, outside quoting and escaping.
fn help_only(words: &[Word]) -> bool {
    let start = match words {
        [codex, exec, resume, ..]
            if codex.text == "codex" && exec.text == "exec" && resume.text == "resume" =>
        {
            3
        }
        [codex, subcommand, ..]
            if codex.text == "codex" && matches!(subcommand.text.as_str(), "exec" | "resume") =>
        {
            2
        }
        _ => return false,
    };
    help_options(&words[start..]) || exec_resume_options(words).is_some_and(help_options)
}

fn help_options(words: &[Word]) -> bool {
    let mut options = words.iter();
    while let Some(word) = options.next() {
        let text = word.text.as_str();
        if text == "--" || !text.starts_with('-') || text == "-" {
            break;
        }
        if !word.quoted_or_escaped && matches!(text, "--help" | "-h") {
            return true;
        }
        if option_takes_value(text) {
            options.next();
        }
    }
    false
}

/// Find the resume subcommand after exec options, stopping at the first
/// positional word. Preserve the narrower, existing UUID-resume grammar above.
fn exec_resume_options(words: &[Word]) -> Option<&[Word]> {
    if words.first()?.text != "codex" || words.get(1)?.text != "exec" {
        return None;
    }
    let mut index = 2;
    while let Some(word) = words.get(index) {
        let text = word.text.as_str();
        if word.redirect || text == "--" || text == "-" {
            return None;
        }
        if !text.starts_with('-') {
            return (text == "resume" && !word.quoted_or_escaped).then_some(&words[index + 1..]);
        }
        index += if option_takes_value(text) { 2 } else { 1 };
    }
    None
}

fn resume_options(words: &[Word]) -> Option<&[Word]> {
    if words.first()?.text == "codex" && words.get(1)?.text == "resume" {
        Some(&words[2..])
    } else {
        exec_resume_options(words)
    }
}

/// C3: skip only options whose arity is known before accepting a positional id.
fn resume_selection(words: &[Word]) -> Option<Option<String>> {
    let mut options = words.iter();
    let mut last = false;
    while let Some(word) = options.next() {
        let text = word.text.as_str();
        if word.redirect || matches!(text, "--" | "-") {
            return None;
        }
        if !text.starts_with('-') {
            return if last {
                Some(None)
            } else {
                uuid_shaped(text).then(|| Some(text.to_owned()))
            };
        }
        if text == "--last" && !word.quoted_or_escaped {
            last = true;
            continue;
        }
        if option_takes_value(text) {
            let value = options.next()?;
            if value.redirect {
                return None;
            }
        } else if !(text.starts_with("--") && text.contains('=')
            || text
                .split_once('=')
                .is_some_and(|(name, _)| option_takes_value(name)))
            && !matches!(
                text,
                "--json"
                    | "--skip-git-repo-check"
                    | "--full-auto"
                    | "--dangerously-bypass-approvals-and-sandbox"
                    | "--ephemeral"
                    | "--all"
                    | "--oss"
            )
        {
            return None;
        }
    }
    last.then_some(None)
}

/// Exact option names only: an equals-form already contains its value.
fn option_takes_value(text: &str) -> bool {
    matches!(
        text,
        "-c" | "-o"
            | "-C"
            | "-s"
            | "--add-dir"
            | "--config"
            | "--output-last-message"
            | "--cd"
            | "--sandbox"
            | "-m"
            | "--model"
            | "-i"
            | "--image"
            | "-p"
            | "--profile"
            | "--enable"
            | "--disable"
            | "--output-schema"
            | "--thread-source"
            | "--cyber-access-program"
            | "--local-provider"
            | "--color"
    )
}

/// Skip the branch introducer and narrow wrapper grammar, including stacked wrappers.
fn wrapper_offset(words: &[Word]) -> usize {
    let mut offset = 0;
    loop {
        match words.get(offset).map(|word| word.text.as_str()) {
            Some("then") if !words[offset].quoted_or_escaped => offset += 1,
            Some("nohup") => offset += 1,
            Some("env") => {
                offset += 1;
                while words.get(offset).is_some_and(|word| assignment(&word.text)) {
                    offset += 1;
                }
            }
            Some("timeout" | "gtimeout")
                if words
                    .get(offset + 1)
                    .is_some_and(|word| duration(&word.text)) =>
            {
                offset += 2;
            }
            _ => return offset,
        }
    }
}

fn assignment(text: &str) -> bool {
    let Some((name, _)) = text.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && name
            .bytes()
            .enumerate()
            .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()))
}

fn duration(text: &str) -> bool {
    let number = text.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(text);
    !number.is_empty()
        && number
            .parse::<f64>()
            .is_ok_and(|n| n.is_finite() && n >= 0.0)
        && number.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

fn changes_directory(words: &[Word]) -> bool {
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let text = word.text.as_str();
        // A literal -- ends options; later tokens are prompt/positional text.
        if text == "--" {
            break;
        }
        let (value, expandable_dollar) = if matches!(text, "-C" | "--cd") {
            let Some(value) = words.next() else {
                return true;
            };
            (value.text.as_str(), value.expandable_dollar)
        } else if let Some(value) = text
            .strip_prefix("-C")
            .or_else(|| text.strip_prefix("--cd="))
        {
            (value, word.expandable_dollar)
        } else {
            continue;
        };
        if value != "." && !(expandable_dollar && matches!(value, "$PWD" | "${PWD}")) {
            return true;
        }
    }
    false
}

fn uuid_shaped(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

/// Tokenise words and segments together so quoted separators stay inside words.
/// Backslash escapes outside single quotes; double quotes preserve backslashes
/// except before shell-escapable characters. Unclosed quotes fail soft.
struct Segment {
    tokens: Vec<Word>,
    span: std::ops::Range<usize>,
    after_subshell: bool,
    /// An expanded heredoc body before this one may have changed a variable.
    after_expanding_heredoc: bool,
    before: &'static str,
    after: &'static str,
    depth: usize,
    /// Had a `{` or `}` word, which tokens leave out.
    braces: bool,
}

#[derive(Default)]
struct Word {
    text: String,
    // Quoting/escaping is removed from text, but literal $PWD must stay distinct.
    expandable_dollar: bool,
    // Unescaped `$` in text, and whether it was double quoted.
    dollars: Vec<(usize, bool)>,
    // Where a quote or an escape split the text.
    breaks: Vec<usize>,
    assignment: bool,
    quoted_or_escaped: bool,
    redirect: bool,
}

impl Word {
    /// In a comment, a quote or `$(` made the reader skip real commands after it.
    fn hides_text(&self) -> bool {
        self.quoted_or_escaped
            || self.text.contains('<')
            || self
                .dollars
                .iter()
                .any(|(at, _)| self.text[*at..].starts_with("$("))
    }

    fn starts_comment(&self) -> bool {
        self.text.starts_with('#') && self.breaks.first() != Some(&0)
    }

    /// `$((N+=1))` and `${S:=/b}` change a variable from inside a word.
    fn assigns_inside(&self) -> bool {
        self.dollars.iter().any(|(at, _)| {
            let rest = &self.text[*at..];
            rest.starts_with("$((")
                || rest.starts_with("$[")
                || (rest.starts_with("${")
                    && rest.split('}').next().is_some_and(|part| {
                        part.contains('=') || part.contains("++") || part.contains("--")
                    }))
        })
    }
}

/// The same inside the body of a heredoc the shell expands.
fn assigns_in_text(line: &str) -> bool {
    line.contains("$((")
        || line.contains("$[")
        || line.split("${").skip(1).any(|rest| {
            rest.split('}')
                .next()
                .is_some_and(|part| part.contains('='))
        })
}

fn segments(command: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut words = Vec::new();
    let mut word = Word::default();
    let mut braces = false;
    let mut started = false;
    let mut quote = None;
    let mut chars = command.char_indices().peekable();
    let mut segment_start = 0;
    let mut after_subshell = false;
    let mut before = "";
    let mut depth: usize = 0;
    let mut heredocs = Vec::new();
    let mut after_expanding_heredoc = false;
    while let Some((index, ch)) = chars.next() {
        // Keep substitutions opaque even inside double quotes. Their quotes and
        // separators belong to the nested shell, not this command's segments.
        if ch == '$' && quote != Some('\'') && chars.peek().is_some_and(|(_, c)| *c == '(') {
            let end = substitution_end(&mut chars);
            word.dollars.push((word.text.len(), quote == Some('"')));
            word.text.push_str(&command[index..end]);
            word.expandable_dollar = true;
            started = true;
            continue;
        }
        if quote.is_none() && ch == '<' && chars.peek().is_some_and(|(_, c)| *c == '<') {
            chars.next();
            // Here-strings are not heredocs.
            if chars.peek().is_some_and(|(_, c)| *c == '<') {
                chars.next();
                continue;
            }
            let tabs = chars.peek().is_some_and(|(_, c)| *c == '-');
            if tabs {
                chars.next();
            }
            while chars.peek().is_some_and(|(_, c)| matches!(c, ' ' | '\t')) {
                chars.next();
            }
            let mut delimiter = String::new();
            let mut delimiter_quote = None;
            let mut literal = false;
            while let Some(&(_, c)) = chars.peek() {
                if delimiter_quote.is_none()
                    && (matches!(
                        c,
                        ' ' | '\t' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>'
                    ))
                {
                    break;
                }
                chars.next();
                literal |= matches!(c, '\'' | '"' | '\\');
                if delimiter_quote == Some(c) {
                    delimiter_quote = None;
                } else if delimiter_quote.is_none() && matches!(c, '\'' | '"') {
                    delimiter_quote = Some(c);
                } else if c == '\\' && delimiter_quote != Some('\'') {
                    if let Some((_, escaped)) = chars.next() {
                        delimiter.push(escaped);
                    }
                } else {
                    delimiter.push(c);
                }
            }
            heredocs.push((delimiter, tabs, literal));
            continue;
        }
        // Preserve shell redirection operators separately from words, including
        // glued targets and descriptor duplication. Quoted operators stay text.
        if quote.is_none()
            && (ch == '>' || (ch == '&' && chars.peek().is_some_and(|(_, c)| *c == '>')))
        {
            let descriptor = if started
                && !word.quoted_or_escaped
                && word.text.bytes().all(|b| b.is_ascii_digit())
            {
                std::mem::take(&mut word.text)
            } else {
                if started {
                    words.push(std::mem::take(&mut word));
                }
                String::new()
            };
            word = Word::default();
            started = false;
            let mut operator = descriptor;
            operator.push(ch);
            if ch == '&' {
                chars.next();
                operator.push('>');
            }
            if let Some(&(_, next)) = chars.peek()
                && matches!(next, '>' | '|' | '&')
            {
                chars.next();
                operator.push(next);
                if next == '&' {
                    while let Some(&(_, digit)) = chars.peek() {
                        if !digit.is_ascii_digit() && digit != '-' {
                            break;
                        }
                        chars.next();
                        operator.push(digit);
                    }
                }
            }
            words.push(Word {
                text: operator,
                redirect: true,
                ..Word::default()
            });
            continue;
        }
        if ch == '\\'
            && quote != Some('\'')
            && let Some(&(_, next)) = chars.peek()
            && (quote.is_none() || matches!(next, '$' | '`' | '"' | '\\' | '\n'))
        {
            chars.next();
            word.quoted_or_escaped = true;
            if next != '\n' {
                word.breaks.push(word.text.len());
                word.text.push(next);
                started = true;
            }
            continue;
        }
        if let Some(delimiter) = quote {
            if ch == delimiter {
                word.breaks.push(word.text.len());
                quote = None;
            } else {
                if ch == '$' && delimiter == '"' {
                    word.dollars.push((word.text.len(), true));
                }
                word.text.push(ch);
                word.expandable_dollar |= ch == '$' && delimiter == '"';
            }
        } else if matches!(ch, '\'' | '"') {
            quote = Some(ch);
            word.breaks.push(word.text.len());
            word.quoted_or_escaped = true;
            started = true;
        } else if matches!(ch, ' ' | '\t' | '\n' | ';' | '|' | '&' | '(' | ')') {
            if started {
                if word.quoted_or_escaped || !matches!(word.text.as_str(), "{" | "}") {
                    words.push(std::mem::take(&mut word));
                } else {
                    braces = true;
                    word = Word::default();
                }
                started = false;
            }
            if matches!(ch, ';' | '|' | '&' | '(' | ')' | '\n') {
                let doubled =
                    matches!(ch, '|' | '&') && chars.peek().map(|(_, next)| *next) == Some(ch);
                if doubled {
                    chars.next();
                }
                let after = match (ch, doubled) {
                    ('&', true) => "&&",
                    ('&', false) => "&",
                    ('|', true) => "||",
                    ('|', false) => "|",
                    (';', _) => ";",
                    ('(', _) => "(",
                    (')', _) => ")",
                    _ => "\n",
                };
                let segment_end = chars.peek().map_or(command.len(), |(index, _)| *index);
                segments.push(Segment {
                    tokens: std::mem::take(&mut words),
                    span: segment_start..index,
                    after_subshell,
                    after_expanding_heredoc,
                    before,
                    after,
                    depth,
                    braces: std::mem::take(&mut braces),
                });
                before = after;
                if ch == '(' {
                    depth += 1;
                }
                if ch == ')' {
                    depth = depth.saturating_sub(1);
                }
                after_subshell |= ch == '(';
                segment_start = segment_end;
                if ch == '\n' {
                    for (delimiter, tabs, literal) in heredocs.drain(..) {
                        while let Some((start, _)) = chars.peek().copied() {
                            let mut end = command.len();
                            for (i, c) in chars.by_ref() {
                                if c == '\n' {
                                    end = i;
                                    break;
                                }
                            }
                            let line = &command[start..end];
                            if (if tabs {
                                line.trim_start_matches('\t')
                            } else {
                                line
                            }) == delimiter
                            {
                                break;
                            }
                            after_expanding_heredoc |= !literal && assigns_in_text(line);
                        }
                    }
                    segment_start = chars.peek().map_or(command.len(), |(i, _)| *i);
                }
            }
        } else {
            if ch == '=' && !word.quoted_or_escaped && variable_name(&word.text) {
                word.assignment = true;
            }
            if ch == '$' {
                word.dollars.push((word.text.len(), false));
            }
            word.text.push(ch);
            word.expandable_dollar |= ch == '$';
            started = true;
        }
    }
    if quote.is_none() {
        if started && (word.quoted_or_escaped || !matches!(word.text.as_str(), "{" | "}")) {
            words.push(word);
        }
        segments.push(Segment {
            tokens: words,
            span: segment_start..command.len(),
            after_subshell,
            after_expanding_heredoc,
            before,
            braces,
            after: "",
            depth,
        });
    }
    segments
}

// The opening '(' is still in the iterator. Return the exclusive byte end.
fn substitution_end(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>) -> usize {
    chars.next();
    let mut depth = 1;
    let mut quote = None;
    let mut end = 0;
    while let Some((index, ch)) = chars.next() {
        end = index + ch.len_utf8();
        if ch == '\\' && quote != Some('\'') {
            if let Some((i, c)) = chars.next() {
                end = i + c.len_utf8();
            }
        } else if quote == Some(ch) {
            quote = None;
        } else if quote.is_none() && matches!(ch, '\'' | '"') {
            quote = Some(ch);
        } else if quote.is_none() && ch == '(' {
            depth += 1;
        } else if quote.is_none() && ch == ')' {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
    }
    end
}

/// Re-read discovered main and subagent files. Missing files are omitted; other
/// I/O errors propagate. Malformed/unknown records were counted by `scan` and
/// are ignored here. Calls lacking required metadata are omitted. Output order
/// is timestamp, parent, invocation, independent of discovery order.
pub fn invocations(root: &Path, scan: &ClaudeScan) -> io::Result<Vec<Invocation>> {
    let mut calls = Vec::new();
    for transcript in &scan.transcripts {
        read_calls(
            root,
            &transcript.transcript,
            &transcript.id,
            false,
            &mut calls,
        )?;
        for file in &transcript.subagent_files {
            read_calls(root, &file.transcript, &transcript.id, true, &mut calls)?;
        }
    }
    calls.sort_by(|a, b| (&a.at, &a.parent, &a.invocation).cmp(&(&b.at, &b.parent, &b.invocation)));
    Ok(calls)
}

fn read_calls(
    root: &Path,
    file: &str,
    main_id: &str,
    subagent: bool,
    calls: &mut Vec<Invocation>,
) -> io::Result<()> {
    let reader = match JsonlReader::from_path(root.join(file), file) {
        Ok(reader) => reader,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut state = CallState::default();
    for record in reader {
        let Ok((_, value)) = record? else { continue };
        state.record(&value, main_id, subagent);
    }
    calls.extend(state.result());
    Ok(())
}

/// Invocation bookkeeping shared by full reads and transcript resume.
#[derive(Default, serde::Serialize)]
pub(crate) struct CallState {
    seen: HashSet<String>,
    kept: HashSet<String>,
    calls: Vec<Invocation>,
    results: HashMap<String, Vec<String>>,
}
impl CallState {
    pub(crate) fn record(&mut self, value: &Value, main_id: &str, subagent: bool) {
        let kind = value.get("type").and_then(Value::as_str);
        let Some(blocks) = value.pointer("/message/content").and_then(Value::as_array) else {
            return;
        };
        let single_result = blocks
            .iter()
            .filter(|block| block["type"] == "tool_result")
            .count()
            == 1;
        for block in blocks {
            if kind == Some("assistant") && block["type"] == "tool_use" {
                let Some(id) = block.get("id").and_then(Value::as_str) else {
                    continue;
                };
                if !self.seen.insert(id.to_owned()) {
                    continue;
                }
                if block["name"] == "Bash"
                    && let Some(call) = parse_call(value, block, main_id, subagent)
                {
                    self.kept.insert(id.to_owned());
                    self.calls.push(call);
                } else {
                    self.results.remove(id);
                }
            } else if kind == Some("user") && block["type"] == "tool_result" {
                let Some(id) = block.get("tool_use_id").and_then(Value::as_str) else {
                    continue;
                };
                if self.seen.contains(id) && !self.kept.contains(id) {
                    continue;
                }
                let text = self.results.entry(id.to_owned()).or_default();
                collect_text(&block["content"], text);
                if let Some(stdout) = value
                    .pointer("/toolUseResult/stdout")
                    .and_then(Value::as_str)
                    .filter(|_| single_result)
                {
                    text.push(stdout.to_owned());
                }
            }
        }
    }
    pub(crate) fn result(&self) -> Vec<Invocation> {
        let mut calls = self.calls.clone();
        for call in &mut calls {
            call.result_text = self
                .results
                .get(&call.invocation)
                .map(|text| text.join("\n"));
        }
        calls
    }
}

fn parse_call(value: &Value, block: &Value, main_id: &str, subagent: bool) -> Option<Invocation> {
    let command = block.pointer("/input/command")?.as_str()?;
    let checkout = value.get("cwd")?.as_str()?;
    let launch = recognise_in(command, checkout)?;
    Some(Invocation {
        step: launch.step,
        parent: if subagent {
            value.get("sessionId")?.as_str()?
        } else {
            main_id
        }
        .to_owned(),
        invocation: block.get("id")?.as_str()?.to_owned(),
        subagent: if subagent {
            value
                .get("agentId")
                .and_then(Value::as_str)
                .map(str::to_owned)
        } else {
            None
        },
        inherited: !subagent
            && value["sessionId"]
                .as_str()
                .is_some_and(|session| session != main_id),
        form: launch.form,
        background: block
            .pointer("/input/run_in_background")
            .and_then(Value::as_bool)
            == Some(true),
        at: Timestamp::parse(value.get("timestamp")?.as_str()?).ok()?,
        checkout: value.get("cwd")?.as_str()?.to_owned(),
        command: command.to_owned(),
        resume_id: launch.resume_id,
        dir_moved: launch.dir_moved,
        launch_dir: launch.launch_dir,
        result_text: None,
    })
}

fn collect_text(content: &Value, output: &mut Vec<String>) {
    if let Some(text) = content.as_str() {
        output.push(text.to_owned());
    } else if let Some(blocks) = content.as_array() {
        for block in blocks {
            if block["type"] == "text"
                && let Some(text) = block.get("text").and_then(Value::as_str)
            {
                output.push(text.to_owned());
            }
        }
    }
}

#[cfg(test)]
mod retention_tests {
    use super::*;
    use serde_json::json;

    fn call(id: &str, name: &str, command: &str) -> Value {
        json!({"type":"assistant","cwd":"/synthetic","timestamp":"2026-12-28T20:00:00Z","message":{"content":[{"type":"tool_use","id":id,"name":name,"input":{"command":command}}]}})
    }
    fn result(id: &str, text: &str) -> Value {
        json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":id,"content":text}]}})
    }
    #[test]
    fn call_state_discards_results_for_seen_unkept_tools() {
        let mut state = CallState::default();
        state.record(&result("read", "early"), "parent", false);
        assert_eq!(state.results.len(), 1);
        state.record(&call("read", "Read", ""), "parent", false);
        assert!(state.results.is_empty());
        state.record(&result("read", "late"), "parent", false);
        state.record(&call("shell", "Bash", "echo ignored"), "parent", false);
        state.record(&result("shell", "large ignored result"), "parent", false);
        assert!(state.results.is_empty());
    }
    #[test]
    fn call_state_preserves_results_before_kept_bash_calls() {
        let mut state = CallState::default();
        state.record(&result("launch", "early"), "parent", false);
        state.record(
            &call("launch", "Bash", "codex exec 'Step 1.2: task'"),
            "parent",
            false,
        );
        state.record(&result("launch", "late"), "parent", false);
        let calls = state.result();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].result_text.as_deref(), Some("early\nlate"));
        assert_eq!(state.result()[0].result_text, calls[0].result_text);
    }
}
