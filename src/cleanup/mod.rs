//! Cleanup: find what agent work and developer tools leave behind, and
//! remove what is provably safe after you confirm. See
//! `docs/design/cleanup.md` for the requirements (FR-n) and decisions (D-n).
//!
//! Nothing here removes anything during a scan. Removal happens only in
//! `remove::run`, for a plan the user confirmed, and each item is checked
//! again right before it goes (`gate::recheck`).

pub mod agent;
pub mod auto;
pub mod backup;
pub mod bulk;
pub mod cli;
pub mod fsevents;
pub mod gate;
pub mod git;
pub mod growth;
pub mod history;
pub mod hooks;
pub mod leftovers;
pub mod pressure;
pub mod remove;
pub mod uninstall;
pub mod worktrees;

use crate::locale::text as l;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    AgentWorktrees,
    XcodeBuild,
    Simulators,
    BuildOutput,
    PackageCaches,
    Logs,
    AgentScratch,
    Downloads,
    Archives,
    AgentHistory,
    AppLeftovers,
    AppCaches,
    DevTools,
    Containers,
    Unclassified,
}

impl Category {
    pub const ALL: [Category; 15] = [
        Self::AgentWorktrees,
        Self::XcodeBuild,
        Self::Simulators,
        Self::BuildOutput,
        Self::PackageCaches,
        Self::Containers,
        Self::Logs,
        Self::AgentScratch,
        Self::Downloads,
        Self::Archives,
        Self::AgentHistory,
        Self::AppLeftovers,
        Self::AppCaches,
        Self::DevTools,
        Self::Unclassified,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::AgentWorktrees => l("Agent worktrees", "Agent-arbeidstrær"),
            Self::XcodeBuild => l("Xcode build data", "Xcode-byggdata"),
            Self::Simulators => l("Simulators", "Simulatorer"),
            Self::BuildOutput => l("Project build output", "Byggresultater i prosjekter"),
            Self::PackageCaches => l("Package caches", "Pakkebufre"),
            Self::Logs => l("Logs and crash reports", "Logger og krasjrapporter"),
            Self::AgentScratch => l("Agent scratch folders", "Agentenes kladdemapper"),
            Self::Downloads => l("Downloads and installers", "Nedlastinger og installasjonsfiler"),
            Self::Archives => l("Backups and archives", "Sikkerhetskopier og arkiver"),
            Self::AgentHistory => l("Agent history", "Agenthistorikk"),
            Self::AppLeftovers => l("Leftovers of removed apps", "Rester etter fjernede apper"),
            Self::AppCaches => l("App and editor caches", "Buffere i apper og editorer"),
            Self::DevTools => l("Toolchains and emulators", "Verktøykjeder og emulatorer"),
            Self::Containers => l("Docker & containers", "Docker og containere"),
            Self::Unclassified => l("Unclassified project folders", "Uklassifiserte prosjektmapper"),
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::AgentWorktrees => "icons/git-compare-arrows.svg",
            Self::XcodeBuild => "icons/hammer.svg",
            Self::Simulators => "icons/smartphone.svg",
            Self::BuildOutput => "icons/folder-code.svg",
            Self::PackageCaches => "icons/package.svg",
            Self::Logs => "icons/file-text.svg",
            Self::AgentScratch => "icons/bot.svg",
            Self::Downloads => "icons/download.svg",
            Self::Archives => "icons/layers.svg",
            Self::AgentHistory => "icons/clock.svg",
            Self::AppLeftovers => "icons/app-window.svg",
            Self::AppCaches => "icons/layout-grid.svg",
            Self::DevTools => "icons/terminal.svg",
            Self::Containers => "icons/package.svg",
            Self::Unclassified => "icons/folder-search.svg",
        }
    }
    /// Plain-language explanation of what this group holds and what happens if removed.
    pub fn summary(self) -> &'static str {
        match self {
            Self::AgentWorktrees => l(
                "Merged, clean git worktrees made by coding agents. Removed via git; branches stay.",
                "Flettede, rene git-arbeidstrær laget av kodeagenter. Fjernes med git; grenene blir værende.",
            ),
            Self::XcodeBuild => l(
                "Temporary Xcode build output. Xcode recreates it the next time you build.",
                "Midlertidige Xcode-byggfiler. Xcode oppretter dem på nytt neste gang du bygger.",
            ),
            Self::Simulators => l(
                "Unavailable simulator runtimes and devices no longer needed by Xcode.",
                "Utilgjengelige simulator-kjøretider og enheter som Xcode ikke lenger trenger.",
            ),
            Self::BuildOutput => l(
                "Untracked node_modules, target and build folders in idle projects. Rebuilt on install.",
                "Usporede node_modules-, target- og byggmapper i inaktive prosjekter. Bygges på nytt ved behov.",
            ),
            Self::PackageCaches => l(
                "Downloaded package caches kept to speed up installs. Package managers refetch as needed.",
                "Nedlastede pakkebufre som gir raskere installasjon. Pakkebehandlere laster ned på nytt ved behov.",
            ),
            Self::Logs => l(
                "Diagnostic logs and old crash reports written over time. Almost never needed.",
                "Diagnoselogger og gamle krasjrapporter skrevet over tid. Nesten aldri nødvendig.",
            ),
            Self::AgentScratch => l(
                "Temporary scratch folders left in /tmp by coding-agent runs.",
                "Midlertidige kladdemapper lagt igjen i /tmp av kodeagenter.",
            ),
            Self::Downloads => l(
                "Installer disk images and packages in Downloads older than 30 days.",
                "Installasjonsbilder og pakker i Nedlastinger eldre enn 30 dager.",
            ),
            Self::Archives => l(
                "Backups and Xcode archives holding your own releases or device copies.",
                "Sikkerhetskopier og Xcode-arkiver med dine egne utgivelser eller enhetskopier.",
            ),
            Self::AgentHistory => l(
                "Saved transcripts and session logs from coding agents.",
                "Lagrede samtaler og øktlogger fra kodeagenter.",
            ),
            Self::AppLeftovers => l(
                "~/Library folders and preferences from makers with no installed app left.",
                "~/Library-mapper og innstillinger fra utviklere uten noen installert app igjen.",
            ),
            Self::AppCaches => l(
                "Temporary caches apps and editors keep to open faster. Rebuilt automatically.",
                "Midlertidige bufre apper og editorer bruker for å åpne raskere. Bygges opp igjen automatisk.",
            ),
            Self::DevTools => l(
                "Installed toolchains, language versions and emulators kept for development.",
                "Installerte verktøykjeder, språkversjoner og emulatorer for utvikling.",
            ),
            Self::Containers => l(
                "Unused Docker or OrbStack build cache and dangling images. Recreated on next build.",
                "Ubrukt byggbuffer og løse bilder fra Docker eller OrbStack. Gjenoppbygges ved neste bygg.",
            ),
            Self::Unclassified => l(
                "Large git-ignored folders no rule recognizes yet. Review in Finder before removing.",
                "Store git-ignorerte mapper som ingen regel gjenkjenner ennå. Sjekk i Finder før du fjerner.",
            ),
        }
    }
}

/// Safe: a pure cache or provably finished work. Rebuild: costs a download
/// or a build. Keep: holds real data; shown, never removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    Safe,
    Rebuild,
    Keep,
}

/// How far a cleanup goes (FR-10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
    Safe,
    #[default]
    Balanced,
    Deep,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Safe => l("Safe", "Trygg"),
            Self::Balanced => l("Balanced", "Balansert"),
            Self::Deep => l("Deep", "Grundig"),
        }
    }
    /// Whether this level ticks `c`. `idle_days` is the Balanced threshold.
    pub fn ticks(self, c: &Candidate, idle_days: u32, now: i64) -> bool {
        let idle = |days: u32| c.last_used.is_none_or(|t| now - t >= days as i64 * 86_400);
        match (c.tier, self) {
            (Tier::Keep, _) => false,
            (Tier::Safe, _) => true,
            (Tier::Rebuild, Level::Safe) => false,
            (Tier::Rebuild, Level::Balanced) => idle(idle_days),
            (Tier::Rebuild, Level::Deep) => idle(7),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolAction {
    GoModCache,
    ShutdownSimulator(String),
    DockerBuilderPrune,
    DockerImagePrune,
}

#[derive(Clone, Debug)]
pub enum Method {
    /// `git worktree remove` from the main checkout; the branch stays.
    GitWorktree { main: PathBuf },
    /// A worktree removed by hand, uncommitted work and all (FR-34, D-18):
    /// the folder goes to the Trash, then `git worktree prune` in `main`.
    TrashWorktree { main: PathBuf },
    /// `git worktree prune` for records whose folder is already gone.
    Prune { main: PathBuf },
    /// Every path moves to the Trash.
    Trash,
    /// A known cache, cleared by `caches::clear` (which validates again).
    KnownCache(crate::caches::Cache),
    Tool(ToolAction),
    /// Shown only.
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorktreeState {
    Removable,
    Review,
    Active,
    InUse,
    Orphan,
}

impl WorktreeState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Removable => l("Removable", "Kan fjernes"),
            Self::Review => l("Review", "Se over"),
            Self::Active => l("Active", "Aktiv"),
            Self::InUse => l("In use", "I bruk"),
            Self::Orphan => l("Orphan", "Foreldreløs"),
        }
    }
}

/// What made the candidate safe at scan time, compared again before removal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fingerprint {
    pub head: Option<String>,
    pub status: u64,
    pub identity: Option<(u64, u64)>,
}

/// The agent's advice on one candidate (FR-18). Advice only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentNote {
    pub keep: bool,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    /// Stable across rescans: the canonical path, or a tool tag.
    pub id: String,
    pub category: Category,
    pub title: String,
    /// One more line: the reason for its state, its branch, its idle time.
    pub detail: String,
    pub paths: Vec<PathBuf>,
    /// Folders where a running process makes it wait.
    pub watch: Vec<PathBuf>,
    pub bytes: Option<u64>,
    pub last_used: Option<i64>,
    pub tier: Tier,
    pub method: Method,
    pub lock: Option<String>,
    pub state: Option<WorktreeState>,
    pub fingerprint: Fingerprint,
    pub note: Option<AgentNote>,
    /// For the agent: repo, branch and so on.
    pub facts: Vec<(&'static str, String)>,
}

impl Candidate {
    pub fn folder(category: Category, path: PathBuf, title: String, tier: Tier) -> Self {
        Self {
            id: path.display().to_string(),
            category,
            title,
            detail: String::new(),
            watch: vec![path.clone()],
            fingerprint: Fingerprint { identity: gate::identity(&path), ..Default::default() },
            paths: vec![path],
            bytes: None,
            last_used: None,
            tier,
            method: Method::Trash,
            lock: None,
            state: None,
            note: None,
            facts: Vec::new(),
        }
    }
    /// Whether it can be ticked now.
    pub fn selectable(&self) -> bool {
        self.tier != Tier::Keep && self.lock.is_none() && self.bytes.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Finding,
    Measuring,
    Done,
}

#[derive(Clone, Debug)]
pub struct ScanState {
    pub candidates: Vec<Candidate>,
    /// Verified build outputs inside each worktree, keyed by worktree candidate id.
    pub worktree_builds: HashMap<String, Vec<Candidate>>,
    /// Largest size increases compared against the previous completed scan.
    pub growth: Option<growth::GrowthReport>,
    /// Places that could not be checked, with why.
    pub skipped: Vec<(String, String)>,
    pub phase: Phase,
    pub finished: Option<Instant>,
    pub pressure: Option<pressure::Pressure>,
    /// Whether git could run at all.
    pub git: bool,
}

impl ScanState {
    pub(crate) fn new() -> Self {
        Self {
            candidates: Vec::new(),
            worktree_builds: HashMap::new(),
            growth: None,
            skipped: Vec::new(),
            phase: Phase::Finding,
            finished: None,
            pressure: None,
            git: git::executable().is_some(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScanConfig {
    pub roots: Vec<PathBuf>,
    pub excluded: Vec<PathBuf>,
    pub active_days: u32,
    pub use_gh: bool,
    pub include_downloads: bool,
    /// Rebuild items idle this long are part of a Balanced cleanup.
    pub build_idle_days: u32,
    /// Look for worktrees only (clean after merge, `tidegauge cleanup worktrees`).
    pub only_worktrees: bool,
}

impl ScanConfig {
    pub fn from_settings(s: &crate::settings::Settings, agent_folders: Vec<PathBuf>) -> Self {
        let mut roots = default_roots();
        roots.extend(s.cleanup_roots.iter().cloned());
        roots.extend(agent_folders);
        Self {
            roots,
            excluded: s.cleanup_excluded_paths.clone(),
            active_days: s.cleanup_active_days.max(1),
            use_gh: s.cleanup_use_gh,
            include_downloads: s.cleanup_include_downloads,
            build_idle_days: s.cleanup_build_idle_days.max(1),
            only_worktrees: false,
        }
    }

    /// From the saved settings, with the folders running agents work in.
    pub fn current() -> Self {
        let agents = crate::engine::latest().agents.iter().filter_map(|s| s.folder.as_ref()).map(PathBuf::from).collect();
        Self::from_settings(&crate::settings::Settings::load(), agents)
    }
}

/// `~/Dev`, `~/Developer`, `~/Projects` and `~/code` when they exist (Q-1).
pub fn default_roots() -> Vec<PathBuf> {
    let Some(home) = gate::home() else { return Vec::new() };
    ["Dev", "Developer", "Projects", "code"]
        .iter()
        .map(|d| home.join(d))
        .filter(|p| p.is_dir())
        .collect()
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn measure(c: &Candidate, cancel: &AtomicBool, token: fsevents::ScanToken) -> Option<u64> {
    let mut total = 0u64;
    let mut measured_any = false;
    for path in &c.paths {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            if c.paths.len() == 1 {
                return None;
            }
            continue;
        };
        if meta.is_file() {
            total = total.saturating_add(bulk::file_private_bytes(path).unwrap_or(0));
            measured_any = true;
            continue;
        }
        use std::os::unix::fs::MetadataExt;
        let dev = meta.dev();
        let ino = meta.ino();
        let mtime = meta.mtime();
        if c.category != Category::AgentScratch {
            if let Some(b) = fsevents::get(path, dev, ino, mtime, &c.fingerprint.head) {
                total = total.saturating_add(b);
                measured_any = true;
                continue;
            }
        }
        let bytes = crate::caches::folder_bytes_until(path, Some(cancel))?;
        fsevents::put_for(
            token,
            path.clone(),
            fsevents::SizeEntry { dev, ino, mtime, head: c.fingerprint.head.clone(), bytes },
        );
        total = total.saturating_add(bytes);
        measured_any = true;
    }
    measured_any.then_some(total)
}

/// What the last full scan found ready at the Balanced level, and when:
/// the menu-bar panel's "ready to free" line (FR-17).
pub static READY: Mutex<Option<(u64, i64)>> = Mutex::new(None);

/// Rich summary of the last full Cleanup scan for the menu-bar popover and ⌘K.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadySummary {
    pub ready_bytes: u64,
    pub merged_worktrees: usize,
    pub wt_build_bytes: u64,
    pub at: i64,
}

pub static SUMMARY: Mutex<Option<ReadySummary>> = Mutex::new(None);

/// Fresh (< 24h) summary of the last completed full Cleanup scan.
pub fn summary_fresh() -> Option<ReadySummary> {
    let s = (*SUMMARY.lock().unwrap())?;
    (now() - s.at < 86_400).then_some(s)
}

/// The Balanced total of the last Cleanup scan when it is at least `min_bytes`
/// and less than a day old.
pub fn ready_fresh(min_bytes: u64) -> Option<u64> {
    let (bytes, at) = (*READY.lock().unwrap())?;
    (bytes >= min_bytes && now() - at < 86_400).then_some(bytes)
}

/// Whether a worktree is idle enough for bulk "Clear idle builds" actions:
/// never Active, never InUse or git-locked, and either already merged
/// (`Removable`) or untouched for at least `active_days`.
pub fn is_idle_worktree_for_builds(c: &Candidate, active_days: u32, now: i64) -> bool {
    if c.category != Category::AgentWorktrees {
        return false;
    }
    if c.lock.is_some() || c.facts.iter().any(|(k, _)| *k == "locked") {
        return false;
    }
    match c.state {
        Some(WorktreeState::Removable) => true,
        Some(WorktreeState::Active | WorktreeState::InUse) | None => false,
        Some(WorktreeState::Review | WorktreeState::Orphan) => {
            c.last_used.is_none_or(|t| now - t >= active_days.max(1) as i64 * 86_400)
        }
    }
}

/// Recompute and publish `READY` / `SUMMARY` from a completed scan state.
pub fn refresh_summary(scan: &ScanState, idle_days: u32, active_days: u32) {
    let at = now();
    let ready = balanced_bytes(&scan.candidates, idle_days);
    let merged_worktrees = scan
        .candidates
        .iter()
        .filter(|c| c.category == Category::AgentWorktrees && c.state == Some(WorktreeState::Removable) && c.selectable())
        .count();
    // Only count idle, non-Removable worktree builds here so Removable
    // worktrees already included in `ready_bytes` aren't double-counted and
    // hot Active checkouts are never suggested for bulk clearing.
    let idle_wt_builds: Vec<&Candidate> = scan
        .candidates
        .iter()
        .filter(|c| c.state != Some(WorktreeState::Removable) && is_idle_worktree_for_builds(c, active_days, at))
        .filter_map(|c| scan.worktree_builds.get(&c.id))
        .flat_map(|v| v.iter())
        .filter(|b| b.selectable() && b.bytes.is_some_and(|n| n > 0))
        .collect();
    let wt_build_bytes: u64 = without_nested(idle_wt_builds).iter().filter_map(|b| b.bytes).sum();
    READY.lock().unwrap().replace((ready, at));
    SUMMARY.lock().unwrap().replace(ReadySummary {
        ready_bytes: ready,
        merged_worktrees,
        wt_build_bytes,
        at,
    });
}

fn covers_candidate(parent: &Candidate, child: &Candidate) -> bool {
    !child.paths.is_empty()
        && child
            .paths
            .iter()
            .any(|cp| parent.paths.iter().any(|pp| cp == pp || cp.starts_with(pp)))
}

/// Select non-nested, selectable items in least-regret order until cumulative
/// estimated size reaches `target_bytes` (for "Free 10 / 20 / 50 GB" presets).
///
/// Nesting is resolved incrementally during selection rather than up front so a
/// higher-regret parent (`Tier::Rebuild` DerivedData) never evicts lower-regret
/// `Tier::Safe` children (orphaned DerivedData projects) before they are picked.
pub fn target_plan<'a>(cands: &'a [Candidate], target_bytes: u64, now: i64) -> Vec<&'a Candidate> {
    if target_bytes == 0 {
        return Vec::new();
    }
    let mut eligible: Vec<&Candidate> = cands
        .iter()
        .filter(|c| c.selectable() && c.bytes.is_some_and(|b| b > 0))
        .collect();
    eligible.sort_by_key(|c| {
        let rank: u8 = match (c.tier, c.category) {
            (Tier::Safe, Category::Logs | Category::AgentScratch | Category::Simulators | Category::DevTools) => 0,
            (Tier::Safe, Category::AgentWorktrees | Category::XcodeBuild) => 1,
            (Tier::Safe, _) => 2,
            (Tier::Rebuild, _) => 3,
            (Tier::Keep, _) => 4,
        };
        // Older items come first inside the same rank (None treated as oldest),
        // tie-broken by larger size so fewer items are touched.
        let age_bucket = c.last_used.unwrap_or(0).min(now);
        (rank, age_bucket, std::cmp::Reverse(c.bytes.unwrap_or(0)))
    });
    let mut picked: Vec<&Candidate> = Vec::new();
    let mut got = 0u64;
    for c in eligible {
        if got >= target_bytes {
            break;
        }
        // Skip if an already-picked candidate already covers `c` (same path or ancestor).
        if picked.iter().any(|p| p.id == c.id || covers_candidate(p, c)) {
            continue;
        }
        let c_bytes = c.bytes.unwrap_or(0);
        // If `c` is an ancestor of already-picked lower-regret items, replace
        // them cleanly so nothing is double-counted or double-deleted.
        let subsumed_bytes: u64 = picked
            .iter()
            .filter(|p| covers_candidate(c, p))
            .filter_map(|p| p.bytes)
            .sum();
        if subsumed_bytes > 0 {
            if c_bytes <= subsumed_bytes {
                continue;
            }
            picked.retain(|p| !covers_candidate(c, p));
            got = got.saturating_sub(subsumed_bytes);
        }
        got = got.saturating_add(c_bytes);
        picked.push(c);
    }
    picked
}

/// Split a plan's bytes into `(immediate_bytes, trash_bytes)`: git/tool
/// actions free space right away, while Trash moves free space when the Trash
/// is emptied.
pub fn reclaim_split(plan: &[&Candidate]) -> (u64, u64) {
    let mut immediate = 0u64;
    let mut trash = 0u64;
    for c in plan {
        let b = c.bytes.unwrap_or(0);
        let is_immediate = match &c.method {
            Method::GitWorktree { .. } | Method::Prune { .. } | Method::Tool(_) => true,
            Method::KnownCache(k) => k.kind.method() == crate::caches::Method::Tool,
            Method::Trash | Method::TrashWorktree { .. } | Method::None => false,
        };
        if is_immediate {
            immediate = immediate.saturating_add(b);
        } else {
            trash = trash.saturating_add(b);
        }
    }
    (immediate, trash)
}

/// Ticked items minus any inside another ticked item, so nothing counts twice.
pub fn without_nested(on: Vec<&Candidate>) -> Vec<&Candidate> {
    // Index every path once; then each candidate looks up its own paths and
    // their parents. Linear in the number of paths, so a scan with tens of
    // thousands of items does not stall a redraw.
    let mut owners: HashMap<&Path, Vec<(usize, &str)>> = HashMap::new();
    for (i, c) in on.iter().enumerate() {
        for p in &c.paths {
            owners.entry(p.as_path()).or_default().push((i, c.id.as_str()));
        }
    }
    let other = |path: &Path, me: &str, before: Option<usize>| {
        owners.get(path).is_some_and(|v| v.iter().any(|(j, id)| *id != me && before.is_none_or(|i| *j < i)))
    };
    on.iter()
        .copied()
        .enumerate()
        .filter(|(i, c)| {
            !c.paths.iter().any(|p| other(p, &c.id, Some(*i)) || p.ancestors().skip(1).any(|a| other(a, &c.id, None)))
        })
        .map(|(_, c)| c)
        .collect()
}

/// The size of a Balanced cleanup with no manual ticks.
pub fn balanced_bytes(cands: &[Candidate], idle_days: u32) -> u64 {
    let now = now();
    without_nested(cands.iter().filter(|c| c.selectable() && Level::Balanced.ticks(c, idle_days, now)).collect())
        .iter()
        .filter_map(|c| c.bytes)
        .sum()
}

/// Run a whole scan on this thread and return the result.
pub fn scan_blocking(cfg: ScanConfig) -> ScanState {
    let state = Arc::new(Mutex::new(ScanState::new()));
    run_scan(cfg, Arc::new(AtomicBool::new(false)), state.clone());
    let s = state.lock().unwrap().clone();
    s
}

/// Start a scan on worker threads (D-9). The view reads the returned state
/// while it draws; `cancel` stops it within about a second.
pub fn scan(cfg: ScanConfig, cancel: Arc<AtomicBool>) -> Arc<Mutex<ScanState>> {
    let state = Arc::new(Mutex::new(ScanState::new()));
    let shared = state.clone();
    std::thread::Builder::new()
        .name("cleanup-scan".into())
        .spawn(move || run_scan(cfg, cancel, shared))
        .ok();
    state
}

fn push(state: &Mutex<ScanState>, excluded: &[PathBuf], mut found: Vec<Candidate>) {
    let mut s = state.lock().unwrap();
    for c in found.drain(..) {
        if !excluded.is_empty() && c.paths.iter().any(|p| gate::is_excluded(p, excluded)) {
            continue;
        }
        // A path already listed under another name (the SwiftPM cache is
        // also a bundle-id folder) is listed once, by whoever came first.
        let claimed = !c.paths.is_empty() && c.paths.iter().all(|p| s.candidates.iter().any(|x| x.paths.contains(p)));
        if !claimed && !s.candidates.iter().any(|x| x.id == c.id) {
            s.candidates.push(c);
        }
    }
}

fn skip(state: &Mutex<ScanState>, place: &Path, why: &str) {
    state.lock().unwrap().skipped.push((place.display().to_string(), why.to_string()));
}

fn run_scan(cfg: ScanConfig, cancel: Arc<AtomicBool>, state: Arc<Mutex<ScanState>>) {
    let Some(home) = gate::home() else {
        state.lock().unwrap().phase = Phase::Done;
        return;
    };
    let procs = gate::Procs::read();
    let stop = || cancel.load(Ordering::Relaxed);

    // Prepare the persistent FSEvents size index for this scan.
    let mut watch_roots = vec![home.clone(), gate::scratch_root()];
    if let Some(clang) = gate::clang_module_cache_dir() {
        watch_roots.push(clang);
    }
    watch_roots.extend(cfg.roots.iter().cloned());
    let scan_token = fsevents::begin_scan(&watch_roots);

    // Worktrees first: the biggest win and the riskiest contract.
    let mut discovered_repos: Vec<PathBuf> = Vec::new();
    if git::executable().is_some() {
        let repos = worktrees::find_repos(&cfg.roots, &home, &cancel);
        discovered_repos = repos.clone();
        let queue = Mutex::new(repos);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| loop {
                    if stop() {
                        return;
                    }
                    let Some(repo) = queue.lock().unwrap().pop() else { return };
                    match worktrees::audit_repo(&repo, &cfg, &home, &procs) {
                        Ok(found) => push(&state, &cfg.excluded, found),
                        Err(why) => skip(&state, &repo, &why),
                    }
                });
            }
        });
        if !stop() {
            push(&state, &cfg.excluded, worktrees::orphans(&cfg.roots, &home));
        }
    }

    // Per-worktree build outputs (so idle checkouts can clear `target`,
    // `node_modules`, `.build`, or custom DerivedData while keeping the branch).
    let wt_entries: Vec<(String, PathBuf, String)> = state
        .lock()
        .unwrap()
        .candidates
        .iter()
        .filter(|c| c.category == Category::AgentWorktrees && !c.paths.is_empty())
        .map(|c| (c.id.clone(), c.paths[0].clone(), c.title.clone()))
        .collect();
    if !stop() && git::executable().is_some() && !wt_entries.is_empty() {
        let wt_queue = Mutex::new(wt_entries);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| loop {
                    if stop() {
                        return;
                    }
                    let Some((wt_id, wt_path, wt_title)) = wt_queue.lock().unwrap().pop() else { return };
                    let outs = worktrees::build_outputs_for(&wt_path, &wt_title, &home, &cfg.excluded, &cfg.roots, &procs, &cancel);
                    if !outs.is_empty() {
                        state.lock().unwrap().worktree_builds.insert(wt_id, outs);
                    }
                });
            }
        });
    }

    // Leftovers and known places.
    if !stop() && !cfg.only_worktrees {
        let worktree_paths: Vec<PathBuf> = state
            .lock()
            .unwrap()
            .candidates
            .iter()
            .filter(|c| c.category == Category::AgentWorktrees)
            .flat_map(|c| c.paths.clone())
            .collect();
        let (caches, unmeasured) = leftovers::known_caches(&cancel);
        push(&state, &cfg.excluded, caches);
        for (place, why) in unmeasured {
            skip(&state, Path::new(&place), &why);
        }
        push(&state, &cfg.excluded, leftovers::derived_orphans(&home));
        if !stop() && git::executable().is_some() {
            let (found, skipped) = leftovers::build_output(&cfg.roots, &worktree_paths, &home, &cancel);
            push(&state, &cfg.excluded, found);
            for (place, why) in skipped {
                skip(&state, Path::new(&place), &why);
            }
        }
        push(&state, &cfg.excluded, leftovers::catalog(&home, cfg.include_downloads));
        push(&state, &cfg.excluded, leftovers::app_leftovers(&home));
        push(&state, &cfg.excluded, crate::containers::cleanup_candidates());
        if !stop() && git::executable().is_some() && !discovered_repos.is_empty() {
            let known_paths: Vec<PathBuf> = state
                .lock()
                .unwrap()
                .candidates
                .iter()
                .flat_map(|c| c.paths.clone())
                .collect();
            let unclass = leftovers::unclassified_ignored(&discovered_repos, &known_paths, &home, &cancel);
            push(&state, &cfg.excluded, unclass);
        }
    }
    if !stop() && !cfg.only_worktrees {
        let p = pressure::read();
        let sims = pressure::simulator_candidates(&p);
        let mut s = state.lock().unwrap();
        s.pressure = Some(p);
        drop(s);
        push(&state, &cfg.excluded, sims);
    }

    // Locks, then sizes.
    {
        let mut s = state.lock().unwrap();
        for c in s.candidates.iter_mut() {
            if c.lock.is_none() && !matches!(c.method, Method::Tool(ToolAction::ShutdownSimulator(_))) {
                c.lock = gate::lock(c, &procs);
            }
        }
        s.phase = Phase::Measuring;
    }
    let todo: Vec<(String, Candidate)> = state
        .lock()
        .unwrap()
        .candidates
        .iter()
        .filter(|c| c.bytes.is_none())
        .map(|c| (c.id.clone(), c.clone()))
        .collect();
    let queue = Mutex::new(todo);
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| loop {
                if stop() {
                    return;
                }
                let Some((id, c)) = queue.lock().unwrap().pop() else { return };
                let bytes = measure(&c, &cancel, scan_token);
                if bytes.is_none() && stop() {
                    return;
                }
                let mut s = state.lock().unwrap();
                if let Some(x) = s.candidates.iter_mut().find(|x| x.id == id) {
                    x.bytes = bytes.or(Some(0));
                }
            });
        }
    });
    // Measure per-worktree build outputs too.
    let wt_build_todo: Vec<(String, String, Candidate)> = state
        .lock()
        .unwrap()
        .worktree_builds
        .iter()
        .flat_map(|(wt_id, list)| list.iter().filter(|c| c.bytes.is_none()).map(move |c| (wt_id.clone(), c.id.clone(), c.clone())))
        .collect();
    if !stop() && !wt_build_todo.is_empty() {
        let bq = Mutex::new(wt_build_todo);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| loop {
                    if stop() {
                        return;
                    }
                    let Some((wt_id, id, c)) = bq.lock().unwrap().pop() else { return };
                    let bytes = measure(&c, &cancel, scan_token);
                    if bytes.is_none() && stop() {
                        return;
                    }
                    let mut s = state.lock().unwrap();
                    if let Some(list) = s.worktree_builds.get_mut(&wt_id) {
                        if let Some(x) = list.iter_mut().find(|x| x.id == id) {
                            x.bytes = bytes.or(Some(0));
                        }
                    }
                });
            }
        });
        let mut s = state.lock().unwrap();
        for list in s.worktree_builds.values_mut() {
            list.retain(|c| c.bytes.unwrap_or(0) > 0);
            list.sort_by_key(|c| std::cmp::Reverse(c.bytes.unwrap_or(0)));
        }
        s.worktree_builds.retain(|_, list| !list.is_empty());
    }
    let finished_cands = {
        let mut s = state.lock().unwrap();
        s.phase = Phase::Done;
        s.finished = Some(Instant::now());
        if !cfg.only_worktrees && !stop() {
            refresh_summary(&s, cfg.build_idle_days, cfg.active_days);
            Some(s.candidates.clone())
        } else {
            None
        }
    };
    if !stop() {
        fsevents::finish_scan(scan_token);
        if let Some(cands) = finished_cands {
            let g = growth::record_and_diff(&cands);
            state.lock().unwrap().growth = g;
        }
    }
}

/// Sizes in a category, for the row and the summary.
pub fn category_bytes<'a>(cands: impl Iterator<Item = &'a Candidate>) -> u64 {
    cands.filter_map(|c| c.bytes).sum()
}

#[cfg(test)]
#[cfg(test)]
mod nested_tests {
    use super::*;

    #[test]
    fn nesting_check_is_fast_and_correct() {
        let mut cands: Vec<Candidate> = (0..30_000)
            .map(|i| Candidate::folder(Category::AppLeftovers, PathBuf::from(format!("/h/Library/Preferences/p{i}.plist")), format!("p{i}"), Tier::Rebuild))
            .collect();
        cands.push(Candidate::folder(Category::XcodeBuild, PathBuf::from("/h/DD"), "all".into(), Tier::Safe));
        cands.push(Candidate::folder(Category::XcodeBuild, PathBuf::from("/h/DD/App-1"), "one".into(), Tier::Safe));
        let mut dup = Candidate::folder(Category::PackageCaches, PathBuf::from("/h/DD"), "dup".into(), Tier::Safe);
        dup.id = "dup".into();
        cands.push(dup);
        let started = std::time::Instant::now();
        let kept = without_nested(cands.iter().collect());
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "the quadratic version takes minutes here; {:?}", started.elapsed());
        assert_eq!(kept.len(), 30_001, "the nested folder and the later duplicate go");
        assert!(kept.iter().any(|c| c.title == "all"));
        assert!(!kept.iter().any(|c| c.title == "one" || c.title == "dup"));
    }

    #[test]
    fn target_plan_picks_least_regret_first_and_splits_immediate_vs_trash() {
        let now = now();
        let mk = |id: &str, cat: Category, tier: Tier, bytes: u64, days: i64, method: Method| {
            let mut c = Candidate::folder(cat, PathBuf::from(id), id.into(), tier);
            c.bytes = Some(bytes);
            c.last_used = Some(now - days * 86_400);
            c.method = method;
            c
        };
        let log = mk("/log", Category::Logs, Tier::Safe, 4, 1, Method::Trash);
        let wt = mk("/wt", Category::AgentWorktrees, Tier::Safe, 8, 5, Method::GitWorktree { main: PathBuf::from("/r") });
        let old_build = mk("/old", Category::BuildOutput, Tier::Rebuild, 10, 60, Method::Trash);
        let fresh_build = mk("/new", Category::BuildOutput, Tier::Rebuild, 10, 1, Method::Trash);
        let kept = mk("/keep", Category::Archives, Tier::Keep, 50, 200, Method::None);
        let cands = vec![fresh_build, kept, old_build, wt, log];

        let plan = target_plan(&cands, 20, now);
        let ids: Vec<&str> = plan.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["/log", "/wt", "/old"], "stops once 22 >= 20, skips Keep and newer build");
        assert_eq!(reclaim_split(&plan), (8, 14), "git worktree immediate, log + build via Trash");
    }

    #[test]
    fn target_plan_picks_safe_orphans_without_eviction_by_rebuild_parent() {
        let now = now();
        let mut dd = Candidate::folder(Category::XcodeBuild, PathBuf::from("/dd"), "All Xcode build data".into(), Tier::Rebuild);
        dd.bytes = Some(30);
        dd.last_used = Some(now - 2 * 86_400);
        let mut orphan = Candidate::folder(Category::XcodeBuild, PathBuf::from("/dd/GoneApp"), "GoneApp".into(), Tier::Safe);
        orphan.bytes = Some(12);
        orphan.last_used = Some(now - 20 * 86_400);
        let cands = vec![dd, orphan];

        // Target 10: Safe orphan (12) satisfies target; Rebuild parent (30) must NOT be picked.
        let p10 = target_plan(&cands, 10, now);
        assert_eq!(p10.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), vec!["/dd/GoneApp"]);

        // Target 25: Rebuild parent (30) cleanly subsumes orphan (12) without double-counting.
        let p25 = target_plan(&cands, 25, now);
        assert_eq!(p25.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), vec!["/dd"]);
    }

    #[test]
    fn is_idle_worktree_for_builds_protects_active_in_use_recent_and_locked() {
        let now = now();
        let mk = |state: WorktreeState, days: i64| {
            let mut c = Candidate::folder(Category::AgentWorktrees, PathBuf::from("/wt"), "app · feat".into(), Tier::Keep);
            c.state = Some(state);
            c.last_used = Some(now - days * 86_400);
            c
        };
        assert!(!is_idle_worktree_for_builds(&mk(WorktreeState::Active, 0), 2, now));
        assert!(!is_idle_worktree_for_builds(&mk(WorktreeState::InUse, 10), 2, now));
        assert!(!is_idle_worktree_for_builds(&mk(WorktreeState::Review, 0), 2, now), "fresh WIP Review stays protected");
        assert!(is_idle_worktree_for_builds(&mk(WorktreeState::Review, 5), 2, now), "aged Review is idle");
        assert!(is_idle_worktree_for_builds(&mk(WorktreeState::Removable, 0), 2, now), "merged Removable is idle");
        let mut git_locked = mk(WorktreeState::Removable, 10);
        git_locked.facts.push(("locked", "yes".into()));
        assert!(!is_idle_worktree_for_builds(&git_locked, 2, now), "git-locked worktree stays protected");
    }
}

pub mod test_support {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// A fresh, canonical temp folder for one test.
    pub fn temp(tag: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "tidegauge-cleanup-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::canonicalize(dir).unwrap()
    }

    pub fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new(super::git::executable().expect("git"))
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "init.defaultBranch=main", "-c", "commit.gpgsign=false"])
            .args(args)
            // Commits are ten days old, so only file times make a worktree recent.
            .env("GIT_AUTHOR_DATE", format!("@{} +0000", super::now() - 10 * 86_400))
            .env("GIT_COMMITTER_DATE", format!("@{} +0000", super::now() - 10 * 86_400))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// A repo with one commit on main, a bare origin it is pushed to, and
    /// origin/HEAD set.
    pub fn repo(root: &Path, name: &str) -> PathBuf {
        let origin = root.join(format!("{name}-origin.git"));
        git(root, &["init", "--bare", "-q", origin.to_str().unwrap()]);
        let repo = root.join(name);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("README.md"), "hi\n").unwrap();
        std::fs::write(repo.join(".gitignore"), "node_modules/\n.env\ntarget/\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "init"]);
        git(&repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
        git(&repo, &["push", "-q", "-u", "origin", "main"]);
        git(&repo, &["remote", "set-head", "origin", "main"]);
        repo
    }

    /// A linked worktree at `<repo>/.claude/worktrees/<name>` on branch `name`
    /// with one commit of its own.
    pub fn worktree(repo: &Path, name: &str) -> PathBuf {
        let path = repo.join(".claude/worktrees").join(name);
        git(repo, &["worktree", "add", "-q", "-b", name, path.to_str().unwrap()]);
        std::fs::write(path.join(format!("{name}.txt")), "work\n").unwrap();
        git(&path, &["add", "."]);
        git(&path, &["commit", "-qm", name]);
        path
    }

    /// Merge `branch` into main and push main.
    pub fn merge(repo: &Path, branch: &str) {
        git(repo, &["merge", "-q", "--no-ff", "-m", "merge", branch]);
        git(repo, &["push", "-q", "origin", "main"]);
    }
}
