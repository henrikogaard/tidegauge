//! The Cleanup page (FR-1, FR-9–FR-12, FR-15, FR-18): free space, what is
//! ready to free, levels, one Clean up button. The finders and the safety
//! rules live in `cleanup/`; this file only draws and asks.

use crate::cleanup::agent::AgentKind;
use crate::cleanup::{self, remove::Report, AgentNote, Candidate, Category, Level, Method, Phase, ScanState, Tier};
use crate::controls::{button, button_accent, segment, segment_group};
use crate::locale::text as l;
use crate::theme as t;
use crate::ui::{caption, card, chip, empty_state, glyph_tile, sub, TideGaugeView};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Size,
    LastUsed,
    Name,
}

pub struct Cleaning {
    pub total: usize,
    pub total_bytes: u64,
    /// The planned items' titles by id: what is in this run.
    pub titles: HashMap<String, String>,
    pub progress: Arc<cleanup::remove::Progress>,
    pub cancel: Arc<AtomicBool>,
}

/// Where one item is in a running cleanup (FR-39).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Waiting,
    Now,
    Removed,
    Skipped,
}

impl Stage {
    fn icon(self) -> &'static str {
        match self {
            Stage::Waiting => "icons/circle-dashed.svg",
            Stage::Now => "icons/loader-circle.svg",
            Stage::Removed => "icons/circle-check.svg",
            Stage::Skipped => "icons/circle-alert.svg",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Stage::Waiting => l("Waiting", "Venter"),
            Stage::Now => l("Cleaning now", "Ryddes nå"),
            Stage::Removed => l("Done", "Ferdig"),
            Stage::Skipped => l("Skipped", "Hoppet over"),
        }
    }
    fn color(self, dark: bool) -> Hsla {
        match self {
            Stage::Waiting => t::ink_dim(dark),
            Stage::Now => t::accent(dark),
            Stage::Removed => t::ok(dark),
            Stage::Skipped => t::caution(dark),
        }
    }
}

impl Cleaning {
    /// The stage of `id`, or None when it isn't part of this run.
    pub fn stage(&self, id: &str) -> Option<Stage> {
        if !self.titles.contains_key(id) {
            return None;
        }
        if let Some(ok) = self.progress.outcome.lock().unwrap().get(id) {
            return Some(if *ok { Stage::Removed } else { Stage::Skipped });
        }
        if self.progress.current.lock().unwrap().as_deref() == Some(id) {
            return Some(Stage::Now);
        }
        Some(Stage::Waiting)
    }
}

fn stage_icon(stage: Stage, dark: bool) -> AnyElement {
    div()
        .flex_shrink_0()
        .size(px(14.))
        .flex()
        .items_center()
        .justify_center()
        .child(svg().path(stage.icon()).size(px(13.)).text_color(stage.color(dark)))
        .into_any_element()
}

/// The header while a cleanup runs: how far, how much, what now (FR-39).
fn cleaning_block(c: &Cleaning, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let done = c.progress.done.load(Ordering::Relaxed).min(c.total);
    let freed = c.progress.bytes.load(Ordering::Relaxed);
    let skipped = c.progress.outcome.lock().unwrap().values().filter(|ok| !**ok).count();
    let now = c.progress.current.lock().unwrap().clone().and_then(|id| c.titles.get(&id).cloned());
    let stopping = c.cancel.load(Ordering::Relaxed);
    let accent = t::accent(dark);
    let frac = done as f32 / c.total.max(1) as f32;
    let target = this.clone();
    let mut block = div()
        .flex()
        .flex_col()
        .gap(t::SPACE_2)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(t::SPACE_3)
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(t::SPACE_2)
                        .child(
                            div()
                                .text_size(t::TEXT_ROW)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("{} {done} {} {}", l("Cleaning", "Rydder"), l("of", "av"), c.total)),
                        )
                        .child(sub(format!("{} {} {} {}", size(freed), l("of", "av"), size(c.total_bytes), l("removed", "fjernet"))).text_color(t::ink_dim(dark))),
                )
                .when(!stopping, |d| {
                    d.child(button("cleanup-stop-run", l("Stop after this item", "Stopp etter dette elementet"), false, dark, move |_, cx| stop_scan(&target, cx)))
                }),
        )
        .child(
            div()
                .h(px(8.))
                .w_full()
                .rounded_full()
                .overflow_hidden()
                .flex()
                .bg(accent.opacity(0.15))
                .child(div().h_full().w(relative(frac)).bg(accent)),
        );
    let line = if stopping {
        l("Stopping after this item…", "Stopper etter dette elementet…").to_string()
    } else {
        match now {
            Some(title) => format!("{} {title}", l("Now:", "Nå:")),
            None => l("Checking the next item…", "Sjekker neste element…").into(),
        }
    };
    block = block.child(sub(line).text_color(accent));
    if skipped > 0 {
        block = block.child(
            sub(format!(
                "{} — {}",
                crate::locale::count(skipped as u64, "skipped", "skipped", "hoppet over", "hoppet over"),
                l("changed or in use; the report says why when it's done.", "endret eller i bruk; rapporten sier hvorfor når den er ferdig.")
            ))
            .text_color(t::caution(dark)),
        );
    }
    block
}

/// What a cleanup will take, by group and size, as chips (FR-39).
fn will_clean(cats: &[(Category, u64)], dark: bool) -> Div {
    let mut row = div().flex().flex_wrap().items_center().gap(t::SPACE_2).child(sub(l("Will clean:", "Rydder:")).text_color(t::ink_dim(dark)));
    for (cat, bytes) in cats {
        row = row.child(chip(format!("{} · {}", cat.label(), size(*bytes)), None, dark));
    }
    row
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SubView {
    #[default]
    Main,
    Worktrees,
    Recent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WtFilter {
    #[default]
    All,
    Removable,
    HasBuilds,
    Active,
    InUse,
    Review,
}

impl WtFilter {
    const ALL: [WtFilter; 6] = [Self::All, Self::Removable, Self::HasBuilds, Self::Active, Self::InUse, Self::Review];

    fn label(self) -> &'static str {
        match self {
            Self::All => l("All", "Alle"),
            Self::Removable => l("Merged", "Flettet"),
            Self::HasBuilds => l("Has builds", "Har byggfiler"),
            Self::Active => l("Active", "Aktiv"),
            Self::InUse => l("In use", "I bruk"),
            Self::Review => l("Review", "Se over"),
        }
    }

    pub fn matches(self, c: &Candidate, has_builds: bool) -> bool {
        use cleanup::WorktreeState as W;
        match self {
            Self::All => true,
            Self::Removable => c.state == Some(W::Removable),
            Self::HasBuilds => has_builds,
            Self::Active => c.state == Some(W::Active),
            Self::InUse => c.state == Some(W::InUse) || c.lock.is_some(),
            Self::Review => matches!(c.state, Some(W::Review | W::Orphan)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WtLayout {
    #[default]
    ByRepo,
    Flat,
}

#[derive(Default)]
pub struct State {
    pub scan: Option<Arc<Mutex<ScanState>>>,
    pub cancel: Arc<AtomicBool>,
    pub level: Level,
    /// Active target-space preset (10 / 20 / 50 GB), when picked.
    pub target_gb: Option<u64>,
    /// Manual ticks by candidate id; they win over the level until it changes.
    pub overrides: HashMap<String, bool>,
    pub open: HashSet<(Category, Tier)>,
    pub kept_open: bool,
    pub sort: Sort,
    pub cleaning: Option<Cleaning>,
    pub report: Option<Report>,
    pub skipped_open: bool,
    pub reviewing: bool,
    pub notes: HashMap<String, AgentNote>,
    pub message: Option<String>,
    /// Which Cleanup sub-view is open: main list, worktrees, or recently removed.
    pub sub: SubView,
    /// The worktree waiting for its typed name, and what is typed (FR-34).
    pub confirm: Option<String>,
    pub confirm_text: String,
    /// Worktree rows expanded in Cleanup → Worktrees to show per-folder build outputs.
    pub wt_open: HashSet<String>,
    /// Worktrees tab filter, layout, collapsed repos, and optional repo filter from Ports.
    pub wt_filter: WtFilter,
    pub wt_layout: WtLayout,
    pub wt_repo_closed: HashSet<String>,
    pub wt_repo_filter: Option<String>,
    /// Recently removed record id → current bytes on disk when a removed folder reappeared.
    pub reappeared: HashMap<String, u64>,
    pub reappeared_checked: bool,
}

impl State {
    fn snapshot(&self) -> Option<ScanState> {
        self.scan.as_ref().map(|s| s.lock().unwrap().clone())
    }
    pub fn scanning(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| s.lock().unwrap().phase != Phase::Done)
    }
    /// Opening the page scans only the first time, or again after a scan
    /// was stopped; otherwise the last result stays until Rescan or a cleanup.
    pub fn needs_scan(&self) -> bool {
        self.scan.is_none() || self.cancel.load(Ordering::Relaxed)
    }
}

fn settings() -> crate::settings::Settings {
    crate::settings::Settings::load()
}

fn ticked(state: &State, c: &Candidate, idle_days: u32, now: i64) -> bool {
    c.selectable()
        && state
            .overrides
            .get(&c.id)
            .copied()
            .unwrap_or_else(|| state.level.ticks(c, idle_days, now) && !state.notes.get(&c.id).is_some_and(|n| n.keep))
}

/// What a cleanup would remove: the ticked items, minus any that sit inside
/// another ticked item (orphaned build data inside all of DerivedData), so
/// sizes are counted once and nothing is reported as skipped for being gone.
fn plan<'a>(st: &State, cands: &'a [Candidate], idle_days: u32, now: i64) -> Vec<&'a Candidate> {
    cleanup::without_nested(cands.iter().filter(|c| ticked(st, c, idle_days, now)).collect())
}

/// A worktree that may be moved to the Trash by hand (FR-34): uncommitted,
/// unpushed, unmerged or recent work, but never one in use, locked by git,
/// orphaned or unreadable. The folder goes to the Trash (D-18).
pub fn manual_target(c: &Candidate) -> Option<Candidate> {
    use cleanup::WorktreeState as W;
    if c.category != Category::AgentWorktrees || !matches!(c.state, Some(W::Review | W::Active | W::Removable)) {
        return None;
    }
    let fact = |k: &str| c.facts.iter().find(|(key, _)| *key == k).map(|(_, v)| v.clone());
    if fact("locked").is_some() || c.lock.is_some() {
        return None;
    }
    let main = std::path::PathBuf::from(fact("main")?);
    c.paths.first().filter(|p| p.is_dir())?;
    let mut t = c.clone();
    t.method = Method::TrashWorktree { main };
    t.tier = Tier::Rebuild;
    Some(t)
}

/// What must be typed to confirm: the worktree's folder name.
pub fn confirm_name(c: &Candidate) -> String {
    c.paths.first().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn open_terminal(path: &std::path::Path) {
    if path.is_absolute() && path.is_dir() {
        if let Ok(mut child) = std::process::Command::new("/usr/bin/open").args(["-a", "Terminal"]).arg(path).spawn() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

/// Open the user's Trash in Finder (Tidegauge never empties the Trash on its own).
pub fn open_trash() {
    if let Some(home) = cleanup::gate::home() {
        let trash = home.join(".Trash");
        if trash.is_dir() {
            if let Ok(mut child) = std::process::Command::new("/usr/bin/open").arg(&trash).spawn() {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
        }
    }
}

/// Extract the blocking process/app name from a localized lock reason
/// (`"In use by node"`, `"I bruk av node"`, `"Waits for Xcode"`, `"Venter på Xcode"`).
pub fn lock_process_name(lock: &str) -> Option<String> {
    for prefix in ["In use by ", "I bruk av ", "Waits for ", "Venter på "] {
        if let Some(rest) = lock.strip_prefix(prefix) {
            let name = rest.trim();
            if !name.is_empty() && name != "unknown" && name != "ukjent" {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Jump from a lock chip (`In use by node` / `Waits for Xcode`) to the live
/// Ports workspace drawer if a listening port owns that folder/process, or to
/// Apps & processes filtered to that process name.
pub fn jump_to_lock(
    this: &Entity<TideGaugeView>,
    lock: &str,
    paths: &[std::path::PathBuf],
    window: &mut Window,
    cx: &mut App,
) {
    let Some(proc_name) = lock_process_name(lock) else { return };
    let proc_lower = proc_name.to_lowercase();
    let matching_port_project: Option<Option<String>> = {
        let view = this.read(cx);
        view.snap
            .ports
            .iter()
            .find(|p| {
                let path_hit = p.project.as_deref().is_some_and(|proj| {
                    let proj_p = std::path::Path::new(proj);
                    paths.iter().any(|cand| cand.starts_with(proj_p) || proj_p.starts_with(cand))
                });
                path_hit || (paths.is_empty() && p.project.is_some() && p.name.eq_ignore_ascii_case(&proc_name))
            })
            .map(|p| p.project.clone())
    };
    if let Some(project) = matching_port_project {
        this.update(cx, |v, cx| {
            v.expanded_project = project;
            cx.notify();
        });
        crate::ui::navigate(this, crate::ui::Destination::Tab(crate::ui::Tab::Projects), cx);
        return;
    }
    // Gradle daemons run as `java` processes (`GradleDaemon` is only in argv).
    let query_text = if proc_lower == "gradle" { "java".to_string() } else { proc_name };
    let query_lower = query_text.to_lowercase();
    let filter = this.read(cx).process_filter.clone();
    filter.update(cx, |i, cx| i.set_value(query_text, window, cx));
    this.update(cx, |v, _| {
        v.process_query = query_lower;
        v.process_recent = false;
        v.only_remaining = false;
        v.expanded_process_group = None;
    });
    crate::process_panel::open(this, cx);
}

fn clickable_lock_chip(
    id: String,
    lock: String,
    paths: Vec<std::path::PathBuf>,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> AnyElement {
    if lock_process_name(&lock).is_none() {
        return chip(lock, Some(t::caution(dark)), dark).into_any_element();
    }
    let lock_click = lock.clone();
    let tip = l("Click to inspect this process in Ports or Apps & processes", "Klikk for å se denne prosessen i Porter eller Apper og prosesser");
    div()
        .id(SharedString::from(id))
        .role(Role::Button)
        .cursor_pointer()
        .rounded(t::RADIUS_CHIP)
        .hover(move |d| d.bg(t::caution(dark).opacity(0.18)))
        .child(chip(lock, Some(t::caution(dark)), dark))
        .tooltip(crate::controls::tip(tip, dark))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            jump_to_lock(&this, &lock_click, &paths, window, cx);
        })
        .into_any_element()
}

/// Open Cleanup → Worktrees, optionally filtered to one repo name (from Ports or ⌘K).
pub fn open_worktrees_for_repo(this: &Entity<TideGaugeView>, repo: Option<String>, cx: &mut App) {
    crate::tools_panel::open_page(this, crate::tools_panel::Page::Cleanup, cx);
    this.update(cx, |v, cx| {
        v.tools.cleanup.sub = SubView::Worktrees;
        v.tools.cleanup.wt_repo_filter = repo;
        v.tools.cleanup.wt_filter = WtFilter::All;
        v.tools.cleanup.confirm = None;
        cx.notify();
    });
}

fn apply_target_overrides(st: &mut State, gb: u64, now: i64) {
    let Some(scan) = st.snapshot() else { return };
    if scan.phase != Phase::Done {
        return;
    }
    st.overrides.clear();
    let picked: HashSet<String> = cleanup::target_plan(&scan.candidates, gb * 1_000_000_000, now)
        .into_iter()
        .map(|c| c.id.clone())
        .collect();
    for c in &scan.candidates {
        if c.selectable() {
            st.overrides.insert(c.id.clone(), picked.contains(&c.id));
        }
    }
}

/// Select least-regret Cleanup items until `gb` GB are targeted, and open Cleanup → Main.
pub fn apply_target_gb(this: &Entity<TideGaugeView>, gb: u64, cx: &mut App) {
    crate::tools_panel::open_page(this, crate::tools_panel::Page::Cleanup, cx);
    let now = cleanup::now();
    this.update(cx, |v, cx| {
        v.tools.cleanup.sub = SubView::Main;
        if v.tools.cleanup.target_gb == Some(gb) {
            v.tools.cleanup.target_gb = None;
            v.tools.cleanup.overrides.clear();
            cx.notify();
            return;
        }
        v.tools.cleanup.target_gb = Some(gb);
        v.tools.cleanup.overrides.clear();
        apply_target_overrides(&mut v.tools.cleanup, gb, now);
        cx.notify();
    });
}

/// Duplication advisor for a repo group: detects when 3+ worktrees duplicate
/// multi-hundred-MB `target/`, `node_modules/`, or `.build/` directories.
pub fn repo_duplication_tip(builds: &[&Candidate]) -> Option<String> {
    const MIN_DUP_BYTES: u64 = 500 * 1024 * 1024;
    let count_kind = |name: &str| -> (usize, u64) {
        let mut wts: HashSet<&str> = HashSet::new();
        let mut bytes = 0u64;
        for b in builds {
            let rel = b.facts.iter().find(|(k, _)| *k == "rel_name").map(|(_, v)| v.as_str()).unwrap_or("");
            let leaf = rel.rsplit('/').next().unwrap_or(rel);
            if leaf == name {
                if let Some((_, wt_id)) = b.facts.iter().find(|(k, _)| *k == "worktree_id") {
                    wts.insert(wt_id.as_str());
                }
                bytes = bytes.saturating_add(b.bytes.unwrap_or(0));
            }
        }
        (wts.len(), bytes)
    };
    let (rust_n, rust_b) = count_kind("target");
    if rust_n >= 3 && rust_b >= MIN_DUP_BYTES {
        return Some(format!(
            "{} {} {} — {}",
            crate::locale::count(rust_n as u64, "worktree duplicates", "worktrees duplicate", "arbeidstre dupliserer", "arbeidstrær dupliserer"),
            size(rust_b),
            l("of target", "av target"),
            l(
                "a shared CARGO_TARGET_DIR or sccache avoids rebuilding per branch.",
                "en delt CARGO_TARGET_DIR eller sccache unngår ombygging per gren."
            ),
        ));
    }
    let (js_n, js_b) = count_kind("node_modules");
    if js_n >= 3 && js_b >= MIN_DUP_BYTES {
        return Some(format!(
            "{} {} {} — {}",
            crate::locale::count(js_n as u64, "worktree duplicates", "worktrees duplicate", "arbeidstre dupliserer", "arbeidstrær dupliserer"),
            size(js_b),
            l("of node_modules", "av node_modules"),
            l(
                "pnpm shares packages across worktrees via APFS clones.",
                "pnpm deler pakker mellom arbeidstrær via APFS-kloner."
            ),
        ));
    }
    let (swift_n, swift_b) = count_kind(".build");
    if swift_n >= 3 && swift_b >= MIN_DUP_BYTES {
        return Some(format!(
            "{} {} {} — {}",
            crate::locale::count(swift_n as u64, "worktree duplicates", "worktrees duplicate", "arbeidstre dupliserer", "arbeidstrær dupliserer"),
            size(swift_b),
            l("of .build", "av .build"),
            l(
                "clear idle worktree builds to keep branches without keeping caches.",
                "fjern byggfiler i inaktive arbeidstrær for å beholde grenene uten bufrene."
            ),
        ));
    }
    None
}

/// Move all unlocked build-output folders across every idle worktree to Trash.
pub fn clear_all_idle_worktree_builds(this: &Entity<TideGaugeView>, window: &mut Window, cx: &mut App) {
    let active_days = settings().cleanup_active_days.max(1);
    let now = cleanup::now();
    let (scanning_or_none, cleaning, builds) = {
        let st = &this.read(cx).tools.cleanup;
        if st.cleaning.is_some() {
            (false, true, Vec::new())
        } else if st.scanning() || st.scan.is_none() {
            (true, false, Vec::new())
        } else if let Some(scan) = st.snapshot() {
            let raw: Vec<Candidate> = scan
                .candidates
                .iter()
                .filter(|c| cleanup::is_idle_worktree_for_builds(c, active_days, now))
                .filter_map(|c| scan.worktree_builds.get(&c.id))
                .flat_map(|v| v.iter())
                .filter(|b| b.selectable() && b.bytes.is_some_and(|n| n > 0))
                .cloned()
                .collect();
            let deduped: Vec<Candidate> = cleanup::without_nested(raw.iter().collect()).into_iter().cloned().collect();
            (false, false, deduped)
        } else {
            (true, false, Vec::new())
        }
    };
    if cleaning {
        return;
    }
    if scanning_or_none {
        this.update(cx, |v, cx| {
            v.tools.cleanup.message = Some(
                l(
                    "Scanning worktrees — run this again once the scan finishes.",
                    "Skanner arbeidstrær — kjør dette på nytt når skanningen er ferdig.",
                )
                .into(),
            );
            cx.notify();
        });
        return;
    }
    if builds.is_empty() {
        this.update(cx, |v, cx| {
            v.tools.cleanup.message = Some(
                l(
                    "No idle worktree build output to clear right now.",
                    "Ingen inaktive byggfiler i arbeidstrær å fjerne akkurat nå.",
                )
                .into(),
            );
            cx.notify();
        });
        return;
    }
    clear_worktree_builds(this, l("All idle worktrees", "Alle inaktive arbeidstrær").to_string(), builds, window, cx);
}

/// Confirm and move verified build-output folders of one or more worktrees to
/// the Trash while keeping the worktree, its branch, and local files intact.
pub fn clear_worktree_builds(
    this: &Entity<TideGaugeView>,
    wt_title: String,
    builds: Vec<Candidate>,
    window: &mut Window,
    cx: &mut App,
) {
    if builds.is_empty() {
        return;
    }
    let total: u64 = builds.iter().filter_map(|c| c.bytes).sum();
    let mut names: Vec<String> = builds
        .iter()
        .take(6)
        .map(|c| {
            let rel = c
                .facts
                .iter()
                .find(|(k, _)| *k == "rel_name")
                .map(|(_, v)| v.as_str())
                .unwrap_or(&c.title);
            format!("{rel} ({})", c.bytes.map(size).unwrap_or_default())
        })
        .collect();
    if builds.len() > 6 {
        names.push(format!("+{}", builds.len() - 6));
    }
    let title = format!("{} {}?", l("Move build output to Trash", "Flytt byggfiler til papirkurven"), size(total));
    let body = format!(
        "{wt_title}: {}\n\n{}",
        names.join(", "),
        l(
            "Keeps the worktree, its branch, and your local files. Only verified ignored build folders go to the Trash, where you can put them back.",
            "Beholder arbeidstreet, grenen og lokale filer. Bare verifiserte ignorerte byggmapper flyttes til papirkurven, hvor du kan legge dem tilbake."
        ),
    );
    let answer = window.prompt(
        PromptLevel::Warning,
        &title,
        Some(&body),
        &[l("Cancel", "Avbryt"), l("Move to Trash", "Flytt til papirkurven")],
        cx,
    );
    run_plan(this, builds, answer, cx);
}

fn exclude_paths(this: &Entity<TideGaugeView>, id: String, paths: Vec<std::path::PathBuf>, cx: &mut App) {
    if paths.is_empty() {
        return;
    }
    let canon_paths: Vec<std::path::PathBuf> = paths
        .into_iter()
        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
        .collect();
    let summary_label = crate::processes::path_summary(&canon_paths[0].display().to_string());
    let _ = crate::settings::mutate(|s| {
        for p in &canon_paths {
            if !s.cleanup_excluded_paths.contains(p) {
                s.cleanup_excluded_paths.push(p.clone());
            }
        }
    });
    let st_cfg = settings();
    let idle = st_cfg.cleanup_build_idle_days.max(1);
    let active = st_cfg.cleanup_active_days.max(1);
    this.update(cx, |v, cx| {
        v.tools.cleanup.overrides.remove(&id);
        if let Some(scan) = &v.tools.cleanup.scan {
            let mut s = scan.lock().unwrap();
            s.candidates.retain(|cand| {
                cand.id != id && !cand.paths.iter().any(|p| cleanup::gate::is_excluded(p, &canon_paths))
            });
            s.worktree_builds.remove(&id);
            s.worktree_builds.retain(|_, list| {
                list.retain(|b| !b.paths.iter().any(|p| cleanup::gate::is_excluded(p, &canon_paths)));
                !list.is_empty()
            });
            if s.phase == Phase::Done {
                cleanup::refresh_summary(&s, idle, active);
            }
        }
        v.tools.cleanup.message = Some(format!(
            "{} {summary_label}",
            l("Excluded from Cleanup:", "Utelatt fra Opprydding:"),
        ));
        cx.notify();
    });
}

fn worktree_row_block(
    view: &TideGaugeView,
    scan: &ScanState,
    c: &Candidate,
    now: i64,
    busy: bool,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> Div {
    let st = &view.tools.cleanup;
    let fact = |k: &str| c.facts.iter().find(|(key, _)| *key == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let state = c.state.map(|s| s.label().to_string()).unwrap_or_default();
    let mut meta = format!("{state} · {}", c.detail);
    if let Some(t) = c.last_used {
        meta = format!("{meta} · {}", ago(t, now));
    }
    let builds = scan.worktree_builds.get(&c.id);
    let build_total: u64 = builds.map_or(0, |v| v.iter().filter_map(|b| b.bytes).sum());
    let has_builds = builds.is_some_and(|v| !v.is_empty());
    let open = has_builds && st.wt_open.contains(&c.id);

    let mut trailing = Vec::new();
    if let Some(lock) = &c.lock {
        trailing.push(clickable_lock_chip(
            format!("cleanup-wt-lock-{}", c.id),
            lock.clone(),
            c.paths.clone(),
            dark,
            this.clone(),
        ));
    } else if c.state == Some(cleanup::WorktreeState::InUse) && lock_process_name(&c.detail).is_some() {
        trailing.push(clickable_lock_chip(
            format!("cleanup-wt-inuse-{}", c.id),
            c.detail.clone(),
            c.paths.clone(),
            dark,
            this.clone(),
        ));
    }
    if build_total > 0 {
        trailing.push(
            chip(format!("{} {}", size(build_total), l("build output", "byggfiler")), Some(t::accent(dark)), dark)
                .into_any_element(),
        );
    }
    trailing.push(size_cell(c.bytes, dark));
    let path = c.paths[0].clone();
    let p = path.clone();
    trailing.push(button(format!("cleanup-wt-show-{}", c.id), l("Show", "Vis"), false, dark, move |_, _| crate::storage::reveal(&p)).into_any_element());
    let p = path.clone();
    trailing.push(button(format!("cleanup-wt-term-{}", c.id), l("Open in Terminal", "Åpne i Terminal"), false, dark, move |_, _| open_terminal(&p)).into_any_element());
    if !busy {
        let excl_this = this.clone();
        let excl_id = c.id.clone();
        let excl_paths = c.paths.clone();
        trailing.push(
            button(format!("cleanup-wt-exclude-{}", c.id), l("Exclude", "Utelat"), false, dark, move |_, cx| {
                exclude_paths(&excl_this, excl_id.clone(), excl_paths.clone(), cx);
            })
            .into_any_element(),
        );
    }
    let target = manual_target(c);
    if target.is_some() && !busy && st.confirm.as_deref() != Some(c.id.as_str()) {
        let id = c.id.clone();
        let this2 = this.clone();
        trailing.push(
            crate::controls::button_destructive(format!("cleanup-wt-trash-{}", c.id), l("Move to Trash…", "Flytt til papirkurven…"), dark, move |window, cx| {
                let input = this2.read(cx).cleanup_confirm.clone();
                input.update(cx, |i, cx| i.set_value("", window, cx));
                this2.update(cx, |v, cx| {
                    v.tools.cleanup.confirm = Some(id.clone());
                    v.tools.cleanup.confirm_text.clear();
                    cx.notify();
                });
            })
            .into_any_element(),
        );
    }
    let leading = if has_builds {
        disclosure(open, glyph_tile(Category::AgentWorktrees.icon(), dark).into_any_element(), dark)
    } else {
        glyph_tile(Category::AgentWorktrees.icon(), dark).into_any_element()
    };
    let on_toggle: Option<std::rc::Rc<dyn Fn(&mut App)>> = has_builds.then(|| {
        let toggle_id = c.id.clone();
        let toggle_this = this.clone();
        std::rc::Rc::new(move |cx: &mut App| {
            toggle_this.update(cx, |v, cx| {
                if !v.tools.cleanup.wt_open.remove(&toggle_id) {
                    v.tools.cleanup.wt_open.insert(toggle_id.clone());
                }
                cx.notify();
            });
        }) as std::rc::Rc<dyn Fn(&mut App)>
    });
    let mut wrap = div().flex().flex_col().child(crate::ui::list_row(
        format!("cleanup-wt-{}", c.id),
        leading,
        c.title.clone(),
        Some(meta),
        trailing,
        open,
        dark,
        on_toggle,
    ));
    if open {
        if let Some(builds) = builds {
            let clearable: Vec<Candidate> = builds.iter().filter(|b| b.selectable()).cloned().collect();
            let clearable_bytes: u64 = clearable.iter().filter_map(|b| b.bytes).sum();
            let mut drawer = div()
                .pl(px(44.))
                .pr(t::SPACE_4)
                .py(t::SPACE_2)
                .bg(t::card_hi(dark).opacity(0.45))
                .flex()
                .flex_col()
                .gap(t::SPACE_2);
            if !clearable.is_empty() && !busy {
                let wt_title = c.title.clone();
                let all_builds = clearable.clone();
                let this_clear = this.clone();
                drawer = drawer.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(t::SPACE_2)
                        .child(
                            sub(l(
                                "Keep this worktree and move its ignored build folders to the Trash.",
                                "Behold dette arbeidstreet og flytt ignorerte byggmapper til papirkurven.",
                            ))
                            .text_color(t::ink_dim(dark)),
                        )
                        .child(button(
                            format!("cleanup-wt-clear-all-{}", c.id),
                            format!("{} ({})", l("Move build output to Trash", "Flytt byggfiler til papirkurven"), size(clearable_bytes)),
                            false,
                            dark,
                            move |window, cx| clear_worktree_builds(&this_clear, wt_title.clone(), all_builds.clone(), window, cx),
                        )),
                );
            }
            for b in builds {
                let rel = b
                    .facts
                    .iter()
                    .find(|(k, _)| *k == "rel_name")
                    .map(|(_, v)| v.clone())
                    .unwrap_or_else(|| b.title.clone());
                let mut b_trailing: Vec<AnyElement> = Vec::new();
                if let Some(lock) = &b.lock {
                    b_trailing.push(clickable_lock_chip(
                        format!("cleanup-wtb-lock-{}", b.id),
                        lock.clone(),
                        b.watch.clone(),
                        dark,
                        this.clone(),
                    ));
                }
                b_trailing.push(size_cell(b.bytes, dark));
                if let Some(bp) = b.paths.first().cloned() {
                    b_trailing.push(
                        button(format!("cleanup-wtb-show-{}", b.id), l("Show", "Vis"), false, dark, move |_, _| crate::storage::reveal(&bp))
                            .into_any_element(),
                    );
                }
                if b.selectable() && !busy {
                    let single = b.clone();
                    let wt_title = c.title.clone();
                    let this_one = this.clone();
                    b_trailing.push(
                        button(format!("cleanup-wtb-trash-{}", b.id), l("Move to Trash", "Flytt til papirkurven"), false, dark, move |window, cx| {
                            clear_worktree_builds(&this_one, wt_title.clone(), vec![single.clone()], window, cx);
                        })
                        .into_any_element(),
                    );
                }
                drawer = drawer.child(crate::ui::list_row(
                    format!("cleanup-wtb-row-{}", b.id),
                    glyph_tile(b.category.icon(), dark).into_any_element(),
                    rel,
                    Some(b.detail.clone()),
                    b_trailing,
                    false,
                    dark,
                    None,
                ));
            }
            wrap = wrap.child(drawer);
        }
    }
    if let (Some(target), true) = (target, st.confirm.as_deref() == Some(c.id.as_str())) {
        let name = confirm_name(c);
        let ok = !busy && st.confirm_text == name;
        let branch = fact("branch");
        let cancel = this.clone();
        let go = this.clone();
        wrap = wrap.child(
            div()
                .px(t::SPACE_4)
                .py(t::SPACE_2)
                .flex()
                .flex_col()
                .gap(t::SPACE_2)
                .child(sub(format!(
                    "{} {name} {} {branch}.",
                    l("Type", "Skriv"),
                    l(
                        "to move this worktree to the Trash. Uncommitted changes and local files go with it, so you can drag them back. Commits stay on the branch",
                        "for å flytte dette arbeidstreet til papirkurven. Endringer som ikke er committet og lokale filer følger med, så du kan dra dem tilbake. Commits blir værende på grenen"
                    ),
                )))
                .child(gpui_kit::base::input::Input::new(&view.cleanup_confirm))
                .child(
                    div()
                        .flex()
                        .gap(t::SPACE_2)
                        .child(button("cleanup-wt-cancel", l("Cancel", "Avbryt"), false, dark, move |_, cx| {
                            cancel.update(cx, |v, cx| {
                                v.tools.cleanup.confirm = None;
                                cx.notify();
                            })
                        }))
                        .child(
                            div().when(!ok, |d| d.opacity(0.4)).child(crate::controls::button_destructive("cleanup-wt-confirm", l("Move to Trash", "Flytt til papirkurven"), dark, move |_, cx| {
                                let v = go.read(cx);
                                let st = &v.tools.cleanup;
                                if st.cleaning.is_some() || st.confirm_text != confirm_name(&target) {
                                    return;
                                }
                                go.update(cx, |v, cx| {
                                    v.tools.cleanup.confirm = None;
                                    cx.notify();
                                });
                                run_plan(&go, vec![target.clone()], std::future::ready(Ok::<usize, ()>(1)), cx);
                            })),
                        ),
                ),
        );
    }
    wrap
}

/// Every worktree with state filters, optional By-repo grouping, repo-level
/// duplication advisor, bulk idle build-output cleanup, per-worktree build
/// breakdown, Exclude, clickable lock chips, and typed Trash confirmation.
fn analyzer(view: &TideGaugeView, scan: &ScanState, now: i64, busy: bool, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let st = &view.tools.cleanup;
    let active_days = settings().cleanup_active_days.max(1);
    let repo_of = |c: &Candidate| -> String {
        c.facts
            .iter()
            .find(|(k, _)| *k == "repo")
            .map(|(_, v)| v.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                c.title
                    .split(" · ")
                    .next()
                    .unwrap_or(&c.title)
                    .to_string()
            })
    };
    let repo_key = |c: &Candidate| -> String {
        c.facts
            .iter()
            .find(|(k, _)| *k == "main")
            .map(|(_, v)| v.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| repo_of(c))
    };
    let mut all_wts: Vec<&Candidate> = scan
        .candidates
        .iter()
        .filter(|c| c.category == Category::AgentWorktrees && !c.paths.is_empty())
        .collect();
    if let Some(rf) = &st.wt_repo_filter {
        let rf_low = rf.to_lowercase();
        let rf_path = std::path::Path::new(rf);
        let rf_canon = std::fs::canonicalize(rf_path).ok();
        all_wts.retain(|c| {
            repo_of(c).to_lowercase() == rf_low
                || c.facts.iter().any(|(k, v)| *k == "main" && v.to_lowercase() == rf_low)
                || c.paths.iter().any(|p| {
                    p == rf_path
                        || p.starts_with(rf_path)
                        || rf_path.starts_with(p)
                        || rf_canon.as_deref().is_some_and(|rc| p == rc || p.starts_with(rc) || rc.starts_with(p))
                })
        });
    }
    all_wts.sort_by_key(|c| std::cmp::Reverse(c.bytes.unwrap_or(0)));

    let has_builds_for = |c: &Candidate| scan.worktree_builds.get(&c.id).is_some_and(|v| !v.is_empty());
    let visible: Vec<&Candidate> = all_wts
        .iter()
        .copied()
        .filter(|c| st.wt_filter.matches(c, has_builds_for(c)))
        .collect();

    let total = cleanup::category_bytes(visible.iter().copied());
    let raw_clearable: Vec<Candidate> = visible
        .iter()
        .filter(|c| cleanup::is_idle_worktree_for_builds(c, active_days, now))
        .filter_map(|c| scan.worktree_builds.get(&c.id))
        .flat_map(|v| v.iter())
        .filter(|b| b.selectable() && b.bytes.is_some_and(|n| n > 0))
        .cloned()
        .collect();
    let clearable_builds: Vec<Candidate> = cleanup::without_nested(raw_clearable.iter().collect())
        .into_iter()
        .cloned()
        .collect();
    let clearable_build_bytes: u64 = clearable_builds.iter().filter_map(|b| b.bytes).sum();
    let total_build_bytes: u64 = visible
        .iter()
        .filter_map(|c| scan.worktree_builds.get(&c.id))
        .flat_map(|v| v.iter())
        .filter_map(|b| b.bytes)
        .sum();

    let mut summary = format!(
        "{} · {}",
        crate::locale::count(visible.len() as u64, "worktree", "worktrees", "arbeidstre", "arbeidstrær"),
        size(total),
    );
    if total_build_bytes > 0 {
        summary = format!("{summary} · {} {}", size(total_build_bytes), l("build output", "byggfiler"));
    }
    summary = format!("{summary} · {}", l("largest first", "største først"));

    // Filter pills + By repo / Flat layout toggle.
    let mut filter_group = segment_group("cleanup-wt-filter", l("Worktree filter", "Filter for arbeidstrær"), dark);
    for f in WtFilter::ALL {
        let count = all_wts.iter().filter(|c| f.matches(c, has_builds_for(c))).count();
        let label = if f == WtFilter::All || count == 0 {
            f.label().to_string()
        } else {
            format!("{} ({count})", f.label())
        };
        let target = this.clone();
        filter_group = filter_group.child(segment(
            format!("cleanup-wt-filter-{f:?}"),
            label,
            st.wt_filter == f,
            dark,
            t::accent(dark),
            move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.cleanup.wt_filter = f;
                    v.tools.cleanup.confirm = None;
                    cx.notify();
                });
            },
        ));
    }

    let mut layout_group = segment_group("cleanup-wt-layout", l("Worktree layout", "Visning for arbeidstrær"), dark);
    for (ly, label) in [(WtLayout::ByRepo, l("By repo", "Per repo")), (WtLayout::Flat, l("List", "Liste"))] {
        let target = this.clone();
        layout_group = layout_group.child(segment(
            format!("cleanup-wt-layout-{ly:?}"),
            label,
            st.wt_layout == ly,
            dark,
            t::accent(dark),
            move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.cleanup.wt_layout = ly;
                    cx.notify();
                });
            },
        ));
    }

    let mut header = div()
        .px(t::SPACE_4)
        .pb(t::SPACE_2)
        .flex()
        .flex_col()
        .gap(t::SPACE_2)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(t::SPACE_2)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(t::SPACE_1)
                        .child(caption(l("All worktrees", "Alle arbeidstrær"), dark))
                        .child(sub(summary).text_color(t::ink_dim(dark))),
                )
                .when(!clearable_builds.is_empty() && !busy, |d| {
                    let bulk_builds = clearable_builds.clone();
                    let this_bulk = this.clone();
                    d.child(button_accent(
                        "cleanup-wt-bulk-builds",
                        format!(
                            "{} ({})",
                            l("Move all idle build output to Trash", "Flytt alle inaktive byggfiler til papirkurven"),
                            size(clearable_build_bytes)
                        ),
                        false,
                        dark,
                        t::accent(dark),
                        move |window, cx| {
                            clear_worktree_builds(
                                &this_bulk,
                                l("All idle worktrees", "Alle inaktive arbeidstrær").to_string(),
                                bulk_builds.clone(),
                                window,
                                cx,
                            );
                        },
                    ))
                }),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(t::SPACE_2)
                .child(filter_group)
                .child(layout_group),
        );
    if let Some(rf) = &st.wt_repo_filter {
        let clear_rf = this.clone();
        let display_rf = std::path::Path::new(rf)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| rf.clone());
        header = header.child(
            div().flex().items_center().gap(t::SPACE_2).child(button(
                "cleanup-wt-clear-repo-filter",
                format!("{} {display_rf} ×", l("Filtered:", "Filtrert:")),
                true,
                dark,
                move |_, cx| {
                    clear_rf.update(cx, |v, cx| {
                        v.tools.cleanup.wt_repo_filter = None;
                        cx.notify();
                    });
                },
            )),
        );
    }

    let mut list = card(dark).p_0().py_2().gap_0().child(header);
    if visible.is_empty() && scan.phase == Phase::Done {
        list = list.child(
            div()
                .px(t::SPACE_4)
                .py(t::SPACE_2)
                .child(sub(l("No matching worktrees.", "Ingen arbeidstrær passer filteret.")).text_color(t::ink_dim(dark))),
        );
        return list;
    }

    if st.wt_layout == WtLayout::ByRepo {
        let mut by_repo: HashMap<String, (String, Vec<&Candidate>)> = HashMap::new();
        for c in visible.iter().take(300) {
            let key = repo_key(c);
            let name = repo_of(c);
            by_repo.entry(key).or_insert_with(|| (name, Vec::new())).1.push(*c);
        }
        let mut name_counts: HashMap<String, usize> = HashMap::new();
        for (name, _) in by_repo.values() {
            *name_counts.entry(name.clone()).or_insert(0) += 1;
        }
        let mut groups: Vec<(String, String, Vec<&Candidate>, u64)> = by_repo
            .into_iter()
            .map(|(key, (name, items))| {
                let bytes = cleanup::category_bytes(items.iter().copied());
                let label = if name_counts.get(&name).copied().unwrap_or(0) > 1 && key != name {
                    format!("{name} ({})", crate::processes::path_summary(&key))
                } else {
                    name
                };
                (key, label, items, bytes)
            })
            .collect();
        groups.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.cmp(&b.1)));

        for (key, repo_label, items, repo_bytes) in groups {
            let repo_builds: Vec<&Candidate> = items
                .iter()
                .filter_map(|c| scan.worktree_builds.get(&c.id))
                .flat_map(|v| v.iter())
                .collect();
            let repo_total_build_bytes: u64 = repo_builds.iter().filter_map(|b| b.bytes).sum();
            let raw_repo_clearable: Vec<Candidate> = items
                .iter()
                .filter(|c| cleanup::is_idle_worktree_for_builds(c, active_days, now))
                .filter_map(|c| scan.worktree_builds.get(&c.id))
                .flat_map(|v| v.iter())
                .filter(|b| b.selectable() && b.bytes.is_some_and(|n| n > 0))
                .cloned()
                .collect();
            let repo_clearable: Vec<Candidate> = cleanup::without_nested(raw_repo_clearable.iter().collect())
                .into_iter()
                .cloned()
                .collect();
            let repo_clearable_bytes: u64 = repo_clearable.iter().filter_map(|b| b.bytes).sum();
            let open = !st.wt_repo_closed.contains(&key);
            let toggle_repo = key.clone();
            let toggle_this = this.clone();
            let mut group_meta = format!(
                "{} · {}",
                crate::locale::count(items.len() as u64, "worktree", "worktrees", "arbeidstre", "arbeidstrær"),
                size(repo_bytes),
            );
            if repo_total_build_bytes > 0 {
                group_meta = format!("{group_meta} · {} {}", size(repo_total_build_bytes), l("build output", "byggfiler"));
            }
            let mut group_trailing: Vec<AnyElement> = Vec::new();
            if !repo_clearable.is_empty() && !busy {
                let repo_title = repo_label.clone();
                let builds_vec = repo_clearable.clone();
                let this_repo = this.clone();
                group_trailing.push(
                    button(
                        format!("cleanup-wt-repo-builds-{key}"),
                        format!("{} ({})", l("Clear idle builds", "Fjern inaktive bygg"), size(repo_clearable_bytes)),
                        false,
                        dark,
                        move |window, cx| clear_worktree_builds(&this_repo, repo_title.clone(), builds_vec.clone(), window, cx),
                    )
                    .into_any_element(),
                );
            }
            group_trailing.push(size_cell(Some(repo_bytes), dark));
            list = list.child(
                div()
                    .border_t_1()
                    .border_color(t::glass_divider(dark))
                    .bg(t::card_hi(dark).opacity(0.35))
                    .child(crate::ui::list_row(
                        format!("cleanup-wt-repo-{key}"),
                        disclosure(open, glyph_tile("icons/folder-tree.svg", dark).into_any_element(), dark),
                        repo_label,
                        Some(group_meta),
                        group_trailing,
                        open,
                        dark,
                        Some(std::rc::Rc::new(move |cx: &mut App| {
                            toggle_this.update(cx, |v, cx| {
                                if !v.tools.cleanup.wt_repo_closed.remove(&toggle_repo) {
                                    v.tools.cleanup.wt_repo_closed.insert(toggle_repo.clone());
                                }
                                cx.notify();
                            });
                        })),
                    )),
            );
            if open {
                if let Some(tip) = repo_duplication_tip(&repo_builds) {
                    list = list.child(
                        div()
                            .px(t::SPACE_4)
                            .py(t::SPACE_2)
                            .bg(t::accent(dark).opacity(0.08))
                            .flex()
                            .items_center()
                            .gap(t::SPACE_2)
                            .child(svg().path("icons/info.svg").size(px(13.)).flex_shrink_0().text_color(t::accent(dark)))
                            .child(sub(tip).text_color(t::ink_dim(dark))),
                    );
                }
                for c in items {
                    list = list.child(div().pl(t::SPACE_3).child(worktree_row_block(view, scan, c, now, busy, dark, this.clone())));
                }
            }
        }
    } else {
        for c in visible.iter().take(300) {
            list = list.child(worktree_row_block(view, scan, c, now, busy, dark, this.clone()));
        }
    }
    list
}

/// Start a scan unless one is running, and redraw while it runs.
pub fn start_scan(this: &Entity<TideGaugeView>, cx: &mut App) {
    if this.read(cx).tools.cleanup.scanning() || this.read(cx).tools.cleanup.cleaning.is_some() {
        return;
    }
    let agent_folders: Vec<std::path::PathBuf> = this
        .read(cx)
        .snap
        .agents
        .iter()
        .filter_map(|s| s.folder.as_ref())
        .map(std::path::PathBuf::from)
        .collect();
    let cfg = cleanup::ScanConfig::from_settings(&settings(), agent_folders);
    let cancel = Arc::new(AtomicBool::new(false));
    let scan = cleanup::scan(cfg, cancel.clone());
    this.update(cx, |v, cx| {
        v.tools.cleanup.scan = Some(scan);
        v.tools.cleanup.cancel = cancel;
        v.tools.cleanup.target_gb = None;
        v.tools.cleanup.overrides.clear();
        cx.notify();
    });
    poll(this, cx);
}

/// Redraw every 300 ms while a scan or a cleanup runs.
fn poll(this: &Entity<TideGaugeView>, cx: &mut App) {
    let this = this.clone();
    cx.spawn(async move |cx| loop {
        smol::Timer::after(std::time::Duration::from_millis(300)).await;
        let busy = this.update(cx, |v, cx| {
            let scanning = v.tools.cleanup.scanning();
            let cleaning = v.tools.cleanup.cleaning.is_some();
            if !scanning && !cleaning {
                if let Some(gb) = v.tools.cleanup.target_gb {
                    if v.tools.cleanup.overrides.is_empty() {
                        apply_target_overrides(&mut v.tools.cleanup, gb, cleanup::now());
                    }
                }
            }
            cx.notify();
            scanning || cleaning
        });
        if !busy {
            break;
        }
    })
    .detach();
}

fn stop_scan(this: &Entity<TideGaugeView>, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.tools.cleanup.cancel.store(true, Ordering::Relaxed);
        if let Some(c) = &v.tools.cleanup.cleaning {
            c.cancel.store(true, Ordering::Relaxed);
        }
        cx.notify();
    });
}

fn size(bytes: u64) -> String {
    crate::engine::fmt_disk_bytes(bytes as f64)
}

/// "just now", "3 hours ago", "2 months ago".
pub fn ago(when: i64, now: i64) -> String {
    let s = (now - when).max(0);
    let (n, one_en, many_en, one_nb, many_nb) = match s {
        0..=89 => return l("just now", "nettopp").into(),
        90..=3599 => (s / 60, "minute", "minutes", "minutt", "minutter"),
        3600..=129_599 => (s / 3600, "hour", "hours", "time", "timer"),
        129_600..=5_183_999 => (s / 86_400, "day", "days", "dag", "dager"),
        5_184_000..=47_303_999 => (s / 2_592_000, "month", "months", "måned", "måneder"),
        _ => (s / 31_536_000, "year", "years", "år", "år"),
    };
    format!("{} {}", crate::locale::count(n as u64, one_en, many_en, one_nb, many_nb), l("ago", "siden"))
}

/// "◐ Looking for worktrees and leftovers… · 83 found so far", with a
/// turning mark so a running scan is plain to see.
pub fn scan_status(phase: Phase, found: usize, frame: usize) -> String {
    let spin = ["◐", "◓", "◑", "◒"][frame % 4];
    let what = match phase {
        Phase::Finding => l("Looking for worktrees and leftovers…", "Ser etter arbeidstrær og rester …"),
        _ => l("Measuring sizes…", "Måler størrelser …"),
    };
    format!("{spin} {what} · {found} {}", l("found so far", "funnet så langt"))
}

/// "A balanced cleanup frees 52 GB: Agent worktrees, Xcode build data and 3 more."
pub fn summary_line(level: Level, total: u64, cats: &[(Category, u64)]) -> String {
    if total == 0 {
        return l("Nothing to free at this level.", "Ingenting å frigjøre på dette nivået.").into();
    }
    let mut names: Vec<&str> = cats.iter().take(2).map(|(c, _)| c.label()).collect();
    let more = cats.len().saturating_sub(2);
    let list = match (names.len(), more) {
        (0, _) => return l("Nothing to free at this level.", "Ingenting å frigjøre på dette nivået.").into(),
        (1, _) => names.remove(0).to_string(),
        (_, 0) => format!("{} {} {}", names[0], l("and", "og"), names[1]),
        _ => format!("{}, {} {} {more} {}", names[0], names[1], l("and", "og"), l("more", "til")),
    };
    format!(
        "{} {} {} {}: {list}.",
        l("A", "En"),
        level.label().to_lowercase(),
        l("cleanup frees", "opprydding frigjør"),
        size(total)
    )
}

/// The checkbox state of a category: none, some or all of its items ticked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Off,
    Mixed,
    On,
}

/// A checkbox, or a lock with its reason on hover when the item can't be
/// picked (FR-38): a faded empty box read as "not selected yet".
#[allow(clippy::too_many_arguments)]
pub(crate) fn checkbox(
    id: String,
    aria: String,
    state: Check,
    enabled: bool,
    why: Option<String>,
    dark: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    if let (false, Some(why)) = (enabled, why) {
        return div()
            .id(SharedString::from(id))
            .aria_label(SharedString::from(format!("{aria}: {why}")))
            .flex_shrink_0()
            .size(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .child(svg().path("icons/lock.svg").size(px(12.)).text_color(t::caution(dark)))
            .tooltip(crate::controls::tip(why, dark))
            .into_any_element();
    }
    let action = std::rc::Rc::new(action);
    let keyboard = action.clone();
    let accent = t::accent(dark);
    let on = state != Check::Off;
    div()
        .id(SharedString::from(id))
        .role(Role::CheckBox)
        .aria_label(SharedString::from(aria))
        .aria_toggled(match state {
            Check::On => Toggled::True,
            Check::Off => Toggled::False,
            Check::Mixed => Toggled::Mixed,
        })
        .when(enabled, |d| d.tab_index(0).cursor_pointer())
        .flex_shrink_0()
        .size(px(14.))
        .rounded(t::RADIUS_BAR)
        .border_1()
        .border_color(if on && enabled { accent } else { t::line(dark) })
        .bg(if on && enabled { accent } else { gpui_kit::transparent_black() })
        .when(!enabled, |d| d.opacity(0.4))
        .focus_visible(move |d| d.border_color(t::accent(dark)))
        .flex()
        .items_center()
        .justify_center()
        .when(state == Check::On && enabled, |d| d.child(svg().path("icons/check.svg").size(px(10.)).text_color(t::on_accent(dark))))
        .when(state == Check::Mixed && enabled, |d| d.child(div().w(px(7.)).h(px(2.)).rounded_full().bg(t::on_accent(dark))))
        .when(enabled, |d| {
            d.on_click(move |_, window, cx| {
                cx.stop_propagation();
                action(window, cx)
            })
            .capture_key_down(move |event, window, cx| {
                if crate::controls::is_activation_key(&event.keystroke) {
                    window.prevent_default();
                    keyboard(window, cx);
                    cx.stop_propagation();
                }
            })
        })
        .into_any_element()
}

/// Used, ready and free in one bar, with a three-dot legend underneath.
fn stacked_bar(used: u64, ready: u64, free: u64, total: u64, dark: bool) -> Div {
    let disk = t::hex(t::metric_rgb(crate::theme::Metric::Disk, dark));
    let ok = t::ok(dark);
    let total = total.max(1) as f32;
    let ready = ready.min(used);
    let dot = |color: Hsla, text: String| {
        div()
            .flex()
            .items_center()
            .gap(t::SPACE_1)
            .child(div().size(px(7.)).rounded_full().bg(color))
            .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).child(text))
    };
    div()
        .flex()
        .flex_col()
        .gap(t::SPACE_2)
        .child(
            div()
                .h(px(10.))
                .w_full()
                .rounded_full()
                .overflow_hidden()
                .flex()
                .bg(disk.opacity(0.15))
                .child(div().h_full().w(relative((used - ready) as f32 / total)).bg(disk))
                .child(div().h_full().w(relative(ready as f32 / total)).bg(ok)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(t::SPACE_4)
                .child(dot(disk, format!("{} {}", l("Used", "Brukt"), size(used.saturating_sub(ready)))))
                .child(dot(ok, format!("{} {}", l("Can free", "Kan frigjøres"), size(ready))))
                .child(dot(disk.opacity(0.25), format!("{} {}", l("Free", "Ledig"), size(free)))),
        )
}

fn title_actions(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Vec<AnyElement> {
    let st = &view.tools.cleanup;
    let mut out = Vec::new();
    if st.scanning() || st.cleaning.is_some() {
        let target = this.clone();
        out.push(button("cleanup-stop", l("Stop", "Stopp"), false, dark, move |_, cx| stop_scan(&target, cx)).into_any_element());
    } else {
        let target = this.clone();
        out.push(button("cleanup-rescan", l("Rescan", "Skann på nytt"), false, dark, move |_, cx| start_scan(&target, cx)).into_any_element());
    }
    if let Some(kind) = settings().cleanup_agent.as_deref().and_then(AgentKind::from_key) {
        if kind.find().is_some() && st.cleaning.is_none() && st.scan.is_some() && !st.scanning() {
            let target = this.clone();
            let label = if st.reviewing {
                format!("{} {}…", l("Asking", "Spør"), kind.label())
            } else {
                format!("{} {}", l("Ask", "Spør"), kind.label())
            };
            out.push(
                button("cleanup-ask-agent", label, st.reviewing, dark, move |window, cx| ask_agent(&target, kind, window, cx))
                    .into_any_element(),
            );
        }
    }
    let target = this.clone();
    out.push(
        button("cleanup-apps", l("Uninstall apps", "Avinstaller apper"), false, dark, move |_, cx| {
            crate::tools_panel::open_packages_apps(&target, cx);
        })
        .into_any_element(),
    );
    out
}

pub fn chrome_parts(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> (&'static str, Vec<AnyElement>) {
    (
        l(
            "Find what agent work and developer tools left behind, and free it safely.",
            "Finn det agentarbeid og utviklerverktøy har lagt igjen, og frigjør det trygt.",
        ),
        title_actions(view, dark, this),
    )
}

pub fn about_notes() -> Vec<&'static str> {
    vec![
        l(
            "Worktrees are removed with git, never forced: git refuses one with changes or new files, and its branch stays. Squash and rebase merges are checked locally with git first, and small local config files like .env are backed up before removal.",
            "Arbeidstrær fjernes med git, aldri med tvang: git nekter hvis det finnes endringer eller nye filer, og grenen blir værende. Squash- og rebase-flettinger sjekkes lokalt med git først, og små lokale konfigurasjonsfiler som .env sikkerhetskopieres før fjerning.",
        ),
        l(
            "Folders go to the Trash, where you can put them back; space is freed when you empty it. Homebrew, Go and simulator cleanups run the tools' own commands and can't be undone. Every item is checked again right before it is removed, and anything that changed is skipped.",
            "Mapper flyttes til papirkurven, hvor du kan legge dem tilbake; plassen frigjøres når du tømmer den. Opprydding i Homebrew, Go og simulatorer kjører verktøyenes egne kommandoer og kan ikke angres. Hvert element sjekkes på nytt rett før det fjernes, og alt som er endret hoppes over.",
        ),
        l(
            "Tidegauge contacts no service. gh and agent review run only when you switch them on in Settings → Cleanup; agent review sends the listed paths to your agent's provider.",
            "Tidegauge kontakter ingen tjeneste. gh og agentgjennomgang kjøres bare når du slår dem på i Innstillinger → Opprydding; agentgjennomgang sender de oppførte stiene til agentens leverandør.",
        ),
    ]
}

pub fn panel(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let st = &view.tools.cleanup;
    let s = settings();
    let now = cleanup::now();
    let idle = s.cleanup_build_idle_days.max(1);
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);
    let Some(scan) = st.snapshot() else {
        return body.child(sub(l("Starting…", "Starter…")).text_color(t::ink_dim(dark)));
    };

    // Messages: an agent problem, then the last cleanup's report.
    if let Some(m) = &st.message {
        body = body.child(card(dark).child(sub(m.clone())));
    }
    if let Some(r) = &st.report {
        body = body.child(report_card(r, st.skipped_open, dark, this.clone()));
    }

    let ready = plan(st, &scan.candidates, idle, now);
    let ready_bytes: u64 = ready.iter().filter_map(|c| c.bytes).sum();
    let wt_count = scan.candidates.iter().filter(|c| c.category == Category::AgentWorktrees && !c.paths.is_empty()).count();
    let recent_records = cleanup::history::load();

    // In-page sub-view switcher (keeps the header strictly for actions).
    {
        let mut sub_nav = segment_group("cleanup-subview", l("Cleanup view", "Oppryddingsvisning"), dark);
        for (sv, label) in [
            (SubView::Main, l("Cleanup", "Opprydding").to_string()),
            (SubView::Worktrees, if wt_count > 0 { format!("{} ({wt_count})", l("Worktrees", "Arbeidstrær")) } else { l("Worktrees", "Arbeidstrær").to_string() }),
            (SubView::Recent, if recent_records.is_empty() { l("Recently removed", "Nylig fjernet").to_string() } else { format!("{} ({})", l("Recently removed", "Nylig fjernet"), recent_records.len()) }),
        ] {
            let target = this.clone();
            sub_nav = sub_nav.child(segment(format!("cleanup-sub-{:?}", sv), label, st.sub == sv, dark, t::accent(dark), move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.cleanup.sub = sv;
                    v.tools.cleanup.confirm = None;
                    cx.notify();
                });
                if sv == SubView::Recent {
                    refresh_reappeared(&target, cx);
                }
            }));
        }
        let mut row = div().flex().flex_wrap().items_center().justify_between().gap(t::SPACE_3).child(sub_nav);
        if st.sub == SubView::Main && st.cleaning.is_none() {
            row = row.child(sort_row(st.sort, dark, this.clone()));
        }
        body = body.child(row);
    }

    // Header: free space of total, what is ready, bar with legend, and level preset.
    let disk = &view.snap.disk;
    let free_context = if disk.total > 0 {
        format!("{} {}", l("free of", "ledig av"), size(disk.total))
    } else {
        l("available", "ledig").into()
    };
    body = body.child(
        card(dark)
            .gap(t::SPACE_3)
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(t::SPACE_2)
                            .child(div().text_size(t::TEXT_STAT).font_weight(FontWeight::SEMIBOLD).child(size(disk.free)))
                            .child(sub(free_context).text_color(t::ink_dim(dark))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(t::SPACE_2)
                            .child(div().text_size(t::TEXT_TITLE).font_weight(FontWeight::SEMIBOLD).text_color(t::ok(dark)).child(size(ready_bytes)))
                            .child(sub(l("selected", "valgt")).text_color(t::ink_dim(dark))),
                    ),
            )
            .child(stacked_bar(disk.used, ready_bytes, disk.free, disk.total, dark))
            .when_some(st.cleaning.as_ref(), |d, c| d.child(cleaning_block(c, dark, this.clone())))
            .when(st.cleaning.is_none() && st.sub == SubView::Main, |d| {
                let (imm_bytes, trash_bytes) = cleanup::reclaim_split(&ready);
                d.child(level_row(st.level, st.target_gb, idle, !st.overrides.is_empty(), dark, this.clone()))
                    .child(if scan.phase == Phase::Done && ready.is_empty() {
                        sub(summary_line(st.level, ready_bytes, &[])).text_color(t::ink_dim(dark))
                    } else if scan.phase == Phase::Done {
                        let mut summary_box = div().flex().flex_col().gap(t::SPACE_1).child(will_clean(&by_category(&ready), dark));
                        if imm_bytes > 0 && trash_bytes > 0 {
                            summary_box = summary_box.child(
                                sub(format!(
                                    "{} {} · {} {}",
                                    size(imm_bytes),
                                    l("freed immediately", "frigjøres med en gang"),
                                    size(trash_bytes),
                                    l("after emptying Trash", "etter tømming av papirkurven")
                                ))
                                .text_color(t::ink_dim(dark)),
                            );
                        } else if trash_bytes > 0 {
                            summary_box = summary_box.child(
                                sub(format!("{} {}", size(trash_bytes), l("after emptying Trash", "etter tømming av papirkurven")))
                                    .text_color(t::ink_dim(dark)),
                            );
                        }
                        summary_box
                    } else {
                        let frame = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) / 300) as usize;
                        sub(scan_status(scan.phase, scan.candidates.len(), frame)).text_color(t::accent(dark))
                    })
            }),
    );

    if !scan.git {
        body = body.child(empty_state(
            "icons/git-compare-arrows.svg",
            t::accent(dark),
            l("git isn't available", "git er ikke tilgjengelig").into(),
            l("Install the Command Line Tools (xcode-select --install) to find agent worktrees. Caches are still listed.", "Installer Command Line Tools (xcode-select --install) for å finne agentenes arbeidstrær. Bufre vises fortsatt.").into(),
            dark,
        ));
    }

    if let Some(p) = &scan.pressure {
        if !p.is_empty() && st.sub == SubView::Main {
            let dev_cands = cleanup::without_nested(scan.candidates.iter().filter(|c| c.tier != Tier::Keep).collect());
            let dev_bytes = cleanup::category_bytes(dev_cands.into_iter());
            body = body.child(system_data_card(p, dev_bytes, dark));
        }
    }

    if let Some(g) = &scan.growth {
        if !g.items.is_empty() && st.sub == SubView::Main {
            body = body.child(growth_card(g, now, dark));
        }
    }

    if st.sub == SubView::Worktrees {
        body = body.child(analyzer(view, &scan, now, st.cleaning.is_some() || st.scanning(), dark, this.clone()));
    } else if st.sub == SubView::Recent {
        body = body.child(recent_view(&recent_records, &st.reappeared, now, dark, this.clone()));
    } else {
        // Safety-grouped sections: "Safe to remove" (Tier::Safe), then
        // "Worth a look" (Tier::Rebuild), then "Kept" (Tier::Keep).
        let busy = st.cleaning.is_some();
        let build_groups = |tier: Tier| -> Vec<(Category, Vec<&Candidate>)> {
            let mut cats: Vec<(Category, Vec<&Candidate>)> = Category::ALL
                .iter()
                .map(|cat| (*cat, scan.candidates.iter().filter(|c| c.category == *cat && c.tier == tier).collect::<Vec<_>>()))
                .filter(|(_, v)| !v.is_empty())
                .collect();
            let cat_bytes = |v: &Vec<&Candidate>| cleanup::category_bytes(v.iter().copied());
            match st.sort {
                Sort::Size => cats.sort_by_key(|(_, v)| std::cmp::Reverse(cat_bytes(v))),
                Sort::LastUsed => cats.sort_by_key(|(_, v)| std::cmp::Reverse(v.iter().filter_map(|c| c.last_used).max())),
                Sort::Name => cats.sort_by_key(|(c, _)| c.label()),
            }
            cats
        };
        let safe_cats = build_groups(Tier::Safe);
        let review_cats = build_groups(Tier::Rebuild);

        if safe_cats.is_empty() && review_cats.is_empty() && scan.phase == Phase::Done {
            body = body.child(empty_state(
                "icons/circle-check.svg",
                t::ok(dark),
                l("Nothing to free right now.", "Ingenting å frigjøre akkurat nå.").into(),
                l("No removable caches, build leftovers or merged worktrees were found.", "Ingen flyttbare bufre, byggrester eller flettede arbeidstrær ble funnet.").into(),
                dark,
            ));
        }

        for (tier, title, subtitle, cats) in [
            (
                Tier::Safe,
                l("Safe to remove", "Trygt å fjerne"),
                l("Rebuilt automatically or already merged", "Bygges opp igjen automatisk eller er allerede flettet"),
                safe_cats,
            ),
            (
                Tier::Rebuild,
                l("Worth a look", "Verdt en titt"),
                l("Rebuildable or your call; folders go to the Trash so you can put them back", "Kan bygges opp igjen eller er ditt valg; mapper går til papirkurven så du kan legge dem tilbake"),
                review_cats,
            ),
        ] {
            if cats.is_empty() {
                continue;
            }
            body = body.child(crate::ui::section_header(title, subtitle, dark));
            let mut list = card(dark).p_0().gap_0();
            for (i, (cat, items)) in cats.iter().enumerate() {
                let in_plan: Vec<&&Candidate> = ready.iter().filter(|c| c.category == *cat && c.tier == tier).collect();
                let picked = (in_plan.len(), in_plan.iter().filter_map(|c| c.bytes).sum::<u64>());
                list = list.child(category_row(st, *cat, tier, items, picked, idle, now, busy, i == 0, dark, this.clone()));
                if st.open.contains(&(*cat, tier)) {
                    let mut items = items.clone();
                    items.sort_by_key(|c| std::cmp::Reverse(c.bytes.unwrap_or(0)));
                    for c in items.iter().take(200) {
                        list = list.child(item_row(st, c, idle, now, busy, dark, this.clone()));
                    }
                }
            }
            body = body.child(list);
        }

        // Kept: shown, never ticked.
        let kept: Vec<&Candidate> = scan.candidates.iter().filter(|c| c.tier == Tier::Keep).collect();
        if !kept.is_empty() {
            body = body.child(kept_card(st, &kept, now, busy, dark, this.clone()));
        }
    }

    // Anchored bottom action card: when checked, skipped places, and the one primary CTA.
    if st.sub == SubView::Main {
        let checked = match scan.finished {
            Some(f) => format!("{} {}", l("Checked", "Sjekket"), ago(now - f.elapsed().as_secs() as i64, now)),
            None => l("Scanning…", "Skanner…").into(),
        };
        let mut left = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(t::SPACE_2)
            .child(sub(format!(
                "{} · {checked}",
                crate::locale::count(ready.len() as u64, "item selected", "items selected", "element valgt", "elementer valgt")
            ))
            .text_color(t::ink_dim(dark)));
        if !scan.skipped.is_empty() {
            let target = this.clone();
            left = left.child(button(
                "cleanup-skipped",
                crate::locale::count(scan.skipped.len() as u64, "place skipped", "places skipped", "sted hoppet over", "steder hoppet over"),
                st.skipped_open,
                dark,
                move |_, cx| {
                    target.update(cx, |v, cx| {
                        v.tools.cleanup.skipped_open = !v.tools.cleanup.skipped_open;
                        cx.notify();
                    })
                },
            ));
        }
        let mut footer = card(dark).flex_row().items_center().justify_between().gap(t::SPACE_3).child(left);
        if let Some(c) = &st.cleaning {
            footer = footer.child(sub(format!(
                "{} {} {} {}…",
                l("Cleaning", "Rydder"),
                c.progress.done.load(Ordering::Relaxed).min(c.total),
                l("of", "av"),
                c.total
            )));
        } else if scan.phase != Phase::Done {
            if !ready.is_empty() {
                footer = footer.child(sub(l("Clean up after the scan finishes", "Rydd opp når skanningen er ferdig")).text_color(t::ink_dim(dark)));
            }
        } else if ready_bytes > 0 || !ready.is_empty() {
            let target = this.clone();
            footer = footer.child(button_accent(
                "cleanup-run",
                format!("{} {}…", l("Clean up", "Rydd opp"), size(ready_bytes)),
                true,
                dark,
                t::accent(dark),
                move |window, cx| clean_up(&target, window, cx),
            ));
        }
        body = body.child(footer);
    }
    if st.skipped_open {
        let mut s = card(dark).gap(t::SPACE_1);
        for (place, why) in scan.skipped.iter().take(60) {
            s = s.child(sub(format!("{} — {why}", crate::processes::path_summary(place))).text_color(t::ink_dim(dark)));
        }
        body = body.child(s);
    }
    body
}

fn by_category(ready: &[&Candidate]) -> Vec<(Category, u64)> {
    let mut out: Vec<(Category, u64)> = Vec::new();
    for c in ready {
        match out.iter_mut().find(|(cat, _)| *cat == c.category) {
            Some((_, b)) => *b += c.bytes.unwrap_or(0),
            None => out.push((c.category, c.bytes.unwrap_or(0))),
        }
    }
    out.sort_by_key(|(_, b)| std::cmp::Reverse(*b));
    out
}

/// What a level picks, in one line (FR-38).
pub fn level_hint(level: Level, idle: u32, changed: bool) -> String {
    let what = match level {
        Level::Safe => l("Picks only what refills by itself or is already merged.", "Velger bare det som fylles på av seg selv eller allerede er flettet.").to_string(),
        Level::Balanced => format!("{} {idle} {}", l("Also picks build output unused for", "Velger også byggfiler som ikke er brukt på"), l("days.", "dager.")),
        Level::Deep => format!("{} 7 {}", l("Also picks build output unused for", "Velger også byggfiler som ikke er brukt på"), l("days.", "dager.")),
    };
    if changed {
        format!("{what} {}", l("You changed some ticks; picking a level resets them.", "Du har endret noen haker; et nytt nivå nullstiller dem."))
    } else {
        what
    }
}

fn level_row(level: Level, target_gb: Option<u64>, idle: u32, changed: bool, dark: bool, this: Entity<TideGaugeView>) -> impl IntoElement {
    let mut g = segment_group("cleanup-level", l("Cleanup level", "Oppryddingsnivå"), dark);
    for lv in [Level::Safe, Level::Balanced, Level::Deep] {
        let target = this.clone();
        g = g.child(segment(format!("cleanup-level-{:?}", lv), lv.label(), target_gb.is_none() && lv == level, dark, t::accent(dark), move |_, cx| {
            target.update(cx, |v, cx| {
                v.tools.cleanup.level = lv;
                v.tools.cleanup.target_gb = None;
                v.tools.cleanup.overrides.clear();
                cx.notify();
            })
        }));
    }
    let mut targets = div().flex().items_center().gap(t::SPACE_1);
    for gb in [10u64, 20, 50] {
        let target = this.clone();
        targets = targets.child(button(
            format!("cleanup-target-{gb}"),
            format!("{} {gb} GB", l("Free up", "Frigjør")),
            target_gb == Some(gb),
            dark,
            move |_, cx| apply_target_gb(&target, gb, cx),
        ));
    }
    let hint = match target_gb {
        Some(gb) => format!(
            "{} {gb} GB {}",
            l("Auto-selected least-regret items to reach", "Valgte elementer med lavest kostnad for å nå"),
            l("(click again or pick a level to reset).", "(klikk igjen eller velg et nivå for å nullstille).")
        ),
        None => level_hint(level, idle, changed),
    };
    div()
        .flex()
        .flex_col()
        .gap(t::SPACE_2)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(t::SPACE_2)
                .child(g)
                .child(targets),
        )
        .child(sub(hint).text_color(t::ink_dim(dark)))
}

fn sort_row(sort: Sort, dark: bool, this: Entity<TideGaugeView>) -> impl IntoElement {
    let mut g = segment_group("cleanup-sort", l("Sort", "Sorter"), dark);
    for (s, label) in [(Sort::Size, l("Size", "Størrelse")), (Sort::LastUsed, l("Last used", "Sist brukt")), (Sort::Name, l("Name", "Navn"))] {
        let target = this.clone();
        g = g.child(segment(format!("cleanup-sort-{label}"), label, s == sort, dark, t::accent(dark), move |_, cx| {
            target.update(cx, |v, cx| {
                v.tools.cleanup.sort = s;
                cx.notify();
            })
        }));
    }
    g
}

fn set_ticks(this: &Entity<TideGaugeView>, ids: Vec<String>, on: bool, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.tools.cleanup.target_gb = None;
        for id in ids {
            v.tools.cleanup.overrides.insert(id, on);
        }
        cx.notify();
    });
}

fn size_cell(bytes: Option<u64>, dark: bool) -> AnyElement {
    div()
        .w(px(80.))
        .flex_shrink_0()
        .flex()
        .justify_end()
        .text_size(t::TEXT_ROW)
        .font_weight(FontWeight::MEDIUM)
        .when(bytes.is_none(), |d| d.text_color(t::ink_dim(dark)))
        .child(match bytes {
            Some(b) => size(b),
            None => l("Measuring…", "Måler …").into(),
        })
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn category_row(
    st: &State,
    cat: Category,
    tier: Tier,
    items: &[&Candidate],
    picked: (usize, u64),
    idle: u32,
    now: i64,
    busy: bool,
    first: bool,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> AnyElement {
    let selectable: Vec<&&Candidate> = items.iter().filter(|c| c.selectable()).collect();
    let on = selectable.iter().filter(|c| ticked(st, c, idle, now)).count();
    let check = match on {
        0 => Check::Off,
        n if n == selectable.len() => Check::On,
        _ => Check::Mixed,
    };
    let ids: Vec<String> = selectable.iter().map(|c| c.id.clone()).collect();
    let target = this.clone();
    let tick = checkbox(
        format!("cleanup-cat-{cat:?}-{tier:?}"),
        format!("{} {}", l("Select all in", "Velg alt i"), cat.label()),
        check,
        !selectable.is_empty() && !busy,
        selectable.is_empty().then(|| items.iter().find_map(|c| c.lock.clone()).unwrap_or_else(|| l("Can't be picked right now", "Kan ikke velges akkurat nå").into())),
        dark,
        move |_, cx| set_ticks(&target, ids.clone(), check != Check::On, cx),
    );
    // During a run: this group's part of it, and one stage for the group.
    let run = st.cleaning.as_ref().map(|cl| {
        let stages: Vec<Stage> = items.iter().filter_map(|c| cl.stage(&c.id)).collect();
        let finished = stages.iter().filter(|s| matches!(s, Stage::Removed | Stage::Skipped)).count();
        let group = if stages.is_empty() {
            None
        } else if stages.contains(&Stage::Now) {
            Some(Stage::Now)
        } else if finished == stages.len() {
            Some(if stages.contains(&Stage::Skipped) { Stage::Skipped } else { Stage::Removed })
        } else {
            Some(Stage::Waiting)
        };
        (finished, stages.len(), group)
    });
    let tick = match run {
        Some((_, _, Some(sg))) => stage_icon(sg, dark),
        _ => tick,
    };
    let last = items.iter().filter_map(|c| c.last_used).max();
    let mut meta = format!("{} {} {} {}", picked.0, l("of", "av"), selectable.len(), l("selected", "valgt"));
    if picked.0 > 0 {
        meta = format!("{meta} ({})", size(picked.1));
    }
    if let Some((finished, n, Some(_))) = run {
        meta = format!("{finished} {} {n} {}", l("of", "av"), l("done", "ferdig"));
    }
    if let Some(t) = last {
        meta = format!("{meta} · {} {}", l("used", "brukt"), ago(t, now));
    }
    let locks: Vec<&String> = items.iter().filter_map(|c| c.lock.as_ref()).collect();
    let open = st.open.contains(&(cat, tier));
    let target = this.clone();
    let keyboard = this.clone();
    let mut trailing = Vec::new();
    if tier == Tier::Rebuild {
        trailing.push(chip(l("Review", "Se over"), Some(t::caution(dark)), dark).into_any_element());
    }
    if let Some(first_lock) = locks.first() {
        let label = if locks.len() == items.len() && locks.iter().all(|r| r == first_lock) {
            (*first_lock).clone()
        } else {
            crate::locale::count(locks.len() as u64, "item on hold", "items on hold", "element venter", "elementer venter")
        };
        trailing.push(
            chip(label, Some(t::caution(dark)), dark)
                .id(SharedString::from(format!("cleanup-hold-{cat:?}-{tier:?}")))
                .tooltip(crate::controls::tip(l("In use right now, so they stay. Open the group to see which.", "I bruk akkurat nå, så de blir. Åpne gruppen for å se hvilke."), dark))
                .into_any_element(),
        );
    }
    let measured = items.iter().all(|c| c.bytes.is_some());
    trailing.push(size_cell(measured.then(|| cleanup::category_bytes(items.iter().copied())), dark));
    div()
        .id(SharedString::from(format!("cleanup-row-{cat:?}-{tier:?}")))
        .role(Role::Button)
        .aria_label(cat.label())
        .aria_expanded(open)
        .tab_index(0)
        .cursor_pointer()
        .px(t::SPACE_4)
        .py(t::SPACE_3)
        .when(!first, |d| d.border_t_1().border_color(t::glass_divider(dark)))
        .when(open, |d| d.bg(t::card_hi(dark).opacity(0.6)))
        .when(!open, |d| d.hover(|h| h.bg(t::card_hi(dark).opacity(0.45))))
        .focus_visible(move |d| d.bg(t::card_hi(dark)))
        .when(matches!(run, Some((_, _, None))), |d| d.opacity(0.45))
        .flex()
        .items_center()
        .gap(t::SPACE_3)
        .child(tick)
        .child(disclosure(open, glyph_tile(cat.icon(), dark).into_any_element(), dark))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(t::SPACE_1)
                .child(div().text_size(t::TEXT_ROW).font_weight(FontWeight::MEDIUM).truncate().child(cat.label()))
                .child(div().text_size(t::TEXT_BODY).text_color(t::ink_dim(dark)).child(cat.summary()))
                .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).truncate().child(meta)),
        )
        .children(trailing)
        .on_click(move |_, _, cx| {
            target.update(cx, |v, cx| {
                let o = &mut v.tools.cleanup.open;
                if !o.remove(&(cat, tier)) {
                    o.insert((cat, tier));
                }
                cx.notify();
            })
        })
        .capture_key_down(move |event, window, cx| {
            if crate::controls::is_activation_key(&event.keystroke) {
                window.prevent_default();
                keyboard.update(cx, |v, cx| {
                    let o = &mut v.tools.cleanup.open;
                    if !o.remove(&(cat, tier)) {
                        o.insert((cat, tier));
                    }
                    cx.notify();
                });
                cx.stop_propagation();
            }
        })
        .into_any_element()
}

/// The open/closed arrow in front of a group's icon, where macOS puts it.
fn disclosure(open: bool, icon: AnyElement, dark: bool) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(t::SPACE_2)
        .child(svg().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).size(px(12.)).text_color(t::ink_dim(dark)))
        .child(icon)
        .into_any_element()
}

fn item_chips(c: &Candidate, dark: bool, this: &Entity<TideGaugeView>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if let Some(state) = c.state {
        use cleanup::WorktreeState::*;
        let color = match state {
            Removable => Some(t::ok(dark)),
            Review | Orphan => Some(t::caution(dark)),
            Active | InUse => None,
        };
        out.push(chip(state.label(), color, dark).into_any_element());
    }
    if let Some(lock) = &c.lock {
        let paths: Vec<std::path::PathBuf> = c.watch.iter().chain(c.paths.iter()).cloned().collect();
        out.push(clickable_lock_chip(
            format!("cleanup-lock-{}", c.id),
            lock.clone(),
            paths,
            dark,
            this.clone(),
        ));
    }
    if let Some(n) = &c.note {
        let (label, color) = if n.keep { (l("Agent: keep", "Agent: behold"), t::caution(dark)) } else { (l("Agent: clean", "Agent: rydd"), t::ok(dark)) };
        out.push(crate::controls::tipped(&n.reason, dark, chip(label, Some(color), dark)));
    }
    out
}

fn item_row(st: &State, c: &Candidate, idle: u32, now: i64, busy: bool, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let on = ticked(st, c, idle, now);
    let id = c.id.clone();
    let target = this.clone();
    let tick = checkbox(
        format!("cleanup-item-{}", c.id),
        c.title.clone(),
        if on { Check::On } else { Check::Off },
        c.selectable() && !busy,
        (!c.selectable()).then(|| c.lock.clone().unwrap_or_else(|| l("Can't be picked right now", "Kan ikke velges akkurat nå").into())),
        dark,
        move |_, cx| set_ticks(&target, vec![id.clone()], !on, cx),
    );
    let mut meta = c.detail.clone();
    if let Some(t) = c.last_used {
        meta = if meta.is_empty() { ago(t, now) } else { format!("{meta} · {}", ago(t, now)) };
    }
    let stage = st.cleaning.as_ref().and_then(|cl| cl.stage(&c.id));
    let mut trailing = item_chips(c, dark, &this);
    if let Some(sg) = stage {
        trailing.insert(0, chip(sg.label(), Some(sg.color(dark)), dark).into_any_element());
    }
    trailing.push(size_cell(c.bytes, dark));
    if let Some(p) = c.paths.first().cloned() {
        let reveal_p = p.clone();
        trailing.push(
            button(format!("cleanup-show-{}", c.id), l("Show in Finder", "Vis i Finder"), false, dark, move |_, _| crate::storage::reveal(&reveal_p))
                .into_any_element(),
        );
        if !busy && c.tier != Tier::Keep {
            let excl_target = this.clone();
            let excl_id = c.id.clone();
            let excl_paths = c.paths.clone();
            trailing.push(
                button(format!("cleanup-exclude-{}", c.id), l("Exclude", "Utelat"), false, dark, move |_, cx| {
                    exclude_paths(&excl_target, excl_id.clone(), excl_paths.clone(), cx);
                })
                .into_any_element(),
            );
        }
    }
    let tick = match stage {
        Some(sg) => stage_icon(sg, dark),
        None => tick,
    };
    div().flex().items_center().pl(px(40.)).when(busy && stage.is_none(), |d| d.opacity(0.45)).child(tick).child(
        crate::ui::list_row(format!("cleanup-it-{}", c.id), div().into_any_element(), c.title.clone(), Some(meta), trailing, false, dark, None).flex_1(),
    )
}

fn kept_card(st: &State, kept: &[&Candidate], now: i64, busy: bool, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let total = cleanup::category_bytes(kept.iter().copied());
    let target = this.clone();
    let mut c = card(dark).p_0().py_2().gap_0().opacity(0.85);
    c = c.child(crate::ui::list_row(
        "cleanup-kept",
        disclosure(st.kept_open, glyph_tile("icons/info.svg", dark).into_any_element(), dark),
        l("Kept", "Beholdes").to_string(),
        Some(format!(
            "{} · {}",
            crate::locale::count(kept.len() as u64, "item", "items", "element", "elementer"),
            l("work in progress or real data; never removed here", "pågående arbeid eller ekte data; fjernes aldri her")
        )),
        vec![size_cell(Some(total), dark)],
        st.kept_open,
        dark,
        Some(std::rc::Rc::new(move |cx: &mut App| {
            target.update(cx, |v, cx| {
                v.tools.cleanup.kept_open = !v.tools.cleanup.kept_open;
                cx.notify();
            })
        })),
    ));
    if st.kept_open {
        let mut kept = kept.to_vec();
        kept.sort_by_key(|c| (c.category, std::cmp::Reverse(c.bytes.unwrap_or(0))));
        for k in kept.iter().take(200) {
            let mut meta = format!("{} · {}", k.category.label(), k.detail);
            if let Some(t) = k.last_used {
                meta = format!("{meta} · {}", ago(t, now));
            }
            let mut trailing = item_chips(k, dark, &this);
            trailing.push(size_cell(k.bytes, dark));
            if let Method::Tool(cleanup::ToolAction::ShutdownSimulator(_)) = &k.method {
                if !busy {
                    let target = this.clone();
                    let cand = (*k).clone();
                    trailing.push(
                        button(format!("cleanup-sim-{}", k.id), l("Shut down…", "Slå av…"), false, dark, move |window, cx| {
                            shut_down(&target, cand.clone(), window, cx)
                        })
                        .into_any_element(),
                    );
                }
            } else if let Some(p) = k.paths.first().cloned() {
                trailing.push(
                    button(format!("cleanup-show-{}", k.id), l("Show in Finder", "Vis i Finder"), false, dark, move |_, _| crate::storage::reveal(&p))
                        .into_any_element(),
                );
            }
            c = c.child(crate::ui::list_row(format!("cleanup-kept-{}", k.id), glyph_tile(k.category.icon(), dark).into_any_element(), k.title.clone(), Some(meta), trailing, false, dark, None));
        }
    }
    c
}

fn system_data_row(
    dot: Hsla,
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    note: impl Into<SharedString>,
    badge: &'static str,
    badge_color: Hsla,
    first: bool,
    dark: bool,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(t::SPACE_3)
        .py(t::SPACE_2)
        .when(!first, |d| d.border_t_1().border_color(t::glass_divider(dark)))
        .child(div().size(px(8.)).flex_shrink_0().rounded_full().bg(dot))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(t::TEXT_ROW).font_weight(FontWeight::MEDIUM).child(title.into()))
                .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).child(note.into())),
        )
        .child(chip(badge, Some(badge_color), dark))
        .child(
            div()
                .w(px(80.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .text_size(t::TEXT_ROW)
                .font_weight(FontWeight::MEDIUM)
                .child(value.into()),
        )
}

fn system_data_card(p: &cleanup::pressure::Pressure, dev_bytes: u64, dark: bool) -> Div {
    use cleanup::pressure::HelperKind;
    let swap = p.swap_used.filter(|s| *s >= 512 << 20).unwrap_or(0);
    let purgeable = if p.purgeable >= 512 << 20 { p.purgeable } else { 0 };
    let snapshots = p.snapshots.unwrap_or(0);

    let dev_color = t::accent(dark);
    let purge_color = t::Metric::Memory.accent(dark);
    let swap_color = t::caution(dark);
    let snap_color = t::Metric::Network.accent(dark);
    let ok = t::ok(dark);

    let mut c = card(dark).gap(t::SPACE_2).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(caption(l("Where System Data goes", "Hvor systemdata går"), dark))
            .child(sub(l("Space that isn't always regular folders", "Plass som ikke alltid er vanlige mapper")).text_color(t::ink_dim(dark))),
    );

    // Visual breakdown bar of measurable System Data components when any are non-zero.
    let bar_total = dev_bytes.saturating_add(purgeable).saturating_add(swap);
    if bar_total > 0 {
        let total_f = bar_total as f32;
        let mut bar = div().h(px(8.)).w_full().rounded_full().overflow_hidden().bg(t::card_hi(dark)).flex();
        let mut legend = div().flex().flex_wrap().items_center().gap(t::SPACE_4);
        let legend_item = |color: Hsla, text: String| {
            div()
                .flex()
                .items_center()
                .gap(t::SPACE_1)
                .child(div().size(px(8.)).rounded_full().bg(color))
                .child(div().text_size(t::TEXT_CAPTION).text_color(t::ink_dim(dark)).child(text))
        };
        if dev_bytes > 0 {
            bar = bar.child(div().h_full().w(relative((dev_bytes as f32 / total_f).max(0.02))).bg(dev_color));
            legend = legend.child(legend_item(dev_color, format!("{} {}", l("Dev caches & builds", "Utviklerbufre og bygg"), size(dev_bytes))));
        }
        if purgeable > 0 {
            bar = bar.child(div().h_full().w(relative((purgeable as f32 / total_f).max(0.02))).bg(purge_color));
            legend = legend.child(legend_item(purge_color, format!("{} {}", l("Purgeable", "Kan frigjøres automatisk"), size(purgeable))));
        }
        if swap > 0 {
            bar = bar.child(div().h_full().w(relative((swap as f32 / total_f).max(0.02))).bg(swap_color));
            legend = legend.child(legend_item(swap_color, format!("{} {}", l("Swap", "Vekselminne"), size(swap))));
        }
        c = c.child(bar).child(legend);
    }

    let mut rows = div().flex().flex_col();
    let mut count = 0usize;
    if dev_bytes > 0 {
        rows = rows.child(system_data_row(
            dev_color,
            l("Dev caches & worktrees", "Utviklerbufre og arbeidstrær"),
            size(dev_bytes),
            l("Rebuildable caches, build output and finished worktrees found below.", "Bufre, byggfiler og ferdige arbeidstrær som kan gjenoppbygges, listet under."),
            l("Safe to clear", "Trygt å tømme"),
            ok,
            count == 0,
            dark,
        ));
        count += 1;
    }
    if purgeable > 0 {
        rows = rows.child(system_data_row(
            purge_color,
            l("macOS purgeable space", "Automatisk frigjørbar plass i macOS"),
            size(purgeable),
            l("Finder already counts this as available; macOS clears it automatically when needed.", "Finder regner allerede dette som ledig; macOS frigjør det selv ved behov."),
            l("Clears itself", "Tømmes selv"),
            purge_color,
            count == 0,
            dark,
        ));
        count += 1;
    }
    if snapshots > 0 {
        let note = if p.update_snapshots > 0 {
            format!(
                "{} {}",
                l("Local APFS snapshots hold deleted files until macOS clears them.", "Lokale APFS-øyeblikksbilder holder på slettede filer til macOS fjerner dem."),
                l("A staged macOS update also holds space until it installs.", "En nedlastet macOS-oppdatering holder også på plass til den installeres.")
            )
        } else {
            l("Local APFS snapshots hold deleted files until macOS clears them.", "Lokale APFS-øyeblikksbilder holder på slettede filer til macOS fjerner dem.").to_string()
        };
        rows = rows.child(system_data_row(
            snap_color,
            l("Local APFS snapshots", "Lokale APFS-øyeblikksbilder"),
            crate::locale::count(snapshots as u64, "snapshot", "snapshots", "øyeblikksbilde", "øyeblikksbilder"),
            note,
            l("Clears itself", "Tømmes selv"),
            snap_color,
            count == 0,
            dark,
        ));
        count += 1;
    }
    if swap > 0 {
        rows = rows.child(system_data_row(
            swap_color,
            l("Memory swap", "Vekselminne på disk"),
            size(swap),
            l("Memory spilled onto the disk; quitting heavy apps frees it.", "Minne som er lagt over på disken; å avslutte tunge apper frigjør det."),
            l("Quit apps", "Avslutt apper"),
            swap_color,
            count == 0,
            dark,
        ));
        count += 1;
    }
    if !p.simulators.is_empty() {
        rows = rows.child(system_data_row(
            swap_color,
            l("Booted simulators", "Startede simulatorer"),
            crate::locale::count(p.simulators.len() as u64, "device", "devices", "enhet", "enheter"),
            l("Shut them down under Kept to free memory without losing data.", "Slå dem av under Beholdes for å frigjøre minne uten å miste data."),
            l("Shut down", "Slå av"),
            swap_color,
            count == 0,
            dark,
        ));
        count += 1;
    }
    for kind in [HelperKind::Emulator, HelperKind::Gradle, HelperKind::Kotlin] {
        let of: Vec<&cleanup::pressure::Helper> = p.helpers.iter().filter(|h| h.kind == kind).collect();
        if of.is_empty() {
            continue;
        }
        let bytes: u64 = of.iter().map(|h| h.bytes).sum();
        rows = rows.child(system_data_row(
            swap_color,
            format!("{} × {}", of.len(), kind.label()),
            size(bytes),
            l("Quit them in Apps & processes when no build needs them.", "Avslutt dem i Apper og prosesser når ingen bygg trenger dem."),
            l("Quit apps", "Avslutt apper"),
            swap_color,
            count == 0,
            dark,
        ));
        count += 1;
    }
    if count > 0 {
        c = c.child(rows);
    }
    c
}

fn growth_card(g: &cleanup::growth::GrowthReport, now: i64, dark: bool) -> Div {
    let mut c = card(dark).gap(t::SPACE_2).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(caption(l("What grew", "Hva som vokste"), dark))
            .child(
                sub(format!("+{} · {} {}", size(g.total_grew), l("since", "siden"), ago(g.since, now)))
                    .text_color(t::ink_dim(dark)),
            ),
    );
    let mut rows = div().flex().flex_col();
    for (i, item) in g.items.iter().take(5).enumerate() {
        let mut trailing: Vec<AnyElement> = vec![
            chip(format!("+{}", size(item.delta_bytes)), Some(t::caution(dark)), dark).into_any_element(),
            div()
                .w(px(86.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .text_size(t::TEXT_SMALL)
                .text_color(t::ink_dim(dark))
                .child(format!("{} {}", l("now", "nå"), size(item.now_bytes)))
                .into_any_element(),
        ];
        if let Some(p) = item.path.clone() {
            trailing.push(
                button(format!("cleanup-growth-show-{i}"), l("Show", "Vis"), false, dark, move |_, _| crate::storage::reveal(&p))
                    .into_any_element(),
            );
        }
        rows = rows.child(
            div()
                .when(i > 0, |d| d.border_t_1().border_color(t::glass_divider(dark)))
                .child(crate::ui::list_row(
                    format!("cleanup-growth-row-{i}"),
                    glyph_tile("icons/arrow-up.svg", dark).into_any_element(),
                    item.title.clone(),
                    Some(item.category.clone()),
                    trailing,
                    false,
                    dark,
                    None,
                )),
        );
    }
    c = c.child(rows);
    c
}

pub fn refresh_reappeared(this: &Entity<TideGaugeView>, cx: &mut App) {
    let this = this.clone();
    cx.spawn(async move |cx| {
        let map = smol::unblock(|| {
            let records = cleanup::history::load();
            cleanup::history::check_reappeared(&records)
        })
        .await;
        this.update(cx, |v, cx| {
            v.tools.cleanup.reappeared = map;
            v.tools.cleanup.reappeared_checked = true;
            cx.notify();
        });
    })
    .detach();
}

fn put_back_record(this: &Entity<TideGaugeView>, id: String, cx: &mut App) {
    let this = this.clone();
    cx.spawn(async move |cx| {
        let res = smol::unblock(move || cleanup::history::put_back(&id)).await;
        this.update(cx, |v, cx| {
            v.tools.cleanup.message = Some(match res {
                Ok(msg) | Err(msg) => msg,
            });
            cx.notify();
        });
        cx.update(|cx| refresh_reappeared(&this, cx));
    })
    .detach();
}

/// Every item removed by Cleanup, newest first, with one-click Put Back for
/// items that went to the Trash, reappearance detection, and worktree `.env` backups.
fn recent_view(
    records: &[cleanup::history::Record],
    reappeared: &HashMap<String, u64>,
    now: i64,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> Div {
    use cleanup::history::RecordKind;
    if records.is_empty() {
        return empty_state(
            "icons/undo-2.svg",
            t::accent(dark),
            l("Nothing removed yet", "Ingenting fjernet ennå").into(),
            l("Folders moved to the Trash are logged here so you can put them back later.", "Mapper som flyttes til papirkurven logges her slik at du kan legge dem tilbake senere.").into(),
            dark,
        );
    }
    let mut list = card(dark).p_0().gap_0();
    for (i, rec) in records.iter().take(100).enumerate() {
        let mut trailing: Vec<AnyElement> = Vec::new();
        if let Some(&now_bytes) = reappeared.get(&rec.id).filter(|_| !rec.restored) {
            let tip = l(
                "This folder reappeared after being cleared; clearing caches that refill quickly only helps briefly.",
                "Denne mappen dukket opp igjen etter å ha blitt fjernet; å tømme bufre som fylles opp raskt hjelper bare kortvarig.",
            );
            trailing.push(crate::controls::tipped(
                tip,
                dark,
                chip(
                    format!("{} · {}", l("Came back", "Kom tilbake"), size(now_bytes)),
                    Some(t::caution(dark)),
                    dark,
                ),
            ));
        }
        if let Some(bk_dir) = rec.backup_dir.clone().filter(|d| d.is_dir() && !rec.backup_files.is_empty()) {
            let count_txt = crate::locale::count(rec.backup_files.len() as u64, "file", "files", "fil", "filer");
            trailing.push(
                chip(format!("{} {count_txt}", l("Backed up", "Sikkerhetskopiert")), Some(t::ok(dark)), dark)
                    .into_any_element(),
            );
            trailing.push(
                button(format!("cleanup-bk-show-{}", rec.id), l("Show backup", "Vis sikkerhetskopi"), false, dark, move |_, _| {
                    crate::storage::reveal(&bk_dir);
                })
                .into_any_element(),
            );
            if let Some(bk_id) = rec.backup_id.clone() {
                let target = this.clone();
                trailing.push(
                    button(format!("cleanup-bk-restore-{}", rec.id), l("Restore files…", "Gjenopprett filer…"), false, dark, move |_, cx| {
                        let answer = cx.prompt_for_paths(PathPromptOptions {
                            files: false,
                            directories: true,
                            multiple: false,
                            prompt: Some(l("Choose destination folder for backed-up files", "Velg målmappe for sikkerhetskopierte filer").into()),
                        });
                        let target = target.clone();
                        let bk_id = bk_id.clone();
                        cx.spawn(async move |cx| {
                            if let Ok(Ok(Some(paths))) = answer.await {
                                if let Some(dest) = paths.into_iter().next() {
                                    let res = smol::unblock(move || cleanup::backup::restore(&bk_id, &dest)).await;
                                    let _ = target.update(cx, |v, cx| {
                                        v.tools.cleanup.message = Some(match res {
                                            Ok(n) => format!(
                                                "{} {}",
                                                l("Restored", "Gjenopprettet"),
                                                crate::locale::count(n as u64, "file", "files", "fil", "filer")
                                            ),
                                            Err(err) => err,
                                        });
                                        cx.notify();
                                    });
                                }
                            }
                        })
                        .detach();
                    })
                    .into_any_element(),
                );
            }
        }
        if rec.bytes > 0 {
            trailing.push(size_cell(Some(rec.bytes), dark));
        }
        if rec.restored {
            trailing.push(chip(l("Put back", "Lagt tilbake"), Some(t::ok(dark)), dark).into_any_element());
        } else if rec.can_put_back() {
            let target = this.clone();
            let id = rec.id.clone();
            trailing.push(
                button(format!("cleanup-putback-{}", rec.id), l("Put Back", "Legg tilbake"), false, dark, move |_, cx| {
                    put_back_record(&target, id.clone(), cx);
                })
                .into_any_element(),
            );
        } else {
            let label = match rec.kind {
                RecordKind::GitWorktree => l("Removed via git · branch kept", "Fjernet med git · grenen beholdt"),
                RecordKind::Tool => l("Cleared by tool", "Ryddet av verktøy"),
                RecordKind::Trashed => l("No longer in Trash", "Ikke lenger i papirkurven"),
            };
            trailing.push(chip(label, None, dark).into_any_element());
        }
        let meta = format!("{} · {}", rec.category, ago(rec.removed_at, now));
        list = list.child(
            div()
                .when(i > 0, |d| d.border_t_1().border_color(t::glass_divider(dark)))
                .child(crate::ui::list_row(
                    format!("cleanup-recent-{}", rec.id),
                    glyph_tile(match rec.kind {
                        RecordKind::Trashed => "icons/undo-2.svg",
                        RecordKind::GitWorktree => "icons/git-compare-arrows.svg",
                        RecordKind::Tool => "icons/terminal.svg",
                    }, dark)
                    .into_any_element(),
                    rec.title.clone(),
                    Some(meta),
                    trailing,
                    false,
                    dark,
                    None,
                )),
        );
    }
    list
}

fn report_card(r: &Report, open: bool, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mut parts = vec![format!("{} {}", l("Freed", "Frigjorde"), size(r.freed_bytes))];
    if r.trashed_bytes > 0 {
        parts.push(format!("{} {}", size(r.trashed_bytes), l("in the Trash", "i papirkurven")));
    }
    let skipped = r.skipped.len() + r.errors.len();
    if skipped > 0 {
        parts.push(crate::locale::count(skipped as u64, "skipped", "skipped", "hoppet over", "hoppet over"));
    }
    let target = this.clone();
    let mut header_actions = div().flex().items_center().gap(t::SPACE_2);
    if !r.trashed_records.is_empty() {
        let recent_target = this.clone();
        header_actions = header_actions.child(button("cleanup-report-recent", l("Recently removed", "Nylig fjernet"), false, dark, move |_, cx| {
            recent_target.update(cx, |v, cx| {
                v.tools.cleanup.sub = SubView::Recent;
                cx.notify();
            });
            refresh_reappeared(&recent_target, cx);
        }));
        if r.trashed_records.len() == 1 {
            let (id, _) = r.trashed_records[0].clone();
            let pb = this.clone();
            header_actions = header_actions.child(button("cleanup-report-putback", l("Put Back", "Legg tilbake"), false, dark, move |_, cx| {
                put_back_record(&pb, id.clone(), cx);
            }));
        }
    }
    if r.trashed_bytes > 0 {
        header_actions = header_actions.child(button("cleanup-report-trash", l("Open Trash", "Åpne papirkurven"), false, dark, move |_, _| {
            open_trash();
        }));
    }
    header_actions = header_actions.child(button("cleanup-report-close", l("Close", "Lukk"), false, dark, move |_, cx| {
        target.update(cx, |v, cx| {
            v.tools.cleanup.report = None;
            cx.notify();
        })
    }));
    let mut c = card(dark).gap(t::SPACE_2).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(sub(parts.join(" · ")).font_weight(FontWeight::MEDIUM))
            .child(header_actions),
    );
    if !r.backups.is_empty() {
        let n_files: u64 = r.backups.iter().map(|b| b.files.len() as u64).sum();
        c = c.child(
            sub(format!(
                "{} {} — {}",
                l("Backed up", "Sikkerhetskopiert"),
                crate::locale::count(n_files, "local file", "local files", "lokal fil", "lokale filer"),
                l("open Recently removed to inspect or restore.", "åpne Nylig fjernet for å se eller gjenopprette.")
            ))
            .text_color(t::ok(dark)),
        );
    }
    if r.trashed_bytes > 0 {
        c = c.child(sub(l("Empty the Trash to free that space too, or use Put Back to restore.", "Tøm papirkurven for å frigjøre den plassen også, eller bruk Legg tilbake for å gjenopprette.")).text_color(t::ink_dim(dark)));
    }
    for (what, why) in r.skipped.iter().chain(&r.errors).take(if open { 60 } else { 5 }) {
        c = c.child(sub(format!("{what} — {why}")).text_color(t::ink_dim(dark)));
    }
    c
}

/// Ask once, then remove every ticked item (FR-12).
pub fn clean_up(this: &Entity<TideGaugeView>, window: &mut Window, cx: &mut App) {
    let st = &this.read(cx).tools.cleanup;
    if st.cleaning.is_some() || st.scanning() {
        return;
    }
    let Some(scan) = st.snapshot() else { return };
    let s = settings();
    let now = cleanup::now();
    let plan: Vec<Candidate> = plan(st, &scan.candidates, s.cleanup_build_idle_days.max(1), now).into_iter().cloned().collect();
    if plan.is_empty() {
        return;
    }
    let total: u64 = plan.iter().filter_map(|c| c.bytes).sum();
    let cats = by_category(&plan.iter().collect::<Vec<_>>());
    let intro = if let Some(gb) = st.target_gb {
        format!(
            "{} {} ({} {gb} GB).",
            l("Target cleanup frees", "Målrettet opprydding frigjør"),
            size(total),
            l("target", "mål")
        )
    } else if total == 0 {
        l("Removes stale git worktree records.", "Fjerner utdaterte git-oppføringer for arbeidstrær.").into()
    } else {
        summary_line(st.level, total, &cats)
    };
    let mut lines: Vec<String> = vec![intro, String::new()];
    lines.extend(cats
        .into_iter()
        .map(|(cat, b)| {
            let n = plan.iter().filter(|c| c.category == cat).count() as u64;
            format!("{} · {} · {}", cat.label(), crate::locale::count(n, "item", "items", "element", "elementer"), size(b))
        }));
    let mut largest: Vec<&Candidate> = plan.iter().collect();
    largest.sort_by_key(|c| std::cmp::Reverse(c.bytes.unwrap_or(0)));
    lines.push(String::new());
    lines.push(l("Largest:", "Største:").into());
    for c in largest.iter().take(3) {
        lines.push(format!("{} · {}", c.title, c.bytes.map(size).unwrap_or_default()));
    }
    lines.push(String::new());
    if plan.iter().any(|c| matches!(c.method, Method::GitWorktree { .. })) {
        lines.push(l("Worktrees are removed with git; their branches stay.", "Arbeidstrær fjernes med git; grenene blir værende.").into());
    }
    if plan.iter().any(|c| matches!(c.method, Method::Trash) || matches!(&c.method, Method::KnownCache(k) if k.kind.method() == crate::caches::Method::Trash)) {
        lines.push(l("Folders go to the Trash.", "Mapper flyttes til papirkurven.").into());
    }
    if plan.iter().any(|c| matches!(c.method, Method::Tool(_)) || matches!(&c.method, Method::KnownCache(k) if k.kind.method() == crate::caches::Method::Tool)) {
        lines.push(l("Homebrew, Go and simulator cleanups can't be undone.", "Opprydding i Homebrew, Go og simulatorer kan ikke angres.").into());
    }
    lines.push(l("Each item is checked again first; anything that changed is skipped.", "Hvert element sjekkes på nytt først; alt som er endret hoppes over.").into());
    let title = format!("{} {}?", l("Clean up", "Rydd opp"), size(total));
    let answer = window.prompt(PromptLevel::Warning, &title, Some(&lines.join("\n")), &[l("Cancel", "Avbryt"), l("Clean up", "Rydd opp")], cx);
    run_plan(this, plan, answer, cx);
}

fn run_plan<E: 'static>(
    this: &Entity<TideGaugeView>,
    plan: Vec<Candidate>,
    answer: impl std::future::Future<Output = Result<usize, E>> + 'static,
    cx: &mut App,
) {
    let this = this.clone();
    cx.spawn(async move |cx| {
        if !matches!(answer.await, Ok(1)) {
            return;
        }
        let progress = Arc::new(cleanup::remove::Progress::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let (d, k) = (progress.clone(), cancel.clone());
        let total = plan.len();
        let total_bytes = plan.iter().filter_map(|c| c.bytes).sum();
        let titles = plan.iter().map(|c| (c.id.clone(), c.title.clone())).collect();
        let mut already_running = false;
        this.update(cx, |v, cx| {
            if v.tools.cleanup.cleaning.is_some() {
                already_running = true;
                return;
            }
            v.tools.cleanup.cleaning = Some(Cleaning { total, total_bytes, titles, progress, cancel });
            v.tools.cleanup.report = None;
            cx.notify();
        });
        if already_running {
            return;
        }
        let poller = this.clone();
        cx.update(|cx| poll(&poller, cx));
        let report = smol::unblock(move || cleanup::remove::run(plan, &k, &d)).await;
        this.update(cx, |v, cx| {
            v.tools.cleanup.cleaning = None;
            v.tools.cleanup.report = Some(report);
            v.tools.cleanup.target_gb = None;
            v.tools.cleanup.overrides.clear();
            v.tools.cleanup.notes.clear();
            cx.notify();
        });
        let rescan = this.clone();
        cx.update(|cx| {
            start_scan(&rescan, cx);
            refresh_reappeared(&rescan, cx);
        });
    })
    .detach();
}

fn shut_down(this: &Entity<TideGaugeView>, c: Candidate, window: &mut Window, cx: &mut App) {
    let title = format!("{} {}?", l("Shut down", "Slå av"), c.title.split(" · ").next().unwrap_or(""));
    let answer = window.prompt(
        PromptLevel::Warning,
        &title,
        Some(l("The simulator stops; its apps and data stay.", "Simulatoren stopper; appene og dataene blir værende.")),
        &[l("Cancel", "Avbryt"), l("Shut down", "Slå av")],
        cx,
    );
    let mut c = c;
    // Shutting down frees memory, not disk; it is never part of a level.
    c.tier = Tier::Safe;
    run_plan(this, vec![c], answer, cx);
}

/// Agent review (FR-18): ask once for consent, then run the agent on the
/// ticked items off the main thread.
fn ask_agent(this: &Entity<TideGaugeView>, kind: AgentKind, window: &mut Window, cx: &mut App) {
    let st = &this.read(cx).tools.cleanup;
    if st.reviewing {
        return;
    }
    let Some(scan) = st.snapshot() else { return };
    let s = settings();
    let now = cleanup::now();
    let cands: Vec<Candidate> = plan(st, &scan.candidates, s.cleanup_build_idle_days.max(1), now).into_iter().cloned().collect();
    if cands.is_empty() {
        this.update(cx, |v, cx| {
            v.tools.cleanup.message = Some(l("Tick something first; the agent reviews ticked items.", "Kryss av noe først; agenten går gjennom avkryssede elementer.").into());
            cx.notify();
        });
        return;
    }
    let consent = if s.cleanup_agent_consent.is_none() {
        let text = format!(
            "{} {}. {}",
            l("Your agent reads the ticked paths, sizes and git states, and the files it opens are sent to", "Agenten leser de avkryssede stiene, størrelsene og git-tilstandene, og filene den åpner sendes til"),
            kind.provider(),
            l("It can only read, and its answer is advice: you still confirm Clean up.", "Den kan bare lese, og svaret er et råd: du bekrefter fortsatt Rydd opp."),
        );
        Some(window.prompt(PromptLevel::Info, &format!("{} {}?", l("Ask", "Spør"), kind.label()), Some(&text), &[l("Cancel", "Avbryt"), l("Continue", "Fortsett")], cx))
    } else {
        None
    };
    let this = this.clone();
    cx.spawn(async move |cx| {
        if let Some(answer) = consent {
            if !matches!(answer.await, Ok(1)) {
                return;
            }
            let _ = crate::settings::mutate(|s| s.cleanup_agent_consent = Some(cleanup::now()));
        }
        this.update(cx, |v, cx| {
            v.tools.cleanup.reviewing = true;
            v.tools.cleanup.message = None;
            cx.notify();
        });
        let result = smol::unblock(move || {
            let refs: Vec<&Candidate> = cands.iter().collect();
            cleanup::agent::review(kind, &refs)
        })
        .await;
        this.update(cx, |v, cx| {
            let st = &mut v.tools.cleanup;
            st.reviewing = false;
            match result {
                Ok(notes) => {
                    for (id, note) in notes {
                        // "keep" unticks; "clean" only adds a mark.
                        if note.keep {
                            st.overrides.insert(id.clone(), false);
                        }
                        st.notes.insert(id, note);
                    }
                    if let Some(scan) = &st.scan {
                        let mut s = scan.lock().unwrap();
                        for c in s.candidates.iter_mut() {
                            c.note = st.notes.get(&c.id).cloned();
                        }
                    }
                }
                Err(e) => st.message = Some(e),
            }
            cx.notify();
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::{ago, level_hint, plan, scan_status, summary_line, ticked, State};
    use crate::cleanup::{self, AgentNote, Candidate, Category, Level, Tier};

    fn cand(id: &str, cat: Category, tier: Tier, bytes: u64, days_idle: i64) -> Candidate {
        let mut c = Candidate::folder(cat, std::path::PathBuf::from(id), id.into(), tier);
        c.bytes = Some(bytes);
        c.last_used = Some(cleanup::now() - days_idle * 86_400);
        c
    }

    #[test]
    fn opening_the_page_scans_only_once() {
        let mut st = State::default();
        assert!(st.needs_scan());
        let mut done = cleanup::ScanState::new();
        done.phase = cleanup::Phase::Done;
        done.finished = Some(std::time::Instant::now() - std::time::Duration::from_secs(3600));
        st.scan = Some(std::sync::Arc::new(std::sync::Mutex::new(done)));
        assert!(!st.needs_scan(), "an hour-old result is kept, not rescanned");
        st.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(st.needs_scan(), "a stopped scan is only partial");
    }

    #[test]
    fn a_running_scan_says_so_and_turns() {
        let a = scan_status(cleanup::Phase::Finding, 83, 0);
        let b = scan_status(cleanup::Phase::Finding, 83, 1);
        assert!(a.contains("83"), "{a}");
        assert_ne!(a, b, "the mark turns between frames");
        assert_ne!(a, scan_status(cleanup::Phase::Measuring, 83, 0));
    }

    #[test]
    fn levels_tick_expected_tiers() {
        let now = cleanup::now();
        let safe = cand("/s", Category::PackageCaches, Tier::Safe, 1, 0);
        let fresh = cand("/r1", Category::BuildOutput, Tier::Rebuild, 1, 10);
        let old = cand("/r2", Category::BuildOutput, Tier::Rebuild, 1, 40);
        let keep = cand("/k", Category::Archives, Tier::Keep, 1, 400);
        let mut st = State { level: Level::Safe, ..Default::default() };
        let picks = |st: &State| [&safe, &fresh, &old, &keep].map(|c| ticked(st, c, 30, now));
        assert_eq!(picks(&st), [true, false, false, false]);
        st.level = Level::Balanced;
        assert_eq!(picks(&st), [true, false, true, false]);
        st.level = Level::Deep;
        assert_eq!(picks(&st), [true, true, true, false]);
    }

    #[test]
    fn manual_tick_wins_and_keep_never_ticks() {
        let now = cleanup::now();
        let fresh = cand("/r1", Category::BuildOutput, Tier::Rebuild, 1, 1);
        let keep = cand("/k", Category::Archives, Tier::Keep, 1, 400);
        let mut st = State::default();
        st.overrides.insert("/r1".into(), true);
        st.overrides.insert("/k".into(), true);
        assert!(ticked(&st, &fresh, 30, now));
        assert!(!ticked(&st, &keep, 30, now), "Keep is never ticked");
        let mut locked = fresh.clone();
        locked.lock = Some("Waits for Xcode".into());
        assert!(!ticked(&st, &locked, 30, now), "a lock wins");
    }

    #[test]
    fn nested_items_count_once() {
        let now = cleanup::now();
        let all = cand("/u/DerivedData", Category::XcodeBuild, Tier::Rebuild, 100, 40);
        let orphan = cand("/u/DerivedData/Gone-abc", Category::XcodeBuild, Tier::Safe, 30, 40);
        let other = cand("/u/.npm/_cacache", Category::PackageCaches, Tier::Safe, 5, 0);
        let st = State::default();
        let both = [all.clone(), orphan.clone(), other.clone()];
        let ids: Vec<&str> = plan(&st, &both, 30, now).iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["/u/DerivedData", "/u/.npm/_cacache"], "the orphan is inside the whole folder");
        let mut st = State::default();
        st.overrides.insert("/u/DerivedData".into(), false);
        let ids: Vec<&str> = plan(&st, &both, 30, now).iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["/u/DerivedData/Gone-abc", "/u/.npm/_cacache"], "only the safe orphan");
    }

    #[test]
    fn agent_keep_unticks_clean_does_not_tick() {
        let now = cleanup::now();
        let safe = cand("/s", Category::PackageCaches, Tier::Safe, 1, 0);
        let fresh = cand("/r1", Category::BuildOutput, Tier::Rebuild, 1, 1);
        let mut st = State::default();
        st.notes.insert("/s".into(), AgentNote { keep: true, reason: "x".into() });
        st.notes.insert("/r1".into(), AgentNote { keep: false, reason: "y".into() });
        assert!(!ticked(&st, &safe, 30, now));
        assert!(!ticked(&st, &fresh, 30, now), "clean does not tick");
    }

    #[test]
    fn each_item_shows_where_it_is_in_a_run() {
        use super::{Cleaning, Stage};
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let progress = Arc::new(cleanup::remove::Progress::default());
        let titles = [("a", "A"), ("b", "B"), ("c", "C")].iter().map(|(i, t)| (i.to_string(), t.to_string())).collect();
        let run = Cleaning { total: 3, total_bytes: 30, titles, progress: progress.clone(), cancel: Arc::new(AtomicBool::new(false)) };
        progress.outcome.lock().unwrap().insert("a".into(), true);
        progress.outcome.lock().unwrap().insert("b".into(), false);
        *progress.current.lock().unwrap() = Some("c".into());
        assert_eq!(run.stage("a"), Some(Stage::Removed));
        assert_eq!(run.stage("b"), Some(Stage::Skipped));
        assert_eq!(run.stage("c"), Some(Stage::Now));
        assert_eq!(run.stage("not-in-run"), None);
        *progress.current.lock().unwrap() = None;
        assert_eq!(run.stage("c"), Some(Stage::Waiting));
    }

    #[test]
    fn level_hint_says_what_it_picks_and_warns_about_resets() {
        let b = level_hint(Level::Balanced, 14, false);
        assert!(b.contains("14"), "{b}");
        assert!(level_hint(Level::Deep, 14, false).contains('7'));
        assert_ne!(level_hint(Level::Safe, 14, false), level_hint(Level::Safe, 14, true), "own ticks get a warning");
    }

    #[test]
    fn summary_and_meta_lines() {
        use crate::locale::{count, text as l};
        let cats = vec![(Category::AgentWorktrees, 40 << 30), (Category::XcodeBuild, 9 << 30), (Category::Logs, 1 << 30), (Category::PackageCaches, 1 << 30)];
        let s = summary_line(Level::Balanced, 51 << 30, &cats);
        let tail = format!("{}, {} {} 2 {}.", Category::AgentWorktrees.label(), Category::XcodeBuild.label(), l("and", "og"), l("more", "til"));
        assert!(s.ends_with(&tail), "{s}");
        assert!(s.contains(&Level::Balanced.label().to_lowercase()), "{s}");
        assert_eq!(summary_line(Level::Safe, 0, &[]), l("Nothing to free at this level.", "Ingenting å frigjøre på dette nivået."));
        let now = 1_000_000_000;
        let ago_s = l("ago", "siden");
        assert_eq!(ago(now - 30, now), l("just now", "nettopp"));
        assert_eq!(ago(now - 3 * 86_400, now), format!("{} {ago_s}", count(3, "day", "days", "dag", "dager")));
        assert_eq!(ago(now - 3600, now), format!("{} {ago_s}", count(1, "hour", "hours", "time", "timer")));
        assert_eq!(ago(now - 59 * 60, now), format!("{} {ago_s}", count(59, "minute", "minutes", "minutt", "minutter")));
    }

    #[test]
    fn lock_process_name_extracts_culprit_in_both_languages() {
        use super::lock_process_name;
        assert_eq!(lock_process_name("In use by node").as_deref(), Some("node"));
        assert_eq!(lock_process_name("I bruk av cargo").as_deref(), Some("cargo"));
        assert_eq!(lock_process_name("Waits for Xcode").as_deref(), Some("Xcode"));
        assert_eq!(lock_process_name("Venter på Gradle").as_deref(), Some("Gradle"));
        assert_eq!(lock_process_name("In use by unknown"), None);
        assert_eq!(lock_process_name("Merged, nothing local"), None);
    }

    #[test]
    fn repo_duplication_tip_triggers_on_three_multi_gb_targets() {
        use super::repo_duplication_tip;
        let mk = |wt: &str, bytes: u64| {
            let mut c = cand(&format!("/{wt}/target"), Category::BuildOutput, Tier::Rebuild, bytes, 1);
            c.facts.push(("worktree_id", wt.into()));
            c.facts.push(("rel_name", "target".into()));
            c
        };
        let a = mk("w1", 300 * 1024 * 1024);
        let b = mk("w2", 300 * 1024 * 1024);
        let c = mk("w3", 300 * 1024 * 1024);
        assert!(repo_duplication_tip(&[&a, &b]).is_none(), "needs at least 3 worktrees");
        let tip = repo_duplication_tip(&[&a, &b, &c]).expect("triggers on 3 duplicated targets");
        assert!(tip.contains("CARGO_TARGET_DIR"), "{tip}");
    }

    #[test]
    fn worktree_filters_match_states_and_builds() {
        use super::WtFilter;
        let mut wt = cand("/wt", Category::AgentWorktrees, Tier::Safe, 100, 5);
        wt.state = Some(cleanup::WorktreeState::Removable);
        assert!(WtFilter::All.matches(&wt, false));
        assert!(WtFilter::Removable.matches(&wt, false));
        assert!(!WtFilter::HasBuilds.matches(&wt, false));
        assert!(WtFilter::HasBuilds.matches(&wt, true));
        assert!(!WtFilter::InUse.matches(&wt, true));
        wt.lock = Some("In use by node".into());
        assert!(WtFilter::InUse.matches(&wt, false));
    }

}
