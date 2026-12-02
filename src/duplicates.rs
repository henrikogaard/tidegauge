//! Exact duplicate file finder (3-pass: size → partial hash → full SHA-256).
//! Never hydrates cloud placeholders (`SF_DATALESS` + `setiopolicy_np`), skips
//! symlinks and other volumes, ignores hard links to the same inode, and never
//! touches protected or user-excluded folders.

use crate::locale::text as l;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

const DEFAULT_MIN_BYTES: u64 = 1_048_576; // 1 MiB
const MAX_VISITED: u64 = 100_000;
const MAX_DEPTH: usize = 64;
const PARTIAL_CHUNK: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DupFile {
    pub path: PathBuf,
    pub mtime: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub hash: String,
    pub bytes: u64,
    pub files: Vec<DupFile>,
}

impl Group {
    /// Bytes freed if all but one copy are moved to the Trash.
    pub fn reclaimable_bytes(&self) -> u64 {
        self.bytes.saturating_mul(self.files.len().saturating_sub(1) as u64)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub root: PathBuf,
    pub scanned_files: u64,
    pub skipped: u64,
    pub limited: bool,
    pub cancelled: bool,
    pub finished: bool,
    pub groups: Vec<Group>,
    pub error: Option<String>,
}

impl Report {
    pub fn total_reclaimable(&self) -> u64 {
        self.groups.iter().map(Group::reclaimable_bytes).sum()
    }
}

#[derive(Clone)]
pub struct Scan {
    pub progress: Arc<Mutex<Report>>,
    pub cancel: Arc<AtomicBool>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        if Arc::strong_count(&self.cancel) <= 2 {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// At least one copy in a duplicate group must always remain unchecked.
pub fn can_trash_selection(group: &Group, selected: &HashSet<PathBuf>) -> bool {
    let picked = group.files.iter().filter(|f| selected.contains(&f.path)).count();
    picked > 0 && picked < group.files.len()
}

/// Start an asynchronous exact-duplicate scan of `root`.
pub fn start(root: PathBuf) -> Scan {
    let progress = Arc::new(Mutex::new(Report {
        root: root.clone(),
        ..Default::default()
    }));
    let cancel = Arc::new(AtomicBool::new(false));
    let scan = Scan {
        progress: progress.clone(),
        cancel: cancel.clone(),
    };
    let excluded = crate::settings::Settings::load().cleanup_excluded_paths;
    let home = crate::cleanup::gate::home().unwrap_or_default();
    std::thread::Builder::new()
        .name("dup-scan".into())
        .spawn(move || {
            let report = scan_blocking(&root, DEFAULT_MIN_BYTES, &home, &excluded, &cancel, &progress);
            *progress.lock().unwrap() = report;
        })
        .ok();
    scan
}

struct Directory(*mut libc::DIR);
impl Drop for Directory {
    fn drop(&mut self) {
        unsafe { libc::closedir(self.0) };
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
        unsafe { libc::close(fd) };
        None
    } else {
        Some(Directory(dir))
    }
}

pub fn scan_blocking(
    root: &Path,
    min_bytes: u64,
    home: &Path,
    excluded: &[PathBuf],
    cancel: &AtomicBool,
    progress: &Mutex<Report>,
) -> Report {
    let mut rep = Report {
        root: root.to_path_buf(),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
        }
        if unsafe { setiopolicy_np(3, 1, 1) } != 0 {
            rep.error = Some(
                l(
                    "Cloud-download protection could not be enabled. The scan was not started.",
                    "Beskyttelse mot skynedlasting kunne ikke aktiveres. Skanningen ble ikke startet.",
                )
                .into(),
            );
            rep.finished = true;
            return rep;
        }
    }
    let Ok(name) = CString::new(root.as_os_str().as_bytes()) else {
        rep.error = Some(l("The folder path is invalid.", "Mappestien er ugyldig.").into());
        rep.finished = true;
        return rep;
    };
    let Some(dir) = open_dir(libc::AT_FDCWD, &name) else {
        rep.error = Some(
            l(
                "The folder could not be opened. Check access permissions.",
                "Mappen kunne ikke åpnes. Kontroller tilgangstillatelsene.",
            )
            .into(),
        );
        rep.finished = true;
        return rep;
    };
    let mut root_stat = unsafe { std::mem::zeroed::<libc::stat>() };
    if unsafe { libc::fstat(libc::dirfd(dir.0), &mut root_stat) } != 0 {
        rep.error = Some(l("The folder's metadata could not be read.", "Mappens metadata kunne ikke leses.").into());
        rep.finished = true;
        return rep;
    }

    // Pass 1: group regular files >= min_bytes by exact logical size,
    // deduplicating hard links by (st_dev, st_ino).
    let mut by_size: HashMap<u64, Vec<DupFile>> = HashMap::new();
    let mut seen_inodes: HashSet<(u64, u64)> = HashSet::new();
    let mut stack = vec![(dir, root.to_path_buf(), 0usize)];
    let mut visited = 0u64;

    while let Some((dir, path, depth)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            rep.cancelled = true;
            break;
        }
        let fd = unsafe { libc::dirfd(dir.0) };
        loop {
            if cancel.load(Ordering::Relaxed) {
                rep.cancelled = true;
                break;
            }
            if visited >= MAX_VISITED {
                rep.limited = true;
                break;
            }
            let ent = unsafe { libc::readdir(dir.0) };
            if ent.is_null() {
                break;
            }
            let cname = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) };
            let bytes = cname.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            visited += 1;
            let child = path.join(std::ffi::OsStr::from_bytes(bytes));
            if crate::cleanup::gate::is_protected(&child, home)
                || crate::cleanup::gate::is_excluded(&child, excluded)
            {
                rep.skipped += 1;
                continue;
            }
            let mut st = unsafe { std::mem::zeroed::<libc::stat>() };
            if unsafe { libc::fstatat(fd, cname.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
                rep.skipped += 1;
                continue;
            }
            if st.st_dev != root_stat.st_dev {
                rep.skipped += 1;
                continue;
            }
            #[cfg(target_os = "macos")]
            if st.st_flags & 0x40000000 != 0 {
                rep.skipped += 1;
                continue;
            }
            match st.st_mode & libc::S_IFMT {
                libc::S_IFDIR => {
                    // Skip .git internals and .app bundles to avoid corrupting repos/apps.
                    if bytes == b".git" || bytes.ends_with(b".app") || depth >= MAX_DEPTH || stack.len() >= 128 {
                        rep.skipped += 1;
                        continue;
                    }
                    if let Some(sub) = open_dir(fd, cname) {
                        stack.push((sub, child, depth + 1));
                    } else {
                        rep.skipped += 1;
                    }
                }
                libc::S_IFREG => {
                    if !seen_inodes.insert((st.st_dev as u64, st.st_ino)) {
                        rep.skipped += 1;
                        continue;
                    }
                    rep.scanned_files += 1;
                    let sz = st.st_size.max(0) as u64;
                    if sz >= min_bytes {
                        by_size.entry(sz).or_default().push(DupFile {
                            path: child,
                            mtime: Some(st.st_mtime),
                        });
                    }
                }
                _ => rep.skipped += 1,
            }
            if visited % 500 == 0 {
                *progress.lock().unwrap() = rep.clone();
            }
        }
        if rep.cancelled || visited >= MAX_VISITED {
            break;
        }
    }

    if rep.cancelled {
        rep.finished = true;
        return rep;
    }

    // Pass 2: partial hash (size + first 8 KB + last 8 KB) for same-size candidates.
    let mut by_partial: HashMap<(u64, [u8; 32]), Vec<DupFile>> = HashMap::new();
    for (sz, files) in by_size {
        if files.len() < 2 {
            continue;
        }
        for f in files {
            if cancel.load(Ordering::Relaxed) {
                rep.cancelled = true;
                rep.finished = true;
                return rep;
            }
            if let Ok(h) = partial_hash(&f.path, sz) {
                by_partial.entry((sz, h)).or_default().push(f);
            } else {
                rep.skipped += 1;
            }
        }
    }

    // Pass 3: full streaming SHA-256 for partial-hash collisions.
    let mut by_full: HashMap<(u64, [u8; 32]), Vec<DupFile>> = HashMap::new();
    for ((sz, _), files) in by_partial {
        if files.len() < 2 {
            continue;
        }
        for f in files {
            if cancel.load(Ordering::Relaxed) {
                rep.cancelled = true;
                rep.finished = true;
                return rep;
            }
            if let Ok(h) = full_sha256(&f.path, cancel) {
                by_full.entry((sz, h)).or_default().push(f);
            } else if cancel.load(Ordering::Relaxed) {
                rep.cancelled = true;
                rep.finished = true;
                return rep;
            } else {
                rep.skipped += 1;
            }
        }
    }

    let mut groups: Vec<Group> = by_full
        .into_iter()
        .filter_map(|((bytes, digest), mut files)| {
            if files.len() < 2 {
                return None;
            }
            // Sort oldest first (then shortest path) so index 0 is the natural
            // original to keep by default.
            files.sort_by(|a, b| {
                a.mtime
                    .unwrap_or(i64::MAX)
                    .cmp(&b.mtime.unwrap_or(i64::MAX))
                    .then_with(|| a.path.as_os_str().len().cmp(&b.path.as_os_str().len()))
                    .then_with(|| a.path.cmp(&b.path))
            });
            Some(Group {
                hash: hex_short(&digest),
                bytes,
                files,
            })
        })
        .collect();
    groups.sort_by(|a, b| b.reclaimable_bytes().cmp(&a.reclaimable_bytes()).then_with(|| b.bytes.cmp(&a.bytes)));
    rep.groups = groups;
    rep.finished = true;
    rep
}

fn partial_hash(path: &Path, size: u64) -> std::io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&size.to_le_bytes());
    let mut buf = [0u8; PARTIAL_CHUNK];
    let n = file.read(&mut buf)?;
    hasher.update(&buf[..n]);
    if size > PARTIAL_CHUNK as u64 {
        let seek_pos = size.saturating_sub(PARTIAL_CHUNK as u64);
        file.seek(SeekFrom::Start(seek_pos))?;
        let n2 = file.read(&mut buf)?;
        hasher.update(&buf[..n2]);
    }
    Ok(hasher.finalize())
}

fn full_sha256(path: &Path, cancel: &AtomicBool) -> std::io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled"));
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize())
}

fn hex_short(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(16);
    for b in &bytes[..8] {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Pure-Rust FIPS 180-4 SHA-256 (zero external crates).
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..].fill(0);
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut out = [0u8; 32];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_all(bytes: [u8; 32]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        let mut h = Sha256::new();
        assert_eq!(
            hex_all(h.finalize()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        h = Sha256::new();
        h.update(b"abc");
        assert_eq!(
            hex_all(h.finalize()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        h = Sha256::new();
        h.update(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(
            hex_all(h.finalize()),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn exact_duplicates_grouped_hardlinks_ignored_and_keep_one_enforced() {
        let root = std::env::temp_dir().join(format!(
            "tidegauge-dups-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let payload = vec![0x5Au8; 20_000];
        let mut diff_middle = payload.clone();
        diff_middle[10_000] = 0xAA; // Same size AND same first/last 8 KB, differs in middle!

        let a = root.join("a.bin");
        let b = root.join("sub/b.bin");
        let hard = root.join("hard.bin");
        let mid = root.join("diff_mid.bin");
        std::fs::write(&a, &payload).unwrap();
        std::fs::write(&b, &payload).unwrap();
        std::fs::hard_link(&a, &hard).unwrap();
        std::fs::write(&mid, &diff_middle).unwrap();

        let p = Mutex::new(Report::default());
        let rep = scan_blocking(&root, 1024, &root, &[], &AtomicBool::new(false), &p);
        assert!(rep.finished);
        assert!(!rep.cancelled);
        assert_eq!(rep.groups.len(), 1, "only the 2 true copies should form a group");
        let g = &rep.groups[0];
        assert_eq!(g.bytes, 20_000);
        assert_eq!(g.files.len(), 2, "hard link and diff-middle file must not be included");
        assert_eq!(g.reclaimable_bytes(), 20_000);

        let mut sel = HashSet::new();
        assert!(!can_trash_selection(g, &sel));
        sel.insert(g.files[1].path.clone());
        assert!(can_trash_selection(g, &sel));
        sel.insert(g.files[0].path.clone());
        assert!(!can_trash_selection(g, &sel), "cannot trash every copy");

        std::fs::remove_dir_all(root).unwrap();
    }
}
