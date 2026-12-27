//! Real-mode cache tests use an isolated HOME and state, never the user's folders.
use std::{
    fs,
    path::Path,
    process::{Command, Output, Stdio},
};

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()));
        } else {
            fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

fn command(root: &Path, state: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_multi-link"));
    command
        .env("HOME", root)
        .env("MULTI_LINK_HOME", state)
        .env("TZ", "UTC")
        .args(["menubar", "--json", "--now", "2026-10-29T23:15:00Z"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn success(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[test]
fn concurrent_processes_and_mutated_transcripts_preserve_uncached_output() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sessions-phase8"),
        root.path(),
    );
    let uncached = || {
        let fresh = tempfile::tempdir().unwrap();
        success(command(root.path(), fresh.path()).output().unwrap())
    };
    let expected = uncached();
    let first = command(root.path(), state.path()).spawn().unwrap();
    let second = command(root.path(), state.path()).spawn().unwrap();
    assert_eq!(success(first.wait_with_output().unwrap()), expected);
    assert_eq!(success(second.wait_with_output().unwrap()), expected);
    assert_eq!(
        success(command(root.path(), state.path()).output().unwrap()),
        expected
    );
    let directory = state.path().join("scan-cache-v1");
    // Both corruption and a future format version fall back to source parsing.
    for bad in ["corrupt".to_owned(), "old-version".to_owned()] {
        for file in fs::read_dir(&directory).unwrap() {
            let path = file.unwrap().path();
            if bad == "corrupt" {
                fs::write(path, "invalid JSON").unwrap();
            } else {
                let mut entry: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                entry["version"] = 999.into();
                fs::write(path, serde_json::to_vec(&entry).unwrap()).unwrap();
            }
        }
        assert_eq!(
            success(command(root.path(), state.path()).output().unwrap()),
            expected
        );
    }
    let project = fs::read_dir(root.path().join(".claude/projects"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let path = fs::read_dir(project)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .unwrap();
    let original = fs::read(&path).unwrap();
    use std::io::Write;
    fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(b"{}\n")
        .unwrap();
    assert_eq!(
        success(command(root.path(), state.path()).output().unwrap()),
        uncached()
    );
    fs::write(&path, b"{}\n").unwrap();
    assert_eq!(
        success(command(root.path(), state.path()).output().unwrap()),
        uncached()
    );
    let replacement = path.with_extension("replacement");
    fs::write(&replacement, &original).unwrap();
    fs::rename(replacement, &path).unwrap();
    assert_eq!(
        success(command(root.path(), state.path()).output().unwrap()),
        uncached()
    );
    fs::remove_file(&path).unwrap();
    assert_eq!(
        success(command(root.path(), state.path()).output().unwrap()),
        uncached()
    );
    // --root is a strict opt out, even when a cache already exists.
    let untouched = tempfile::tempdir().unwrap();
    success(
        command(root.path(), untouched.path())
            .arg("--root")
            .arg(root.path())
            .output()
            .unwrap(),
    );
    assert_eq!(fs::read_dir(untouched.path()).unwrap().count(), 0);
}
