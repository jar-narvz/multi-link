//! Disposable parsed-file shards. Never a source of discovery or report state.
use super::{AppRecordRead, Cache, ParsedFile, Rollout, Skipped, Stamp};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    fs::{self, OpenOptions},
    hash::{Hash, Hasher},
    io::{self, BufReader, BufWriter, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime},
};

// Bump VERSION for parser changes within one release; package versions isolate releases.
// 3: interrupted Codex turns (Step 29.11g).
// 4: background commands, inherited hand-offs, echoes after a question (Step 29.11k).
const VERSION: u32 = 4;
const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");
const SAVE_PERIOD: Duration = Duration::from_secs(60);
const TEMP_MAX_AGE: Duration = Duration::from_secs(3600);
static NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Deserialize)]
struct Entry<T> {
    version: u32,
    package_version: String,
    root: PathBuf,
    path: PathBuf,
    stamp: Stamp,
    value: T,
}

pub(super) struct DiskCache {
    root: PathBuf,
    state: PathBuf,
    directory: Option<PathBuf>,
    saved: HashMap<PathBuf, Stamp>,
    last_save: Option<Instant>,
}

fn protected(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str() == ".claude" || part.as_os_str() == ".codex")
}

// Check both spelling and resolved ancestors, including a non-existent suffix.
fn safe(path: &Path, root: &Path) -> bool {
    if !path.is_absolute() || protected(path) {
        return false;
    }
    let mut parent = path;
    loop {
        if let Ok(resolved) = parent.canonicalize() {
            return !protected(&resolved)
                && [".claude", ".codex"].iter().all(|name| {
                    root.join(name)
                        .canonicalize()
                        .map_or(true, |agent| !resolved.starts_with(agent))
                });
        }
        let Some(next) = parent.parent() else {
            return false;
        };
        parent = next;
    }
}

impl DiskCache {
    pub(super) fn new(root: &Path, state: &Path) -> Self {
        Self {
            root: root.to_owned(),
            state: state.to_owned(),
            directory: safe(state, root).then(|| state.join("scan-cache-v1")),
            saved: HashMap::new(),
            last_save: None,
        }
    }

    pub(super) fn matches(&self, state: &Path) -> bool {
        self.state == state
    }

    fn name(&self, path: &Path, stamp: &Stamp, kind: &str) -> String {
        let mut hash = DefaultHasher::new();
        (
            VERSION,
            PACKAGE_VERSION,
            &self.root,
            path,
            stamp.len,
            stamp.modified,
            stamp.inode,
            kind,
        )
            .hash(&mut hash);
        format!("{:016x}.json", hash.finish())
    }

    pub(super) fn load<T: DeserializeOwned>(
        &mut self,
        path: &Path,
        stamp: &Stamp,
        kind: &str,
    ) -> Option<T> {
        let directory = self.directory.as_ref()?;
        if fs::symlink_metadata(directory)
            .ok()?
            .file_type()
            .is_symlink()
        {
            return None;
        }
        let entry: Entry<T> = serde_json::from_reader(BufReader::new(
            fs::File::open(directory.join(self.name(path, stamp, kind))).ok()?,
        ))
        .ok()?;
        if entry.version != VERSION
            || entry.package_version != PACKAGE_VERSION
            || entry.root != self.root
            || entry.path != path
            || entry.stamp != *stamp
        {
            return None;
        }
        self.saved.insert(path.to_owned(), stamp.clone());
        Some(entry.value)
    }

    fn write<T: Serialize>(
        &mut self,
        path: &Path,
        stamp: &Stamp,
        value: &T,
        kind: &str,
    ) -> io::Result<()> {
        if self.saved.get(path) == Some(stamp) {
            return Ok(());
        }
        let directory = self.directory.as_ref().unwrap();
        let target = directory.join(self.name(path, stamp, kind));
        let temporary = directory.join(format!(
            ".{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temporary)?;
            let mut writer = BufWriter::new(file);
            serde_json::to_writer(
                &mut writer,
                &Entry {
                    version: VERSION,
                    package_version: PACKAGE_VERSION.to_owned(),
                    root: self.root.clone(),
                    path: path.to_owned(),
                    stamp: stamp.clone(),
                    value,
                },
            )?;
            writer.flush()?;
            fs::rename(&temporary, target)
        })();
        let _ = fs::remove_file(&temporary);
        if result.is_ok() {
            self.saved.insert(path.to_owned(), stamp.clone());
        }
        result
    }

    pub(super) fn save(
        &mut self,
        claude: &Cache<ParsedFile>,
        codex: &Cache<(Option<Rollout>, Vec<Skipped>)>,
        apps: &Cache<AppRecordRead>,
    ) {
        self.save_at(claude, codex, apps, Instant::now());
    }

    fn save_at(
        &mut self,
        claude: &Cache<ParsedFile>,
        codex: &Cache<(Option<Rollout>, Vec<Skipped>)>,
        apps: &Cache<AppRecordRead>,
        now: Instant,
    ) {
        if self
            .last_save
            .is_some_and(|last| now.duration_since(last) < SAVE_PERIOD)
        {
            return;
        }
        let Some(directory) = self.directory.clone() else {
            return;
        };
        if !safe(&directory, &self.root) {
            return;
        }
        let result = (|| -> io::Result<()> {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&directory)?;
            if fs::symlink_metadata(&directory)?.file_type().is_symlink() {
                return Ok(());
            }
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
            let mut live = HashSet::new();
            for (path, (stamp, value)) in &claude.0 {
                live.insert(self.name(path, stamp, "claude"));
                self.write(path, stamp, value, "claude")?;
            }
            for (path, (stamp, value)) in &codex.0 {
                live.insert(self.name(path, stamp, "codex"));
                self.write(path, stamp, value, "codex")?;
            }
            for (path, (stamp, value)) in &apps.0 {
                live.insert(self.name(path, stamp, "app"));
                self.write(path, stamp, value, "app")?;
            }
            // Give other writers an hour to finish before removing abandoned temps.
            // A stale concurrent writer can evict a shard; that is only a cache miss.
            let wall_now = SystemTime::now();
            for entry in fs::read_dir(&directory)? {
                let entry = entry?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                let abandoned_temp = name.ends_with(".tmp")
                    && entry
                        .metadata()
                        .and_then(|metadata| metadata.modified())
                        .ok()
                        .and_then(|modified| wall_now.duration_since(modified).ok())
                        .is_some_and(|age| age > TEMP_MAX_AGE);
                if (name.ends_with(".json") && !live.contains(name)) || abandoned_temp {
                    let _ = fs::remove_file(entry.path());
                }
            }
            Ok(())
        })();
        // Fail soft, and avoid retrying a failed write on every tick.
        let _ = result;
        self.last_save = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn shards_without_codex_abort_evidence_are_a_cache_miss() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let path = root.path().join("rollout.jsonl");
        fs::write(&path, "{}\n").unwrap();
        let stamp = Stamp::read(&path).unwrap();
        let mut disk = DiskCache::new(root.path(), state.path());
        let directory = disk.directory.as_ref().unwrap().clone();
        fs::create_dir(&directory).unwrap();
        disk.write(&path, &stamp, &42_u32, "codex").unwrap();
        let target = directory.join(disk.name(&path, &stamp, "codex"));
        let mut entry: serde_json::Value =
            serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
        entry["version"] = 2.into();
        fs::write(&target, serde_json::to_vec(&entry).unwrap()).unwrap();
        let mut fresh = DiskCache::new(root.path(), state.path());
        assert_eq!(fresh.load::<u32>(&path, &stamp, "codex"), None);
    }

    #[test]
    fn another_package_version_is_a_cache_miss() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let path = root.path().join("source.jsonl");
        fs::write(&path, "{}\n").unwrap();
        let stamp = Stamp::read(&path).unwrap();
        let mut disk = DiskCache::new(root.path(), state.path());
        let directory = disk.directory.as_ref().unwrap().clone();
        fs::create_dir(&directory).unwrap();
        disk.write(&path, &stamp, &42_u32, "test").unwrap();
        let target = directory.join(disk.name(&path, &stamp, "test"));
        let mut entry: serde_json::Value =
            serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
        assert_eq!(entry["package_version"], env!("CARGO_PKG_VERSION"));
        entry["package_version"] = "another-release".into();
        fs::write(&target, serde_json::to_vec(&entry).unwrap()).unwrap();
        let mut fresh = DiskCache::new(root.path(), state.path());
        assert_eq!(fresh.load::<u32>(&path, &stamp, "test"), None);
        entry["package_version"] = env!("CARGO_PKG_VERSION").into();
        fs::write(&target, serde_json::to_vec(&entry).unwrap()).unwrap();
        assert_eq!(fresh.load::<u32>(&path, &stamp, "test"), Some(42));
    }

    #[test]
    fn a_cache_from_before_the_subagent_records_is_a_miss() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let path = root.path().join("source.jsonl");
        fs::write(&path, "{}\n").unwrap();
        let value = multi_link_claude::parse_file(root.path(), &path, false).unwrap();
        let stamp = Stamp::read(&path).unwrap();
        let mut disk = DiskCache::new(root.path(), state.path());
        let directory = disk.directory.as_ref().unwrap().clone();
        fs::create_dir(&directory).unwrap();
        disk.write(&path, &stamp, &value, "claude").unwrap();
        let target = directory.join(disk.name(&path, &stamp, "claude"));
        let current: serde_json::Value =
            serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
        let load = || {
            DiskCache::new(root.path(), state.path())
                .load::<ParsedFile>(&path, &stamp, "claude")
                .is_some()
        };
        assert!(load());
        // 1.22 wrote version 1: neither its number nor its shape is accepted.
        let mut old = current.clone();
        old["version"] = 1.into();
        fs::write(&target, serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(!load());
        let mut old = current;
        old["value"]["transcript"]
            .as_object_mut()
            .unwrap()
            .remove("finished_subagents")
            .unwrap();
        fs::write(&target, serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(!load());
    }

    #[test]
    fn save_removes_only_temporary_files_older_than_one_hour() {
        use std::fs::FileTimes;

        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let mut disk = DiskCache::new(root.path(), state.path());
        let directory = disk.directory.as_ref().unwrap();
        fs::create_dir(directory).unwrap();
        let old = directory.join(".crashed.tmp");
        let recent = directory.join(".active.tmp");
        let future = directory.join(".future.tmp");
        let unrelated = directory.join("keep.txt");
        let now = SystemTime::now();
        for (path, modified) in [
            (&old, now - Duration::from_secs(3601)),
            (&recent, now - Duration::from_secs(1800)),
            (&future, now + Duration::from_secs(3600)),
            (&unrelated, now - Duration::from_secs(7200)),
        ] {
            fs::write(path, "parsed text").unwrap();
            fs::File::open(path)
                .unwrap()
                .set_times(FileTimes::new().set_modified(modified))
                .unwrap();
        }
        disk.save(&Cache::default(), &Cache::default(), &Cache::default());
        assert!(!old.exists(), "crashed temporary file should be pruned");
        assert_eq!(fs::read_to_string(recent).unwrap(), "parsed text");
        assert_eq!(fs::read_to_string(future).unwrap(), "parsed text");
        assert_eq!(fs::read_to_string(unrelated).unwrap(), "parsed text");
    }

    #[test]
    fn saves_only_changed_shards_at_most_once_per_minute_and_prunes_deleted_files() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let path = root.path().join("old.jsonl");
        fs::write(&path, "{}\n").unwrap();
        let value = multi_link_claude::parse_file(root.path(), &path, false).unwrap();
        let stamp = Stamp::read(&path).unwrap();
        let mut claude = Cache::default();
        claude
            .0
            .insert(path.clone(), (stamp.clone(), value.clone()));
        let stable = root.path().join("stable.jsonl");
        fs::write(&stable, "{}\n").unwrap();
        let stable_stamp = Stamp::read(&stable).unwrap();
        claude
            .0
            .insert(stable.clone(), (stable_stamp.clone(), value.clone()));
        let mut disk = DiskCache::new(root.path(), state.path());
        let start = Instant::now();
        disk.save_at(&claude, &Cache::default(), &Cache::default(), start);
        let directory = state.path().join("scan-cache-v1");
        let old = directory.join(disk.name(&path, &stamp, "claude"));
        let old_meta = fs::metadata(&old).unwrap();
        let stable_file = directory.join(disk.name(&stable, &stable_stamp, "claude"));
        let stable_meta = fs::metadata(&stable_file).unwrap();
        assert_eq!(old_meta.permissions().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
        for tick in 1..20 {
            let mut growing = stamp.clone();
            growing.len += tick;
            claude.0.insert(path.clone(), (growing, value.clone()));
            disk.save_at(
                &claude,
                &Cache::default(),
                &Cache::default(),
                start + Duration::from_secs(tick * 3),
            );
            assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
            assert_eq!(
                fs::metadata(&old).unwrap().modified().unwrap(),
                old_meta.modified().unwrap()
            );
        }
        disk.save_at(
            &claude,
            &Cache::default(),
            &Cache::default(),
            start + SAVE_PERIOD,
        );
        assert!(!old.exists());
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
        use std::os::unix::fs::MetadataExt;
        assert_eq!(fs::metadata(&stable_file).unwrap().ino(), stable_meta.ino());
        assert_eq!(
            fs::metadata(&stable_file).unwrap().modified().unwrap(),
            stable_meta.modified().unwrap()
        );
        // A successful next save drops entries no longer in discovery.
        claude.0.clear();
        disk.save_at(
            &claude,
            &Cache::default(),
            &Cache::default(),
            start + SAVE_PERIOD * 2,
        );
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
    }

    #[test]
    fn relocated_agent_directory_is_protected_by_its_resolved_identity() {
        let root = tempfile::tempdir().unwrap();
        let relocated = tempfile::tempdir().unwrap();
        symlink(relocated.path(), root.path().join(".claude")).unwrap();
        let disk = DiskCache::new(root.path(), &relocated.path().join("cache"));
        assert!(
            disk.directory.is_none(),
            "a relocated agent folder remains read-only"
        );
    }

    #[test]
    fn protected_state_paths_and_symlink_aliases_never_create_cache() {
        let root = tempfile::tempdir().unwrap();
        for name in [".claude", ".codex"] {
            let protected = root.path().join(name);
            fs::create_dir(&protected).unwrap();
            let alias = root.path().join(format!("alias-{}", &name[1..]));
            symlink(&protected, &alias).unwrap();
            for state in [protected.clone(), protected.join("new"), alias.join("new")] {
                let disk = DiskCache::new(root.path(), &state);
                assert!(disk.directory.is_none());
            }
            assert_eq!(fs::read_dir(&protected).unwrap().count(), 0);
        }
    }
}
