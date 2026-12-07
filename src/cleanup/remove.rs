//! The remover (FR-4, FR-12): runs a confirmed plan one item at a time,
//! checking each again first. A failure leaves the rest untouched and is
//! never retried on its own.

use super::backup::{self, Backup};
use super::gate::{self, Procs};
use super::history::{self, Record, RecordKind, RemovedPath};
use super::{Candidate, Method, ToolAction};
use crate::locale::text as l;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Measured gain in free space.
    pub freed_bytes: u64,
    /// Sizes of what went to the Trash (freed once the Trash is emptied).
    pub trashed_bytes: u64,
    pub removed: Vec<String>,
    /// History record ids of trashed items from this run (for immediate Put Back).
    pub trashed_records: Vec<(String, String)>,
    /// Backups of local config files (e.g. `.env`) created before removing worktrees.
    pub backups: Vec<Backup>,
    pub skipped: Vec<(String, String)>,
    pub errors: Vec<(String, String)>,
}

fn free_now() -> u64 {
    crate::metrics::disk_stats().free
}

/// Live progress of a run, read by the page while it works (FR-39).
#[derive(Debug, Default)]
pub struct Progress {
    /// Items finished, removed or skipped.
    pub done: AtomicUsize,
    /// Sizes of the items removed so far.
    pub bytes: AtomicU64,
    /// The id of the item being removed now.
    pub current: Mutex<Option<String>>,
    /// Each finished item's id: true when removed, false when skipped.
    pub outcome: Mutex<HashMap<String, bool>>,
}

/// Remove every candidate in `plan`, recording each one in `progress`.
pub fn run(plan: Vec<Candidate>, cancel: &AtomicBool, progress: &Progress) -> Report {
    run_ignoring_procs(plan, cancel, progress, &[])
}

/// Like [`run`], but excludes specific `(pid, name)` entries (such as an
/// invoked hook process itself) from each fresh `Procs::read()` recheck while
/// still respecting every other running process.
pub fn run_ignoring_procs(
    plan: Vec<Candidate>,
    cancel: &AtomicBool,
    progress: &Progress,
    ignore_procs: &[(i32, String)],
) -> Report {
    let done = &progress.done;
    let finish = |id: &str, ok: bool| {
        progress.outcome.lock().unwrap().insert(id.to_string(), ok);
        done.fetch_add(1, Ordering::Relaxed);
    };
    let mut report = Report::default();
    let Some(home) = gate::home() else {
        report.errors.push((String::new(), l("Your home folder could not be resolved.", "Hjemmemappen kunne ikke finnes.").into()));
        for c in &plan {
            finish(&c.id, false);
        }
        return report;
    };
    let before = free_now();
    let delete_branches = crate::settings::Settings::load().cleanup_delete_branches;
    for c in plan {
        if cancel.load(Ordering::Relaxed) {
            report.skipped.push((c.title.clone(), l("Stopped", "Stoppet").into()));
            finish(&c.id, false);
            continue;
        }
        *progress.current.lock().unwrap() = Some(c.id.clone());
        let mut procs = Procs::read();
        if procs.ok && !ignore_procs.is_empty() {
            procs.list.retain(|p| !ignore_procs.iter().any(|(pid, name)| p.pid == *pid && p.name == *name));
        }
        match gate::recheck(&c, &home, &procs).and_then(|()| apply(&c)) {
            Ok((kind, moved_paths, saved_backup)) => {
                for p in &c.paths {
                    super::fsevents::invalidate(p);
                }
                if kind == RecordKind::Trashed {
                    report.trashed_bytes += c.bytes.unwrap_or(0);
                }
                let mut title = c.title.clone();
                if delete_branches && delete_branch(&c) {
                    title = format!("{title} ({})", l("branch deleted", "grenen slettet"));
                }
                let rec_id = history::new_id("rm");
                let (backup_id, backup_dir, backup_files) = match &saved_backup {
                    Some(b) => (Some(b.id.clone()), Some(b.backup_dir.clone()), b.files.clone()),
                    None => (None, None, Vec::new()),
                };
                if let Some(b) = saved_backup {
                    report.backups.push(b);
                }
                history::append(Record {
                    id: rec_id.clone(),
                    title: title.clone(),
                    category: c.category.label().to_string(),
                    bytes: c.bytes.unwrap_or(0),
                    removed_at: super::now(),
                    kind,
                    paths: moved_paths,
                    original_paths: c.paths.clone(),
                    restored: false,
                    backup_id,
                    backup_dir,
                    backup_files,
                });
                if kind == RecordKind::Trashed {
                    report.trashed_records.push((rec_id, title.clone()));
                }
                report.removed.push(title);
                progress.bytes.fetch_add(c.bytes.unwrap_or(0), Ordering::Relaxed);
                finish(&c.id, true);
            }
            Err(why) => {
                report.skipped.push((c.title.clone(), why));
                finish(&c.id, false);
            }
        }
    }
    *progress.current.lock().unwrap() = None;
    report.freed_bytes = free_now().saturating_sub(before);
    report
}

/// After a merged worktree is gone, delete its local branch with
/// `git branch -d`, which refuses a branch git does not see as merged.
/// The remote branch is never touched (FR-22).
pub fn delete_branch(c: &Candidate) -> bool {
    let Method::GitWorktree { main } = &c.method else { return false };
    let Some((_, branch)) = c.facts.iter().find(|(k, _)| *k == "branch_ref") else { return false };
    if branch.starts_with('-') || branch.is_empty() {
        return false;
    }
    super::git::write(main, &["branch", "-d", "--", branch])
}

fn maybe_backup_worktree(c: &Candidate, backup_root: &std::path::Path) -> Result<Option<Backup>, String> {
    let Some(encoded) = c.facts.iter().find(|(k, _)| *k == "backup_files").map(|(_, v)| v) else {
        return Ok(None);
    };
    let raw_list: Vec<String> = serde_json::from_str(encoded).map_err(|_| {
        l("Could not read local backup file list.", "Kunne ikke lese listen over lokale sikkerhetskopifiler.").to_string()
    })?;
    let rels: Vec<PathBuf> = raw_list
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    if rels.is_empty() {
        return Ok(None);
    }
    let Some(wt) = c.paths.first() else { return Ok(None) };
    backup::save_files_in(backup_root, wt, &rels, &c.title).map(Some)
}

fn apply(c: &Candidate) -> Result<(RecordKind, Vec<RemovedPath>, Option<Backup>), String> {
    apply_with_backup_root(c, &backup::base_dir())
}

fn apply_with_backup_root(c: &Candidate, backup_root: &std::path::Path) -> Result<(RecordKind, Vec<RemovedPath>, Option<Backup>), String> {
    match &c.method {
        Method::GitWorktree { main } => {
            // Back up small ignored local files (e.g. `.env`) BEFORE removing
            // the worktree; fail closed if backup fails.
            let saved = maybe_backup_worktree(c, backup_root)?;
            // Never --force: git refuses a tree with changes or new files.
            let ok = super::git::write(main, &["worktree", "remove", c.paths[0].to_str().unwrap_or("")]);
            if ok && !c.paths[0].exists() {
                Ok((RecordKind::GitWorktree, Vec::new(), saved))
            } else {
                Err(l("git refused to remove it; it may have changed.", "git nektet å fjerne den; den kan ha endret seg.").into())
            }
        }
        Method::TrashWorktree { main } => {
            let saved = maybe_backup_worktree(c, backup_root)?;
            let trashed = crate::move_to_applications::trash_returning_url(&c.paths[0])?;
            // The record now points at nothing; prune drops it. The branch
            // and its commits stay.
            super::git::write(main, &["worktree", "prune"]);
            let paths = (!trashed.as_os_str().is_empty())
                .then(|| RemovedPath { original: c.paths[0].clone(), trashed })
                .into_iter()
                .collect();
            Ok((RecordKind::Trashed, paths, saved))
        }
        Method::Prune { main } => {
            if super::git::write(main, &["worktree", "prune"]) {
                Ok((RecordKind::GitWorktree, Vec::new(), None))
            } else {
                Err(l("git worktree prune failed.", "git worktree prune mislyktes.").into())
            }
        }
        Method::Trash => {
            let mut moved = Vec::new();
            for p in &c.paths {
                match crate::move_to_applications::trash_returning_url(p) {
                    Ok(trashed) => {
                        super::fsevents::invalidate(p);
                        if !trashed.as_os_str().is_empty() {
                            moved.push(RemovedPath { original: p.clone(), trashed });
                        }
                    }
                    Err(err) => {
                        // Preserve Put Back history for paths already moved to Trash
                        // before the failure.
                        if !moved.is_empty() {
                            let origs = moved.iter().map(|m| m.original.clone()).collect();
                            history::append(Record {
                                id: history::new_id("rm"),
                                title: c.title.clone(),
                                category: c.category.label().to_string(),
                                bytes: 0,
                                removed_at: super::now(),
                                kind: RecordKind::Trashed,
                                paths: moved,
                                original_paths: origs,
                                restored: false,
                                backup_id: None,
                                backup_dir: None,
                                backup_files: Vec::new(),
                            });
                        }
                        return Err(err);
                    }
                }
            }
            Ok((RecordKind::Trashed, moved, None))
        }
        Method::KnownCache(cache) => {
            let pairs = crate::caches::clear_recording(cache)?;
            if cache.kind.method() == crate::caches::Method::Trash {
                let moved = pairs
                    .into_iter()
                    .filter(|(_, t)| !t.as_os_str().is_empty())
                    .map(|(original, trashed)| RemovedPath { original, trashed })
                    .collect();
                Ok((RecordKind::Trashed, moved, None))
            } else {
                Ok((RecordKind::Tool, Vec::new(), None))
            }
        }
        Method::Tool(action) => {
            tool(action)?;
            Ok((RecordKind::Tool, Vec::new(), None))
        }
        Method::None => Err(l("Kept items are never removed.", "Elementer som beholdes fjernes aldri.").into()),
    }
}

fn tool(action: &ToolAction) -> Result<(), String> {
    let mut c = match action {
        ToolAction::GoModCache => {
            let go = ["/opt/homebrew/bin/go", "/usr/local/go/bin/go", "/usr/local/bin/go"]
                .into_iter()
                .find(|p| std::path::Path::new(p).exists())
                .ok_or_else(|| l("Go was not found.", "Fant ikke Go.").to_string())?;
            // Pin the folder the row showed; go would otherwise clean
            // whatever GOMODCACHE points to.
            let home = gate::home().ok_or_else(|| l("Your home folder could not be resolved.", "Hjemmemappen kunne ikke finnes.").to_string())?;
            let mut c = std::process::Command::new(go);
            c.args(["clean", "-modcache"]).env("GOMODCACHE", home.join("go/pkg/mod")).env("GOFLAGS", "");
            c
        }
        ToolAction::ShutdownSimulator(udid) => {
            let mut c = std::process::Command::new("/usr/bin/xcrun");
            c.args(["simctl", "shutdown", udid]);
            c
        }
        ToolAction::DockerBuilderPrune => crate::containers::docker_command(&["builder", "prune", "-f"])?,
        ToolAction::DockerImagePrune => crate::containers::docker_command(&["image", "prune", "-f"])?,
    };
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .current_dir("/");
    match crate::packages::run_command(c, Duration::from_secs(120)) {
        Ok(o) if o.status.success() => Ok(()),
        _ => Err(l("The command failed or timed out.", "Kommandoen mislyktes eller fikk tidsavbrudd.").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::worktrees::audit_repo;
    use super::super::{ScanConfig, WorktreeState};
    use super::*;

    fn removable(r: &std::path::Path, home: &std::path::Path, name: &str) -> Candidate {
        let cfg = ScanConfig { roots: vec![], excluded: vec![], active_days: 2, use_gh: false, include_downloads: false, build_idle_days: 30, only_worktrees: false };
        // Recent mtimes would make it Active; age the folder.
        let c = audit_repo(r, &ScanConfig { active_days: 0, ..cfg }, home, &Procs { list: vec![], ok: true }).unwrap();
        let c = c.into_iter().find(|c| c.title.ends_with(name)).unwrap();
        assert_eq!(c.state, Some(WorktreeState::Removable));
        c
    }

    #[test]
    fn remove_keeps_branch_and_drops_listing() {
        let home = temp("remove");
        let r = repo(&home, "r");
        let w = worktree(&r, "done");
        merge(&r, "done");
        let c = removable(&r, &home, "done");
        let p = Procs { list: vec![], ok: true };
        gate::recheck(&c, &home, &p).unwrap();
        apply(&c).unwrap();
        assert!(!w.exists());
        let list = git(&r, &["worktree", "list"]);
        assert!(!list.contains("done"), "{list}");
        assert!(git(&r, &["branch", "--list", "done"]).contains("done"), "branch stays");
    }

    #[test]
    fn branch_delete_only_when_merged() {
        let home = temp("branch");
        let r = repo(&home, "r");
        worktree(&r, "merged");
        merge(&r, "merged");
        let c = removable(&r, &home, "merged");
        apply(&c).unwrap();
        assert!(delete_branch(&c));
        assert!(!git(&r, &["branch", "--list", "merged"]).contains("merged"));
        // An unmerged branch is refused by git -d.
        let w = worktree(&r, "open");
        git(&r, &["worktree", "remove", w.to_str().unwrap()]);
        let mut fake = c.clone();
        fake.facts = vec![("branch_ref", "open".into())];
        assert!(!delete_branch(&fake));
        assert!(git(&r, &["branch", "--list", "open"]).contains("open"));
    }

    #[test]
    fn recheck_refuses_after_new_commit_or_file() {
        let home = temp("recheck");
        let r = repo(&home, "r");
        let w = worktree(&r, "a");
        merge(&r, "a");
        let c = removable(&r, &home, "a");
        let p = Procs { list: vec![], ok: true };
        std::fs::write(w.join("new.txt"), "x").unwrap();
        assert!(gate::recheck(&c, &home, &p).is_err(), "new file");
        git(&w, &["add", "."]);
        git(&w, &["commit", "-qm", "later"]);
        assert!(gate::recheck(&c, &home, &p).is_err(), "new commit");
    }

    #[test]
    fn recheck_refuses_after_folder_swap_and_new_process() {
        let home = temp("swap");
        let r = repo(&home, "r");
        let w = worktree(&r, "b");
        merge(&r, "b");
        let c = removable(&r, &home, "b");
        let busy = Procs { list: vec![gate::Proc { pid: 9, ppid: 1, name: "node".into(), cwd: w.clone(), ..Default::default() }], ok: true };
        assert!(gate::recheck(&c, &home, &busy).is_err(), "process inside");
        assert!(gate::recheck(&c, &home, &Procs::default()).is_err(), "blind fails closed");
        let moved = home.join("moved");
        std::fs::rename(&w, &moved).unwrap();
        std::fs::create_dir(&w).unwrap();
        assert!(gate::recheck(&c, &home, &Procs { list: vec![], ok: true }).is_err(), "swapped folder");
    }

    #[test]
    fn dirty_worktree_can_be_trashed_by_hand_only_when_safe() {
        let home = temp("manual");
        let r = repo(&home, "r");
        let w = worktree(&r, "wip");
        std::fs::write(w.join("draft.txt"), "x").unwrap();
        let cfg = ScanConfig { roots: vec![], excluded: vec![], active_days: 0, use_gh: false, include_downloads: false, build_idle_days: 30, only_worktrees: false };
        let none = Procs { list: vec![], ok: true };
        let c = audit_repo(&r, &cfg, &home, &none).unwrap().into_iter().find(|c| c.title.ends_with("wip")).unwrap();
        assert_eq!(c.state, Some(WorktreeState::Review));
        assert!(!c.selectable(), "never in a normal cleanup");
        let t = crate::cleanup_panel::manual_target(&c).expect("a Review worktree can be trashed by hand");
        assert!(matches!(t.method, Method::TrashWorktree { .. }));
        assert_eq!(crate::cleanup_panel::confirm_name(&t), "wip");
        gate::recheck(&t, &home, &none).unwrap();
        let busy = Procs { list: vec![gate::Proc { pid: 9, ppid: 1, name: "zsh".into(), cwd: w.clone(), ..Default::default() }], ok: true };
        assert!(gate::recheck(&t, &home, &busy).is_err(), "in use");
        assert!(gate::recheck(&t, &home, &Procs::default()).is_err(), "blind fails closed");
        // In use at scan time: not offered at all.
        let used = audit_repo(&r, &cfg, &home, &busy).unwrap().into_iter().find(|c| c.title.ends_with("wip")).unwrap();
        assert!(crate::cleanup_panel::manual_target(&used).is_none());
        // Locked by git: not offered.
        git(&r, &["worktree", "lock", w.to_str().unwrap()]);
        let locked = audit_repo(&r, &cfg, &home, &none).unwrap().into_iter().find(|c| c.title.ends_with("wip")).unwrap();
        assert!(crate::cleanup_panel::manual_target(&locked).is_none());
        git(&r, &["worktree", "unlock", w.to_str().unwrap()]);
        // Swapped folder: refused.
        std::fs::rename(&w, home.join("moved")).unwrap();
        std::fs::create_dir(&w).unwrap();
        assert!(gate::recheck(&t, &home, &none).is_err(), "swapped folder");
    }

    #[test]
    fn git_refuses_dirty_even_if_recheck_passed() {
        let home = temp("dirty");
        let r = repo(&home, "r");
        let w = worktree(&r, "c");
        merge(&r, "c");
        let c = removable(&r, &home, "c");
        std::fs::write(w.join("late.txt"), "x").unwrap();
        assert!(apply(&c).is_err());
        assert!(w.join("late.txt").exists());
    }

    #[test]
    fn removing_merged_worktree_backs_up_env_before_git_remove() {
        let home = temp("env-backup");
        let bk_root = home.join("backups");
        let r = repo(&home, "r");
        let w = worktree(&r, "with-env");
        merge(&r, "with-env");
        std::fs::write(w.join(".env"), "API_SECRET=42\n").unwrap();
        let c = removable(&r, &home, "with-env");
        let (_, _, saved) = apply_with_backup_root(&c, &bk_root).unwrap();
        let bk = saved.expect("should back up .env before removing worktree");
        assert!(!w.exists(), "worktree removed");
        assert_eq!(std::fs::read_to_string(bk.backup_dir.join(".env")).unwrap(), "API_SECRET=42\n");
        assert_eq!(backup::load_in(&bk_root).len(), 1);
    }

    #[test]
    fn progress_records_each_item() {
        use super::{run, Progress};
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut gone = Candidate::folder(super::super::Category::Logs, "/nowhere/at/all".into(), "gone".into(), super::super::Tier::Safe);
        gone.bytes = Some(5);
        let progress = Progress::default();
        let r = run(vec![gone], &AtomicBool::new(false), &progress);
        assert_eq!(progress.done.load(Ordering::Relaxed), 1);
        assert_eq!(progress.outcome.lock().unwrap().get("/nowhere/at/all"), Some(&false), "{:?}", r.skipped);
        assert!(progress.current.lock().unwrap().is_none());
        assert_eq!(progress.bytes.load(Ordering::Relaxed), 0);
        let stopped = Progress::default();
        let c = Candidate::folder(super::super::Category::Logs, "x".into(), "x".into(), super::super::Tier::Safe);
        run(vec![c], &AtomicBool::new(true), &stopped);
        assert_eq!(stopped.outcome.lock().unwrap().get("x"), Some(&false));
    }

}
