//! FSEvents incremental scan journal and persistent folder size index.
//!
//! Replaying macOS FSEvents ("which folders changed since event N?") lets a
//! Cleanup rescan survive app restarts, stay accurate when deep writes happen
//! inside `target/` or `node_modules/` without a new git commit, and re-measure
//! only folders whose contents actually changed.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// Folders whose contents changed since the previous event id.
    pub paths: Vec<PathBuf>,
    /// Folders the journal asks to rescan completely.
    pub rescan_dirs: Vec<PathBuf>,
    /// The journal dropped or wrapped events: callers should re-measure.
    pub lost: bool,
}

#[cfg(target_os = "macos")]
mod imp {
    #![allow(non_upper_case_globals, non_snake_case, non_camel_case_types)]
    use super::Changes;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    type CFRef = *const c_void;
    type FSEventStreamRef = *mut c_void;

    #[repr(C)]
    struct FSEventStreamContext {
        version: isize,
        info: *mut c_void,
        retain: *const c_void,
        release: *const c_void,
        copy_description: *const c_void,
    }

    type Callback = extern "C" fn(FSEventStreamRef, *mut c_void, usize, *mut c_void, *const u32, *const u64);

    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn FSEventStreamCreate(
            alloc: CFRef,
            cb: Callback,
            ctx: *const FSEventStreamContext,
            paths: CFRef,
            since: u64,
            latency: f64,
            flags: u32,
        ) -> FSEventStreamRef;
        fn FSEventStreamScheduleWithRunLoop(s: FSEventStreamRef, rl: CFRef, mode: CFRef);
        fn FSEventStreamStart(s: FSEventStreamRef) -> u8;
        fn FSEventStreamStop(s: FSEventStreamRef);
        fn FSEventStreamInvalidate(s: FSEventStreamRef);
        fn FSEventStreamRelease(s: FSEventStreamRef);
        fn FSEventsGetCurrentEventId() -> u64;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: CFRef;
        static kCFTypeArrayCallBacks: c_void;
        fn CFStringCreateWithCString(alloc: CFRef, s: *const c_char, enc: u32) -> CFRef;
        fn CFArrayCreate(alloc: CFRef, values: *const CFRef, n: isize, cb: *const c_void) -> CFRef;
        fn CFRunLoopGetCurrent() -> CFRef;
        fn CFRunLoopRunInMode(mode: CFRef, seconds: f64, return_after: u8) -> i32;
        fn CFRunLoopStop(rl: CFRef);
        fn CFRelease(cf: CFRef);
    }

    const UTF8: u32 = 0x0800_0100;
    const NO_DEFER: u32 = 0x02;
    const WATCH_ROOT: u32 = 0x04;
    const MUST_SCAN_SUBDIRS: u32 = 0x01;
    const USER_DROPPED: u32 = 0x02;
    const KERNEL_DROPPED: u32 = 0x04;
    const IDS_WRAPPED: u32 = 0x08;
    const HISTORY_DONE: u32 = 0x10;
    const ROOT_CHANGED: u32 = 0x20;

    pub fn current_id() -> u64 {
        unsafe { FSEventsGetCurrentEventId() }
    }

    struct State {
        paths: Vec<PathBuf>,
        rescan_dirs: Vec<PathBuf>,
        lost: bool,
        done: bool,
        until: u64,
    }

    extern "C" fn callback(_s: FSEventStreamRef, info: *mut c_void, n: usize, paths: *mut c_void, flags: *const u32, ids: *const u64) {
        let st = unsafe { &mut *(info as *mut State) };
        let paths = paths as *const *const c_char;
        for i in 0..n {
            let f = unsafe { *flags.add(i) };
            // Check HISTORY_DONE before touching the path pointer (`FSEvents.h`
            // does not guarantee a meaningful path for HISTORY_DONE).
            if f & HISTORY_DONE != 0 {
                st.done = true;
                unsafe { CFRunLoopStop(CFRunLoopGetCurrent()) };
                continue;
            }
            // Never drop journal-loss or wrap signals even if their id exceeds `until`.
            if f & (USER_DROPPED | KERNEL_DROPPED | IDS_WRAPPED | ROOT_CHANGED) != 0 {
                st.lost = true;
            }
            if unsafe { *ids.add(i) } > st.until {
                continue;
            }
            let raw = unsafe { *paths.add(i) };
            if raw.is_null() {
                continue;
            }
            let s = unsafe { CStr::from_ptr(raw) }.to_string_lossy();
            let trimmed = s.trim_end_matches('/');
            let p = PathBuf::from(if trimmed.is_empty() && s.starts_with('/') { "/" } else { trimmed });
            if f & MUST_SCAN_SUBDIRS != 0 {
                st.rescan_dirs.push(p.clone());
            }
            st.paths.push(p);
        }
    }

    pub fn changes_since(roots: &[PathBuf], since: u64, until: u64, timeout: Duration) -> Option<Changes> {
        if roots.is_empty() {
            return Some(Changes::default());
        }
        let mut st = State { paths: vec![], rescan_dirs: vec![], lost: false, done: false, until };
        // Fail closed if any root path is not valid UTF-8 / CString.
        let mut cstrs: Vec<CString> = Vec::with_capacity(roots.len());
        for r in roots {
            let s = r.to_str()?;
            cstrs.push(CString::new(s.as_bytes()).ok()?);
        }
        let s = unsafe {
            let mut cfs: Vec<CFRef> = Vec::with_capacity(cstrs.len());
            for c in &cstrs {
                let cf = CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8);
                if cf.is_null() {
                    for prev in &cfs {
                        CFRelease(*prev);
                    }
                    return None;
                }
                cfs.push(cf);
            }
            let arr = CFArrayCreate(std::ptr::null(), cfs.as_ptr(), cfs.len() as isize, &kCFTypeArrayCallBacks as *const c_void);
            for c in &cfs {
                CFRelease(*c);
            }
            if arr.is_null() {
                return None;
            }
            let ctx = FSEventStreamContext {
                version: 0,
                info: &mut st as *mut State as *mut c_void,
                retain: std::ptr::null(),
                release: std::ptr::null(),
                copy_description: std::ptr::null(),
            };
            let stream = FSEventStreamCreate(std::ptr::null(), callback, &ctx, arr, since, 0.0, NO_DEFER | WATCH_ROOT);
            CFRelease(arr);
            if stream.is_null() {
                return None;
            }
            stream
        };
        unsafe {
            FSEventStreamScheduleWithRunLoop(s, CFRunLoopGetCurrent(), kCFRunLoopDefaultMode);
            if FSEventStreamStart(s) == 0 {
                FSEventStreamInvalidate(s);
                FSEventStreamRelease(s);
                return None;
            }
            let start = Instant::now();
            while !st.done && start.elapsed() < timeout {
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.2, 0);
            }
            FSEventStreamStop(s);
            FSEventStreamInvalidate(s);
            FSEventStreamRelease(s);
        }
        if !st.done {
            return None;
        }
        st.paths.sort();
        st.paths.dedup();
        st.rescan_dirs.sort();
        st.rescan_dirs.dedup();
        Some(Changes { paths: st.paths, rescan_dirs: st.rescan_dirs, lost: st.lost })
    }
}

#[cfg(target_os = "macos")]
pub use imp::{changes_since, current_id};

#[cfg(not(target_os = "macos"))]
pub fn current_id() -> u64 {
    0
}

#[cfg(not(target_os = "macos"))]
pub fn changes_since(_: &[PathBuf], _: u64, _: u64, _: Duration) -> Option<Changes> {
    None
}

// ---------- Persistent SizeIndex ----------

const INDEX_VERSION: u32 = 1;
const MAX_ENTRIES: usize = 8_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SizeEntry {
    pub dev: u64,
    pub ino: u64,
    pub mtime: i64,
    #[serde(default)]
    pub head: Option<String>,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SizeIndex {
    pub version: u32,
    pub last_event_id: u64,
    pub watched_roots: Vec<PathBuf>,
    pub entries: HashMap<PathBuf, SizeEntry>,
    #[serde(skip)]
    scan_gen: u64,
}

/// Token linking a scan's `begin_scan`, `put_for`, and `finish_scan` calls so
/// concurrent scans cannot stamp stale sizes under a newer FSEvents cursor.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScanToken {
    pub event_id: u64,
    pub generation: u64,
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

fn index_path() -> PathBuf {
    let dir = directories::ProjectDirs::from("no", "ogard", "tidegauge")
        .map(|p| p.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/tidegauge-{}", unsafe { libc::getuid() })));
    let _ = std::fs::create_dir_all(&dir);
    dir.join("cleanup-size-index.json")
}

fn global_index() -> &'static Mutex<SizeIndex> {
    static INDEX: OnceLock<Mutex<SizeIndex>> = OnceLock::new();
    INDEX.get_or_init(|| Mutex::new(load_from(&index_path())))
}

pub fn load_from(path: &Path) -> SizeIndex {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<SizeIndex>(&b).ok())
        .filter(|i| i.version == INDEX_VERSION)
        .unwrap_or_else(|| SizeIndex { version: INDEX_VERSION, ..Default::default() })
}

pub fn save_to(path: &Path, idx: &SizeIndex) {
    let lock_path = path.with_extension("json.lock");
    let lock_file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock_path).ok();
    if let Some(ref f) = lock_file {
        flock_retry(f.as_raw_fd(), libc::LOCK_EX);
    }
    // Never overwrite a newer on-disk cursor written by a concurrent CLI/MCP process.
    let disk = load_from(path);
    if disk.last_event_id > idx.last_event_id {
        if let Some(ref f) = lock_file {
            flock_retry(f.as_raw_fd(), libc::LOCK_UN);
        }
        return;
    }
    let mut trimmed = idx.clone();
    trimmed.version = INDEX_VERSION;
    if trimmed.entries.len() > MAX_ENTRIES {
        trimmed.entries.clear();
    }
    if let Ok(bytes) = serde_json::to_vec(&trimmed) {
        let tmp = path.with_extension("json.tmp");
        if let Ok(mut f) = std::fs::File::create(&tmp) {
            if f.write_all(&bytes).is_ok() && f.sync_all().is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }
    if let Some(ref f) = lock_file {
        flock_retry(f.as_raw_fd(), libc::LOCK_UN);
    }
}

/// Whether a directory change at `changed` may have altered sizes under `entry`
/// (either a descendant write inside `entry`, or a replacement of an ancestor).
pub fn overlaps(entry: &Path, changed: &Path) -> bool {
    changed.starts_with(entry) || entry.starts_with(changed)
}

/// Apply an FSEvents `Changes` batch to an index, dropping any entry that
/// overlaps a changed folder (or clearing all entries when events were lost).
pub fn apply_changes(idx: &mut SizeIndex, changes: &Changes) {
    if changes.lost {
        idx.entries.clear();
        return;
    }
    if changes.paths.is_empty() && changes.rescan_dirs.is_empty() {
        return;
    }
    idx.entries.retain(|path, _| {
        !changes.paths.iter().any(|c| overlaps(path, c))
            && !changes.rescan_dirs.iter().any(|c| overlaps(path, c))
    });
}

/// Prepare the shared size index for a scan over `roots`. Returns a scan token
/// so `put_for` / `finish_scan` can guard against concurrent scan races.
pub fn begin_scan(roots: &[PathBuf]) -> ScanToken {
    let scan_id = current_id();
    let mut watch: Vec<PathBuf> = roots
        .iter()
        .filter(|r| r.is_dir())
        .map(|r| std::fs::canonicalize(r).unwrap_or_else(|_| r.clone()))
        .collect();
    watch.sort();
    watch.dedup();

    let (my_gen, prev_event_id, prev_roots) = {
        let mut idx = global_index().lock().unwrap();
        // Refresh from disk if another process advanced the cursor since load.
        let disk = load_from(&index_path());
        if disk.last_event_id > idx.last_event_id {
            let gen = idx.scan_gen;
            *idx = disk;
            idx.scan_gen = gen;
        }
        idx.scan_gen = idx.scan_gen.wrapping_add(1);
        (idx.scan_gen, idx.last_event_id, idx.watched_roots.clone())
    };

    let can_replay = prev_event_id > 0 && prev_event_id <= scan_id && !watch.is_empty() && !prev_roots.is_empty();
    // Run FSEvents replay OUTSIDE the global index mutex so concurrent UI reads never stall.
    let replayed = if can_replay {
        changes_since(&watch, prev_event_id, scan_id, Duration::from_secs(3))
    } else {
        None
    };

    let mut idx = global_index().lock().unwrap();
    if idx.scan_gen != my_gen {
        return ScanToken { event_id: scan_id, generation: my_gen };
    }
    if can_replay {
        // Keep only entries covered by BOTH the previous watched roots and the
        // current replayed roots so shrinking watch roots never leaves stale entries.
        idx.entries.retain(|p, _| {
            prev_roots.iter().any(|r| p.starts_with(r)) && watch.iter().any(|r| p.starts_with(r))
        });
        match replayed {
            Some(ch) => apply_changes(&mut idx, &ch),
            None => idx.entries.clear(),
        }
    } else if scan_id > 0 {
        idx.entries.clear();
    }
    idx.watched_roots = watch;
    ScanToken { event_id: scan_id, generation: my_gen }
}

/// Lookup a cached size when device, inode, root mtime, and HEAD all match.
pub fn get(path: &Path, dev: u64, ino: u64, mtime: i64, head: &Option<String>) -> Option<u64> {
    let idx = global_index().lock().unwrap();
    let e = idx.entries.get(path)?;
    (e.dev == dev && e.ino == ino && e.mtime == mtime && &e.head == head).then_some(e.bytes)
}

/// Record a freshly measured folder size only if `token` is still the active scan.
pub fn put_for(token: ScanToken, path: PathBuf, entry: SizeEntry) {
    let mut idx = global_index().lock().unwrap();
    if idx.scan_gen != token.generation {
        return;
    }
    if idx.entries.len() >= MAX_ENTRIES {
        idx.entries.clear();
    }
    idx.entries.insert(path, entry);
}

/// Drop cached entries overlapping `path` (after removing or restoring it).
pub fn invalidate(path: &Path) {
    let mut idx = global_index().lock().unwrap();
    let canon = std::fs::canonicalize(path).ok();
    idx.entries.retain(|p, _| {
        !overlaps(p, path) && canon.as_deref().is_none_or(|c| !overlaps(p, c))
    });
}

/// Advance the event cursor to `token.event_id` and persist the index to disk
/// (skipped if a newer scan superseded `token`).
pub fn finish_scan(token: ScanToken) {
    let snapshot = {
        let mut idx = global_index().lock().unwrap();
        if idx.scan_gen != token.generation {
            return;
        }
        if token.event_id > idx.last_event_id {
            idx.last_event_id = token.event_id;
        }
        idx.clone()
    };
    save_to(&index_path(), &snapshot);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::test_support::temp;

    #[test]
    fn apply_changes_invalidates_deep_writes_and_keeps_siblings() {
        let mut idx = SizeIndex { version: INDEX_VERSION, ..Default::default() };
        let entry = SizeEntry { dev: 1, ino: 2, mtime: 100, head: Some("abc".into()), bytes: 5000 };
        idx.entries.insert(PathBuf::from("/Users/u/Dev/repoA/target"), entry.clone());
        idx.entries.insert(PathBuf::from("/Users/u/Dev/repoB/target"), entry.clone());

        let ch = Changes {
            paths: vec![PathBuf::from("/Users/u/Dev/repoA/target/debug/deps")],
            rescan_dirs: vec![],
            lost: false,
        };
        apply_changes(&mut idx, &ch);
        assert!(!idx.entries.contains_key(Path::new("/Users/u/Dev/repoA/target")), "deep write inside target invalidates it");
        assert!(idx.entries.contains_key(Path::new("/Users/u/Dev/repoB/target")), "sibling repo stays cached");

        apply_changes(&mut idx, &Changes { lost: true, ..Default::default() });
        assert!(idx.entries.is_empty(), "lost journal clears all");
    }

    #[test]
    fn index_persists_across_reloads() {
        let dir = temp("fsidx");
        let file = dir.join("idx.json");
        let mut idx = SizeIndex {
            version: INDEX_VERSION,
            last_event_id: 42,
            watched_roots: vec![dir.clone()],
            entries: HashMap::new(),
            ..Default::default()
        };
        idx.entries.insert(
            dir.join("target"),
            SizeEntry { dev: 7, ino: 9, mtime: 123, head: None, bytes: 999 },
        );
        save_to(&file, &idx);
        let loaded = load_from(&file);
        assert_eq!(loaded.last_event_id, 42);
        assert_eq!(loaded.entries.get(&dir.join("target")).unwrap().bytes, 999);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn current_event_id_is_nonzero_and_replay_terminates() {
        let dir = temp("fsevents-live");
        let before = current_id();
        assert!(before > 0);
        std::fs::write(dir.join("hello.txt"), b"hi").unwrap();
        let after = current_id();
        let ch = changes_since(&[dir], before, after, Duration::from_secs(3));
        assert!(ch.is_some(), "historical FSEvents replay should finish within timeout");
    }
}
