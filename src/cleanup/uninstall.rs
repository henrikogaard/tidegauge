//! Uninstall an app together with what it left in `~/Library` (FR-36).
//! The app and every leftover go to the Trash after you confirm; a running
//! app, Apple's apps and Tidegauge itself are never offered.

use super::{gate, history, remove, Candidate, Category, Method, Tier};
use crate::locale::text as l;
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where leftovers named by a bundle id live, under `~/Library`.
const PLACES: [&str; 7] = ["Application Support", "Caches", "Saved Application State", "HTTPStorages", "WebKit", "Logs", "Preferences"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftoverItem {
    pub place: &'static str,
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct AppDetails {
    pub bundle_id: Option<String>,
    pub app_bytes: u64,
    pub last_used: Option<i64>,
    pub running: bool,
    pub can_manage: bool,
    pub reason: Option<String>,
    pub leftovers: Vec<LeftoverItem>,
}

impl AppDetails {
    pub fn leftovers_bytes(&self) -> u64 {
        self.leftovers.iter().map(|l| l.bytes).sum()
    }
    pub fn total_bytes(&self) -> u64 {
        self.app_bytes.saturating_add(self.leftovers_bytes())
    }
}

/// Convert civil date (proleptic Gregorian) to days since Unix epoch 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Parse `/usr/bin/mdls -raw -name kMDItemLastUsedDate` output such as
/// `2026-03-14 09:22:11 +0000` into Unix epoch seconds.
pub fn parse_mdls_timestamp(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.is_empty() || s == "(null)" {
        return None;
    }
    let mut parts = s.split_whitespace();
    let date = parts.next()?;
    let time = parts.next()?;
    let tz = parts.next().unwrap_or("+0000");

    let mut dp = date.split('-');
    let year: i64 = dp.next()?.parse().ok()?;
    let month: i64 = dp.next()?.parse().ok()?;
    let day: i64 = dp.next()?.parse().ok()?;

    let mut tp = time.split(':');
    let hour: i64 = tp.next()?.parse().ok()?;
    let min: i64 = tp.next()?.parse().ok()?;
    let sec: i64 = tp.next()?.parse().ok()?;
    if !(0..=23).contains(&hour) || !(0..=59).contains(&min) || !(0..=60).contains(&sec) {
        return None;
    }

    let tz_offset = if tz.len() == 5 && (tz.starts_with('+') || tz.starts_with('-')) {
        let sign = if tz.starts_with('-') { -1i64 } else { 1i64 };
        let th: i64 = tz[1..3].parse().ok()?;
        let tm: i64 = tz[3..5].parse().ok()?;
        sign * (th * 3600 + tm * 60)
    } else {
        0
    };

    let days = days_from_civil(year, month, day)?;
    Some(days * 86_400 + hour * 3600 + min * 60 + sec - tz_offset)
}

/// Query Spotlight's `kMDItemLastUsedDate` for one `.app`.
pub fn last_used_date(app: &Path) -> Option<i64> {
    let mut c = std::process::Command::new("/usr/bin/mdls");
    c.args(["-raw", "-name", "kMDItemLastUsedDate"])
        .arg(app)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let out = crate::packages::run_command(c, Duration::from_secs(2)).ok()?;
    if !out.status.success() {
        return None;
    }
    parse_mdls_timestamp(&String::from_utf8_lossy(&out.stdout))
}

/// Batch-query `kMDItemLastUsedDate` for many `.app` paths in fast chunks.
pub fn last_used_batch(apps: &[PathBuf]) -> HashMap<PathBuf, Option<i64>> {
    let mut result = HashMap::with_capacity(apps.len());
    for chunk in apps.chunks(40) {
        let existing: Vec<&PathBuf> = chunk.iter().filter(|p| p.exists()).collect();
        if existing.is_empty() {
            continue;
        }
        let mut c = std::process::Command::new("/usr/bin/mdls");
        c.args(["-raw", "-name", "kMDItemLastUsedDate"]);
        for p in &existing {
            c.arg(p);
        }
        c.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        let ok = crate::packages::run_command(c, Duration::from_secs(5))
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                let raw = String::from_utf8_lossy(&o.stdout).into_owned();
                let items: Vec<&str> = raw.split('\0').collect();
                (items.len() == existing.len()).then(|| {
                    existing
                        .iter()
                        .zip(items)
                        .map(|(p, v)| ((*p).clone(), parse_mdls_timestamp(v)))
                        .collect::<Vec<_>>()
                })
            });
        if let Some(pairs) = ok {
            for (p, ts) in pairs {
                result.insert(p, ts);
            }
        } else {
            for p in existing {
                result.insert(p.clone(), last_used_date(p));
            }
        }
    }
    result
}

/// Categorized leftovers under `~/Library` with measured sizes, largest first.
pub fn leftover_items_for(home: &Path, id: &str) -> Vec<LeftoverItem> {
    let names = [id.to_string(), format!("{id}.plist"), format!("{id}.savedState")];
    let mut out = Vec::new();
    for place in PLACES {
        for n in &names {
            let p = home.join("Library").join(place).join(n);
            if std::fs::symlink_metadata(&p).is_ok() && gate::validate(&p, home).is_ok() {
                let bytes = if p.is_dir() {
                    crate::caches::folder_bytes_until(&p, None).unwrap_or(0)
                } else {
                    std::fs::metadata(&p).map_or(0, |m| m.len())
                };
                out.push(LeftoverItem { place, path: p, bytes });
            }
        }
    }
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    out
}

/// Inspect one `.app` bundle off the UI thread: bundle size, last-used date,
/// running check, manageability, and measured `~/Library` leftovers.
pub fn inspect_app(app: &Path, home: &Path) -> AppDetails {
    let app_bytes = if app.is_dir() {
        crate::caches::folder_bytes_until(app, None).unwrap_or(0)
    } else {
        0
    };
    let bundle_id = bundle_id_of(app);
    let last_used = last_used_date(app);
    let is_running = running(app);

    let mut can_manage = false;
    let mut reason = None;
    match validate_app(app, home) {
        Err(why) => reason = Some(why),
        Ok(()) => match bundle_id.as_deref() {
            Some(id) if offered(id) => can_manage = true,
            Some(id) if id.starts_with("com.apple.") => {
                reason = Some(l("Apple apps are protected by macOS.", "Apple-apper er beskyttet av macOS.").to_string());
            }
            Some(id) if id.contains("tidegauge") => {
                reason = Some(l("Tidegauge cannot uninstall itself.", "Tidegauge kan ikke avinstallere seg selv.").to_string());
            }
            _ => {
                reason = Some(l("No standard bundle identifier found.", "Fant ingen vanlig pakke-ID.").to_string());
            }
        },
    }
    if is_running && reason.is_none() {
        reason = Some(l("Quit the app first before resetting or uninstalling.", "Avslutt appen først før du nullstiller eller avinstallerer.").to_string());
    }
    let leftovers = match bundle_id.as_deref() {
        Some(id) if offered(id) => leftover_items_for(home, id),
        _ => Vec::new(),
    };
    AppDetails {
        bundle_id,
        app_bytes,
        last_used,
        running: is_running,
        can_manage,
        reason,
        leftovers,
    }
}

fn trash_app_paths(
    title: String,
    category: &'static str,
    paths: Vec<PathBuf>,
) -> Result<remove::Report, String> {
    let mut report = remove::Report::default();
    let mut removed_paths = Vec::new();
    let mut bytes_total = 0u64;
    for p in paths {
        let size = if p.is_dir() {
            crate::caches::folder_bytes_until(&p, None).unwrap_or(0)
        } else {
            std::fs::metadata(&p).map_or(0, |m| m.len())
        };
        match crate::move_to_applications::trash_returning_url(&p) {
            Ok(trashed) => {
                bytes_total = bytes_total.saturating_add(size);
                report.trashed_bytes = report.trashed_bytes.saturating_add(size);
                report.removed.push(p.display().to_string());
                removed_paths.push(history::RemovedPath { original: p, trashed });
            }
            Err(e) => {
                report.errors.push((p.display().to_string(), e));
            }
        }
    }
    if !removed_paths.is_empty() {
        let id = history::new_id(&title);
        report.trashed_records.push((id.clone(), title.clone()));
        let orig_paths = removed_paths.iter().map(|p| p.original.clone()).collect();
        let _ = history::append(history::Record {
            id,
            title,
            category: category.to_string(),
            bytes: bytes_total,
            removed_at: super::now(),
            kind: history::RecordKind::Trashed,
            paths: removed_paths,
            original_paths: orig_paths,
            restored: false,
            backup_id: None,
            backup_dir: None,
            backup_files: Vec::new(),
        });
    }
    Ok(report)
}

fn verified_leftovers(home: &Path, bundle_id: &str, selected: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let allowed: HashSet<PathBuf> = leftovers_for(home, bundle_id).into_iter().collect();
    let mut verified = Vec::new();
    for p in selected {
        if !allowed.contains(p) {
            return Err(l("A selected item does not belong to this app.", "Et valgt element tilhører ikke denne appen.").to_string());
        }
        gate::validate(p, home)?;
        verified.push(p.clone());
    }
    Ok(verified)
}

/// Reset an app to a fresh state: keeps the `.app` bundle untouched and moves
/// ONLY the user-selected `~/Library` leftovers to Trash (with Put Back).
pub fn reset_app(app: &Path, bundle_id: &str, selected_leftovers: &[PathBuf], home: &Path) -> Result<remove::Report, String> {
    if !offered(bundle_id) {
        return Err(l("This app cannot be reset here.", "Denne appen kan ikke nullstilles her.").to_string());
    }
    validate_app(app, home)?;
    if running(app) {
        return Err(l("Quit the app first before resetting it.", "Avslutt appen først før du nullstiller den.").to_string());
    }
    let targets = verified_leftovers(home, bundle_id, selected_leftovers)?;
    if targets.is_empty() {
        return Err(l("No app data selected to reset.", "Ingen appdata er valgt for nullstilling.").to_string());
    }
    let name = app.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| bundle_id.to_string());
    trash_app_paths(
        format!("{} ({})", name, l("Reset", "Nullstill")),
        l("App reset", "Nullstilling av app"),
        targets,
    )
}

/// Uninstall an app: moves the `.app` bundle plus the user-selected `~/Library`
/// leftovers to Trash (with Put Back).
pub fn uninstall_app(app: &Path, bundle_id: &str, selected_leftovers: &[PathBuf], home: &Path) -> Result<remove::Report, String> {
    if !offered(bundle_id) {
        return Err(l("This app cannot be uninstalled here.", "Denne appen kan ikke avinstalleres her.").to_string());
    }
    validate_app(app, home)?;
    if running(app) {
        return Err(l("Quit the app first before uninstalling it.", "Avslutt appen først før du avinstallerer den.").to_string());
    }
    let mut targets = vec![app.to_path_buf()];
    targets.extend(verified_leftovers(home, bundle_id, selected_leftovers)?);
    let name = app.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| bundle_id.to_string());
    trash_app_paths(name, l("App uninstalled", "Avinstallert app"), targets)
}

fn bundle_id_of(app: &Path) -> Option<String> {
    let mut c = std::process::Command::new("/usr/bin/plutil");
    c.args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let out = crate::packages::run_command(c, Duration::from_secs(5)).ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !id.is_empty()).then_some(id)
}

/// Whether an id may be offered at all.
pub fn offered(id: &str) -> bool {
    // Only a plain reverse-DNS id: it is joined into Library paths, so "."
    // or a "/" must never get through.
    let plain = id.len() >= 3
        && id.split('.').count() >= 2
        && id.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    plain && !id.starts_with("com.apple.") && !id.contains("tidegauge")
}

/// Folders and files in `~/Library` named exactly for `id`.
pub fn leftovers_for(home: &Path, id: &str) -> Vec<PathBuf> {
    let names = [id.to_string(), format!("{id}.plist"), format!("{id}.savedState")];
    let mut out = Vec::new();
    for place in PLACES {
        for n in &names {
            let p = home.join("Library").join(place).join(n);
            if std::fs::symlink_metadata(&p).is_ok() && gate::validate(&p, home).is_ok() {
                out.push(p);
            }
        }
    }
    out
}

/// An app bundle that may go to the Trash: a real `.app` folder (no link)
/// directly in `/Applications` or `~/Applications`, or one folder below,
/// owned by you.
pub fn validate_app(app: &Path, home: &Path) -> Result<(), String> {
    let refuse = |en: &'static str, nb: &'static str| Err(l(en, nb).to_string());
    if app.extension().is_none_or(|x| x != "app") || app.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return refuse("Not an app.", "Ikke en app.");
    }
    let roots = [PathBuf::from("/Applications"), home.join("Applications")];
    let parent = app.parent().unwrap_or(Path::new("/"));
    let placed = roots.iter().any(|r| parent == r || parent.parent() == Some(r.as_path()));
    if !placed {
        return refuse("Only apps in Applications can be uninstalled here.", "Bare apper i Programmer kan avinstalleres her.");
    }
    let Ok(meta) = std::fs::symlink_metadata(app) else {
        return refuse("It no longer exists.", "Den finnes ikke lenger.");
    };
    if !meta.is_dir() || std::fs::canonicalize(app).ok().as_deref() != Some(app) {
        return refuse("It is a link, so it was left alone.", "Det er en lenke, så den ble latt være.");
    }
    if meta.uid() != unsafe { libc::getuid() } {
        return refuse("An administrator installed it; remove it in Finder.", "En administrator installerte den; fjern den i Finder.");
    }
    Ok(())
}

/// Whether any process runs from inside the app.
pub fn running(app: &Path) -> bool {
    let app = app.to_string_lossy().to_string() + "/";
    crate::processes::list_pids().into_iter().any(|pid| crate::processes::proc_path(pid).starts_with(&app))
}

/// One app and its leftovers, ready to confirm.
#[cfg_attr(not(test), allow(dead_code))]
pub fn candidate(app: &Path, id: &str, home: &Path) -> Candidate {
    let name = app.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut c = Candidate::folder(Category::AppLeftovers, app.to_path_buf(), name, Tier::Rebuild);
    c.id = format!("uninstall:{id}");
    let extra = leftovers_for(home, id);
    c.detail = format!("{} · {}", id, crate::locale::count(extra.len() as u64, "leftover place", "leftover places", "rest", "rester"));
    c.paths.extend(extra);
    c.watch = Vec::new();
    c.method = Method::Trash;
    c.facts = vec![("bundle_id", id.to_string())];
    c
}

#[cfg(test)]
mod tests {
    use super::super::test_support::temp;
    use super::*;

    #[test]
    fn finds_only_exact_leftovers() {
        let home = std::fs::canonicalize(temp("uninstall")).unwrap();
        let lib = home.join("Library");
        for p in ["Application Support/com.example.app", "Caches/com.example.app", "Caches/com.example.app.helper", "Saved Application State/com.example.app.savedState", "Application Support/com.example.other"] {
            std::fs::create_dir_all(lib.join(p)).unwrap();
        }
        std::fs::create_dir_all(lib.join("Preferences")).unwrap();
        std::fs::write(lib.join("Preferences/com.example.app.plist"), "x").unwrap();
        let mut got: Vec<String> = leftovers_for(&home, "com.example.app").iter().map(|p| p.strip_prefix(&lib).unwrap().display().to_string()).collect();
        got.sort();
        assert_eq!(got, vec!["Application Support/com.example.app", "Caches/com.example.app", "Preferences/com.example.app.plist", "Saved Application State/com.example.app.savedState"]);
    }

    #[test]
    fn only_apps_in_applications_and_never_apple_or_tidegauge() {
        let home = std::fs::canonicalize(temp("uninstall2")).unwrap();
        let ok = home.join("Applications/Foo.app");
        let nested = home.join("Applications/Tools/Bar.app");
        let outside = home.join("Desktop/Baz.app");
        for p in [&ok, &nested, &outside] {
            std::fs::create_dir_all(p).unwrap();
        }
        assert!(validate_app(&ok, &home).is_ok());
        assert!(validate_app(&nested, &home).is_ok());
        assert!(validate_app(&outside, &home).is_err());
        assert!(validate_app(&home.join("Applications/Gone.app"), &home).is_err());
        std::os::unix::fs::symlink(&ok, home.join("Applications/Link.app")).unwrap();
        assert!(validate_app(&home.join("Applications/Link.app"), &home).is_err());
        assert!(!offered("com.apple.Safari"));
        assert!(!offered("no.ogard.tidegauge"));
        assert!(offered("com.example.app"));
        for bad in [".", "..", "a/b.c", "com..x", "Google/Chrome", "x"] {
            assert!(!offered(bad), "{bad}");
        }
        let c = candidate(&ok, "com.example.app", &home);
        assert_eq!(c.id, "uninstall:com.example.app");
        assert_eq!(c.paths[0], ok);
        assert!(matches!(c.method, Method::Trash));
    }

    #[test]
    fn parses_mdls_timestamps_and_null() {
        assert_eq!(parse_mdls_timestamp("(null)"), None);
        assert_eq!(parse_mdls_timestamp(""), None);
        assert_eq!(parse_mdls_timestamp("1970-01-01 00:00:00 +0000"), Some(0));
        assert_eq!(parse_mdls_timestamp("2024-02-29 12:00:00 +0000"), Some(1_709_208_000));
        // +0200 is 2 hours ahead of UTC, so epoch is 7200s earlier.
        assert_eq!(parse_mdls_timestamp("2024-02-29 14:00:00 +0200"), Some(1_709_208_000));
        assert_eq!(parse_mdls_timestamp("2024-02-29 07:00:00 -0500"), Some(1_709_208_000));
    }

    #[test]
    fn reset_refuses_unrelated_paths_and_leaves_bundle_alone() {
        let home = std::fs::canonicalize(temp("reset-guard")).unwrap();
        let app = home.join("Applications/Sample.app");
        let legit = home.join("Library/Caches/com.example.sample");
        let foreign = home.join("Library/Caches/com.other.app");
        for p in [&app, &legit, &foreign] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(legit.join("data"), vec![1u8; 64]).unwrap();

        let items = leftover_items_for(&home, "com.example.sample");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].place, "Caches");
        assert_eq!(items[0].path, legit);
        assert!(items[0].bytes >= 64);

        // Selecting a path that doesn't belong to this app must be rejected before trashing anything.
        assert!(reset_app(&app, "com.example.sample", &[foreign.clone()], &home).is_err());
        assert!(app.exists());
        assert!(foreign.exists());
        // Empty selection is also refused.
        assert!(reset_app(&app, "com.example.sample", &[], &home).is_err());
        assert!(app.exists());
    }
}
