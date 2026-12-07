//! Scan-over-scan growth tracking: persists compact completed-scan snapshots
//! and surfaces the largest disk-space increases by project or cache.

use super::Candidate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

const MAX_SNAPSHOTS: usize = 40;
const KEEP_SECS: i64 = 30 * 86_400;
/// Minimum growth to highlight in the UI (50 MiB).
pub const MIN_GROWTH_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotItem {
    pub id: String,
    pub title: String,
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanSnapshot {
    pub at: i64,
    pub disk_free: u64,
    pub items: Vec<SnapshotItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrowthItem {
    pub id: String,
    pub title: String,
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    pub prev_bytes: u64,
    pub now_bytes: u64,
    pub delta_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrowthReport {
    /// Timestamp of the baseline scan compared against.
    pub since: i64,
    /// Sum of positive deltas across reported items.
    pub total_grew: u64,
    /// Items that grew most, largest increase first.
    pub items: Vec<GrowthItem>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Store {
    snapshots: Vec<ScanSnapshot>,
}

fn store_path() -> PathBuf {
    let dir = directories::ProjectDirs::from("no", "ogard", "tidegauge")
        .map(|p| p.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/tidegauge-{}", unsafe { libc::getuid() })));
    let _ = std::fs::create_dir_all(&dir);
    dir.join("cleanup-scan-history.json")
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

/// Build a compact snapshot from a completed scan's candidates (deduplicating
/// nested paths so parent/child pairs like DerivedData + orphans aren't double-counted).
pub fn snapshot_from(cands: &[Candidate], disk_free: u64, at: i64) -> ScanSnapshot {
    let deduped = super::without_nested(cands.iter().collect());
    let mut items: Vec<SnapshotItem> = deduped
        .into_iter()
        .filter_map(|c| {
            let bytes = c.bytes.filter(|b| *b > 0)?;
            Some(SnapshotItem {
                id: c.id.clone(),
                title: c.title.clone(),
                category: c.category.label().to_string(),
                path: c.paths.first().cloned(),
                bytes,
            })
        })
        .collect();
    items.sort_by(|a, b| a.id.cmp(&b.id));
    ScanSnapshot { at, disk_free, items }
}

/// Compare `current` against `previous`, returning all items that grew by at
/// least `min_delta` bytes, largest increase first.
pub fn diff(previous: &ScanSnapshot, current: &ScanSnapshot, min_delta: u64) -> GrowthReport {
    let prev_map: HashMap<&str, u64> = previous.items.iter().map(|i| (i.id.as_str(), i.bytes)).collect();
    let mut grown: Vec<GrowthItem> = current
        .items
        .iter()
        .filter_map(|item| {
            let prev = prev_map.get(item.id.as_str()).copied().unwrap_or(0);
            let delta = item.bytes.saturating_sub(prev);
            (delta >= min_delta).then(|| GrowthItem {
                id: item.id.clone(),
                title: item.title.clone(),
                category: item.category.clone(),
                path: item.path.clone(),
                prev_bytes: prev,
                now_bytes: item.bytes,
                delta_bytes: delta,
            })
        })
        .collect();
    grown.sort_by(|a, b| b.delta_bytes.cmp(&a.delta_bytes).then_with(|| a.title.cmp(&b.title)));
    let total_grew = grown.iter().map(|g| g.delta_bytes).sum();
    GrowthReport { since: previous.at, total_grew, items: grown }
}

fn pick_baseline<'a>(history: &'a [ScanSnapshot], current: &ScanSnapshot, min_delta: u64) -> Option<(&'a ScanSnapshot, GrowthReport)> {
    // Prefer the most recent prior scan that actually shows growth; if two
    // quick rescans happened back-to-back, look back up to 7 days so recent
    // growth doesn't vanish on a second click of Rescan.
    let week_ago = current.at - 7 * 86_400;
    for snap in history.iter().rev() {
        if snap.at >= current.at {
            continue;
        }
        let report = diff(snap, current, min_delta);
        if !report.items.is_empty() {
            return Some((snap, report));
        }
        if snap.at < week_ago {
            break;
        }
    }
    None
}

/// Record a completed scan snapshot and return what grew since the previous scan.
pub fn record_and_diff(cands: &[Candidate]) -> Option<GrowthReport> {
    let disk_free = crate::metrics::disk_stats().free;
    let snap = snapshot_from(cands, disk_free, super::now());
    record_and_diff_in(&store_path(), snap, MIN_GROWTH_BYTES)
}

pub fn record_and_diff_in(path: &Path, current: ScanSnapshot, min_delta: u64) -> Option<GrowthReport> {
    let lock_path = path.with_extension("json.lock");
    let lock_file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock_path).ok();
    if let Some(ref f) = lock_file {
        flock_retry(f.as_raw_fd(), libc::LOCK_EX);
    }
    let mut store: Store = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();

    let report = pick_baseline(&store.snapshots, &current, min_delta).map(|(_, r)| r);

    let same_as_last = store
        .snapshots
        .last()
        .is_some_and(|last| last.items == current.items);
    if !same_as_last && !current.items.is_empty() {
        store.snapshots.push(current);
        let cutoff = super::now() - KEEP_SECS;
        store.snapshots.retain(|s| s.at >= cutoff);
        if store.snapshots.len() > MAX_SNAPSHOTS {
            let drop_n = store.snapshots.len() - MAX_SNAPSHOTS;
            store.snapshots.drain(..drop_n);
        }
        if let Ok(bytes) = serde_json::to_vec(&store) {
            let tmp = path.with_extension("json.tmp");
            if let Ok(mut f) = std::fs::File::create(&tmp) {
                if f.write_all(&bytes).is_ok() && f.sync_all().is_ok() {
                    let _ = std::fs::rename(&tmp, path);
                }
            }
        }
    }
    if let Some(ref f) = lock_file {
        flock_retry(f.as_raw_fd(), libc::LOCK_UN);
    }
    report
}

/// Read the latest growth report without modifying the saved scan history
/// (comparing the latest saved scan against the best earlier baseline).
pub fn latest() -> Option<GrowthReport> {
    latest_in(&store_path(), MIN_GROWTH_BYTES)
}

pub fn latest_in(path: &Path, min_delta: u64) -> Option<GrowthReport> {
    let store: Store = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok())?;
    let (current, prior) = store.snapshots.split_last()?;
    pick_baseline(prior, current, min_delta).map(|(_, r)| r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::test_support::temp;
    use crate::cleanup::{Category, Tier};

    fn cand(id: &str, title: &str, bytes: u64) -> Candidate {
        let mut c = Candidate::folder(Category::BuildOutput, PathBuf::from(id), title.into(), Tier::Rebuild);
        c.bytes = Some(bytes);
        c
    }

    #[test]
    fn surfaces_largest_increases_across_completed_scans() {
        let dir = temp("growth");
        let file = dir.join("history.json");
        let t0 = crate::cleanup::now() - 3600;
        let t1 = crate::cleanup::now() - 60;

        let s0 = snapshot_from(&[cand("/a/target", "a · target", 100), cand("/b/target", "b · target", 500)], 50_000, t0);
        assert!(record_and_diff_in(&file, s0, 50).is_none(), "first scan has no baseline");

        let s1 = snapshot_from(
            &[
                cand("/a/target", "a · target", 900),
                cand("/b/target", "b · target", 510),
                cand("/c/target", "c · target", 400),
            ],
            48_000,
            t1,
        );
        let r = record_and_diff_in(&file, s1, 50).unwrap();
        assert_eq!(r.since, t0);
        assert_eq!(r.items.len(), 2);
        assert_eq!(r.items[0].title, "a · target");
        assert_eq!(r.items[0].delta_bytes, 800);
        assert_eq!(r.items[1].title, "c · target");
        assert_eq!(r.items[1].delta_bytes, 400);
        assert_eq!(r.total_grew, 1200);

        // A quick unchanged rescan still reports the growth from t0.
        let s2 = snapshot_from(
            &[
                cand("/a/target", "a · target", 900),
                cand("/b/target", "b · target", 510),
                cand("/c/target", "c · target", 400),
            ],
            48_000,
            t1 + 10,
        );
        let r2 = record_and_diff_in(&file, s2, 50).unwrap();
        assert_eq!(r2.items[0].delta_bytes, 800);
    }

    #[test]
    fn snapshot_from_deduplicates_nested_candidates() {
        let parent = cand("/dd", "All Xcode build data", 30_000);
        let child = cand("/dd/GoneApp", "GoneApp · project gone", 10_000);
        let snap = snapshot_from(&[parent, child], 100_000, 1000);
        assert_eq!(snap.items.len(), 1);
        assert_eq!(snap.items[0].id, "/dd");
    }
}
