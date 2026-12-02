//! Local cloud-storage cache inspector & safe iCloud Drive eviction.
//! Never hydrates cloud placeholders (`SF_DATALESS` + `setiopolicy_np`), and
//! only offers "Make online-only" for iCloud Drive files that macOS explicitly
//! reports as already uploaded (`NSURLUbiquitousItemIsUploadedKey`).

use crate::locale::text as l;
use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const MIN_FILE_BYTES: u64 = 1_048_576; // 1 MiB
const MAX_VISITED: u64 = 40_000;
const MAX_DEPTH: usize = 32;
const MAX_FILES: usize = 150;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummary {
    pub name: String,
    pub root: PathBuf,
    pub is_icloud: bool,
    pub local_files: u64,
    pub local_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudFile {
    pub provider: String,
    pub path: PathBuf,
    pub allocated: u64,
    pub mtime: Option<i64>,
    pub can_evict: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub providers: Vec<ProviderSummary>,
    pub files: Vec<CloudFile>,
    pub total_local_bytes: u64,
    pub skipped: u64,
    pub error: Option<String>,
}

impl Inventory {
    /// Remove an evicted file from cached results immediately.
    pub fn remove_file(&mut self, path: &Path) {
        if let Some(pos) = self.files.iter().position(|f| f.path == path) {
            let removed = self.files.remove(pos);
            self.total_local_bytes = self.total_local_bytes.saturating_sub(removed.allocated);
            if let Some(p) = self.providers.iter_mut().find(|p| p.name == removed.provider) {
                p.local_bytes = p.local_bytes.saturating_sub(removed.allocated);
                p.local_files = p.local_files.saturating_sub(1);
            }
        }
    }
}

pub fn icloud_root(home: &Path) -> PathBuf {
    home.join("Library/Mobile Documents/com~apple~CloudDocs")
}

pub fn provider_display_name(folder_name: &str) -> String {
    if folder_name.eq_ignore_ascii_case("com~apple~CloudDocs") {
        return "iCloud Drive".into();
    }
    let clean = folder_name.split('-').next().unwrap_or(folder_name);
    match clean {
        "GoogleDrive" => "Google Drive".into(),
        "OneDrive" => "OneDrive".into(),
        "Dropbox" => "Dropbox".into(),
        "Box" => "Box".into(),
        other if !other.is_empty() => other.to_string(),
        _ => folder_name.to_string(),
    }
}

/// Discover iCloud Drive and `~/Library/CloudStorage/*` folders and list
/// locally hydrated files (`st_flags & SF_DATALESS == 0`).
pub fn scan() -> Inventory {
    let Some(home) = crate::cleanup::gate::home() else {
        return Inventory {
            error: Some(l("Could not determine the home folder.", "Fant ikke hjemmemappen.").into()),
            ..Default::default()
        };
    };
    scan_home(&home)
}

pub fn scan_home(home: &Path) -> Inventory {
    let mut inv = Inventory::default();
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
        }
        if unsafe { setiopolicy_np(3, 1, 1) } != 0 {
            inv.error = Some(
                l(
                    "Cloud-download protection could not be enabled. The scan was not started.",
                    "Beskyttelse mot skynedlasting kunne ikke aktiveres. Skanningen ble ikke startet.",
                )
                .into(),
            );
            return inv;
        }
    }

    let mut roots: Vec<(String, PathBuf, bool)> = Vec::new();
    let icloud = icloud_root(home);
    if icloud.is_dir() {
        roots.push(("iCloud Drive".into(), icloud, true));
    }
    let cloud_storage = home.join("Library/CloudStorage");
    if let Ok(entries) = std::fs::read_dir(&cloud_storage) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let name = provider_display_name(&e.file_name().to_string_lossy());
                roots.push((name, p, false));
            }
        }
    }

    for (name, root, is_icloud) in roots {
        let (summary, files, skipped) = scan_provider_dir(&name, &root, is_icloud, MIN_FILE_BYTES);
        inv.total_local_bytes = inv.total_local_bytes.saturating_add(summary.local_bytes);
        inv.skipped = inv.skipped.saturating_add(skipped);
        inv.providers.push(summary);
        inv.files.extend(files);
    }
    inv.files.sort_by(|a, b| b.allocated.cmp(&a.allocated).then_with(|| a.path.cmp(&b.path)));
    inv.files.truncate(MAX_FILES);
    // For iCloud files in the visible top list, verify uploaded state so we
    // only enable "Make online-only" when macOS confirms the cloud copy exists.
    for f in &mut inv.files {
        if f.can_evict {
            f.can_evict = is_icloud_uploaded(&f.path);
        }
    }
    inv.providers.sort_by(|a, b| b.local_bytes.cmp(&a.local_bytes).then_with(|| a.name.cmp(&b.name)));
    inv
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

fn scan_provider_dir(
    provider: &str,
    root: &Path,
    is_icloud: bool,
    min_bytes: u64,
) -> (ProviderSummary, Vec<CloudFile>, u64) {
    let mut summary = ProviderSummary {
        name: provider.to_string(),
        root: root.to_path_buf(),
        is_icloud,
        local_files: 0,
        local_bytes: 0,
    };
    let mut files = Vec::new();
    let mut skipped = 0u64;
    let Ok(cname) = CString::new(root.as_os_str().as_bytes()) else {
        return (summary, files, skipped);
    };
    let Some(dir) = open_dir(libc::AT_FDCWD, &cname) else {
        return (summary, files, skipped);
    };
    let mut stack = vec![(dir, root.to_path_buf(), 0usize)];
    let mut visited = 0u64;

    while let Some((dir, path, depth)) = stack.pop() {
        let fd = unsafe { libc::dirfd(dir.0) };
        loop {
            if visited >= MAX_VISITED {
                break;
            }
            let ent = unsafe { libc::readdir(dir.0) };
            if ent.is_null() {
                break;
            }
            let name = unsafe { CStr::from_ptr((*ent).d_name.as_ptr()) };
            let bytes = name.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            visited += 1;
            let child = path.join(std::ffi::OsStr::from_bytes(bytes));
            let mut st = unsafe { std::mem::zeroed::<libc::stat>() };
            if unsafe { libc::fstatat(fd, name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
                skipped += 1;
                continue;
            }
            // SF_DATALESS: already cloud-only — skip without hydrating!
            #[cfg(target_os = "macos")]
            if st.st_flags & 0x40000000 != 0 {
                continue;
            }
            match st.st_mode & libc::S_IFMT {
                libc::S_IFDIR => {
                    if depth < MAX_DEPTH && stack.len() < 128 {
                        if let Some(sub) = open_dir(fd, name) {
                            stack.push((sub, child, depth + 1));
                        } else {
                            skipped += 1;
                        }
                    } else {
                        skipped += 1;
                    }
                }
                libc::S_IFREG => {
                    let allocated = (st.st_blocks.max(0) as u64).saturating_mul(512);
                    if allocated > 0 {
                        summary.local_files += 1;
                        summary.local_bytes = summary.local_bytes.saturating_add(allocated);
                    }
                    if allocated >= min_bytes {
                        files.push(CloudFile {
                            provider: provider.to_string(),
                            path: child,
                            allocated,
                            mtime: Some(st.st_mtime),
                            can_evict: is_icloud,
                        });
                    }
                }
                _ => skipped += 1,
            }
        }
        if visited >= MAX_VISITED {
            break;
        }
    }
    files.sort_by(|a, b| b.allocated.cmp(&a.allocated).then_with(|| a.path.cmp(&b.path)));
    files.truncate(MAX_FILES);
    (summary, files, skipped)
}

#[cfg(target_os = "macos")]
fn is_icloud_uploaded(path: &Path) -> bool {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSArray, NSDictionary, NSError, NSString, NSURL};

    let Some(s) = path.to_str() else { return false };
    let url = NSURL::fileURLWithPath(&NSString::from_str(s));
    let key = NSString::from_str("NSURLUbiquitousItemIsUploadedKey");
    let keys = NSArray::from_slice(&[&*key]);
    let values: Result<Retained<NSDictionary<NSString, AnyObject>>, Retained<NSError>> =
        unsafe { msg_send![&*url, resourceValuesForKeys: &*keys, error: _] };
    let Ok(dict) = values else { return false };
    let Some(val) = dict.objectForKey(&key) else { return false };
    let uploaded: bool = unsafe { msg_send![&*val, boolValue] };
    uploaded
}

#[cfg(not(target_os = "macos"))]
fn is_icloud_uploaded(_path: &Path) -> bool {
    false
}

/// Evict the local downloaded copy of an uploaded iCloud Drive file using
/// `NSFileManager::evictUbiquitousItemAtURL:error:`. The file stays safely in
/// iCloud and downloads automatically the next time it is opened.
pub fn evict_icloud_file(path: &Path) -> Result<(), String> {
    let Some(home) = crate::cleanup::gate::home() else {
        return Err(l("Could not determine the home folder.", "Fant ikke hjemmemappen.").into());
    };
    evict_icloud_file_in(path, &home)
}

fn evict_icloud_file_in(path: &Path, home: &Path) -> Result<(), String> {
    let root = icloud_root(home);
    if !path.is_absolute() || !path.starts_with(&root) || path == root {
        return Err(
            l(
                "Only files inside iCloud Drive can be made online-only here.",
                "Bare filer inne i iCloud Drive kan gjøres tilgjengelig kun i skyen her.",
            )
            .into(),
        );
    }
    let meta = std::fs::symlink_metadata(path)
        .map_err(|_| l("It no longer exists.", "Den finnes ikke lenger.").to_string())?;
    if !meta.file_type().is_file() {
        return Err(l("Only individual files can be made online-only.", "Bare enkeltfiler kan gjøres tilgjengelig kun i skyen.").into());
    }
    if !is_icloud_uploaded(path) {
        return Err(
            l(
                "This file is not confirmed uploaded to iCloud yet, so its local copy was kept.",
                "Denne filen er ikke bekreftet lastet opp til iCloud ennå, så den lokale kopien ble beholdt.",
            )
            .into(),
        );
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSFileManager, NSString, NSURL};
        let Some(s) = path.to_str() else {
            return Err(l("The file path is invalid.", "Filstien er ugyldig.").into());
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(s));
        let fm = NSFileManager::defaultManager();
        fm.evictUbiquitousItemAtURL_error(&url)
            .map_err(|e| e.localizedDescription().to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("macOS only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_name_formats_known_cloud_folders() {
        assert_eq!(provider_display_name("com~apple~CloudDocs"), "iCloud Drive");
        assert_eq!(provider_display_name("GoogleDrive-user@example.com"), "Google Drive");
        assert_eq!(provider_display_name("OneDrive-Personal"), "OneDrive");
        assert_eq!(provider_display_name("Dropbox"), "Dropbox");
    }

    #[test]
    fn evict_refuses_paths_outside_icloud_drive() {
        let home = std::env::temp_dir().join(format!("tidegauge-cloud-home-{}", std::process::id()));
        assert!(evict_icloud_file_in(&home.join("Documents/report.pdf"), &home).is_err());
        assert!(evict_icloud_file_in(&icloud_root(&home), &home).is_err());
    }

    #[test]
    fn scan_provider_dir_skips_symlinks_and_sorts_largest_first() {
        let root = std::env::temp_dir().join(format!(
            "tidegauge-cloud-scan-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("small.txt"), vec![1u8; 64]).unwrap();
        std::fs::write(root.join("sub/big.bin"), vec![2u8; 32_768]).unwrap();
        std::fs::write(root.join("mid.bin"), vec![3u8; 16_384]).unwrap();
        std::os::unix::fs::symlink(root.join("sub/big.bin"), root.join("link.bin")).unwrap();

        let (summary, files, skipped) = scan_provider_dir("Dropbox", &root, false, 8_192);
        assert_eq!(summary.local_files, 3);
        assert_eq!(skipped, 1);
        assert_eq!(files.len(), 2);
        assert!(files[0].allocated >= files[1].allocated);
        assert_eq!(files[0].path, root.join("sub/big.bin"));
        assert!(!files[0].can_evict);

        std::fs::remove_dir_all(root).unwrap();
    }
}
