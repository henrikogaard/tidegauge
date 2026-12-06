//! Safe backups of small ignored local files (`.env`, `Local.xcconfig`, etc.)
//! copied aside before a merged worktree is removed.
//!
//! Each backup lives in `<config_dir>/backups/YYYY-MM-DD/<HHMMSS>-<label>/`
//! and is logged to `index.jsonl` so the user can inspect or restore it later.
//! If copying any file fails, the backup fails closed and worktree removal is
//! aborted.

use crate::locale::text as l;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::{Component, Path, PathBuf};

/// Largest single ignored config file eligible for automatic backup (1 MiB).
pub const MAX_FILE_BYTES: u64 = 1_024 * 1_024;
/// Maximum total backup bytes per worktree (10 MiB).
pub const MAX_TOTAL_BYTES: u64 = 10 * 1_024 * 1_024;
/// Maximum number of individual files automatically backed up per worktree.
pub const MAX_FILES: usize = 30;

/// Extensions that hold mutable local data/databases or large binaries rather
/// than small config files — these keep a worktree in Review instead of being
/// silently backed up.
const NON_CONFIG_EXTS: &[&str] = &[
    "db", "sqlite", "sqlite3", "wal", "shm", "ldb", "rdb", "dump", "bak", "parquet", "tar", "gz",
    "tgz", "zip", "7z", "rar", "dmg", "pkg", "iso", "img", "bin", "dylib", "so", "a", "o", "gguf",
    "safetensors", "onnx", "pt", "ckpt", "mp4", "mov", "mkv", "wav", "mp3", "pdf", "psd",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub id: String,
    pub at: i64,
    pub label: String,
    pub source: PathBuf,
    pub backup_dir: PathBuf,
    pub files: Vec<PathBuf>,
    pub bytes: u64,
}

pub fn base_dir() -> PathBuf {
    let dir = directories::ProjectDirs::from("no", "ogard", "tidegauge")
        .map(|p| p.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("/tmp/tidegauge"));
    dir.join("backups")
}

fn has_unsafe_rel(p: &Path) -> bool {
    p.is_absolute()
        || p.as_os_str().is_empty()
        || p.components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir | Component::RootDir | Component::Prefix(_)))
}

/// Whether `rel` inside `checkout` is a small, regular, non-symlink config file
/// safe to back up automatically before removing a merged worktree.
pub fn is_auto_backup_file(checkout: &Path, rel: &Path) -> Option<u64> {
    if has_unsafe_rel(rel) {
        return None;
    }
    if let Some(ext) = rel.extension().and_then(|e| e.to_str()) {
        if NON_CONFIG_EXTS.contains(&ext.to_ascii_lowercase().as_str()) {
            return None;
        }
    }
    let full = checkout.join(rel);
    let meta = std::fs::symlink_metadata(&full).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return None;
    }
    let len = meta.len();
    (len <= MAX_FILE_BYTES).then_some(len)
}

/// Split non-disposable ignored entries into `(auto_backup_files, blocking_entries)`.
/// If the total file count or size exceeds the safety caps, everything stays
/// blocking so the worktree remains in Review.
pub fn partition_ignored(checkout: &Path, ignored_kept: &[String]) -> (Vec<PathBuf>, Vec<String>) {
    let mut backup = Vec::new();
    let mut blocking = Vec::new();
    let mut total = 0u64;
    for raw in ignored_kept {
        if raw.ends_with('/') {
            blocking.push(raw.clone());
            continue;
        }
        let rel = PathBuf::from(raw);
        if let Some(len) = is_auto_backup_file(checkout, &rel) {
            total = total.saturating_add(len);
            backup.push(rel);
        } else {
            blocking.push(raw.clone());
        }
    }
    if backup.len() > MAX_FILES || total > MAX_TOTAL_BYTES {
        blocking.extend(backup.into_iter().map(|p| p.display().to_string()));
        return (Vec::new(), blocking);
    }
    (backup, blocking)
}

fn sanitize_label(label: &str) -> String {
    let s: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' })
        .take(64)
        .collect();
    let s = s.trim_matches('-');
    if s.is_empty() { "worktree".into() } else { s.into() }
}

fn format_date_time(unix: i64) -> (String, String) {
    // Civil date from Unix timestamp (Howard Hinnant's algorithm, UTC).
    let secs = unix.max(0);
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (format!("{y:04}-{m:02}-{d:02}"), format!("{hh:02}{mm:02}{ss:02}"))
}

fn new_folder(root: &Path, label: &str, at: i64) -> std::io::Result<PathBuf> {
    let (date, time) = format_date_time(at);
    let safe = sanitize_label(label);
    let parent = root.join(date);
    std::fs::create_dir_all(&parent)?;
    let base = format!("{time}-{safe}");
    for n in 1u32..100 {
        let p = if n == 1 { parent.join(&base) } else { parent.join(format!("{base}-{n}")) };
        match std::fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "backup folder collision"))
}

/// Copy `rel_paths` from `checkout` into a dated backup directory under `root`
/// and log it. Fails closed (cleans up the partial folder and returns `Err`) if
/// any file cannot be validated or copied identically.
pub fn save_files_in(root: &Path, checkout: &Path, rel_paths: &[PathBuf], label: &str) -> Result<Backup, String> {
    if rel_paths.is_empty() {
        return Err(l("Nothing to back up.", "Ingenting å ta sikkerhetskopi av.").into());
    }
    let at = super::now();
    let dest_root = new_folder(root, label, at).map_err(|e| format!("{} ({e})", l("Could not create backup folder.", "Kunne ikke opprette sikkerhetskopimappe.")))?;
    let mut total = 0u64;
    let mut copied = Vec::new();
    for rel in rel_paths {
        let Some(expected_len) = is_auto_backup_file(checkout, rel) else {
            let _ = std::fs::remove_dir_all(&dest_root);
            return Err(format!(
                "{} {}",
                l("Could not back up local file:", "Kunne ikke sikkerhetskopiere lokal fil:"),
                rel.display()
            ));
        };
        let src = checkout.join(rel);
        let dst = dest_root.join(rel);
        if let Some(parent) = dst.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                let _ = std::fs::remove_dir_all(&dest_root);
                return Err(format!("{} ({e})", l("Could not back up local files.", "Kunne ikke sikkerhetskopiere lokale filer.")));
            }
        }
        match std::fs::copy(&src, &dst) {
            Ok(written) if written == expected_len => {
                total = total.saturating_add(written);
                copied.push(rel.clone());
            }
            Ok(_) | Err(_) => {
                let _ = std::fs::remove_dir_all(&dest_root);
                return Err(format!(
                    "{} {}",
                    l("Could not back up local file:", "Kunne ikke sikkerhetskopiere lokal fil:"),
                    rel.display()
                ));
            }
        }
    }
    let backup = Backup {
        id: super::history::new_id("bk"),
        at,
        label: label.to_string(),
        source: checkout.to_path_buf(),
        backup_dir: dest_root,
        files: copied,
        bytes: total,
    };
    if let Err(e) = append_index(root, &backup) {
        let _ = std::fs::remove_dir_all(&backup.backup_dir);
        return Err(e);
    }
    Ok(backup)
}

fn append_index(root: &Path, backup: &Backup) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let index = root.join("index.jsonl");
    let lock_path = root.join("index.jsonl.lock");
    let lock_file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock_path).ok();
    if let Some(ref f) = lock_file {
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) };
    }
    let res = (|| {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&index).map_err(|e| e.to_string())?;
        let mut line = serde_json::to_vec(backup).map_err(|e| e.to_string())?;
        line.push(b'\n');
        f.write_all(&line).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Some(ref f) = lock_file {
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) };
    }
    res
}

/// Load recorded backups, newest first, keeping only those still present on disk.
pub fn load() -> Vec<Backup> {
    load_in(&base_dir())
}

pub fn load_in(root: &Path) -> Vec<Backup> {
    let Ok(text) = std::fs::read_to_string(root.join("index.jsonl")) else {
        return Vec::new();
    };
    let mut out: Vec<Backup> = text
        .lines()
        .filter_map(|line| serde_json::from_str::<Backup>(line).ok())
        .filter(|b| b.backup_dir.is_dir())
        .collect();
    out.reverse();
    out
}

/// Restore a backup's files into `dest_dir`, refusing to overwrite existing files.
pub fn restore(id: &str, dest_dir: &Path) -> Result<usize, String> {
    restore_in(&base_dir(), id, dest_dir)
}

pub fn restore_in(root: &Path, id: &str, dest_dir: &Path) -> Result<usize, String> {
    let backups = load_in(root);
    let Some(bk) = backups.into_iter().find(|b| b.id == id) else {
        return Err(l("That backup is no longer available.", "Den sikkerhetskopien er ikke lenger tilgjengelig.").into());
    };
    for rel in &bk.files {
        if has_unsafe_rel(rel) {
            return Err(l("Not a plain path.", "Ikke en vanlig sti.").into());
        }
        let src = bk.backup_dir.join(rel);
        let dst = dest_dir.join(rel);
        if !src.is_file() {
            return Err(l("A backed-up file is missing.", "En sikkerhetskopiert fil mangler.").into());
        }
        if std::fs::symlink_metadata(&dst).is_ok() {
            return Err(l("Something already exists at the original location.", "Noe finnes allerede på den opprinnelige plasseringen.").into());
        }
    }
    for rel in &bk.files {
        let src = bk.backup_dir.join(rel);
        let dst = dest_dir.join(rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
    }
    Ok(bk.files.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::test_support::temp;

    #[test]
    fn partitions_small_config_files_and_keeps_databases_blocking() {
        let dir = temp("bk-part");
        std::fs::write(dir.join(".env"), "API_KEY=secret\n").unwrap();
        std::fs::create_dir_all(dir.join("ios")).unwrap();
        std::fs::write(dir.join("ios/Local.xcconfig"), "TEAM = ABC\n").unwrap();
        std::fs::write(dir.join("local.sqlite"), b"sqlite").unwrap();
        std::fs::create_dir_all(dir.join("ignored-dir")).unwrap();

        let (bk, block) = partition_ignored(
            &dir,
            &[".env".into(), "ios/Local.xcconfig".into(), "local.sqlite".into(), "ignored-dir/".into()],
        );
        assert_eq!(bk, vec![PathBuf::from(".env"), PathBuf::from("ios/Local.xcconfig")]);
        assert_eq!(block, vec!["local.sqlite", "ignored-dir/"]);
    }

    #[test]
    fn saves_lists_and_restores_without_overwriting() {
        let dir = temp("bk-save");
        let wt = dir.join("wt");
        let root = dir.join("backups");
        let restore_dst = dir.join("restored");
        std::fs::create_dir_all(wt.join("sub")).unwrap();
        std::fs::write(wt.join(".env"), "TOKEN=123\n").unwrap();
        std::fs::write(wt.join("sub/local.json"), "{}\n").unwrap();

        let bk = save_files_in(&root, &wt, &[PathBuf::from(".env"), PathBuf::from("sub/local.json")], "app · feat").unwrap();
        assert_eq!(bk.files.len(), 2);
        assert!(bk.backup_dir.join(".env").is_file());
        assert_eq!(load_in(&root).len(), 1);

        let n = restore_in(&root, &bk.id, &restore_dst).unwrap();
        assert_eq!(n, 2);
        assert_eq!(std::fs::read_to_string(restore_dst.join(".env")).unwrap(), "TOKEN=123\n");
        assert!(restore_in(&root, &bk.id, &restore_dst).is_err(), "refuses to overwrite");
    }
}
