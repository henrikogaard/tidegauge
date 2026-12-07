//! Fast, APFS-clone-accurate directory sizing using macOS `getattrlistbulk(2)`.
//!
//! One syscall reads names, types, flags, hard-link counts, allocated sizes,
//! and extended clone flags for many entries at once instead of `readdir` plus
//! `lstat` per file. Cloud placeholders (`SF_DATALESS`) and symlinks are never
//! opened or materialized, mount points are never crossed, hard links are
//! counted once by `(dev, ino)`, and APFS copy-on-write clones
//! (`EF_MAY_SHARE_BLOCKS`) report their true `ATTR_CMNEXT_PRIVATESIZE` so
//! shared extents are not double-counted as reclaimable space.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// `SF_DATALESS` from `<sys/stat.h>`: cloud placeholder not stored locally.
const SF_DATALESS: u32 = 0x4000_0000;

/// Recursive private on-disk bytes under `root`, stopping if `cancel` is set.
/// Returns `None` if `root` is missing, a symlink, a dataless placeholder, not
/// a directory, or if cancelled.
pub fn folder_bytes_until(root: &Path, cancel: Option<&AtomicBool>) -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        imp::folder_bytes_until(root, cancel)
    }
    #[cfg(not(target_os = "macos"))]
    {
        fallback_folder_bytes(root, cancel)
    }
}

/// Private on-disk bytes for a single regular file (respecting APFS clones).
pub fn file_private_bytes(path: &Path) -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        imp::file_private_bytes(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(path).ok()?;
        if !m.is_file() {
            return None;
        }
        Some(m.blocks().saturating_mul(512))
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use libc::{attrlist, attrreference_t, attribute_set_t, c_void};
    use std::ffi::{CString, OsStr};
    use std::os::macos::fs::MetadataExt;
    use std::os::unix::ffi::OsStrExt;

    /// Verified against `MacOSX.sdk/usr/include/sys/attr.h` and `sys/stat.h`.
    const ATTR_CMN_ERROR: u32 = 0x2000_0000;
    const ATTR_CMN_FLAGS: u32 = 0x0004_0000;
    const DIR_MNTSTATUS_MNTPOINT: u32 = 0x0000_0001;
    const DIR_MNTSTATUS_TRIGGER: u32 = 0x0000_0002;
    const SF_FIRMLINK: u32 = 0x0080_0000;
    const ATTR_CMNEXT_PRIVATESIZE: u32 = 0x0000_0008;
    const ATTR_CMNEXT_EXT_FLAGS: u32 = 0x0000_0200;
    const FSOPT_NOFOLLOW: u64 = 0x0000_0001;
    const FSOPT_ATTR_CMN_EXTENDED: u64 = 0x0000_0020;
    const EF_MAY_SHARE_BLOCKS: u64 = 0x0000_0001;
    /// `enum vtype` from `<sys/vnode.h>`.
    const VREG: u32 = 1;
    const VDIR: u32 = 2;

    const CMN: u32 = libc::ATTR_CMN_RETURNED_ATTRS
        | libc::ATTR_CMN_NAME
        | libc::ATTR_CMN_DEVID
        | libc::ATTR_CMN_OBJTYPE
        | ATTR_CMN_FLAGS
        | libc::ATTR_CMN_FILEID
        | ATTR_CMN_ERROR;
    const DIR: u32 = libc::ATTR_DIR_MOUNTSTATUS;
    const FILE: u32 = libc::ATTR_FILE_LINKCOUNT | libc::ATTR_FILE_ALLOCSIZE;

    /// 256 KiB, 8-byte aligned.
    const BUF_WORDS: usize = 32 * 1024;

    struct Fd(i32);
    impl Drop for Fd {
        fn drop(&mut self) {
            unsafe { libc::close(self.0) };
        }
    }

    struct Cur<'a> {
        b: &'a [u8],
        off: usize,
    }
    impl Cur<'_> {
        fn take<T: Copy>(&mut self) -> Option<T> {
            let n = std::mem::size_of::<T>();
            let s = self.b.get(self.off..self.off + n)?;
            self.off += n;
            Some(unsafe { std::ptr::read_unaligned(s.as_ptr() as *const T) })
        }
    }

    /// Exact APFS private size for one potentially-cloned file via `getattrlist`.
    fn private_size_for_file(path: &Path, alloc: u64) -> u64 {
        let Ok(c) = CString::new(path.as_os_str().as_bytes()) else {
            return alloc;
        };
        let mut al = attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: libc::ATTR_CMN_RETURNED_ATTRS,
            volattr: 0,
            dirattr: 0,
            fileattr: 0,
            forkattr: ATTR_CMNEXT_PRIVATESIZE,
        };
        let mut buf = [0u64; 8];
        let rc = unsafe {
            libc::getattrlist(
                c.as_ptr(),
                &mut al as *mut attrlist as *mut c_void,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() * 8,
                (FSOPT_NOFOLLOW | FSOPT_ATTR_CMN_EXTENDED) as libc::c_uint,
            )
        };
        if rc != 0 {
            return alloc;
        }
        let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len() * 8) };
        let mut cur = Cur { b: bytes, off: 4 };
        let Some(ret) = cur.take::<attribute_set_t>() else {
            return alloc;
        };
        if ret.forkattr & ATTR_CMNEXT_PRIVATESIZE == 0 {
            return alloc;
        }
        let Some(p) = cur.take::<i64>() else {
            return alloc;
        };
        (p.max(0) as u64).min(alloc)
    }

    pub fn file_private_bytes(path: &Path) -> Option<u64> {
        let meta = std::fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || meta.st_flags() & SF_DATALESS != 0 {
            return None;
        }
        let alloc = meta.st_blocks().saturating_mul(512);
        Some(private_size_for_file(path, alloc))
    }

    pub fn folder_bytes_until(root: &Path, cancel: Option<&AtomicBool>) -> Option<u64> {
        let root_meta = std::fs::symlink_metadata(root).ok()?;
        if !root_meta.is_dir() || root_meta.st_flags() & SF_DATALESS != 0 {
            return None;
        }
        // Fail closed when the root itself cannot be opened (e.g. TCC/EACCES),
        // so unreadable folders are reported as unmeasured rather than 0 B.
        std::fs::read_dir(root).ok()?;
        let device = root_meta.st_dev();
        let mut seen: HashSet<(u64, u64)> = HashSet::new();
        let mut pending: Vec<PathBuf> = vec![root.to_path_buf()];
        let mut total = 0u64;
        let mut entries_seen = 0u64;

        thread_local! {
            static BUF: std::cell::RefCell<Vec<u64>> = std::cell::RefCell::new(vec![0u64; BUF_WORDS]);
        }

        while let Some(dir) = pending.pop() {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return None;
            }
            let ok = BUF.with(|cell| match cell.try_borrow_mut() {
                Ok(mut buf) => scan_dir_bulk(&dir, device, &mut pending, &mut seen, &mut total, &mut entries_seen, cancel, &mut buf),
                Err(_) => {
                    let mut buf = vec![0u64; BUF_WORDS];
                    scan_dir_bulk(&dir, device, &mut pending, &mut seen, &mut total, &mut entries_seen, cancel, &mut buf)
                }
            });
            match ok {
                BulkOutcome::Done => {}
                BulkOutcome::Cancelled => return None,
                BulkOutcome::Fallback => {
                    if !scan_dir_lstat(&dir, device, &mut pending, &mut seen, &mut total, &mut entries_seen, cancel) {
                        return None;
                    }
                }
            }
        }
        Some(total)
    }

    enum BulkOutcome {
        Done,
        Cancelled,
        Fallback,
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_dir_bulk(
        dir: &Path,
        device: u64,
        pending: &mut Vec<PathBuf>,
        seen: &mut HashSet<(u64, u64)>,
        total: &mut u64,
        entries_seen: &mut u64,
        cancel: Option<&AtomicBool>,
        buf: &mut [u64],
    ) -> BulkOutcome {
        let Ok(c) = CString::new(dir.as_os_str().as_bytes()) else {
            return BulkOutcome::Fallback;
        };
        let raw = loop {
            let fd = unsafe {
                libc::open(
                    c.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                )
            };
            if fd >= 0 {
                break fd;
            }
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            return BulkOutcome::Done;
        };
        let fd = Fd(raw);
        let mut al = attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: CMN,
            volattr: 0,
            dirattr: DIR,
            fileattr: FILE,
            forkattr: ATTR_CMNEXT_EXT_FLAGS,
        };
        let size = buf.len() * 8;
        // Stage this directory's results locally so a mid-directory error or
        // malformed buffer falls back to `scan_dir_lstat` without double-counting.
        let mut local_total = 0u64;
        let mut local_pending: Vec<PathBuf> = Vec::new();
        let mut local_seen: HashSet<(u64, u64)> = HashSet::new();
        loop {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return BulkOutcome::Cancelled;
            }
            let n = unsafe {
                libc::getattrlistbulk(
                    fd.0,
                    &mut al as *mut attrlist as *mut c_void,
                    buf.as_mut_ptr() as *mut c_void,
                    size,
                    FSOPT_ATTR_CMN_EXTENDED,
                )
            };
            if n < 0 {
                if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                return BulkOutcome::Fallback;
            }
            if n == 0 {
                break;
            }
            let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, size) };
            let mut pos = 0usize;
            for _ in 0..n {
                *entries_seen += 1;
                if (*entries_seen).is_multiple_of(1000) && cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return BulkOutcome::Cancelled;
                }
                let Some(len_bytes) = bytes.get(pos..pos + 4).and_then(|s| s.try_into().ok()) else {
                    return BulkOutcome::Fallback;
                };
                let len = u32::from_ne_bytes(len_bytes) as usize;
                if len < 4 || pos + len > size {
                    return BulkOutcome::Fallback;
                }
                let group = &bytes[pos..pos + len];
                pos += len;
                if !parse_entry(dir, group, device, &mut local_pending, seen, &mut local_seen, &mut local_total) {
                    return BulkOutcome::Fallback;
                }
            }
        }
        *total = total.saturating_add(local_total);
        pending.extend(local_pending);
        seen.extend(local_seen);
        BulkOutcome::Done
    }

    /// Parse one `getattrlistbulk` record. Returns `false` only on malformed buffer.
    fn parse_entry(
        dir: &Path,
        g: &[u8],
        device: u64,
        pending: &mut Vec<PathBuf>,
        global_seen: &HashSet<(u64, u64)>,
        local_seen: &mut HashSet<(u64, u64)>,
        total: &mut u64,
    ) -> bool {
        let mut c = Cur { b: g, off: 4 };
        let Some(ret) = c.take::<attribute_set_t>() else {
            return false;
        };
        let has = |set: u32, bit: u32| set & bit != 0;
        let mut err = 0u32;
        if has(ret.commonattr, ATTR_CMN_ERROR) {
            let Some(e) = c.take::<u32>() else { return false };
            err = e;
        }
        if !has(ret.commonattr, libc::ATTR_CMN_NAME) {
            return false;
        }
        let name_at = c.off;
        let Some(r) = c.take::<attrreference_t>() else {
            return false;
        };
        let Some(start) = name_at.checked_add_signed(r.attr_dataoffset as isize) else {
            return false;
        };
        let Some(raw) = g.get(start..start + r.attr_length as usize) else {
            return false;
        };
        let raw = raw.split(|&b| b == 0).next().unwrap_or(raw);
        let os = OsStr::from_bytes(raw);
        let path = dir.join(os);

        let dev: Option<i32> = if has(ret.commonattr, libc::ATTR_CMN_DEVID) { c.take() } else { None };
        let objtype: Option<u32> = if has(ret.commonattr, libc::ATTR_CMN_OBJTYPE) { c.take() } else { None };
        let flags: Option<u32> = if has(ret.commonattr, ATTR_CMN_FLAGS) { c.take() } else { None };
        let ino: Option<u64> = if has(ret.commonattr, libc::ATTR_CMN_FILEID) { c.take() } else { None };

        let (Some(dev), Some(objtype), Some(flags), Some(ino)) = (dev, objtype, flags, ino) else {
            add_lstat_entry_staged(&path, device, pending, global_seen, local_seen, total);
            return true;
        };
        if err != 0 {
            add_lstat_entry_staged(&path, device, pending, global_seen, local_seen, total);
            return true;
        }
        let dev_u64 = dev as i64 as u64;
        if dev_u64 != device || flags & (SF_DATALESS | SF_FIRMLINK) != 0 {
            return true;
        }

        if objtype == VDIR {
            let mnt: u32 = if has(ret.dirattr, libc::ATTR_DIR_MOUNTSTATUS) {
                let Some(m) = c.take() else { return false };
                m
            } else {
                0
            };
            if mnt & (DIR_MNTSTATUS_MNTPOINT | DIR_MNTSTATUS_TRIGGER) != 0 {
                return true;
            }
            pending.push(path);
        } else if objtype == VREG {
            if !has(ret.fileattr, libc::ATTR_FILE_LINKCOUNT) || !has(ret.fileattr, libc::ATTR_FILE_ALLOCSIZE) {
                add_lstat_entry_staged(&path, device, pending, global_seen, local_seen, total);
                return true;
            }
            let Some(nlink) = c.take::<u32>() else { return false };
            let Some(alloc) = c.take::<i64>() else { return false };
            let ext_flags: u64 = if has(ret.forkattr, ATTR_CMNEXT_EXT_FLAGS) {
                c.take().unwrap_or(0)
            } else {
                0
            };
            if nlink < 2 || (!global_seen.contains(&(dev_u64, ino)) && local_seen.insert((dev_u64, ino))) {
                let alloc_u64 = alloc.max(0) as u64;
                let bytes = if ext_flags & EF_MAY_SHARE_BLOCKS != 0 && alloc_u64 > 0 {
                    private_size_for_file(&path, alloc_u64)
                } else {
                    alloc_u64
                };
                *total = total.saturating_add(bytes);
            }
        }
        true
    }

    fn add_lstat_entry_staged(
        path: &Path,
        device: u64,
        pending: &mut Vec<PathBuf>,
        global_seen: &HashSet<(u64, u64)>,
        local_seen: &mut HashSet<(u64, u64)>,
        total: &mut u64,
    ) {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return;
        };
        if meta.st_dev() != device || meta.st_flags() & (SF_DATALESS | SF_FIRMLINK) != 0 {
            return;
        }
        if meta.is_dir() {
            pending.push(path.to_path_buf());
        } else if meta.is_file()
            && (meta.st_nlink() < 2
                || (!global_seen.contains(&(meta.st_dev(), meta.st_ino())) && local_seen.insert((meta.st_dev(), meta.st_ino()))))
        {
            let alloc = meta.st_blocks().saturating_mul(512);
            *total = total.saturating_add(private_size_for_file(path, alloc));
        }
    }

    fn add_lstat_entry(
        path: &Path,
        device: u64,
        pending: &mut Vec<PathBuf>,
        seen: &mut HashSet<(u64, u64)>,
        total: &mut u64,
    ) {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return;
        };
        if meta.st_dev() != device || meta.st_flags() & (SF_DATALESS | SF_FIRMLINK) != 0 {
            return;
        }
        if meta.is_dir() {
            pending.push(path.to_path_buf());
        } else if meta.is_file() && (meta.st_nlink() < 2 || seen.insert((meta.st_dev(), meta.st_ino()))) {
            let alloc = meta.st_blocks().saturating_mul(512);
            *total = total.saturating_add(private_size_for_file(path, alloc));
        }
    }

    fn scan_dir_lstat(
        dir: &Path,
        device: u64,
        pending: &mut Vec<PathBuf>,
        seen: &mut HashSet<(u64, u64)>,
        total: &mut u64,
        entries_seen: &mut u64,
        cancel: Option<&AtomicBool>,
    ) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return true;
        };
        for entry in entries.flatten() {
            *entries_seen += 1;
            if (*entries_seen).is_multiple_of(1000) && cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return false;
            }
            add_lstat_entry(&entry.path(), device, pending, seen, total);
        }
        true
    }
}

#[cfg(not(target_os = "macos"))]
fn fallback_folder_bytes(root: &Path, cancel: Option<&AtomicBool>) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    let root_meta = std::fs::symlink_metadata(root).ok()?;
    if !root_meta.is_dir() {
        return None;
    }
    let device = root_meta.dev();
    let mut seen: HashSet<(u64, u64)> = HashSet::new();
    let mut pending = vec![root.to_path_buf()];
    let mut total = 0u64;
    let mut entries_seen = 0u64;
    while let Some(dir) = pending.pop() {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return None;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            entries_seen += 1;
            if entries_seen.is_multiple_of(1000) && cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return None;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.dev() != device {
                continue;
            }
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() && (meta.nlink() < 2 || seen.insert((meta.dev(), meta.ino()))) {
                total = total.saturating_add(meta.blocks().saturating_mul(512));
            }
        }
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::test_support::temp;

    #[test]
    fn bulk_counts_hardlinks_once_and_skips_symlinks() {
        let dir = temp("bulk-basic");
        let a = dir.join("a");
        let outside = dir.join("outside");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(a.join("f.bin"), vec![1u8; 16_384]).unwrap();
        std::fs::hard_link(a.join("f.bin"), a.join("h.bin")).unwrap();
        std::fs::write(outside.join("big.bin"), vec![2u8; 65_536]).unwrap();
        std::os::unix::fs::symlink(&outside, a.join("link")).unwrap();

        let bytes = folder_bytes_until(&a, None).unwrap();
        assert!(bytes >= 16_384 && bytes < 32_768, "hardlink counted once, symlink skipped: {bytes}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn bulk_reports_zero_private_bytes_for_apfs_clone() {
        let dir = temp("bulk-clone");
        let src = dir.join("src");
        let dst = dir.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        let orig = src.join("blob.bin");
        std::fs::write(&orig, vec![0xABu8; 128 * 1024]).unwrap();
        let cloned = dst.join("blob.bin");
        let ok = std::process::Command::new("/bin/cp")
            .args(["-c"])
            .arg(&orig)
            .arg(&cloned)
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            // Non-APFS volume (e.g. tmpfs): skip clone-specific check.
            return;
        }
        let cloned_bytes = folder_bytes_until(&dst, None).unwrap();
        assert_eq!(cloned_bytes, 0, "APFS clone shares all extents so deleting it alone frees 0 bytes");
    }
}
