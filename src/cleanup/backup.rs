//! Safe backups of small ignored local files (`.env`, `Local.xcconfig`, etc.)
//! copied aside before a merged worktree is removed.
//!
//! Each backup lives in `<config_dir>/backups/YYYY-MM-DD/<HHMMSS>-<label>/`
//! and is logged to `index.jsonl` so the user can inspect or restore it later.
//! If copying any file fails, the backup fails closed and worktree removal is
//! aborted.

use crate::locale::text as l;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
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
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/tidegauge-{}", unsafe { libc::getuid() })));
    dir.join("backups")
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

fn has_unsafe_rel(p: &Path) -> bool {
    p.is_absolute()
        || p.as_os_str().is_empty()
        || p.components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir | Component::RootDir | Component::Prefix(_)))
}

/// Ensure no existing component along `root/rel` is a symlink and any existing
/// prefix canonicalizes inside `root_canon`.
fn no_symlink_path(root_canon: &Path, rel: &Path) -> bool {
    if has_unsafe_rel(rel) {
        return false;
    }
    let mut cur = root_canon.to_path_buf();
    for comp in rel.components() {
        cur.push(comp.as_os_str());
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return false;
                }
                let Ok(c) = std::fs::canonicalize(&cur) else {
                    return false;
                };
                if !c.starts_with(root_canon) {
                    return false;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => return false,
        }
    }
    true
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
    let checkout_canon = std::fs::canonicalize(checkout).ok()?;
    if !no_symlink_path(&checkout_canon, rel) {
        return None;
    }
    let full = checkout_canon.join(rel);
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

fn set_dir_private(path: &Path) {
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
}

fn copy_regular_nofollow(src: &Path, dst: &Path, max_bytes: Option<u64>, mode: Option<u32>) -> std::io::Result<u64> {
    let mut reader = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(src)?;
    let meta = reader.metadata()?;
    if !meta.is_file() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a regular file"));
    }
    let len = meta.len();
    if max_bytes.is_some_and(|cap| len > cap) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "file exceeds size cap"));
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    if let Some(m) = mode {
        opts.mode(m);
    }
    let mut writer = opts.open(dst)?;
    let written = std::io::copy(&mut reader, &mut writer)?;
    if written != len {
        let _ = std::fs::remove_file(dst);
        return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "size changed during copy"));
    }
    writer.sync_all()?;
    Ok(written)
}

fn new_folder(root: &Path, label: &str, at: i64) -> std::io::Result<PathBuf> {
    let (date, time) = format_date_time(at);
    let safe = sanitize_label(label);
    std::fs::create_dir_all(root)?;
    set_dir_private(root);
    let parent = root.join(date);
    std::fs::create_dir_all(&parent)?;
    set_dir_private(&parent);
    let base = format!("{time}-{safe}");
    for n in 1u32..100 {
        let p = if n == 1 { parent.join(&base) } else { parent.join(format!("{base}-{n}")) };
        match std::fs::create_dir(&p) {
            Ok(()) => {
                set_dir_private(&p);
                return Ok(p);
            }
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
    let Ok(checkout_canon) = std::fs::canonicalize(checkout) else {
        return Err(l("Could not back up local files.", "Kunne ikke sikkerhetskopiere lokale filer.").into());
    };
    let mut unique = HashSet::new();
    for rel in rel_paths {
        if !unique.insert(rel.as_path()) {
            return Err(l("Could not back up local files.", "Kunne ikke sikkerhetskopiere lokale filer.").into());
        }
    }
    let at = super::now();
    let dest_root = new_folder(root, label, at).map_err(|e| format!("{} ({e})", l("Could not create backup folder.", "Kunne ikke opprette sikkerhetskopimappe.")))?;
    let mut total = 0u64;
    let mut copied = Vec::new();
    for rel in rel_paths {
        if is_auto_backup_file(&checkout_canon, rel).is_none() {
            let _ = std::fs::remove_dir_all(&dest_root);
            return Err(format!(
                "{} {}",
                l("Could not back up local file:", "Kunne ikke sikkerhetskopiere lokal fil:"),
                rel.display()
            ));
        }
        let src = checkout_canon.join(rel);
        let dst = dest_root.join(rel);
        if let Some(parent) = dst.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                let _ = std::fs::remove_dir_all(&dest_root);
                return Err(format!("{} ({e})", l("Could not back up local files.", "Kunne ikke sikkerhetskopiere lokale filer.")));
            }
            set_dir_private(parent);
        }
        match copy_regular_nofollow(&src, &dst, Some(MAX_FILE_BYTES), Some(0o600)) {
            Ok(written) => {
                total = total.saturating_add(written);
                copied.push(rel.clone());
            }
            Err(_) => {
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
    set_dir_private(root);
    let index = root.join("index.jsonl");
    let lock_path = root.join("index.jsonl.lock");
    let lock_file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock_path).ok();
    if let Some(ref f) = lock_file {
        flock_retry(f.as_raw_fd(), libc::LOCK_EX);
    }
    let res = (|| {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&index).map_err(|e| e.to_string())?;
        let mut line = serde_json::to_vec(backup).map_err(|e| e.to_string())?;
        line.push(b'\n');
        f.write_all(&line).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Some(ref f) = lock_file {
        flock_retry(f.as_raw_fd(), libc::LOCK_UN);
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
    let Ok(root_canon) = std::fs::canonicalize(root) else {
        return Err(l("That backup is no longer available.", "Den sikkerhetskopien er ikke lenger tilgjengelig.").into());
    };
    let Ok(bk_canon) = std::fs::canonicalize(&bk.backup_dir) else {
        return Err(l("That backup is no longer available.", "Den sikkerhetskopien er ikke lenger tilgjengelig.").into());
    };
    if !bk_canon.starts_with(&root_canon) || bk_canon == root_canon {
        return Err(l("Not a plain path.", "Ikke en vanlig sti.").into());
    }
    if let Ok(m) = std::fs::symlink_metadata(dest_dir) {
        if m.file_type().is_symlink() || !m.is_dir() {
            return Err(l("Not a plain path.", "Ikke en vanlig sti.").into());
        }
    } else {
        std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    }
    let dest_canon = std::fs::canonicalize(dest_dir).map_err(|e| e.to_string())?;

    let mut unique = HashSet::new();
    for rel in &bk.files {
        if has_unsafe_rel(rel) || !unique.insert(rel.as_path()) {
            return Err(l("Not a plain path.", "Ikke en vanlig sti.").into());
        }
        if !no_symlink_path(&bk_canon, rel) || !no_symlink_path(&dest_canon, rel) {
            return Err(l("It is a link, so it was left alone.", "Det er en lenke, så den ble latt være.").into());
        }
        let src = bk_canon.join(rel);
        let dst = dest_canon.join(rel);
        let Ok(src_meta) = std::fs::symlink_metadata(&src) else {
            return Err(l("A backed-up file is missing.", "En sikkerhetskopiert fil mangler.").into());
        };
        if !src_meta.is_file() || src_meta.file_type().is_symlink() {
            return Err(l("A backed-up file is missing.", "En sikkerhetskopiert fil mangler.").into());
        }
        if std::fs::symlink_metadata(&dst).is_ok() {
            return Err(l("Something already exists at the original location.", "Noe finnes allerede på den opprinnelige plasseringen.").into());
        }
    }

    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let rollback = |files: &[PathBuf], dirs: &[PathBuf]| {
        for f in files.iter().rev() {
            let _ = std::fs::remove_file(f);
        }
        for d in dirs.iter().rev() {
            let _ = std::fs::remove_dir(d);
        }
    };
    for rel in &bk.files {
        let src = bk_canon.join(rel);
        let dst = dest_canon.join(rel);
        if let Some(parent) = rel.parent() {
            let mut cur = dest_canon.clone();
            for comp in parent.components() {
                cur.push(comp.as_os_str());
                match std::fs::symlink_metadata(&cur) {
                    Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
                    Ok(_) => {
                        rollback(&created_files, &created_dirs);
                        return Err(l("Not a plain path.", "Ikke en vanlig sti.").into());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        if let Err(err) = std::fs::create_dir(&cur) {
                            rollback(&created_files, &created_dirs);
                            return Err(err.to_string());
                        }
                        created_dirs.push(cur.clone());
                    }
                    Err(err) => {
                        rollback(&created_files, &created_dirs);
                        return Err(err.to_string());
                    }
                }
            }
        }
        if let Err(err) = copy_regular_nofollow(&src, &dst, None, None) {
            rollback(&created_files, &created_dirs);
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                return Err(l("Something already exists at the original location.", "Noe finnes allerede på den opprinnelige plasseringen.").into());
            }
            return Err(err.to_string());
        }
        created_files.push(dst);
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

    #[test]
    fn rejects_symlinked_intermediate_dirs_on_backup_and_restore() {
        let dir = temp("bk-symlink");
        let wt = dir.join("wt");
        let outside = dir.join("outside");
        let root = dir.join("backups");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.env"), "SECRET=1\n").unwrap();
        std::os::unix::fs::symlink(&outside, wt.join("sub")).unwrap();

        assert!(is_auto_backup_file(&wt, Path::new("sub/secret.env")).is_none());
        assert!(save_files_in(&root, &wt, &[PathBuf::from("sub/secret.env")], "app").is_err());

        // Real backup, then attempt restore into a dest with a symlinked `sub` dir.
        let wt2 = dir.join("wt2");
        std::fs::create_dir_all(wt2.join("sub")).unwrap();
        std::fs::write(wt2.join("sub/local.env"), "A=1\n").unwrap();
        let bk = save_files_in(&root, &wt2, &[PathBuf::from("sub/local.env")], "app").unwrap();

        let dest = dir.join("dest");
        std::fs::create_dir_all(&dest).unwrap();
        std::os::unix::fs::symlink(&outside, dest.join("sub")).unwrap();
        assert!(restore_in(&root, &bk.id, &dest).is_err(), "must not restore across symlinked subdir");
        assert!(!outside.join("local.env").exists());
    }
}
