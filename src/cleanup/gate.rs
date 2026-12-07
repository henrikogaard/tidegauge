//! The safety gate: what may be listed, what waits, and the last check
//! before anything is removed (FR-9, FR-13, FR-14, NFR-2).

use super::{Candidate, Category, Method};
use crate::locale::text as l;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// The processes of this user, with what they are and where they run.
#[derive(Clone, Debug, Default)]
pub struct Procs {
    pub list: Vec<Proc>,
    /// False when the process list could not be read; then everything is
    /// treated as in use (fail closed).
    pub ok: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Proc {
    #[allow(dead_code)]
    pub pid: i32,
    /// The parent, to name who really uses a folder (FR-37).
    pub ppid: i32,
    pub name: String,
    /// Full executable path (used to match versioned binaries like Claude Code).
    pub exe: String,
    pub cwd: PathBuf,
    pub args: Vec<String>,
    /// Project or output paths referenced by build-tool arguments or
    /// `CARGO_TARGET_DIR`, resolved against `cwd`.
    pub watch_paths: Vec<PathBuf>,
    /// Explicit `-derivedDataPath` / `--target-dir` / `CARGO_TARGET_DIR`
    /// output path when the build tool named where it writes.
    pub pinned_output: Option<PathBuf>,
}

const BUILD_ARG_TOOLS: &[&str] = &[
    "java", "node", "cargo", "rustc", "cargo-nextest", "xcodebuild", "swift-build",
    "swift-package", "swift-test", "gradle", "gradlew", "clang", "go", "pnpm", "npm", "yarn", "bun",
];

fn resolve_arg_path(raw: &str, cwd: &Path) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() || raw.starts_with('-') {
        return None;
    }
    let p = PathBuf::from(raw);
    let abs = if p.is_absolute() {
        p
    } else if !cwd.as_os_str().is_empty() {
        cwd.join(p)
    } else {
        return None;
    };
    Some(std::fs::canonicalize(&abs).unwrap_or(abs))
}

/// Extract project/output paths from a build tool's argv and `CARGO_TARGET_DIR`.
pub fn parse_build_paths(args: &[String], target_dirs: &[String], cwd: &Path) -> (Vec<PathBuf>, Option<PathBuf>) {
    let mut watch = Vec::new();
    let mut pinned: Option<PathBuf> = None;
    let mut push = |p: Option<PathBuf>, is_output: bool| {
        if let Some(p) = p {
            if is_output && pinned.is_none() {
                pinned = Some(p.clone());
            }
            if !watch.contains(&p) {
                watch.push(p);
            }
        }
    };
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        let next = args.get(i + 1).map(String::as_str);
        if let Some(v) = a.strip_prefix("--manifest-path=") {
            let resolved = resolve_arg_path(v, cwd).map(|p| p.parent().map(Path::to_path_buf).unwrap_or(p));
            push(resolved, false);
        } else if a == "--manifest-path" {
            if let Some(v) = next {
                let resolved = resolve_arg_path(v, cwd).map(|p| p.parent().map(Path::to_path_buf).unwrap_or(p));
                push(resolved, false);
                i += 1;
            }
        } else if let Some(v) = a.strip_prefix("--target-dir=") {
            push(resolve_arg_path(v, cwd), true);
        } else if a == "--target-dir" {
            if let Some(v) = next {
                push(resolve_arg_path(v, cwd), true);
                i += 1;
            }
        } else if let Some(v) = a.strip_prefix("-derivedDataPath=") {
            push(resolve_arg_path(v, cwd), true);
        } else if a == "-derivedDataPath" {
            if let Some(v) = next {
                push(resolve_arg_path(v, cwd), true);
                i += 1;
            }
        } else if matches!(a, "-project" | "-workspace" | "--package-path" | "-C") {
            if let Some(v) = next {
                let resolved = resolve_arg_path(v, cwd).map(|p| {
                    if p.extension().is_some_and(|e| e == "xcodeproj" || e == "xcworkspace") {
                        p.parent().map(Path::to_path_buf).unwrap_or(p)
                    } else {
                        p
                    }
                });
                push(resolved, false);
                i += 1;
            }
        }
        i += 1;
    }
    for td in target_dirs {
        push(resolve_arg_path(td, cwd), true);
    }
    (watch, pinned)
}

impl Procs {
    pub fn read() -> Self {
        let uid = unsafe { libc::getuid() };
        let pids = crate::processes::list_pids();
        let mut list = Vec::new();
        for pid in &pids {
            let Some(bsd) = crate::processes::proc_bsd(*pid) else { continue };
            if bsd.pbi_uid != uid {
                continue;
            }
            let exe = crate::processes::proc_path(*pid);
            let name = Path::new(&exe)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let cwd = PathBuf::from(crate::processes::proc_cwd(*pid));
            let (args, watch_paths, pinned_output) = if BUILD_ARG_TOOLS.contains(&name.as_str()) {
                match crate::processes::proc_args_and_target_dirs(*pid) {
                    Some((args, targets)) => {
                        let (watch, pinned) = parse_build_paths(&args, &targets, &cwd);
                        (args, watch, pinned)
                    }
                    None => (Vec::new(), Vec::new(), None),
                }
            } else {
                (Vec::new(), Vec::new(), None)
            };
            list.push(Proc { pid: *pid, ppid: bsd.pbi_ppid as i32, name, exe, cwd, args, watch_paths, pinned_output });
        }
        Self { ok: !pids.is_empty() && !list.is_empty(), list }
    }

    /// The first process whose working folder or build-tool arguments touch `path`.
    pub fn inside(&self, path: &Path) -> Option<&Proc> {
        self.list.iter().find(|p| {
            (!p.cwd.as_os_str().is_empty() && p.cwd.starts_with(path))
                || p.watch_paths.iter().any(|w| w.starts_with(path) || path.starts_with(w))
        })
    }

    /// Who uses `path`: the first process inside it, named by the program
    /// that started it when that process is only a shell or a helper such as
    /// `sleep` (FR-37). Falls back to the helper's own name.
    pub fn user_of(&self, path: &Path) -> Option<String> {
        let first = self.inside(path)?;
        let mut p = first;
        for _ in 0..8 {
            if !HELPERS.contains(&p.name.as_str()) {
                return Some(p.name.clone());
            }
            match self.list.iter().find(|q| q.pid == p.ppid && q.pid != p.pid) {
                Some(parent) => p = parent,
                None => break,
            }
        }
        Some(first.name.clone())
    }

    fn running(&self, test: impl Fn(&Proc) -> bool) -> Option<&Proc> {
        self.list.iter().find(|p| test(p))
    }
}

/// Shells and small helpers that only run for someone else; the folder's
/// real user is the program above them.
const HELPERS: [&str; 15] =
    ["sleep", "sh", "bash", "zsh", "fish", "dash", "env", "timeout", "gtimeout", "nohup", "xargs", "tail", "cat", "caffeinate", "login"];

/// Whether `name` is a shell or thin wrapper process (used by hook ancestor filtering).
pub fn is_helper(name: &str) -> bool {
    HELPERS.contains(&name)
}

/// Why something must wait right now, or none.
pub fn lock(candidate: &Candidate, procs: &Procs) -> Option<String> {
    if !procs.ok {
        return Some(l("Can't check running apps", "Kan ikke sjekke kjørende apper").into());
    }
    let waits = |app: &str| format!("{} {app}", l("Waits for", "Venter på"));
    let named = |names: &[&str]| procs.running(|p| names.contains(&p.name.as_str()));
    match candidate.category {
        Category::XcodeBuild => {
            if candidate.id.ends_with("/clang/ModuleCache") {
                return named(&[
                    "Xcode",
                    "xcodebuild",
                    "XCBBuildService",
                    "swift-frontend",
                    "swift-build",
                    "clang",
                    "sourcekit-lsp",
                    "SourceKitService",
                ])
                .map(|p| waits(&p.name));
            }
            // Custom `-derivedDataPath` folders inside a project/worktree are
            // scoped to processes touching that folder/project rather than
            // globally blocked by unrelated xcodebuild runs.
            let is_custom_dd = candidate.facts.iter().any(|(k, _)| *k == "custom_derived_data");
            if is_custom_dd {
                if let Some(user) = candidate
                    .watch
                    .iter()
                    .chain(candidate.paths.iter())
                    .find_map(|path| procs.user_of(path))
                {
                    return Some(format!("{} {user}", l("In use by", "I bruk av")));
                }
                if named(&["Xcode"]).is_some() {
                    return Some(waits("Xcode"));
                }
                // An xcodebuild whose target path could not be determined fails closed.
                let unpinned_xb = procs.running(|p| {
                    matches!(p.name.as_str(), "xcodebuild" | "XCBBuildService")
                        && p.pinned_output.is_none()
                        && p.watch_paths.is_empty()
                });
                return unpinned_xb.map(|_| waits("Xcode"));
            }
            named(&["Xcode", "xcodebuild", "XCBBuildService"]).map(|_| waits("Xcode"))
        }
        Category::Simulators => named(&["Simulator", "launchd_sim"]).map(|_| waits("Simulator")),
        Category::PackageCaches => {
            if candidate.id.contains(".gradle") {
                return procs
                    .running(|p| p.name == "java" && p.args.iter().any(|a| a.contains("GradleDaemon")))
                    .map(|_| waits("Gradle"));
            }
            let tools = cache_tools(&candidate.id);
            procs
                .running(|p| {
                    tools.contains(&p.name.as_str())
                        || (p.name == "node"
                            && p.args.iter().take(2).any(|a| tools.iter().any(|t| a.contains(&format!("/{t}")))))
                })
                .map(|p| waits(&p.name))
        }
        Category::AppCaches => {
            let apps = app_names(&candidate.id);
            named(apps).map(|p| waits(&p.name))
        }
        Category::DevTools => {
            if candidate.id.contains("/Claude/claude-code") {
                return procs
                    .running(|p| p.name == "Claude" || p.exe.contains("/Claude/claude-code/"))
                    .map(|_| waits("Claude"));
            }
            if candidate.id.contains("/claude/versions") {
                return procs
                    .running(|p| p.name == "claude" || p.exe.contains("/claude/versions/"))
                    .map(|_| waits("Claude Code"));
            }
            None
        }
        _ => candidate
            .watch
            .iter()
            .chain(candidate.paths.iter())
            .find_map(|path| procs.user_of(path))
            .map(|name| format!("{} {name}", l("In use by", "I bruk av"))),
    }
}

/// The programs that use one package cache, by its id (path or tool tag).
/// Only these make it wait: a running cargo says nothing about pip's cache.
pub fn cache_tools(id: &str) -> &'static [&'static str] {
    const MAP: [(&str, &[&str]); 14] = [
        ("/.npm", &["npm"]),
        ("pnpm", &["pnpm"]),
        ("Yarn", &["yarn"]),
        ("/.bun", &["bun"]),
        ("/.cargo", &["cargo"]),
        ("Homebrew", &["brew"]),
        ("CocoaPods", &["pod"]),
        ("/pip", &["pip", "pip3"]),
        ("pypoetry", &["poetry"]),
        ("/uv", &["uv"]),
        ("swiftpm", &["swift-build", "swift-package", "xcodebuild"]),
        ("/go/pkg/mod", &["go"]),
        ("/.m2/", &["mvn", "mvnd"]),
        ("pub-cache", &["dart", "flutter"]),
    ];
    MAP.iter().find(|(k, _)| id.contains(k)).map_or(&[], |(_, t)| t)
}

/// The apps that use one app cache, by its path. An app's cache is cleared
/// only while it is not running (FR-27).
pub fn app_names(id: &str) -> &'static [&'static str] {
    const MAP: [(&str, &[&str]); 6] = [
        ("/Code/", &["Code", "Electron", "Code Helper"]),
        ("/Cursor/", &["Cursor", "Cursor Helper"]),
        ("/Slack/", &["Slack", "Slack Helper"]),
        ("/discord/", &["Discord", "Discord Helper"]),
        ("JetBrains", &["idea", "webstorm", "pycharm", "clion", "goland", "rustrover", "rider", "phpstorm", "studio", "fleet"]),
        ("/Unity/", &["Unity", "Unity Hub"]),
    ];
    MAP.iter().find(|(k, _)| id.contains(k)).map_or(&[], |(_, t)| t)
}

/// The user's home folder, resolved.
pub fn home() -> Option<PathBuf> {
    let home = std::fs::canonicalize(std::env::var_os("HOME").map(PathBuf::from)?).ok()?;
    (home.is_absolute() && home.components().count() > 2).then_some(home)
}

/// Agent scratch is one allowed place outside home: `/private/tmp/claude-<uid>`.
pub fn scratch_root() -> PathBuf {
    PathBuf::from(format!("/private/tmp/claude-{}", unsafe { libc::getuid() }))
}

/// Per-user macOS Clang/Swift CLI module cache (`$DARWIN_USER_CACHE_DIR/clang/ModuleCache`).
pub fn clang_module_cache_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut buf = [0u8; 4096];
        let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_CACHE_DIR, buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
        if n > 1 && n <= buf.len() {
            let s = String::from_utf8_lossy(&buf[..n - 1]).trim_end_matches('/').to_string();
            if !s.is_empty() {
                let p = PathBuf::from(s).join("clang/ModuleCache");
                return Some(std::fs::canonicalize(&p).unwrap_or(p));
            }
        }
    }
    std::env::var_os("DARWIN_USER_CACHE_DIR").map(|d| {
        let p = PathBuf::from(d).join("clang/ModuleCache");
        std::fs::canonicalize(&p).unwrap_or(p)
    })
}

/// Whether `path` sits inside a mounted external volume under `/Volumes/<vol>/<dir>/...`
/// (never the volume root itself and never a system folder) AND either lies
/// under an explicitly configured root or inside a git linked worktree.
fn is_allowed_external_path(path: &Path, allowed_roots: &[PathBuf]) -> bool {
    if allowed_roots
        .iter()
        .any(|r| !r.as_os_str().is_empty() && path.starts_with(r) && path != r.as_path())
    {
        return true;
    }
    // Check `/Volumes/<vol>/<sub...>` with at least 4 components (`/`, `Volumes`, `<vol>`, `<dir>`).
    let mut comps = path.components();
    let is_volumes = matches!(comps.next(), Some(Component::RootDir))
        && comps.next().is_some_and(|c| c.as_os_str() == "Volumes")
        && comps.next().is_some()
        && comps.next().is_some();
    if !is_volumes {
        return false;
    }
    // Only allow external `/Volumes/*` paths that are themselves a git linked
    // worktree or sit inside one (e.g. `/Volumes/Data/Worktrees/T3/repo/wt/target`).
    path.ancestors().any(|anc| {
        anc.components().count() >= 4
            && std::fs::symlink_metadata(anc.join(".git")).is_ok_and(|m| m.is_file())
    })
}

/// Paths that are never offered, nor any folder holding one.
fn protected(home: &Path) -> Vec<PathBuf> {
    [
        ".ssh",
        "Library/Keychains",
        "Library/MobileDevice/Provisioning Profiles",
        ".claude/settings.json",
        ".claude/settings.local.json",
        ".claude/CLAUDE.md",
        ".codex/config.toml",
        ".config/gh",
        ".gnupg",
        ".aws",
        ".kube",
        ".docker/config.json",
    ]
    .iter()
    .map(|r| home.join(r))
    .collect()
}

const PROTECTED_NAMES: [&str; 3] = ["gradle.properties", "debug.keystore", "release.keystore"];

fn paths_overlap(a: &Path, b: &Path) -> bool {
    if a.starts_with(b) || b.starts_with(a) {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        // On APFS's default case-insensitive layout, an excluded folder typed with
        // different casing (e.g. `~/dev/app` vs `~/Dev/app`) must still match.
        let al = PathBuf::from(a.to_string_lossy().to_lowercase());
        let bl = PathBuf::from(b.to_string_lossy().to_lowercase());
        if al.starts_with(&bl) || bl.starts_with(&al) {
            return true;
        }
    }
    false
}

/// Whether `path` matches or overlaps a user-excluded folder (exact match,
/// inside it, or a parent containing it), resolving symlinks on both sides.
pub fn is_excluded(path: &Path, excluded: &[PathBuf]) -> bool {
    let p_canon = std::fs::canonicalize(path).ok();
    excluded.iter().any(|ex| {
        if ex.as_os_str().is_empty() {
            return false;
        }
        if paths_overlap(path, ex) {
            return true;
        }
        let ex_canon = std::fs::canonicalize(ex).ok();
        match (&p_canon, &ex_canon) {
            (Some(pc), Some(ec)) => paths_overlap(pc, ec),
            (Some(pc), None) => paths_overlap(pc, ex),
            (None, Some(ec)) => paths_overlap(path, ec),
            (None, None) => false,
        }
    })
}

/// Whether `path` is protected, holds a protected path, or is home itself.
pub fn is_protected(path: &Path, home: &Path) -> bool {
    if path == home || home.starts_with(path) {
        return true;
    }
    if protected(home).iter().any(|p| p.starts_with(path) || path.starts_with(p)) {
        return true;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if PROTECTED_NAMES.contains(&name) || name.ends_with(".keystore") || name.ends_with(".jks") {
        return true;
    }
    false
}

/// A path that may be moved to the Trash: absolute, inside home (or agent
/// scratch, Clang module cache, configured project roots, or a git worktree on
/// a mounted volume), not a link nor behind one, owned by the user, not
/// protected, and not in the user's excluded folders.
pub fn validate(path: &Path, home: &Path) -> Result<PathBuf, String> {
    let s = crate::settings::Settings::load();
    validate_with_roots(path, home, &s.cleanup_excluded_paths, &s.cleanup_roots)
}

#[cfg(test)]
pub fn validate_with_excluded(path: &Path, home: &Path, excluded: &[PathBuf]) -> Result<PathBuf, String> {
    validate_with_roots(path, home, excluded, &[])
}

pub fn validate_with_roots(path: &Path, home: &Path, excluded: &[PathBuf], allowed_roots: &[PathBuf]) -> Result<PathBuf, String> {
    let refuse = |en: &'static str, nb: &'static str| Err(l(en, nb).to_string());
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return refuse("Not a plain path.", "Ikke en vanlig sti.");
    }
    let scratch = scratch_root();
    let in_scratch = path.starts_with(&scratch) && path != scratch;
    let in_clang_cache = clang_module_cache_dir().is_some_and(|c| path == c || path.starts_with(&c));
    let in_home = path.starts_with(home) && path != home;
    let canon_roots: Vec<PathBuf> = allowed_roots
        .iter()
        .map(|r| std::fs::canonicalize(r).unwrap_or_else(|_| r.clone()))
        .collect();
    let in_external = is_allowed_external_path(path, &canon_roots);
    if !in_home && !in_scratch && !in_clang_cache && !in_external {
        return refuse("Outside your home folder.", "Utenfor hjemmemappen din.");
    }
    if is_protected(path, home) {
        return refuse("A protected file or folder.", "En beskyttet fil eller mappe.");
    }
    if is_excluded(path, excluded) {
        return refuse("In your excluded folders.", "Ligger i dine utelatte mapper.");
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return refuse("It no longer exists.", "Den finnes ikke lenger.");
    };
    if meta.file_type().is_symlink() {
        return refuse("It is a link, so it was left alone.", "Det er en lenke, så den ble latt være.");
    }
    if meta.uid() != unsafe { libc::getuid() } {
        return refuse("It belongs to another user.", "Den tilhører en annen bruker.");
    }
    if std::fs::canonicalize(path).ok().as_deref() != Some(path) {
        return refuse("It sits behind a link, so it was left alone.", "Den ligger bak en lenke, så den ble latt være.");
    }
    Ok(path.to_path_buf())
}

/// What a folder looked like when it was scanned.
pub fn identity(path: &Path) -> Option<(u64, u64)> {
    std::fs::symlink_metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

/// The last check, right before removal: refuses when anything that made the
/// candidate safe has changed since the scan.
pub fn recheck(candidate: &Candidate, home: &Path, procs: &Procs) -> Result<(), String> {
    if !procs.ok {
        return Err(l("Running apps could not be checked.", "Kjørende apper kunne ikke sjekkes.").into());
    }
    let shutdown = matches!(candidate.method, Method::Tool(super::ToolAction::ShutdownSimulator(_)));
    if let Some(reason) = lock(candidate, procs).filter(|_| !shutdown) {
        return Err(reason);
    }
    match &candidate.method {
        Method::GitWorktree { .. } => {
            let path = &candidate.paths[0];
            validate(path, home)?;
            let changed = |en: &'static str, nb: &'static str| {
                Err(format!("{} {}", l("Changed since the scan:", "Endret siden skanningen:"), l(en, nb)))
            };
            if identity(path) != candidate.fingerprint.identity {
                return changed("the folder was replaced", "mappen ble byttet ut");
            }
            if super::git::head(path) != candidate.fingerprint.head {
                return changed("new commit", "ny commit");
            }
            match super::git::status(path) {
                Some(s) if s.changed.is_empty() && super::worktrees::status_hash(&s) == candidate.fingerprint.status => Ok(()),
                Some(_) => changed("files changed", "filer endret"),
                None => Err(l("git did not answer.", "git svarte ikke.").into()),
            }
        }
        Method::TrashWorktree { main } => {
            let path = &candidate.paths[0];
            validate(path, home)?;
            if identity(path) != candidate.fingerprint.identity {
                return Err(l("Changed since the scan: the folder was replaced.", "Endret siden skanningen: mappen ble byttet ut.").into());
            }
            match super::git::link_target(path) {
                Some((m, true)) if std::fs::canonicalize(&m).ok() == std::fs::canonicalize(main).ok() => Ok(()),
                _ => Err(l("It is no longer a worktree of that repo.", "Den er ikke lenger et arbeidstre i det repoet.").into()),
            }
        }
        Method::Prune { main } => {
            let s = crate::settings::Settings::load();
            if is_excluded(main, &s.cleanup_excluded_paths) {
                return Err(l("In your excluded folders.", "Ligger i dine utelatte mapper.").into());
            }
            Ok(())
        }
        Method::KnownCache(cache) => {
            let s = crate::settings::Settings::load();
            if cache.paths.iter().any(|p| is_excluded(p, &s.cleanup_excluded_paths)) {
                return Err(l("In your excluded folders.", "Ligger i dine utelatte mapper.").into());
            }
            Ok(())
        }
        Method::Tool(action) => {
            if matches!(action, super::ToolAction::GoModCache) {
                let s = crate::settings::Settings::load();
                if is_excluded(&home.join("go/pkg/mod"), &s.cleanup_excluded_paths) {
                    return Err(l("In your excluded folders.", "Ligger i dine utelatte mapper.").into());
                }
            }
            Ok(())
        }
        Method::Trash => {
            let is_project_output = candidate.category == Category::BuildOutput
                || candidate.facts.iter().any(|(k, _)| *k == "custom_derived_data");
            if is_project_output {
                let (Some(project), Some(folder)) = (candidate.watch.first(), candidate.paths.first()) else {
                    return Err(l("Changed since the scan: git now tracks it.", "Endret siden skanningen: git sporer den nå.").into());
                };
                if !super::leftovers::still_output(project, folder) {
                    return Err(l("Changed since the scan: git now tracks it.", "Endret siden skanningen: git sporer den nå.").into());
                }
            }
            let uninstall = candidate.id.starts_with("uninstall:");
            if uninstall {
                let app = &candidate.paths[0];
                super::uninstall::validate_app(app, home)?;
                if identity(app) != candidate.fingerprint.identity {
                    return Err(l("Changed since the scan: the folder was replaced.", "Endret siden skanningen: mappen ble byttet ut.").into());
                }
                if super::uninstall::running(app) {
                    return Err(l("The app is running. Quit it first.", "Appen kjører. Avslutt den først.").into());
                }
            }
            for path in candidate.paths.iter().skip(usize::from(uninstall)) {
                validate(path, home)?;
                if let Some(id) = candidate.fingerprint.identity {
                    if candidate.paths.len() == 1 && identity(path) != Some(id) {
                        return Err(l("Changed since the scan: the folder was replaced.", "Endret siden skanningen: mappen ble byttet ut.").into());
                    }
                }
            }
            Ok(())
        }
        Method::None => Err(l("Kept items are never removed.", "Elementer som beholdes fjernes aldri.").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_cache_waits_only_for_its_own_tool() {
        use super::super::{Candidate, Category, Tier};
        let procs = Procs {
            list: vec![Proc { pid: 1, ppid: 0, name: "cargo".into(), cwd: PathBuf::from("/"), ..Default::default() }],
            ok: true,
        };
        let pip = Candidate::folder(Category::PackageCaches, PathBuf::from("/Users/u/Library/Caches/pip"), "pip".into(), Tier::Safe);
        let cargo = Candidate::folder(Category::PackageCaches, PathBuf::from("/Users/u/.cargo/registry/cache"), "c".into(), Tier::Rebuild);
        assert_eq!(lock(&pip, &procs), None);
        assert!(lock(&cargo, &procs).is_some());
        let xcode = Procs { list: vec![Proc { pid: 2, name: "Xcode".into(), ..Default::default() }], ok: true };
        let dd = Candidate::folder(Category::XcodeBuild, PathBuf::from("/Users/u/Library/Developer/Xcode/DerivedData/A"), "a".into(), Tier::Safe);
        assert!(lock(&dd, &xcode).is_some());
    }

    #[test]
    fn protected_paths_never_listed() {
        let home = Path::new("/Users/u");
        for p in [
            "/Users/u/.ssh",
            "/Users/u/.ssh/id_ed25519",
            "/Users/u/Library/Keychains",
            "/Users/u/.claude/settings.json",
            "/Users/u/app/android/gradle.properties",
            "/Users/u/app/debug.keystore",
            "/Users/u/app/sign.jks",
            "/Users/u",
        ] {
            assert!(is_protected(Path::new(p), home), "{p}");
        }
        assert!(!is_protected(Path::new("/Users/u/Dev/r/target"), home));
    }

    #[test]
    fn parent_of_protected_refused() {
        let home = Path::new("/Users/u");
        assert!(is_protected(Path::new("/Users/u/Library"), home));
        assert!(is_protected(Path::new("/Users/u/.claude"), home));
        assert!(is_protected(Path::new("/Users"), home));
    }

    #[test]
    fn validate_refuses_links_and_outside_home() {
        let dir = super::super::test_support::temp("gate");
        let home = std::fs::canonicalize(&dir).unwrap();
        let real = home.join("real");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, home.join("link")).unwrap();
        assert!(validate(&real, &home).is_ok());
        assert!(validate(&home.join("link"), &home).is_err());
        assert!(validate(Path::new("/etc"), &home).is_err());
        assert!(validate(&home, &home).is_err());
        assert!(validate(&home.join("real/../real"), &home).is_err());
    }

    #[test]
    fn excluded_folders_block_exact_children_and_parents() {
        let dir = super::super::test_support::temp("excluded");
        let home = std::fs::canonicalize(&dir).unwrap();
        let keep = home.join("Dev/client");
        let child = keep.join("node_modules");
        let other = home.join("Dev/other");
        std::fs::create_dir_all(&child).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let ex = vec![keep.clone()];
        assert!(validate_with_excluded(&keep, &home, &ex).is_err(), "exact match");
        assert!(validate_with_excluded(&child, &home, &ex).is_err(), "child inside excluded");
        assert!(validate_with_excluded(&home.join("Dev"), &home, &ex).is_err(), "parent holding excluded");
        assert!(validate_with_excluded(&other, &home, &ex).is_ok(), "sibling unaffected");
    }

    #[test]
    fn names_who_started_a_helper() {
        let dir = PathBuf::from("/Users/x/Dev/app");
        let p = |pid, ppid, name: &str, cwd: &str| Proc { pid, ppid, name: name.into(), cwd: PathBuf::from(cwd), ..Default::default() };
        let procs = Procs {
            list: vec![p(30, 20, "sleep", "/Users/x/Dev/app/src"), p(20, 10, "zsh", "/Users/x/Dev/app"), p(10, 1, "claude", "/Users/x")],
            ok: true,
        };
        assert_eq!(procs.user_of(&dir).as_deref(), Some("claude"));
        let alone = Procs { list: vec![p(20, 5, "zsh", "/Users/x/Dev/app")], ok: true };
        assert_eq!(alone.user_of(&dir).as_deref(), Some("zsh"), "a terminal tab still names its shell");
        let looped = Procs { list: vec![p(7, 7, "sleep", "/Users/x/Dev/app")], ok: true };
        assert_eq!(looped.user_of(&dir).as_deref(), Some("sleep"));
        assert_eq!(procs.user_of(Path::new("/elsewhere")), None);
    }

    #[test]
    fn argv_and_target_dir_scope_locks_accurately() {
        use super::super::{Candidate, Category, Tier};
        let (watch, pinned) = parse_build_paths(
            &["cargo".into(), "build".into(), "--manifest-path".into(), "/Users/u/Dev/repoA/Cargo.toml".into()],
            &["/Users/u/Dev/shared-target".into()],
            Path::new("/Users/u"),
        );
        assert!(watch.contains(&PathBuf::from("/Users/u/Dev/repoA")));
        assert_eq!(pinned, Some(PathBuf::from("/Users/u/Dev/shared-target")));

        let (xb_watch, xb_pin) = parse_build_paths(
            &["xcodebuild".into(), "-derivedDataPath".into(), "/Users/u/Dev/appA/.dd".into()],
            &[],
            Path::new("/Users/u"),
        );
        let procs = Procs {
            list: vec![Proc {
                pid: 42,
                ppid: 1,
                name: "xcodebuild".into(),
                exe: String::new(),
                cwd: PathBuf::from("/Users/u"),
                args: vec!["xcodebuild".into(), "-derivedDataPath".into(), "/Users/u/Dev/appA/.dd".into()],
                watch_paths: xb_watch,
                pinned_output: xb_pin,
            }],
            ok: true,
        };
        let mut dd_a = Candidate::folder(Category::XcodeBuild, PathBuf::from("/Users/u/Dev/appA/.dd"), "appA · .dd".into(), Tier::Rebuild);
        dd_a.watch = vec![PathBuf::from("/Users/u/Dev/appA")];
        dd_a.facts.push(("custom_derived_data", "yes".into()));
        let mut dd_b = Candidate::folder(Category::XcodeBuild, PathBuf::from("/Users/u/Dev/appB/.dd"), "appB · .dd".into(), Tier::Rebuild);
        dd_b.watch = vec![PathBuf::from("/Users/u/Dev/appB")];
        dd_b.facts.push(("custom_derived_data", "yes".into()));

        assert!(lock(&dd_a, &procs).is_some(), "targeted custom DerivedData is locked");
        assert!(lock(&dd_b, &procs).is_none(), "unrelated custom DerivedData is not blocked");
    }

    #[test]
    fn configured_external_roots_pass_validate_with_roots() {
        let dir = super::super::test_support::temp("ext-root");
        let home = dir.join("home");
        let ext = dir.join("vol-root");
        let child = ext.join("repo/target");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&child).unwrap();
        assert!(validate_with_roots(&child, &home, &[], &[]).is_err());
        assert!(validate_with_roots(&child, &home, &[], &[ext.clone()]).is_ok());
        assert!(validate_with_roots(&ext, &home, &[], &[ext.clone()]).is_err(), "never removes the configured root itself");
    }

    #[test]
    fn recheck_refuses_custom_derived_data_when_files_become_tracked() {
        use super::super::test_support::*;
        use super::super::{Category, Tier};
        let home = temp("recheck-dd");
        let r = repo(&home, "app");
        std::fs::write(r.join(".gitignore"), ".dd/\n").unwrap();
        git(&r, &["add", ".gitignore"]);
        git(&r, &["commit", "-qm", "ignore dd"]);
        let dd = r.join(".dd");
        std::fs::create_dir_all(dd.join("Build")).unwrap();
        std::fs::create_dir_all(dd.join("Logs")).unwrap();
        std::fs::create_dir_all(dd.join("Index.noindex")).unwrap();

        let mut c = super::super::Candidate::folder(Category::XcodeBuild, dd.clone(), "app · .dd".into(), Tier::Rebuild);
        c.watch = vec![r.clone()];
        c.facts.push(("custom_derived_data", "yes".into()));
        let procs = Procs { list: Vec::new(), ok: true };
        assert!(recheck(&c, &home, &procs).is_ok(), "ignored untracked custom DerivedData passes");

        // Now force-track a file inside `.dd`: recheck must fail closed even though category is XcodeBuild.
        std::fs::write(dd.join("Logs/keep.txt"), "tracked").unwrap();
        git(&r, &["add", "-f", ".dd/Logs/keep.txt"]);
        assert!(recheck(&c, &home, &procs).is_err(), "newly tracked file inside custom DerivedData must be refused");
    }

    #[test]
    fn devtools_lock_matches_versioned_claude_code_exe_path() {
        use super::super::{Candidate, Category, Tier};
        let procs = Procs {
            list: vec![Proc {
                pid: 42,
                ppid: 1,
                name: "2.1.300".into(),
                exe: "/Users/u/.local/share/claude/versions/2.1.300".into(),
                ..Default::default()
            }],
            ok: true,
        };
        let mut cli = Candidate::folder(
            Category::DevTools,
            PathBuf::from("/Users/u/.local/share/claude/versions/2.1.100"),
            "Old Claude Code versions".into(),
            Tier::Safe,
        );
        cli.id = "claude:cli-versions:/Users/u/.local/share/claude/versions".into();
        assert!(lock(&cli, &procs).is_some(), "native versioned claude binary must lock CLI cleanup");
    }

    #[test]
    fn is_excluded_resolves_symlinks() {
        let dir = super::super::test_support::temp("excl-sym");
        let real = dir.join("real/project");
        let link = dir.join("link");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(dir.join("real"), &link).unwrap();
        assert!(is_excluded(&real.join("target"), &[link.join("project")]));
    }

}
