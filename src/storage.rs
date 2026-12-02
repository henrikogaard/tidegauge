//! Metadata-only, descriptor-relative scan. Never follows links or reads file contents.
use crate::locale::text as l;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

const FOLDER_MAX_VISITED: u64 = 500_000;
const DISK_MAX_VISITED: u64 = 4_000_000;
const MAX_DEPTH: usize = 64;
const FOLDER_MAX_CHILDREN: usize = 80;
const DISK_MAX_CHILDREN: usize = 48;
const MAX_TRACKED_DIRS: usize = 64_000;
/// On whole-disk scans, omit per-directory drill-down maps for tiny leaf
/// folders (< 1 MiB) beyond depth 3 so RAM stays low while every parent total
/// remains 100% exact.
const DISK_MIN_RETAINED_DIR_BYTES: u64 = 1_048_576;

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub path: PathBuf,
    pub logical: u64,
    pub allocated: u64,
    pub mtime: Option<i64>,
    pub files: u64,
    pub is_dir: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub root: PathBuf,
    /// True when scanning an entire mounted volume (such as `/` or `/Volumes/Data`).
    pub whole_disk: bool,
    /// Volume display name (e.g. `"Macintosh HD"`, `"Data"`) when `whole_disk` is true.
    pub volume_name: Option<String>,
    /// Disk capacity snapshot captured when starting a whole-volume scan.
    pub volume_capacity: Option<crate::metrics::VolumeCapacity>,
    pub files: u64,
    pub logical: u64,
    pub allocated: u64,
    pub skipped: u64,
    pub errors: u64,
    pub limited: bool,
    pub cancelled: bool,
    pub finished: bool,
    pub folders: Vec<Item>,
    pub largest: Vec<Item>,
    /// Direct children (subfolders with recursive totals + direct files) keyed
    /// by parent folder path, for instant drill-down and Storage Map browsing.
    pub children: HashMap<PathBuf, Vec<Item>>,
    pub error: Option<String>,
}

impl Progress {
    /// Direct children of `dir`, falling back to top-level `folders` if `dir`
    /// is `root` and `children` hasn't been finalized yet (mid-scan).
    pub fn children_of(&self, dir: &Path) -> &[Item] {
        if let Some(list) = self.children.get(dir) {
            return list;
        }
        if dir == self.root {
            return &self.folders;
        }
        &[]
    }

    /// Unaccounted used disk space on a finished volume scan: APFS local
    /// snapshots, macOS purgeable space, other users' data, and folders
    /// protected by macOS privacy controls (Full Disk Access).
    pub fn hidden_space(&self) -> u64 {
        if !self.whole_disk || !self.finished || self.cancelled || self.limited {
            return 0;
        }
        let Some(cap) = self.volume_capacity else {
            return 0;
        };
        cap.used_allocated().saturating_sub(self.allocated)
    }

    /// Friendly label for `self.root` (`Macintosh HD` for `/`, volume name for
    /// `/Volumes/<name>`, or shortened path otherwise).
    pub fn root_label(&self) -> String {
        if let Some(name) = &self.volume_name {
            return name.clone();
        }
        crate::processes::path_summary(&self.root.display().to_string())
    }

    /// Remove a trashed file from cached scan views so the UI reflects it
    /// immediately without waiting for a full rescan.
    pub fn remove_item(&mut self, path: &Path) {
        let mut removed_alloc = 0u64;
        let mut removed_logic = 0u64;
        let mut found = false;
        if let Some(pos) = self.largest.iter().position(|i| i.path == path) {
            let it = self.largest.remove(pos);
            removed_alloc = it.allocated;
            removed_logic = it.logical;
            found = true;
        }
        if let Some(parent) = path.parent() {
            if let Some(list) = self.children.get_mut(parent) {
                if let Some(pos) = list.iter().position(|i| i.path == path) {
                    let it = list.remove(pos);
                    if !found {
                        removed_alloc = it.allocated;
                        removed_logic = it.logical;
                        found = true;
                    }
                }
            }
        }
        if found {
            self.files = self.files.saturating_sub(1);
            self.allocated = self.allocated.saturating_sub(removed_alloc);
            self.logical = self.logical.saturating_sub(removed_logic);
            // Update ancestor folder entries in `children` and `folders`.
            let mut cur = path.parent();
            while let Some(dir) = cur {
                if let Some(gp) = dir.parent() {
                    if let Some(list) = self.children.get_mut(gp) {
                        if let Some(entry) = list.iter_mut().find(|i| i.path == dir) {
                            entry.allocated = entry.allocated.saturating_sub(removed_alloc);
                            entry.logical = entry.logical.saturating_sub(removed_logic);
                            entry.files = entry.files.saturating_sub(1);
                        }
                    }
                }
                if let Some(f) = self.folders.iter_mut().find(|i| i.path == dir) {
                    f.allocated = f.allocated.saturating_sub(removed_alloc);
                    f.logical = f.logical.saturating_sub(removed_logic);
                    f.files = f.files.saturating_sub(1);
                }
                if dir == self.root {
                    break;
                }
                cur = dir.parent();
            }
        }
    }
}

/// True when `path` is `/` or a real mounted volume directly under `/Volumes`.
pub fn is_volume_root(path: &Path) -> bool {
    if path == Path::new("/") {
        return true;
    }
    path.parent() == Some(Path::new("/Volumes"))
        && std::fs::symlink_metadata(path)
            .map(|m| m.is_dir() && !m.file_type().is_symlink())
            .unwrap_or(false)
}

/// Top-level or exact paths under `/` that are virtual mounts, other volumes,
/// or APFS firmlink duplicates of `/` itself (`/System/Volumes/Data`).
pub(crate) fn should_skip_system_path(root: &Path, child: &Path) -> bool {
    if root != Path::new("/") {
        return false;
    }
    matches!(
        child.to_str(),
        Some(
            "/Volumes"
                | "/System/Volumes"
                | "/dev"
                | "/Network"
                | "/.vol"
                | "/home"
                | "/net"
        )
    )
}

pub fn is_installer(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("dmg" | "pkg" | "iso" | "xip" | "mpkg")
    )
}

pub fn is_media_or_archive(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some(
            "mov"
                | "mp4"
                | "mkv"
                | "avi"
                | "m4v"
                | "webm"
                | "wav"
                | "aiff"
                | "flac"
                | "zip"
                | "tar"
                | "gz"
                | "tgz"
                | "xz"
                | "bz2"
                | "7z"
                | "rar"
                | "zst"
        )
    )
}

pub fn observed_totals(p: &Progress) -> Option<(u64, u64, u64)> {
    if p.error.is_some()
        || (p.files == 0 && (p.errors > 0 || p.skipped > 0 || p.limited || p.cancelled))
    {
        None
    } else {
        Some((p.files, p.allocated, p.logical))
    }
}

#[derive(Clone)]
pub struct Scan {
    pub progress: Arc<Mutex<Progress>>,
    pub cancel: Arc<AtomicBool>,
}
impl Drop for Scan {
    fn drop(&mut self) {
        if Arc::strong_count(&self.cancel) <= 2 {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }
}

struct Directory(*mut libc::DIR);
unsafe impl Send for Directory {}
impl Drop for Directory {
    fn drop(&mut self) {
        unsafe {
            libc::closedir(self.0);
        }
    }
}

pub fn start(root: PathBuf) -> Scan {
    let whole_disk = is_volume_root(&root);
    let volume_name = if whole_disk {
        if root == Path::new("/") {
            Some(crate::metrics::boot_volume_name())
        } else {
            root.file_name().map(|n| n.to_string_lossy().into_owned())
        }
    } else {
        None
    };
    let volume_capacity = if whole_disk {
        crate::metrics::volume_capacity(&root)
    } else {
        None
    };
    let progress = Arc::new(Mutex::new(Progress {
        root: root.clone(),
        whole_disk,
        volume_name,
        volume_capacity,
        ..Default::default()
    }));
    let cancel = Arc::new(AtomicBool::new(false));
    let result = Scan {
        progress: progress.clone(),
        cancel: cancel.clone(),
    };
    std::thread::spawn(move || {
        let data = walk(&root, &cancel, &progress);
        *progress.lock().unwrap() = data;
    });
    result
}

fn enable_no_hydration() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
        }
        // Refuse hydration on this scanner thread, including directory placeholders.
        unsafe { setiopolicy_np(3, 1, 1) == 0 }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

fn open_dir(parent: i32, name: &CStr) -> Option<Directory> {
    let fd = unsafe {
        libc::openat(
            parent,
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return None;
    }
    let dir = unsafe { libc::fdopendir(fd) };
    if dir.is_null() {
        unsafe {
            libc::close(fd);
        }
        None
    } else {
        Some(Directory(dir))
    }
}

fn max_opt(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    }
}

fn sort_and_cap(items: &mut Vec<Item>, limit: usize) {
    items.sort_by(|a, b| {
        b.allocated
            .cmp(&a.allocated)
            .then_with(|| a.path.cmp(&b.path))
    });
    items.truncate(limit);
}

fn push_largest(largest: &mut Vec<Item>, item: Item, limit: usize) {
    if largest.len() < limit || largest.last().is_some_and(|last| item.allocated > last.allocated) {
        largest.push(item);
        sort_and_cap(largest, limit);
    }
}

fn allowed_devices(root: &Path, root_dev: libc::dev_t) -> Vec<libc::dev_t> {
    let mut devs = vec![root_dev];
    #[cfg(target_os = "macos")]
    if root == Path::new("/") {
        let mut data_st = unsafe { std::mem::zeroed::<libc::stat>() };
        if unsafe { libc::stat(c"/System/Volumes/Data".as_ptr(), &mut data_st) } == 0
            && data_st.st_dev != root_dev
        {
            devs.push(data_st.st_dev);
        }
    }
    devs
}

struct Frame {
    dir: Directory,
    fd: i32,
    path: PathBuf,
    depth: usize,
    allocated: u64,
    logical: u64,
    files: u64,
    mtime: Option<i64>,
    children: Vec<Item>,
}

struct SubtreeOutput {
    root_item: Item,
    files: u64,
    allocated: u64,
    logical: u64,
    skipped: u64,
    errors: u64,
    limited: bool,
    cancelled: bool,
    children: HashMap<PathBuf, Vec<Item>>,
    largest: Vec<Item>,
}

#[allow(clippy::too_many_arguments)]
fn walk_subtree(
    scan_root: &Path,
    start_dir: Directory,
    start_path: PathBuf,
    start_depth: usize,
    start_mtime: Option<i64>,
    whole_disk: bool,
    allowed_devs: &[libc::dev_t],
    max_visited: u64,
    visited_counter: &AtomicU64,
    cancel: &AtomicBool,
    shared_hardlinks: &Mutex<HashSet<(libc::dev_t, libc::ino_t)>>,
    mut on_tick: impl FnMut(u64, u64, u64, u64, u64, u64),
) -> SubtreeOutput {
    let max_children = if whole_disk {
        DISK_MAX_CHILDREN
    } else {
        FOLDER_MAX_CHILDREN
    };
    let start_fd = unsafe { libc::dirfd(start_dir.0) };
    let mut stack = vec![Frame {
        dir: start_dir,
        fd: start_fd,
        path: start_path.clone(),
        depth: start_depth,
        allocated: 0,
        logical: 0,
        files: 0,
        mtime: start_mtime,
        children: Vec::new(),
    }];
    let mut children_map: HashMap<PathBuf, Vec<Item>> = HashMap::new();
    let mut largest: Vec<Item> = Vec::new();
    let mut files = 0u64;
    let mut allocated = 0u64;
    let mut logical = 0u64;
    let mut skipped = 0u64;
    let mut errors = 0u64;
    let mut limited = false;
    let mut cancelled = false;
    let mut local_visited = 0u64;
    let mut root_item = Item {
        path: start_path,
        mtime: start_mtime,
        is_dir: true,
        ..Default::default()
    };

    let finish_frame = |mut frame: Frame,
                        stack: &mut Vec<Frame>,
                        children_map: &mut HashMap<PathBuf, Vec<Item>>,
                        root_item: &mut Item| {
        sort_and_cap(&mut frame.children, max_children);
        let retain = !frame.children.is_empty()
            && (!whole_disk
                || frame.depth <= 3
                || frame.allocated >= DISK_MIN_RETAINED_DIR_BYTES)
            && children_map.len() < MAX_TRACKED_DIRS;
        if retain {
            children_map.insert(frame.path.clone(), frame.children);
        }
        let item = Item {
            path: frame.path,
            logical: frame.logical,
            allocated: frame.allocated,
            mtime: frame.mtime,
            files: frame.files,
            is_dir: true,
        };
        if let Some(parent) = stack.last_mut() {
            parent.allocated = parent.allocated.saturating_add(item.allocated);
            parent.logical = parent.logical.saturating_add(item.logical);
            parent.files = parent.files.saturating_add(item.files);
            parent.mtime = max_opt(parent.mtime, item.mtime);
            parent.children.push(item);
            if parent.children.len() >= max_children * 2 {
                sort_and_cap(&mut parent.children, max_children);
            }
        } else {
            *root_item = item;
        }
    };

    let tick_stride = if whole_disk { 2_000 } else { 250 };

    while !stack.is_empty() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let next_entry = {
            let frame = stack.last_mut().unwrap();
            #[cfg(target_os = "macos")]
            unsafe {
                *libc::__error() = 0;
            }
            let ent = unsafe { libc::readdir(frame.dir.0) };
            if ent.is_null() {
                #[cfg(target_os = "macos")]
                if unsafe { *libc::__error() } != 0 {
                    errors += 1;
                }
                None
            } else {
                let name = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) };
                Some(name.to_bytes().to_vec())
            }
        };

        let Some(name_bytes) = next_entry else {
            let frame = stack.pop().unwrap();
            finish_frame(frame, &mut stack, &mut children_map, &mut root_item);
            continue;
        };

        if name_bytes == b"." || name_bytes == b".." {
            continue;
        }

        let prev_visited = visited_counter.fetch_add(1, Ordering::Relaxed);
        if prev_visited >= max_visited {
            limited = true;
            break;
        }
        local_visited += 1;

        let Ok(name_cstr) = CString::new(name_bytes.as_slice()) else {
            errors += 1;
            continue;
        };
        let (fd, child, depth) = {
            let frame = stack.last().unwrap();
            (
                frame.fd,
                frame.path.join(std::ffi::OsStr::from_bytes(&name_bytes)),
                frame.depth,
            )
        };

        if should_skip_system_path(scan_root, &child) {
            skipped += 1;
            continue;
        }

        let mut st = unsafe { std::mem::zeroed::<libc::stat>() };
        if unsafe { libc::fstatat(fd, name_cstr.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) }
            != 0
        {
            errors += 1;
            continue;
        }
        if !allowed_devs.contains(&st.st_dev) {
            skipped += 1;
            continue;
        }
        // SF_DATALESS: do not traverse or hydrate cloud placeholders.
        #[cfg(target_os = "macos")]
        if st.st_flags & 0x40000000 != 0 {
            skipped += 1;
            continue;
        }

        match st.st_mode & libc::S_IFMT {
            libc::S_IFDIR => {
                if depth >= MAX_DEPTH {
                    limited = true;
                    skipped += 1;
                } else if let Some(sub) = open_dir(fd, &name_cstr) {
                    let sub_fd = unsafe { libc::dirfd(sub.0) };
                    let mut actual = unsafe { std::mem::zeroed::<libc::stat>() };
                    if unsafe { libc::fstat(sub_fd, &mut actual) } != 0
                        || actual.st_dev != st.st_dev
                        || actual.st_ino != st.st_ino
                    {
                        errors += 1;
                    } else {
                        stack.push(Frame {
                            dir: sub,
                            fd: sub_fd,
                            path: child,
                            depth: depth + 1,
                            allocated: 0,
                            logical: 0,
                            files: 0,
                            mtime: Some(st.st_mtime),
                            children: Vec::new(),
                        });
                    }
                } else {
                    errors += 1;
                }
            }
            libc::S_IFREG => {
                if st.st_nlink > 1 {
                    let inserted = shared_hardlinks
                        .lock()
                        .unwrap()
                        .insert((st.st_dev, st.st_ino));
                    if !inserted {
                        skipped += 1;
                        if local_visited % tick_stride == 0 {
                            on_tick(local_visited, files, allocated, logical, errors, skipped);
                        }
                        continue;
                    }
                }
                let f_logical = st.st_size.max(0) as u64;
                let f_allocated = (st.st_blocks.max(0) as u64).saturating_mul(512);
                let mtime = Some(st.st_mtime);
                files += 1;
                logical = logical.saturating_add(f_logical);
                allocated = allocated.saturating_add(f_allocated);

                let file_item = Item {
                    path: child,
                    logical: f_logical,
                    allocated: f_allocated,
                    mtime,
                    files: 1,
                    is_dir: false,
                };
                let frame = stack.last_mut().unwrap();
                frame.allocated = frame.allocated.saturating_add(f_allocated);
                frame.logical = frame.logical.saturating_add(f_logical);
                frame.files = frame.files.saturating_add(1);
                frame.mtime = max_opt(frame.mtime, mtime);
                frame.children.push(file_item.clone());
                if frame.children.len() >= max_children * 2 {
                    sort_and_cap(&mut frame.children, max_children);
                }
                push_largest(&mut largest, file_item, 200);
            }
            _ => skipped += 1,
        }

        if local_visited % tick_stride == 0 {
            on_tick(local_visited, files, allocated, logical, errors, skipped);
        }
    }

    // Unwind any open frames if cancelled or capped so partial totals bubble cleanly.
    while let Some(frame) = stack.pop() {
        finish_frame(frame, &mut stack, &mut children_map, &mut root_item);
    }

    SubtreeOutput {
        root_item,
        files,
        allocated,
        logical,
        skipped,
        errors,
        limited,
        cancelled,
        children: children_map,
        largest,
    }
}

fn walk(root: &Path, cancel: &AtomicBool, progress: &Mutex<Progress>) -> Progress {
    let whole_disk = is_volume_root(root);
    let volume_name = if whole_disk {
        if root == Path::new("/") {
            Some(crate::metrics::boot_volume_name())
        } else {
            root.file_name().map(|n| n.to_string_lossy().into_owned())
        }
    } else {
        None
    };
    let volume_capacity = if whole_disk {
        crate::metrics::volume_capacity(root)
    } else {
        None
    };

    if whole_disk {
        walk_whole_disk(root, volume_name, volume_capacity, cancel, progress)
    } else {
        walk_with_progress(root, cancel, |data| {
            *progress.lock().unwrap() = data.clone()
        })
    }
}

fn top_level_priority(path: &Path) -> u8 {
    match path.file_name().and_then(|n| n.to_str()) {
        Some("Users") => 0,
        Some("Applications") => 1,
        Some("System") => 2,
        Some("Library") => 3,
        Some("opt") => 4,
        Some("private") => 5,
        _ => 6,
    }
}

/// Parallel whole-volume scan: lists the volume root once, then walks top-level
/// subtrees across up to 4 worker threads with per-thread hydration refusal.
fn walk_whole_disk(
    root: &Path,
    volume_name: Option<String>,
    volume_capacity: Option<crate::metrics::VolumeCapacity>,
    cancel: &AtomicBool,
    progress: &Mutex<Progress>,
) -> Progress {
    let mut data = Progress {
        root: root.to_path_buf(),
        whole_disk: true,
        volume_name: volume_name.clone(),
        volume_capacity,
        ..Default::default()
    };
    if !enable_no_hydration() {
        data.error = Some(
            l(
                "Cloud-download protection could not be enabled. The scan was not started.",
                "Beskyttelse mot skynedlasting kunne ikke aktiveres. Skanningen ble ikke startet.",
            )
            .into(),
        );
        data.finished = true;
        return data;
    }
    let Some(name) = CString::new(root.as_os_str().as_bytes()).ok() else {
        data.error = Some(l("The folder path is invalid.", "Mappestien er ugyldig.").into());
        data.finished = true;
        return data;
    };
    let Some(dir) = open_dir(libc::AT_FDCWD, &name) else {
        data.error = Some(
            l(
                "The folder could not be opened. Check access permissions.",
                "Mappen kunne ikke åpnes. Kontroller tilgangstillatelsene.",
            )
            .into(),
        );
        data.finished = true;
        return data;
    };
    let fd = unsafe { libc::dirfd(dir.0) };
    let mut root_stat = unsafe { std::mem::zeroed::<libc::stat>() };
    if unsafe { libc::fstat(fd, &mut root_stat) } != 0 {
        data.errors += 1;
        data.error = Some(
            l(
                "The folder's metadata could not be read.",
                "Mappens metadata kunne ikke leses.",
            )
            .into(),
        );
        data.finished = true;
        return data;
    }
    let allowed_devs = allowed_devices(root, root_stat.st_dev);
    let shared_hardlinks: Mutex<HashSet<(libc::dev_t, libc::ino_t)>> = Mutex::new(HashSet::new());

    // First pass: enumerate direct children of the volume root.
    let mut top_dirs: Vec<(Directory, PathBuf, Option<i64>)> = Vec::new();
    let mut root_direct_files: Vec<Item> = Vec::new();
    let mut root_files = 0u64;
    let mut root_allocated = 0u64;
    let mut root_logical = 0u64;
    let mut root_errors = 0u64;
    let mut root_skipped = 0u64;

    loop {
        if cancel.load(Ordering::Relaxed) {
            data.cancelled = true;
            data.finished = true;
            return data;
        }
        #[cfg(target_os = "macos")]
        unsafe {
            *libc::__error() = 0;
        }
        let ent = unsafe { libc::readdir(dir.0) };
        if ent.is_null() {
            #[cfg(target_os = "macos")]
            if unsafe { *libc::__error() } != 0 {
                root_errors += 1;
            }
            break;
        }
        let ent_name = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) };
        let bytes = ent_name.to_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        let child = root.join(std::ffi::OsStr::from_bytes(bytes));
        if should_skip_system_path(root, &child) {
            root_skipped += 1;
            continue;
        }
        let mut st = unsafe { std::mem::zeroed::<libc::stat>() };
        if unsafe { libc::fstatat(fd, ent_name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0
        {
            root_errors += 1;
            continue;
        }
        if !allowed_devs.contains(&st.st_dev) {
            root_skipped += 1;
            continue;
        }
        #[cfg(target_os = "macos")]
        if st.st_flags & 0x40000000 != 0 {
            root_skipped += 1;
            continue;
        }
        match st.st_mode & libc::S_IFMT {
            libc::S_IFDIR => {
                if let Some(sub) = open_dir(fd, ent_name) {
                    let mut actual = unsafe { std::mem::zeroed::<libc::stat>() };
                    if unsafe { libc::fstat(libc::dirfd(sub.0), &mut actual) } != 0
                        || actual.st_dev != st.st_dev
                        || actual.st_ino != st.st_ino
                    {
                        root_errors += 1;
                    } else {
                        top_dirs.push((sub, child, Some(st.st_mtime)));
                    }
                } else {
                    root_errors += 1;
                }
            }
            libc::S_IFREG => {
                if st.st_nlink > 1
                    && !shared_hardlinks
                        .lock()
                        .unwrap()
                        .insert((st.st_dev, st.st_ino))
                {
                    root_skipped += 1;
                    continue;
                }
                let f_logical = st.st_size.max(0) as u64;
                let f_allocated = (st.st_blocks.max(0) as u64).saturating_mul(512);
                root_files += 1;
                root_logical = root_logical.saturating_add(f_logical);
                root_allocated = root_allocated.saturating_add(f_allocated);
                let item = Item {
                    path: child,
                    logical: f_logical,
                    allocated: f_allocated,
                    mtime: Some(st.st_mtime),
                    files: 1,
                    is_dir: false,
                };
                push_largest(&mut data.largest, item.clone(), 200);
                root_direct_files.push(item);
            }
            _ => root_skipped += 1,
        }
    }
    drop(dir);

    // Queue heavy macOS system/user folders first so all workers stay balanced.
    top_dirs.sort_by(|a, b| {
        top_level_priority(&a.1)
            .cmp(&top_level_priority(&b.1))
            .then_with(|| a.1.cmp(&b.1))
    });

    struct LiveState {
        last_publish: Instant,
        per_top: HashMap<PathBuf, (u64, u64, u64, u64, u64)>,
    }
    let live = Mutex::new(LiveState {
        last_publish: Instant::now() - Duration::from_secs(1),
        per_top: HashMap::new(),
    });

    let queue = Mutex::new(VecDeque::from(top_dirs));
    let visited_counter = AtomicU64::new(0);
    let results: Mutex<Vec<SubtreeOutput>> = Mutex::new(Vec::new());
    let worker_error: Mutex<Option<String>> = Mutex::new(None);
    let workers = 4usize.min(queue.lock().unwrap().len()).max(1);

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let queue = &queue;
            let results = &results;
            let live = &live;
            let visited_counter = &visited_counter;
            let shared_hardlinks = &shared_hardlinks;
            let allowed_devs = &allowed_devs;
            let worker_error = &worker_error;
            let volume_name = &volume_name;
            scope.spawn(move || {
                if !enable_no_hydration() {
                    let mut err = worker_error.lock().unwrap();
                    if err.is_none() {
                        *err = Some(
                            l(
                                "Cloud-download protection could not be enabled. The scan was not started.",
                                "Beskyttelse mot skynedlasting kunne ikke aktiveres. Skanningen ble ikke startet.",
                            )
                            .into(),
                        );
                    }
                    cancel.store(true, Ordering::Relaxed);
                    return;
                }
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let task = queue.lock().unwrap().pop_front();
                    let Some((sub_dir, sub_path, sub_mtime)) = task else {
                        break;
                    };
                    let tick_path = sub_path.clone();
                    let out = walk_subtree(
                        root,
                        sub_dir,
                        sub_path.clone(),
                        1,
                        sub_mtime,
                        true,
                        allowed_devs,
                        DISK_MAX_VISITED,
                        visited_counter,
                        cancel,
                        shared_hardlinks,
                        |_v, f, alloc, logic, errs, skips| {
                            let mut st = live.lock().unwrap();
                            st.per_top.insert(tick_path.clone(), (f, alloc, logic, errs, skips));
                            if st.last_publish.elapsed() >= Duration::from_millis(200) {
                                st.last_publish = Instant::now();
                                let mut snap = Progress {
                                    root: root.to_path_buf(),
                                    whole_disk: true,
                                    volume_name: volume_name.clone(),
                                    volume_capacity,
                                    files: root_files,
                                    allocated: root_allocated,
                                    logical: root_logical,
                                    errors: root_errors,
                                    skipped: root_skipped,
                                    ..Default::default()
                                };
                                let mut folders: Vec<Item> = Vec::with_capacity(st.per_top.len());
                                for (p, (tf, ta, tl, te, ts)) in &st.per_top {
                                    snap.files = snap.files.saturating_add(*tf);
                                    snap.allocated = snap.allocated.saturating_add(*ta);
                                    snap.logical = snap.logical.saturating_add(*tl);
                                    snap.errors = snap.errors.saturating_add(*te);
                                    snap.skipped = snap.skipped.saturating_add(*ts);
                                    folders.push(Item {
                                        path: p.clone(),
                                        logical: *tl,
                                        allocated: *ta,
                                        mtime: None,
                                        files: *tf,
                                        is_dir: true,
                                    });
                                }
                                sort_and_cap(&mut folders, DISK_MAX_CHILDREN);
                                snap.folders = folders;
                                *progress.lock().unwrap() = snap;
                            }
                        },
                    );
                    {
                        let mut st = live.lock().unwrap();
                        st.per_top.insert(
                            sub_path,
                            (out.files, out.allocated, out.logical, out.errors, out.skipped),
                        );
                    }
                    results.lock().unwrap().push(out);
                }
            });
        }
    });

    data.files = root_files;
    data.allocated = root_allocated;
    data.logical = root_logical;
    data.errors = root_errors;
    data.skipped = root_skipped;
    data.error = worker_error.into_inner().unwrap();

    let mut root_children = root_direct_files;
    for out in results.into_inner().unwrap() {
        data.files = data.files.saturating_add(out.files);
        data.allocated = data.allocated.saturating_add(out.allocated);
        data.logical = data.logical.saturating_add(out.logical);
        data.errors = data.errors.saturating_add(out.errors);
        data.skipped = data.skipped.saturating_add(out.skipped);
        data.limited |= out.limited;
        data.cancelled |= out.cancelled;
        data.folders.push(out.root_item.clone());
        root_children.push(out.root_item);
        for item in out.largest {
            push_largest(&mut data.largest, item, 200);
        }
        for (dir_path, list) in out.children {
            if data.children.len() < MAX_TRACKED_DIRS {
                data.children.insert(dir_path, list);
            }
        }
    }
    sort_and_cap(&mut root_children, DISK_MAX_CHILDREN);
    if !root_children.is_empty() {
        data.children.insert(root.to_path_buf(), root_children);
    }
    data.folders.sort_by(|a, b| {
        b.allocated
            .cmp(&a.allocated)
            .then_with(|| a.path.cmp(&b.path))
    });
    data.finished = true;
    data
}

fn walk_with_progress(
    root: &Path,
    cancel: &AtomicBool,
    mut publish: impl FnMut(&Progress),
) -> Progress {
    let mut data = Progress {
        root: root.into(),
        ..Default::default()
    };
    if !enable_no_hydration() {
        data.error = Some(
            l(
                "Cloud-download protection could not be enabled. The scan was not started.",
                "Beskyttelse mot skynedlasting kunne ikke aktiveres. Skanningen ble ikke startet.",
            )
            .into(),
        );
        data.finished = true;
        return data;
    }
    let Some(name) = CString::new(root.as_os_str().as_bytes()).ok() else {
        data.error = Some(l("The folder path is invalid.", "Mappestien er ugyldig.").into());
        data.finished = true;
        return data;
    };
    let Some(dir) = open_dir(libc::AT_FDCWD, &name) else {
        data.error = Some(
            l(
                "The folder could not be opened. Check access permissions.",
                "Mappen kunne ikke åpnes. Kontroller tilgangstillatelsene.",
            )
            .into(),
        );
        data.finished = true;
        return data;
    };
    let mut root_stat = unsafe { std::mem::zeroed::<libc::stat>() };
    if unsafe { libc::fstat(libc::dirfd(dir.0), &mut root_stat) } != 0 {
        data.errors += 1;
        data.error = Some(
            l(
                "The folder's metadata could not be read.",
                "Mappens metadata kunne ikke leses.",
            )
            .into(),
        );
        data.finished = true;
        return data;
    }

    let allowed_devs = allowed_devices(root, root_stat.st_dev);
    let shared_hardlinks: Mutex<HashSet<(libc::dev_t, libc::ino_t)>> = Mutex::new(HashSet::new());
    let visited_counter = AtomicU64::new(0);

    let out = walk_subtree(
        root,
        dir,
        root.to_path_buf(),
        0,
        Some(root_stat.st_mtime),
        false,
        &allowed_devs,
        FOLDER_MAX_VISITED,
        &visited_counter,
        cancel,
        &shared_hardlinks,
        |_v, files, allocated, logical, errors, skipped| {
            data.files = files;
            data.allocated = allocated;
            data.logical = logical;
            data.errors = errors;
            data.skipped = skipped;
            publish(&data);
        },
    );

    data.files = out.files;
    data.allocated = out.allocated;
    data.logical = out.logical;
    data.skipped = out.skipped;
    data.errors = out.errors;
    data.limited = out.limited;
    data.cancelled = out.cancelled;
    data.largest = out.largest;
    data.children = out.children;
    data.folders = data
        .children
        .get(root)
        .cloned()
        .unwrap_or_default();
    data.finished = true;
    data
}

pub fn reveal(path: &Path) {
    if path.is_absolute() && path.exists() {
        if let Ok(mut child) = std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path)
            .spawn()
        {
            // Reap it, so it does not linger as a zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_sparse_files_and_cancellation_are_honest() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("tidegauge-storage-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Folder.app")).unwrap();
        std::fs::write(root.join("file"), vec![1u8; 4096]).unwrap();
        std::fs::hard_link(root.join("file"), root.join("hard")).unwrap();
        symlink(&root, root.join("cycle")).unwrap();
        let sparse = std::fs::File::create(root.join("Folder.app/sparse")).unwrap();
        sparse.set_len(1_000_000).unwrap();
        let p = Mutex::new(Progress::default());
        let d = walk(&root, &AtomicBool::new(false), &p);
        assert_eq!(d.files, 2);
        assert_eq!(d.logical, 1_004_096);
        assert!(d.allocated < d.logical);
        assert_eq!(d.skipped, 2);
        assert!(d.finished);
        let d = walk(&root, &AtomicBool::new(true), &p);
        assert!(d.cancelled);
        assert_eq!(d.files, 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mid_scan_cancellation_stops_after_real_traversal() {
        let root = std::env::temp_dir().join(format!(
            "tidegauge-storage-cancel-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        for i in 0..300 {
            std::fs::write(root.join(format!("f{i}")), [1u8]).unwrap();
        }
        let cancel = AtomicBool::new(false);
        let d = walk_with_progress(&root, &cancel, |_| {
            cancel.store(true, Ordering::Relaxed);
        });
        assert!(d.finished);
        assert!(d.cancelled);
        assert_eq!(d.files, 250);
        assert_eq!(d.logical, 250);
        assert_eq!(d.errors, 0);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 300);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "macos")]
    /// Files and placeholder folders, without listing a placeholder folder.
    fn provider_entries(root: &Path) -> Vec<(PathBuf, bool, u64, u64)> {
        use std::os::macos::fs::MetadataExt;
        let mut found = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let meta = std::fs::symlink_metadata(&path).unwrap();
                let dataless = meta.st_flags() & 0x40000000 != 0;
                if meta.is_dir() && !dataless {
                    pending.push(path);
                } else if meta.is_file() || meta.is_dir() {
                    found.push((path, dataless, meta.st_blocks(), meta.st_size()));
                }
            }
        }
        found.sort();
        found
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "Scans the provider-backed folder in TIDEGAUGE_PROVIDER_FIXTURE; needs genuinely offloaded files"]
    fn native_provider_placeholders_stay_offloaded() {
        let root = PathBuf::from(
            std::env::var_os("TIDEGAUGE_PROVIDER_FIXTURE")
                .expect("set TIDEGAUGE_PROVIDER_FIXTURE to an owned provider-backed folder"),
        );
        let before = provider_entries(&root);
        let offloaded: Vec<_> = before.iter().filter(|f| f.1).collect();
        let local: Vec<_> = before.iter().filter(|f| !f.1).collect();
        assert!(!offloaded.is_empty(), "fixture has no offloaded entries");
        assert!(offloaded.iter().all(|f| f.2 == 0));

        let p = Mutex::new(Progress::default());
        let d = walk(&root, &AtomicBool::new(false), &p);
        println!("before={before:#?}\nscan={d:#?}");

        assert!(d.finished);
        assert!(d.error.is_none());
        assert_eq!(d.errors, 0);
        assert_eq!(provider_entries(&root), before);
        assert_eq!(d.files, local.len() as u64);
        assert_eq!(d.skipped, offloaded.len() as u64);
        assert_eq!(d.logical, local.iter().map(|f| f.3).sum::<u64>());
        assert!(d
            .largest
            .iter()
            .all(|item| offloaded.iter().all(|f| f.0 != item.path)));
    }

    #[test]
    fn observed_totals_withhold_sizes_when_coverage_is_unknown() {
        let finished_empty = Progress {
            finished: true,
            ..Default::default()
        };
        assert_eq!(observed_totals(&finished_empty), Some((0, 0, 0)));

        let errored = Progress {
            finished: true,
            error: Some("unreadable".into()),
            ..Default::default()
        };
        assert_eq!(observed_totals(&errored), None);

        for data in [
            Progress {
                files: 0,
                errors: 1,
                ..Default::default()
            },
            Progress {
                files: 0,
                skipped: 1,
                ..Default::default()
            },
            Progress {
                files: 0,
                limited: true,
                ..Default::default()
            },
            Progress {
                files: 0,
                cancelled: true,
                ..Default::default()
            },
        ] {
            assert_eq!(observed_totals(&data), None);
        }

        let partial_known = Progress {
            files: 1,
            errors: 1,
            ..Default::default()
        };
        assert_eq!(observed_totals(&partial_known), Some((1, 0, 0)));

        let measured = Progress {
            files: 2,
            allocated: 4096,
            logical: 1000000,
            ..Default::default()
        };
        assert_eq!(observed_totals(&measured), Some((2, 4096, 1000000)));
    }

    #[test]
    fn drill_down_children_mtime_and_remove_item() {
        let root = std::env::temp_dir().join(format!(
            "tidegauge-storage-drill-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("alpha/nested")).unwrap();
        std::fs::write(root.join("alpha/nested/big.dmg"), vec![1u8; 8192]).unwrap();
        std::fs::write(root.join("alpha/note.txt"), vec![2u8; 4096]).unwrap();
        std::fs::write(root.join("top.zip"), vec![3u8; 4096]).unwrap();

        let p = Mutex::new(Progress::default());
        let mut d = walk(&root, &AtomicBool::new(false), &p);
        assert!(d.finished);
        assert_eq!(d.files, 3);
        let top_children = d.children_of(&root);
        assert_eq!(top_children.len(), 2);
        assert!(top_children[0].is_dir);
        assert_eq!(top_children[0].path, root.join("alpha"));
        assert_eq!(top_children[0].files, 2);
        assert!(top_children[0].mtime.is_some());

        let alpha_children = d.children_of(&root.join("alpha"));
        assert_eq!(alpha_children.len(), 2);
        let nested_children = d.children_of(&root.join("alpha/nested"));
        assert_eq!(nested_children.len(), 1);
        assert_eq!(nested_children[0].path, root.join("alpha/nested/big.dmg"));
        assert!(is_installer(&nested_children[0].path));
        assert!(is_media_or_archive(&root.join("top.zip")));

        let before_files = d.files;
        d.remove_item(&root.join("alpha/nested/big.dmg"));
        assert_eq!(d.files, before_files - 1);
        assert!(d.children_of(&root.join("alpha/nested")).is_empty());
        assert!(!d
            .largest
            .iter()
            .any(|i| i.path == root.join("alpha/nested/big.dmg")));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn whole_disk_skips_virtual_and_duplicate_mounts() {
        let root = Path::new("/");
        assert!(should_skip_system_path(root, Path::new("/System/Volumes")));
        assert!(should_skip_system_path(root, Path::new("/Volumes")));
        assert!(should_skip_system_path(root, Path::new("/dev")));
        assert!(!should_skip_system_path(root, Path::new("/Users")));
        assert!(!should_skip_system_path(root, Path::new("/Applications")));
        assert!(!should_skip_system_path(root, Path::new("/System")));
        assert!(!should_skip_system_path(root, Path::new("/opt")));
        assert!(!should_skip_system_path(root, Path::new("/private")));
        assert!(!should_skip_system_path(root, Path::new("/Library")));
        // Non-root scans never skip paths named like those.
        assert!(!should_skip_system_path(Path::new("/tmp"), Path::new("/Volumes")));
    }

    #[test]
    fn hidden_space_reports_unaccounted_allocated_disk_when_finished() {
        let cap = crate::metrics::VolumeCapacity {
            total: 1_000_000_000_000,
            statfs_free: 500_000_000_000,
            finder_free: 630_000_000_000,
            purgeable: 130_000_000_000,
        };
        let p = Progress {
            root: PathBuf::from("/"),
            whole_disk: true,
            volume_capacity: Some(cap),
            allocated: 320_000_000_000,
            finished: true,
            ..Default::default()
        };
        assert_eq!(p.hidden_space(), 180_000_000_000);

        // Mid-scan, cancelled, or limited scans never invent hidden space.
        assert_eq!(Progress { finished: false, ..p.clone() }.hidden_space(), 0);
        assert_eq!(Progress { cancelled: true, ..p.clone() }.hidden_space(), 0);
        assert_eq!(Progress { limited: true, ..p.clone() }.hidden_space(), 0);
        assert_eq!(Progress { whole_disk: false, ..p }.hidden_space(), 0);
    }
}
