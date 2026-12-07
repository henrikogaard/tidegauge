//! Recently removed log and one-click Put Back for items Tidegauge moved to
//! the Trash. Stored locally under `cleanup-history.json` with an flock lock.
//! Git worktree removals and tool commands are recorded honestly as non-Trash
//! actions so the user always sees what happened.

use crate::locale::text as l;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::{Component, Path, PathBuf};

const MAX_RECORDS: usize = 200;
const KEEP_SECS: i64 = 90 * 86_400;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovedPath {
    pub original: PathBuf,
    pub trashed: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Trashed,
    GitWorktree,
    Tool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub title: String,
    pub category: String,
    pub bytes: u64,
    pub removed_at: i64,
    pub kind: RecordKind,
    #[serde(default)]
    pub paths: Vec<RemovedPath>,
    /// Original on-disk paths for all removal kinds (including tool-cleared
    /// caches and git worktrees), used to detect when a cache reappears.
    #[serde(default)]
    pub original_paths: Vec<PathBuf>,
    #[serde(default)]
    pub restored: bool,
    /// Backup id / folder if local config files (e.g. `.env`) were backed up
    /// before removing a worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub backup_files: Vec<PathBuf>,
}

impl Record {
    /// Whether this record can still be restored from the Trash right now.
    pub fn can_put_back(&self) -> bool {
        self.kind == RecordKind::Trashed
            && !self.restored
            && !self.paths.is_empty()
            && self.paths.iter().all(|p| !p.trashed.as_os_str().is_empty() && p.trashed.exists())
    }

    /// The original on-disk paths recorded for this removal.
    pub fn tracked_paths(&self) -> Vec<&Path> {
        if !self.original_paths.is_empty() {
            self.original_paths.iter().map(PathBuf::as_path).collect()
        } else {
            self.paths.iter().map(|p| p.original.as_path()).collect()
        }
    }
}

/// Check which non-restored records have reappeared on disk (for example a
/// cache or build folder that refilled after being cleared) and measure their
/// current on-disk size. Runs off the UI thread.
///
/// Only the newest non-restored record for a given path is reported, so older
/// history entries for the same cache are not all tagged repeatedly.
pub fn check_reappeared(records: &[Record]) -> HashMap<String, u64> {
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let mut out = HashMap::new();
    for rec in records {
        let paths = rec.tracked_paths();
        if paths.is_empty() {
            continue;
        }
        // Mark paths as seen even on restored records so putting back a newer
        // removal never falsely tags an older record for the same path as "Came back".
        if rec.restored {
            for p in paths {
                seen_paths.insert(p.to_path_buf());
            }
            continue;
        }
        let mut current = 0u64;
        let mut any_reappeared = false;
        for p in paths {
            if !seen_paths.insert(p.to_path_buf()) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(p) else { continue };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if let Some(b) = super::bulk::folder_bytes_until(p, None) {
                    if b > 0 {
                        any_reappeared = true;
                        current = current.saturating_add(b);
                    }
                }
            } else if meta.is_file() {
                if let Some(b) = super::bulk::file_private_bytes(p) {
                    if b > 0 {
                        any_reappeared = true;
                        current = current.saturating_add(b);
                    }
                }
            }
        }
        if any_reappeared {
            out.insert(rec.id.clone(), current);
        }
    }
    out
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Store {
    records: Vec<Record>,
}

fn store_path() -> PathBuf {
    let dir = directories::ProjectDirs::from("no", "ogard", "tidegauge")
        .map(|p| p.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/tidegauge-{}", unsafe { libc::getuid() })));
    let _ = std::fs::create_dir_all(&dir);
    dir.join("cleanup-history.json")
}

fn flock_retry(fd: i32, op: i32) {
    loop {
        if unsafe { libc::flock(fd, op) } == 0 {
            return;
        }
        if std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
            return;
        }
    }
}

fn with_lock<T>(path: &Path, f: impl FnOnce(&mut Store) -> T) -> T {
    let lock_path = path.with_extension("json.lock");
    let lock_file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock_path).ok();
    if let Some(ref file) = lock_file {
        flock_retry(file.as_raw_fd(), libc::LOCK_EX);
    }
    let mut store: Store = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let result = f(&mut store);
    let now = super::now();
    store.records.retain(|r| now - r.removed_at <= KEEP_SECS);
    if store.records.len() > MAX_RECORDS {
        store.records.truncate(MAX_RECORDS);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(&store) {
        let tmp = path.with_extension("json.tmp");
        if let Ok(mut f) = std::fs::File::create(&tmp) {
            if f.write_all(&bytes).is_ok() && f.sync_all().is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }
    if let Some(ref file) = lock_file {
        flock_retry(file.as_raw_fd(), libc::LOCK_UN);
    }
    result
}

/// Record one removed item at the front (newest first).
pub fn append(record: Record) {
    append_in(&store_path(), record);
}

pub fn append_in(path: &Path, record: Record) {
    with_lock(path, |store| {
        store.records.insert(0, record);
    });
}

/// Load saved records, newest first.
pub fn load() -> Vec<Record> {
    load_in(&store_path())
}

pub fn load_in(path: &Path) -> Vec<Record> {
    let store: Store = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    store.records
}

fn has_traversal(p: &Path) -> bool {
    !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

/// Restore one trashed record back to its original location(s).
/// Refuses to overwrite an existing destination or touch anything outside
/// the user's Trash folder.
pub fn put_back(id: &str) -> Result<String, String> {
    let home = super::gate::home().ok_or_else(|| l("Your home folder could not be resolved.", "Hjemmemappen kunne ikke finnes.").to_string())?;
    let trash_root = home.join(".Trash");
    put_back_in(&store_path(), id, &trash_root)
}

/// Whether `canon` resides strictly inside either the user's `~/.Trash` or a
/// mounted volume's per-user Trash (`/Volumes/<vol>/.Trashes/<uid>/...`).
pub fn is_in_allowed_trash(canon: &Path, trash_canon: &Path, uid: u32) -> bool {
    if canon.starts_with(trash_canon) && canon != trash_canon {
        return true;
    }
    use std::os::unix::fs::MetadataExt;
    let uid_str = uid.to_string();
    let mut comps = canon.components();
    let is_vol_trash = matches!(comps.next(), Some(Component::RootDir))
        && comps.next().is_some_and(|c| c.as_os_str() == "Volumes")
        && comps.next().is_some()
        && comps.next().is_some_and(|c| c.as_os_str() == ".Trashes")
        && comps.next().is_some_and(|c| c.as_os_str() == uid_str.as_str())
        && comps.next().is_some();
    if !is_vol_trash {
        return false;
    }
    let vol_name = canon.components().nth(2).map(|c| c.as_os_str());
    let Some(vol_name) = vol_name else { return false };
    let vol_trash = PathBuf::from("/Volumes").join(vol_name).join(".Trashes").join(&uid_str);
    std::fs::symlink_metadata(&vol_trash).is_ok_and(|m| m.is_dir() && m.uid() == uid)
}

pub fn put_back_in(path: &Path, id: &str, trash_root: &Path) -> Result<String, String> {
    let refuse = |en: &'static str, nb: &'static str| Err(l(en, nb).to_string());
    let trash_canon = std::fs::canonicalize(trash_root).unwrap_or_else(|_| trash_root.to_path_buf());
    let uid = unsafe { libc::getuid() };
    with_lock(path, |store| {
        let Some(rec) = store.records.iter_mut().find(|r| r.id == id) else {
            return refuse("That item is no longer in the list.", "Det elementet er ikke lenger i listen.");
        };
        if rec.kind != RecordKind::Trashed {
            return refuse("This removal did not use the Trash and can't be put back.", "Denne fjerningen brukte ikke papirkurven og kan ikke legges tilbake.");
        }
        if rec.restored {
            return refuse("Already put back.", "Allerede lagt tilbake.");
        }
        if rec.paths.is_empty() {
            return refuse("No Trash location was recorded for this item.", "Ingen plassering i papirkurven ble lagret for dette elementet.");
        }
        // Validate every path before moving any of them.
        for p in &rec.paths {
            if has_traversal(&p.trashed) || has_traversal(&p.original) {
                return refuse("Not a plain path.", "Ikke en vanlig sti.");
            }
            let Ok(meta) = std::fs::symlink_metadata(&p.trashed) else {
                return refuse("It is no longer in the Trash.", "Det er ikke lenger i papirkurven.");
            };
            if meta.file_type().is_symlink() {
                return refuse("It is a link, so it was left alone.", "Det er en lenke, så den ble latt være.");
            }
            let Ok(canon) = std::fs::canonicalize(&p.trashed) else {
                return refuse("It is no longer in the Trash.", "Det er ikke lenger i papirkurven.");
            };
            if !is_in_allowed_trash(&canon, &trash_canon, uid) {
                return refuse("The item is outside the Trash.", "Elementet ligger utenfor papirkurven.");
            }
            if std::fs::symlink_metadata(&p.original).is_ok() {
                return refuse("Something already exists at the original location.", "Noe finnes allerede på den opprinnelige plasseringen.");
            }
        }
        // Move each path back, rolling back on a partial failure.
        let mut moved: Vec<&RemovedPath> = Vec::new();
        for p in &rec.paths {
            if let Some(parent) = p.original.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(err) = std::fs::rename(&p.trashed, &p.original) {
                for done in moved.into_iter().rev() {
                    let _ = std::fs::rename(&done.original, &done.trashed);
                }
                return Err(format!("{} ({err})", l("Could not put it back.", "Kunne ikke legge det tilbake.")));
            }
            super::fsevents::invalidate(&p.original);
            moved.push(p);
        }
        rec.restored = true;
        Ok(format!("{} {}", l("Put back", "La tilbake"), rec.title))
    })
}

/// Generate a unique record id for one removal.
pub fn new_id(prefix: &str) -> String {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{prefix}-{}-{}-{n}", super::now(), std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::test_support::temp;

    #[test]
    fn put_back_restores_trashed_item_and_refuses_overwrite() {
        let dir = temp("history");
        let trash = dir.join(".Trash");
        let orig_dir = dir.join("orig");
        std::fs::create_dir_all(&trash).unwrap();
        std::fs::create_dir_all(&orig_dir).unwrap();
        let trashed = trash.join("cache-folder");
        std::fs::create_dir_all(&trashed).unwrap();
        std::fs::write(trashed.join("data.bin"), b"ok").unwrap();
        let original = orig_dir.join("cache-folder");
        let store = dir.join("cleanup-history.json");

        let rec = Record {
            id: "r1".into(),
            title: "Test cache".into(),
            category: "Package caches".into(),
            bytes: 1024,
            removed_at: crate::cleanup::now(),
            kind: RecordKind::Trashed,
            paths: vec![RemovedPath { original: original.clone(), trashed: trashed.clone() }],
            original_paths: vec![original.clone()],
            restored: false,
            backup_id: None,
            backup_dir: None,
            backup_files: vec![],
        };
        append_in(&store, rec);
        assert_eq!(load_in(&store).len(), 1);
        assert!(load_in(&store)[0].can_put_back());

        // An existing file at the destination blocks Put Back safely.
        std::fs::write(&original, b"keep").unwrap();
        assert!(put_back_in(&store, "r1", &trash).is_err());
        assert!(trashed.exists());
        std::fs::remove_file(&original).unwrap();

        // Removing the conflict lets Put Back succeed.
        let msg = put_back_in(&store, "r1", &trash).unwrap();
        assert!(msg.contains("Test cache"));
        assert!(original.join("data.bin").exists());
        assert!(!trashed.exists());
        assert!(load_in(&store)[0].restored);
        assert!(put_back_in(&store, "r1", &trash).is_err(), "cannot put back twice");
    }

    #[test]
    fn non_trash_and_outside_trash_records_are_refused() {
        let dir = temp("history2");
        let trash = dir.join(".Trash");
        std::fs::create_dir_all(&trash).unwrap();
        let outside = dir.join("not-in-trash");
        std::fs::write(&outside, b"x").unwrap();
        let store = dir.join("cleanup-history.json");

        append_in(&store, Record {
            id: "git1".into(),
            title: "wt".into(),
            category: "Agent worktrees".into(),
            bytes: 10,
            removed_at: crate::cleanup::now(),
            kind: RecordKind::GitWorktree,
            paths: vec![],
            original_paths: vec![],
            restored: false,
            backup_id: None,
            backup_dir: None,
            backup_files: vec![],
        });
        assert!(put_back_in(&store, "git1", &trash).is_err());

        append_in(&store, Record {
            id: "escape".into(),
            title: "escape".into(),
            category: "Logs".into(),
            bytes: 10,
            removed_at: crate::cleanup::now(),
            kind: RecordKind::Trashed,
            paths: vec![RemovedPath { original: dir.join("dst"), trashed: outside }],
            original_paths: vec![],
            restored: false,
            backup_id: None,
            backup_dir: None,
            backup_files: vec![],
        });
        assert!(put_back_in(&store, "escape", &trash).is_err());
    }

    #[test]
    fn detects_reappeared_caches_only_on_newest_record() {
        let dir = temp("reappear");
        let cache = dir.join("npm-cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("pkg.tgz"), vec![1u8; 8192]).unwrap();
        let now = crate::cleanup::now();
        let records = vec![
            Record {
                id: "new".into(),
                title: "npm cache".into(),
                category: "Package caches".into(),
                bytes: 16_384,
                removed_at: now - 60,
                kind: RecordKind::Trashed,
                paths: vec![],
                original_paths: vec![cache.clone()],
                restored: false,
                backup_id: None,
                backup_dir: None,
                backup_files: vec![],
            },
            Record {
                id: "old".into(),
                title: "npm cache".into(),
                category: "Package caches".into(),
                bytes: 16_384,
                removed_at: now - 3600,
                kind: RecordKind::Trashed,
                paths: vec![],
                original_paths: vec![cache],
                restored: false,
                backup_id: None,
                backup_dir: None,
                backup_files: vec![],
            },
        ];
        let re = check_reappeared(&records);
        assert!(re.get("new").is_some_and(|&b| b >= 8192), "{re:?}");
        assert!(!re.contains_key("old"), "older record for same path is not tagged twice");

        // When the newer record was Put Back (`restored: true`), the older record
        // must NOT be falsely tagged as "Came back".
        let mut records_restored = records;
        records_restored[0].restored = true;
        let re2 = check_reappeared(&records_restored);
        assert!(re2.is_empty(), "restored newer record suppresses reappeared tag on older record: {re2:?}");
    }
}
