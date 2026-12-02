//! Persisted settings: menu-bar items, theme, thresholds.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
pub struct MenuItem {
    pub metric: String, // cpu|memory|disk|network|battery|gpu|power
    pub style: String,  // icon|value|graph|both|bars|pie|gauge, see `style_fits`
}

/// How much of the dashboard window lets the desktop show through.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Transparency {
    #[default]
    Off,
    /// Only the sidebar.
    Sidebar,
    /// The window's ground and sidebar; cards stay mostly opaque.
    Window,
    /// Everything, cards included; only text, charts and lines stay solid.
    Everything,
}

/// The colour theme of the dashboard and the menu-bar panel, each in a light
/// and a dark version (Settings → Look → Theme).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Neutral greys, as Tidegauge has always looked.
    #[default]
    Graphite,
    /// Cool blue-slate.
    Ocean,
    /// Warm paper and espresso.
    Sand,
    /// Soft green.
    Forest,
    /// Black and white with strong lines, for the most legible text.
    Contrast,
}

/// Where metric colours come from (Settings → Colors). The transform lives in
/// `theme::Look`; warning and error colours ignore it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    /// One colour per metric.
    #[default]
    Tidegauge,
    /// The Okabe–Ito colours, told apart with any colour vision; good,
    /// warning and critical never rely on red against green.
    Colorblind,
    /// Every metric in the macOS accent colour.
    Macos,
    /// Every metric in one muted blue-gray.
    Calm,
}

/// How often Tidegauge runs a quiet, read-only Cleanup scan reminder.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum CleanupReminder {
    #[default]
    Off,
    Weekly,
    Monthly,
}

impl CleanupReminder {
    pub fn secs(self) -> Option<i64> {
        match self {
            Self::Off => None,
            Self::Weekly => Some(7 * 86_400),
            Self::Monthly => Some(30 * 86_400),
        }
    }
}

/// How sparklines and area charts draw a series (Settings → Charts).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum ChartStyle {
    Line,
    #[default]
    Filled,
    Bars,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub dark: Option<bool>, // None = follow system
    pub colors: ColorMode,
    pub theme: Theme,
    pub charts: ChartStyle,
    pub show_app_icon: bool,
    /// Menu-bar readings in each metric's accent colours, turning orange and
    /// red at warning levels. Off: the menu bar's own ink.
    pub menu_colored: bool,
    /// "By load": menu-bar readings stay in the menu bar's own ink until one
    /// reaches a warning level, then turn orange or red. Used only while
    /// `menu_colored` is off.
    pub menu_by_load: bool,
    pub menu_items: Vec<MenuItem>,
    pub alert_cpu_pct: f64,
    pub alert_mem_pct: f64,
    pub alert_cpu_enabled: bool,
    pub alert_mem_enabled: bool,
    pub alert_disk_enabled: bool,
    pub alert_network_enabled: bool,
    /// Heavy disk activity: read plus write, in MB/s, held for 30 seconds.
    pub alert_disk_mbps: f64,
    /// Heavy network activity: in plus out, in MB/s, held for 30 seconds.
    pub alert_network_mbps: f64,
    /// Alert when one app stays above `alert_app_cpu_pct` (of one core) for
    /// five minutes.
    pub alert_app_enabled: bool,
    pub alert_app_cpu_pct: f64,
    /// Alert when one app holds more than `alert_app_mem_gb` for five minutes.
    pub alert_app_mem_enabled: bool,
    pub alert_app_mem_gb: f64,
    /// Alert when one app's memory has climbed steadily for three hours.
    pub alert_leak_enabled: bool,
    /// Alert when the startup disk has less than 10 GB free.
    pub alert_low_disk_enabled: bool,
    /// Alert when macOS reports a serious or critical thermal state.
    pub alert_thermal_enabled: bool,
    /// Alert when macOS reports warning or critical memory pressure.
    pub alert_pressure_enabled: bool,
    /// Alert when the chip's hottest sensor stays above `alert_temp_c`.
    pub alert_temp_enabled: bool,
    pub alert_temp_c: f64,
    /// Alert when the charge falls to `alert_battery_low_pct` on battery.
    pub alert_battery_low_enabled: bool,
    pub alert_battery_low_pct: f64,
    /// Alert once when the battery reaches full on the adapter.
    pub alert_battery_full_enabled: bool,
    /// Alert when an internal disk reports failing health.
    pub alert_disk_health_enabled: bool,
    /// Alert when the Mac has had no usable network path for ten seconds, and
    /// again when it is back.
    pub alert_offline_enabled: bool,
    /// The Shortcut to run when an alert is sent; `None` runs nothing.
    pub alert_shortcut: Option<String>,
    pub launch_at_login: bool,
    /// Write the headline readings to `live.json` on every sampling pass, for
    /// scripts. Off by default.
    pub live_export_enabled: bool,
    pub dashboard_tabs: Vec<String>,
    pub favorite_metrics: Vec<String>,
    /// The tiles in the menu-bar panel, in order; any of `PANEL_TILES`.
    pub panel_tiles: Vec<String>,
    /// Show the AI plans section in the menu-bar panel. Plans that are not
    /// updating are left out whatever this says.
    pub panel_show_plans: bool,
    /// Show the Busiest apps section in the menu-bar panel.
    pub panel_show_apps: bool,
    /// App CPU as a share of one core (100 % is one full core, like Activity
    /// Monitor) instead of a share of the whole Mac.
    pub app_cpu_per_core: bool,
    pub compact_dashboard: bool,
    /// The app's language: "en", "nb", or `None` to follow macOS.
    pub language: Option<String>,
    /// The keyboard shortcut that opens the menu-bar panel, one of
    /// `shortcut::CHOICES`, or `None` for none.
    pub panel_shortcut: Option<String>,
    /// "Don't ask again" on the Move to Applications prompt.
    pub move_prompt_declined: bool,
    /// The first-run welcome on Overview has been dismissed. A settings file
    /// from before the welcome existed lacks this key and counts as
    /// dismissed: only a first launch, with no file, shows it.
    #[serde(default = "already_welcomed")]
    pub welcomed: bool,
    /// Where the dashboard window is see-through.
    pub transparency: Transparency,
    /// Whether the menu-bar panel is see-through.
    pub panel_transparency: bool,
    /// How see-through, in percent; shared by the window and the panel.
    pub transparency_amount: f64,
    /// Apple Liquid Glass surface language: native `NSGlassEffectView` lensing,
    /// floating inset sidebar rail, specular borders, and frosted popover pockets.
    #[serde(default = "default_liquid_glass")]
    pub liquid_glass: bool,
    /// Extra folders Cleanup searches for repos, beside ~/Dev, ~/Developer,
    /// ~/Projects and ~/code.
    pub cleanup_roots: Vec<std::path::PathBuf>,
    /// Folders Cleanup never scans, lists, moves or deletes (nor any folder
    /// containing one).
    pub cleanup_excluded_paths: Vec<std::path::PathBuf>,
    /// Quiet read-only scan cadence: notifies only when >= 10 GB is ready.
    pub cleanup_reminder: CleanupReminder,
    /// Unix timestamp of the last quiet cleanup reminder scan.
    pub cleanup_reminder_last: Option<i64>,
    /// A worktree touched within this many days is Active, not Removable.
    pub cleanup_active_days: u32,
    /// Build output idle this many days is ticked by a Balanced cleanup.
    pub cleanup_build_idle_days: u32,
    /// Ask GitHub's gh whether a branch was squash-merged.
    pub cleanup_use_gh: bool,
    /// List old installers in Downloads (macOS may ask for access).
    pub cleanup_include_downloads: bool,
    /// The agent CLI that reviews a cleanup ("claude" or "codex"); none = off.
    pub cleanup_agent: Option<String>,
    /// When you accepted that the agent's provider sees the listed paths.
    pub cleanup_agent_consent: Option<i64>,
    /// Clean up Safe, undoable items by itself when free space drops below
    /// `cleanup_auto_limit_gb` (D-14).
    pub cleanup_auto: bool,
    pub cleanup_auto_limit_gb: u32,
    /// When the safe step is not enough, also trash build output of projects
    /// idle 14 days or more, oldest first, until back over the limit (D-19).
    pub cleanup_auto_build: bool,
    /// Remove a worktree by itself once its branch is merged (D-14).
    pub cleanup_after_merge: bool,
    /// Delete a removed worktree's local branch when git agrees it is merged.
    pub cleanup_delete_branches: bool,
    /// Let `tidegauge cleanup worktrees --apply` and the MCP server remove
    /// merged worktrees. Off: they only list.
    pub cleanup_agent_remove: bool,
    /// Let the MCP server's `stop_port` stop dev servers in the calling
    /// agent's own project. Off: agents can only look.
    pub agents_stop_servers: bool,
    /// Saved per-app volume levels (`0.0..1.0`), keyed by app name, restored
    /// automatically when the app starts playing audio again.
    #[serde(default)]
    pub app_volumes: std::collections::BTreeMap<String, f32>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            dark: None,
            colors: ColorMode::default(),
            theme: Theme::default(),
            charts: ChartStyle::default(),
            show_app_icon: true,
            menu_colored: false,
            menu_by_load: false,
            menu_items: Vec::new(),
            alert_cpu_pct: 90.0,
            alert_mem_pct: 92.0,
            alert_cpu_enabled: false,
            alert_mem_enabled: false,
            alert_disk_enabled: false,
            alert_network_enabled: false,
            alert_disk_mbps: DISK_ALERT_DEFAULT,
            alert_network_mbps: NETWORK_ALERT_DEFAULT,
            alert_app_enabled: false,
            alert_app_cpu_pct: APP_CPU_DEFAULT,
            alert_app_mem_enabled: false,
            alert_app_mem_gb: APP_MEMORY_DEFAULT,
            alert_leak_enabled: false,
            alert_low_disk_enabled: false,
            alert_thermal_enabled: false,
            alert_pressure_enabled: false,
            alert_temp_enabled: false,
            alert_temp_c: CHIP_TEMP_DEFAULT,
            alert_battery_low_enabled: false,
            alert_battery_low_pct: BATTERY_LOW_DEFAULT,
            alert_battery_full_enabled: false,
            alert_disk_health_enabled: false,
            alert_offline_enabled: false,
            alert_shortcut: None,
            launch_at_login: false,
            live_export_enabled: false,
            dashboard_tabs: DASHBOARD_TABS.iter().map(|s| (*s).into()).collect(),
            favorite_metrics: DEFAULT_FAVORITES.iter().map(|s| (*s).into()).collect(),
            panel_tiles: DEFAULT_PANEL_TILES.iter().map(|s| (*s).into()).collect(),
            panel_show_plans: true,
            panel_show_apps: true,
            app_cpu_per_core: false,
            compact_dashboard: false,
            language: None,
            panel_shortcut: None,
            move_prompt_declined: false,
            welcomed: false,
            transparency: Transparency::Off,
            panel_transparency: false,
            transparency_amount: TRANSPARENCY_DEFAULT,
            liquid_glass: true,
            cleanup_roots: Vec::new(),
            cleanup_excluded_paths: Vec::new(),
            cleanup_reminder: CleanupReminder::Off,
            cleanup_reminder_last: None,
            cleanup_active_days: 2,
            cleanup_build_idle_days: 30,
            cleanup_use_gh: false,
            cleanup_include_downloads: false,
            cleanup_agent: None,
            cleanup_agent_consent: None,
            cleanup_auto: false,
            cleanup_auto_limit_gb: 20,
            cleanup_auto_build: false,
            cleanup_after_merge: false,
            cleanup_delete_branches: false,
            cleanup_agent_remove: false,
            agents_stop_servers: false,
            app_volumes: std::collections::BTreeMap::new(),
        }
    }
}

/// What a settings file without the `welcomed` key means: an existing user.
fn already_welcomed() -> bool {
    true
}

fn default_liquid_glass() -> bool {
    true
}

fn path() -> PathBuf {
    static PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let d = directories::ProjectDirs::from("no", "ogard", "tidegauge")
            .map(|p| p.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("/tmp/tidegauge"));
        let _ = std::fs::create_dir_all(&d);
        d.join("settings.json")
    })
    .clone()
}

/// The file's identity when it was last read: unchanged identity means the
/// parsed settings can be reused. Drawing the window asks for settings many
/// times a frame, so this saves a read and a parse each time.
type Stamp = (Option<std::time::SystemTime>, u64);

/// How long a read is trusted without even looking at the file again. A frame
/// asks many times within a millisecond; a change made by another process is
/// picked up within this long.
const TRUST: std::time::Duration = std::time::Duration::from_millis(250);

#[derive(Default)]
struct Cache {
    entry: Option<(Stamp, std::time::Instant, Settings)>,
}

static CACHE: std::sync::Mutex<Cache> = std::sync::Mutex::new(Cache { entry: None });

fn stamp(path: &std::path::Path) -> Option<Stamp> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok(), metadata.len()))
}

/// The settings in `path`. Only a missing file gives the first-run defaults;
/// a file that exists but cannot be read or parsed belongs to an existing
/// user, so it falls back to defaults that do not show the welcome.
fn read_file(path: &std::path::Path) -> Settings {
    let fallback = || Settings { welcomed: true, ..Settings::default() };
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| fallback()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(_) => fallback(),
    }
}

impl Cache {
    /// The settings in `path`. With `trust_recent` a read from the last
    /// moments is returned without looking at the file; otherwise the file's
    /// identity is checked and the file is parsed again only if it changed.
    fn load(&mut self, path: &std::path::Path, trust_recent: bool) -> Settings {
        if let Some((_, at, settings)) = &self.entry {
            if trust_recent && at.elapsed() < TRUST {
                return settings.clone();
            }
        }
        let current = stamp(path);
        if let (Some(current), Some((cached, at, settings))) = (current, self.entry.as_mut()) {
            if *cached == current {
                *at = std::time::Instant::now();
                return settings.clone();
            }
        }
        let mut settings = read_file(path);
        settings.normalize();
        self.entry = current.map(|current| (current, std::time::Instant::now(), settings.clone()));
        settings
    }
}

impl Settings {
    /// The saved settings, reused for a quarter of a second at a time.
    pub fn load() -> Self {
        CACHE.lock().unwrap().load(&path(), true)
    }
    /// The saved settings as the file holds them now, for a read that is
    /// followed by a write.
    fn load_fresh() -> Self {
        CACHE.lock().unwrap().load(&path(), false)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let result = self.write_to(&path());
        // Read the saved file afresh next time, whatever its timestamp says.
        CACHE.lock().unwrap().entry = None;
        // The menu-bar item may show something else now.
        crate::app::PUMP.notify();
        result
    }

    pub fn normalize(&mut self) {
        self.alert_cpu_pct = valid_threshold(self.alert_cpu_pct, 90.);
        self.alert_mem_pct = valid_threshold(self.alert_mem_pct, 92.);
        self.alert_disk_mbps = valid_disk_mbps(self.alert_disk_mbps);
        self.alert_network_mbps = valid_network_mbps(self.alert_network_mbps);
        self.alert_app_cpu_pct = valid_app_threshold(self.alert_app_cpu_pct);
        self.alert_app_mem_gb = valid_app_memory_gb(self.alert_app_mem_gb);
        self.alert_temp_c = valid_chip_temp(self.alert_temp_c);
        self.alert_battery_low_pct = valid_battery_low(self.alert_battery_low_pct);
        self.transparency_amount = valid_transparency_amount(self.transparency_amount);
        normalize_choices(&mut self.dashboard_tabs, &DASHBOARD_TABS);
        normalize_choices(&mut self.favorite_metrics, &FAVORITE_METRICS);
        normalize_choices(&mut self.panel_tiles, &PANEL_TILES);
        self.app_volumes.retain(|name, vol| !name.trim().is_empty() && vol.is_finite() && *vol >= 0.0 && *vol < 0.999);
    }

    /// Persist or clear a saved per-app volume for `app_name`.
    pub fn set_app_volume(&mut self, app_name: &str, volume: f32) {
        let key = app_name.trim();
        if key.is_empty() || !volume.is_finite() {
            return;
        }
        let v = volume.clamp(0.0, 1.0);
        if v >= 0.999 {
            self.app_volumes.remove(key);
        } else {
            self.app_volumes.insert(key.to_string(), v);
        }
    }

    /// Where the dashboard is see-through, given whether macOS has "Reduce
    /// transparency" on, which always wins.
    pub fn window_transparency(&self, reduce_transparency: bool) -> Transparency {
        if reduce_transparency {
            Transparency::Off
        } else {
            self.transparency
        }
    }

    /// Whether the menu-bar panel is see-through, under the same rule.
    pub fn panel_is_transparent(&self, reduce_transparency: bool) -> bool {
        self.panel_transparency && !reduce_transparency
    }

    /// Whether Liquid Glass surfaces (specular rims, floating sidebar rail,
    /// native `NSGlassEffectView` lensing) are active, giving way to macOS's
    /// "Reduce transparency" accessibility preference.
    pub fn liquid_glass_active(&self, reduce_transparency: bool) -> bool {
        self.liquid_glass && !reduce_transparency
    }

    /// Whether Overview shows the first-run welcome.
    pub fn show_welcome(&self) -> bool {
        !self.welcomed
    }

    pub fn reset_dashboard(&mut self) {
        self.dashboard_tabs = DASHBOARD_TABS.iter().map(|s| (*s).into()).collect();
        self.favorite_metrics = DEFAULT_FAVORITES.iter().map(|s| (*s).into()).collect();
        self.compact_dashboard = false;
    }

    fn write_to(&self, destination: &std::path::Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        let temporary = destination.with_extension("json.tmp");
        std::fs::write(&temporary, bytes)?;
        std::fs::rename(temporary, destination)
    }

    pub fn set_menu_style(&mut self, metric: &str, style: Option<&str>) {
        if !MENU_METRICS.iter().any(|(key, _)| *key == metric) {
            return;
        }
        if style.is_some_and(|style| !style_fits(metric, style)) {
            return;
        }
        self.menu_items.retain(|item| item.metric != metric);
        if let Some(style) = style {
            self.menu_items.push(MenuItem {
                metric: metric.into(),
                style: style.into(),
            });
        }
        self.menu_items
            .sort_by_key(|item| MENU_METRICS.iter().position(|(key, _)| *key == item.metric));
    }
}

pub const DASHBOARD_TABS: [&str; 10] = [
    "cpu",
    "memory",
    "disk",
    "network",
    "gpu",
    "battery",
    "sound",
    "bluetooth",
    "projects",
    "history",
];
/// Every card Overview can show, in its order.
pub const FAVORITE_METRICS: [&str; 9] = ["cpu", "memory", "gpu", "disk", "network", "battery", "temperature", "fans", "power"];
/// The cards a new or reset Overview shows.
pub const DEFAULT_FAVORITES: [&str; 6] = ["cpu", "memory", "gpu", "disk", "network", "battery"];
/// Every tile the menu-bar panel can show, in its order.
pub const PANEL_TILES: [&str; 9] = ["cpu", "memory", "network", "disk", "gpu", "battery", "temperature", "fans", "power"];
pub const DEFAULT_PANEL_TILES: [&str; 4] = ["cpu", "memory", "network", "disk"];

pub fn valid_threshold(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(1., 100.)
    } else {
        fallback
    }
}

pub const APP_CPU_DEFAULT: f64 = 80.;
pub const APP_CPU_RANGE: (f64, f64) = (20., 400.);

/// An app's CPU can pass 100 % across cores, so its threshold runs to 400 %.
pub fn valid_app_threshold(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(APP_CPU_RANGE.0, APP_CPU_RANGE.1)
    } else {
        APP_CPU_DEFAULT
    }
}

pub const CHIP_TEMP_DEFAULT: f64 = 95.;
pub const CHIP_TEMP_RANGE: (f64, f64) = (70., 105.);

pub fn valid_chip_temp(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(CHIP_TEMP_RANGE.0, CHIP_TEMP_RANGE.1)
    } else {
        CHIP_TEMP_DEFAULT
    }
}

pub const BATTERY_LOW_DEFAULT: f64 = 20.;
pub const BATTERY_LOW_RANGE: (f64, f64) = (5., 50.);

pub fn valid_battery_low(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(BATTERY_LOW_RANGE.0, BATTERY_LOW_RANGE.1)
    } else {
        BATTERY_LOW_DEFAULT
    }
}

pub const TRANSPARENCY_DEFAULT: f64 = 40.;
pub const TRANSPARENCY_RANGE: (f64, f64) = (0., 100.);

pub fn valid_transparency_amount(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(TRANSPARENCY_RANGE.0, TRANSPARENCY_RANGE.1)
    } else {
        TRANSPARENCY_DEFAULT
    }
}

pub const DISK_ALERT_DEFAULT: f64 = 400.;
pub const DISK_ALERT_RANGE: (f64, f64) = (50., 2000.);

pub fn valid_disk_mbps(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(DISK_ALERT_RANGE.0, DISK_ALERT_RANGE.1)
    } else {
        DISK_ALERT_DEFAULT
    }
}

pub const NETWORK_ALERT_DEFAULT: f64 = 80.;
pub const NETWORK_ALERT_RANGE: (f64, f64) = (1., 500.);

pub fn valid_network_mbps(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(NETWORK_ALERT_RANGE.0, NETWORK_ALERT_RANGE.1)
    } else {
        NETWORK_ALERT_DEFAULT
    }
}

pub const APP_MEMORY_DEFAULT: f64 = 4.;
pub const APP_MEMORY_RANGE: (f64, f64) = (1., 64.);

pub fn valid_app_memory_gb(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(APP_MEMORY_RANGE.0, APP_MEMORY_RANGE.1)
    } else {
        APP_MEMORY_DEFAULT
    }
}

fn normalize_choices(choices: &mut Vec<String>, supported: &[&str]) {
    let mut seen = std::collections::HashSet::new();
    choices.retain(|s| supported.contains(&s.as_str()) && seen.insert(s.clone()));
}

/// The favorite or panel-tile choices to offer: a Mac macOS says has no
/// battery is not offered a battery card.
pub fn offered_choices(all: &'static [&'static str], battery_absent: bool) -> Vec<&'static &'static str> {
    all.iter().filter(|key| !(battery_absent && **key == "battery")).collect()
}

/// The panel tiles to draw: on a Mac with no battery the battery tile gives
/// way to Power, so a saved choice never leaves the panel empty.
pub fn panel_tiles_shown(saved: &[String], battery_absent: bool) -> Vec<String> {
    let mut shown: Vec<String> = Vec::new();
    for tile in saved {
        let tile = if battery_absent && tile == "battery" { "power" } else { tile.as_str() };
        if !shown.iter().any(|t| t == tile) {
            shown.push(tile.to_string());
        }
    }
    shown
}

/// How many of the saved tiles are on offer, which is what "keep at least
/// one" counts.
pub fn offered_tile_count(saved: &[String], battery_absent: bool) -> usize {
    saved.iter().filter(|t| !(battery_absent && *t == "battery")).count()
}

pub const MENU_METRICS: [(&str, &str); 7] = [
    ("cpu", "CPU"),
    ("memory", "Memory"),
    ("gpu", "GPU"),
    ("disk", "Disk"),
    ("network", "Network"),
    ("battery", "Battery"),
    ("power", "Power"),
];
pub const MENU_STYLES: [(&str, &str); 8] = [
    ("icon", "Icon"),
    ("value", "Value"),
    ("free", "Free space"),
    ("graph", "Graph"),
    ("both", "Value + graph"),
    ("bars", "Bars"),
    ("pie", "Ring"),
    ("gauge", "Gauge"),
];

/// Whether a style suits a metric: bars show each CPU core, free shows free
/// disk space, a ring shows one percentage (CPU, memory, free disk space,
/// battery) and the gauge is a battery.
pub fn style_fits(metric: &str, style: &str) -> bool {
    match style {
        "icon" | "value" | "graph" | "both" => true,
        "free" => metric == "disk",
        "bars" => metric == "cpu",
        "pie" => matches!(metric, "cpu" | "memory" | "disk" | "battery"),
        "gauge" => metric == "battery",
        _ => false,
    }
}

/// A ready-made set of menu-bar readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPreset {
    IconOnly,
    CpuMemory,
    Full,
}

impl MenuPreset {
    pub const ALL: [MenuPreset; 3] = [MenuPreset::IconOnly, MenuPreset::CpuMemory, MenuPreset::Full];

    pub fn label(self) -> &'static str {
        use crate::locale::text as l;
        match self {
            MenuPreset::IconOnly => l("Icon only", "Bare ikon"),
            MenuPreset::CpuMemory => l("CPU + Memory", "CPU + minne"),
            MenuPreset::Full => l("Full", "Alle"),
        }
    }

    /// The readings as (metric, style), in menu order. Battery is left out
    /// on a Mac that has none.
    fn readings(self, has_battery: bool) -> Vec<(&'static str, &'static str)> {
        match self {
            MenuPreset::IconOnly => Vec::new(),
            MenuPreset::CpuMemory => vec![("cpu", "value"), ("memory", "value")],
            MenuPreset::Full => {
                let mut items = vec![("cpu", "value"), ("memory", "value"), ("gpu", "value"), ("network", "value")];
                if has_battery {
                    items.push(("battery", "value"));
                }
                items
            }
        }
    }
}

impl Settings {
    /// Replace the menu-bar readings with a preset's. Icon only also brings
    /// the icon back, so the bar is never empty.
    pub fn apply_menu_preset(&mut self, preset: MenuPreset, has_battery: bool) {
        self.menu_items = preset
            .readings(has_battery)
            .into_iter()
            .map(|(metric, style)| MenuItem { metric: metric.into(), style: style.into() })
            .collect();
        if preset == MenuPreset::IconOnly {
            self.show_app_icon = true;
        }
    }

    /// The preset the current readings amount to, if any.
    pub fn menu_preset(&self, has_battery: bool) -> Option<MenuPreset> {
        MenuPreset::ALL.into_iter().find(|&preset| {
            let wanted = preset.readings(has_battery);
            self.menu_items.len() == wanted.len()
                && wanted
                    .iter()
                    .all(|(metric, style)| self.menu_items.iter().any(|i| i.metric == *metric && i.style == *style))
                && (preset != MenuPreset::IconOnly || self.show_app_icon)
        })
    }
}

pub fn localized_metric_label(metric: &str) -> Option<&'static str> {
    use crate::locale::text as l;
    Some(match metric {
        "cpu" => l("CPU", "CPU"),
        "memory" => l("Memory", "Minne"),
        "gpu" => l("GPU", "GPU"),
        "disk" => l("Disk", "Disk"),
        "network" => l("Network", "Nettverk"),
        "battery" => l("Battery", "Batteri"),
        "power" => l("Power", "Effekt"),
        _ => return None,
    })
}

pub fn localized_style_label(style: &str) -> Option<&'static str> {
    use crate::locale::text as l;
    Some(match style {
        "icon" => l("Icon", "Ikon"),
        "value" => l("Value", "Verdi"),
        "free" => l("Free space", "Ledig plass"),
        "graph" => l("Graph", "Graf"),
        "both" => l("Value + graph", "Verdi + graf"),
        "bars" => l("Bars", "Søyler"),
        "pie" => l("Ring", "Ring"),
        "gauge" => l("Gauge", "Måler"),
        _ => return None,
    })
}

/// Read the latest file before changing one setting, preserving other preferences.
pub fn mutate(f: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
    let mut settings = Settings::load_fresh();
    f(&mut settings);
    settings.normalize();
    settings.save()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_tile_never_empties_the_panel_without_a_battery() {
        let tiles = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(panel_tiles_shown(&tiles(&["battery"]), true), tiles(&["power"]));
        assert_eq!(panel_tiles_shown(&tiles(&["battery", "cpu"]), true), tiles(&["power", "cpu"]));
        assert_eq!(panel_tiles_shown(&tiles(&["battery", "power"]), true), tiles(&["power"]));
        assert_eq!(panel_tiles_shown(&tiles(&["battery"]), false), tiles(&["battery"]));
    }

    #[test]
    fn the_last_tile_check_counts_only_offered_tiles() {
        let tiles = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(offered_tile_count(&tiles(&["battery", "cpu"]), true), 1);
        assert_eq!(offered_tile_count(&tiles(&["battery", "cpu"]), false), 2);
    }

    #[test]
    fn no_battery_choice_is_offered_without_a_battery() {
        assert!(offered_choices(&FAVORITE_METRICS, false).iter().any(|k| **k == "battery"));
        let without = offered_choices(&PANEL_TILES, true);
        assert!(!without.iter().any(|k| **k == "battery") && without.iter().any(|k| **k == "power"));
        assert_eq!(without.len(), PANEL_TILES.len() - 1);
    }

    #[test]
    fn presets_apply_and_are_detected() {
        let mut s = Settings::default();
        assert_eq!(s.menu_preset(true), Some(MenuPreset::IconOnly), "a new install is icon only");
        s.apply_menu_preset(MenuPreset::CpuMemory, true);
        assert_eq!(s.menu_preset(true), Some(MenuPreset::CpuMemory));
        s.apply_menu_preset(MenuPreset::Full, true);
        let metrics: Vec<_> = s.menu_items.iter().map(|i| i.metric.as_str()).collect();
        assert_eq!(metrics, ["cpu", "memory", "gpu", "network", "battery"]);
        assert!(s.menu_items.iter().all(|i| style_fits(&i.metric, &i.style)));
        assert_eq!(s.menu_preset(true), Some(MenuPreset::Full));
        s.apply_menu_preset(MenuPreset::IconOnly, true);
        assert!(s.menu_items.is_empty() && s.show_app_icon);
    }

    #[test]
    fn full_preset_skips_battery_on_a_mac_without_one() {
        let mut s = Settings::default();
        s.apply_menu_preset(MenuPreset::Full, false);
        assert!(!s.menu_items.iter().any(|i| i.metric == "battery"));
        assert_eq!(s.menu_preset(false), Some(MenuPreset::Full));
    }

    #[test]
    fn a_changed_reading_matches_no_preset() {
        let mut s = Settings::default();
        s.apply_menu_preset(MenuPreset::CpuMemory, true);
        s.set_menu_style("cpu", Some("graph"));
        assert_eq!(s.menu_preset(true), None);
        s.set_menu_style("cpu", Some("value"));
        s.set_menu_style("disk", Some("value"));
        assert_eq!(s.menu_preset(true), None);
        let mut hidden = Settings { show_app_icon: false, ..Settings::default() };
        assert_eq!(hidden.menu_preset(true), None, "no readings and no icon is not icon only");
        hidden.apply_menu_preset(MenuPreset::IconOnly, true);
        assert_eq!(hidden.menu_preset(true), Some(MenuPreset::IconOnly));
    }

    #[test]
    fn io_alert_thresholds_default_clamp_and_load_from_old_files() {
        let old: Settings = serde_json::from_str(r#"{"alert_disk_enabled":true}"#).unwrap();
        assert_eq!((old.alert_disk_mbps, old.alert_network_mbps), (400., 80.));
        assert_eq!(valid_disk_mbps(10.), 50.);
        assert_eq!(valid_disk_mbps(9000.), 2000.);
        assert_eq!(valid_disk_mbps(f64::NAN), 400.);
        assert_eq!(valid_network_mbps(0.), 1.);
        assert_eq!(valid_network_mbps(900.), 500.);
        assert_eq!(valid_network_mbps(f64::INFINITY), 80.);
        let mut wild: Settings = serde_json::from_str(r#"{"alert_disk_mbps":-5,"alert_network_mbps":1e9}"#).unwrap();
        wild.normalize();
        assert_eq!((wild.alert_disk_mbps, wild.alert_network_mbps), (50., 500.));
    }

    #[test]
    fn only_a_missing_file_is_a_first_run() {
        let dir = std::env::temp_dir().join(format!("tidegauge-welcome-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        let _ = std::fs::remove_file(&file);
        assert!(read_file(&file).show_welcome(), "no file is a first run");
        std::fs::write(&file, b"{ not json").unwrap();
        assert!(!read_file(&file).show_welcome(), "a malformed file is an existing user");
        std::fs::remove_file(&file).unwrap();
        // Unreadable: a directory where the file should be.
        std::fs::create_dir(&file).unwrap();
        assert!(!read_file(&file).show_welcome(), "an unreadable file is an existing user");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_first_launch_without_a_settings_file_is_welcomed() {
        // No file: the defaults, which have not welcomed anyone.
        assert!(Settings::default().show_welcome());
        // A file from before the welcome existed: an existing user.
        let existing: Settings = serde_json::from_str(r#"{"dark":true}"#).unwrap();
        assert!(!existing.show_welcome());
        let empty: Settings = serde_json::from_str("{}").unwrap();
        assert!(!empty.show_welcome());
        // A first run that saved something before dismissing still sees it,
        // and dismissing is remembered.
        let mut saved: Settings = serde_json::from_str(&serde_json::to_string(&Settings::default()).unwrap()).unwrap();
        assert!(saved.show_welcome());
        saved.welcomed = true;
        let again: Settings = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert!(!again.show_welcome());
    }

    #[test]
    fn roadmap_settings_migrate_normalize_and_reset_independently() {
        let mut settings: Settings = serde_json::from_str(
            r#"{"dark":true,"alert_cpu_pct":73,"menu_items":[{"metric":"cpu","style":"value"}]}"#,
        )
        .unwrap();
        assert!(!settings.alert_cpu_enabled);
        assert!(!settings.alert_battery_low_enabled, "older files get the new alerts off");
        assert!(!settings.alert_battery_full_enabled);
        assert!(!settings.alert_disk_health_enabled);
        assert!(settings.alert_shortcut.is_none(), "no Shortcut runs unless one is picked");
        assert_eq!(settings.alert_battery_low_pct, 20.);
        assert_eq!(settings.dashboard_tabs.len(), 10);
        settings.dashboard_tabs = vec![
            "history".into(),
            "cpu".into(),
            "history".into(),
            "invalid".into(),
        ];
        settings.favorite_metrics.clear();
        settings.alert_mem_pct = f64::NAN;
        settings.normalize();
        assert_eq!(settings.dashboard_tabs, ["history", "cpu"]);
        assert!(settings.favorite_metrics.is_empty());
        assert_eq!(settings.alert_mem_pct, 92.);
        let loaded: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(loaded.dashboard_tabs, settings.dashboard_tabs);
        settings.favorite_metrics = vec!["fans".into(), "nonsense".into(), "temperature".into()];
        settings.panel_tiles = vec!["power".into(), "power".into(), "gpu".into()];
        settings.normalize();
        assert_eq!(settings.favorite_metrics, ["fans", "temperature"], "new cards are kept, in the order chosen");
        assert_eq!(settings.panel_tiles, ["power", "gpu"], "one of each, in the order chosen");
        settings.reset_dashboard();
        assert_eq!(settings.favorite_metrics.len(), 6);
        assert_eq!(settings.dark, Some(true));
        assert_eq!(settings.alert_cpu_pct, 73.);
        assert_eq!(settings.menu_items[0].style, "value");
    }

    #[test]
    fn old_settings_files_get_the_panel_section_and_app_cpu_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"panel_tiles":["cpu"],"dark":false}"#).unwrap();
        assert!(settings.panel_show_plans);
        assert!(settings.panel_show_apps);
        assert!(!settings.app_cpu_per_core, "a share of the whole Mac unless chosen otherwise");
        assert_eq!(settings.panel_tiles, ["cpu"]);
        let off: Settings = serde_json::from_str(r#"{"panel_show_plans":false,"app_cpu_per_core":true}"#).unwrap();
        assert!(!off.panel_show_plans && off.panel_show_apps && off.app_cpu_per_core);
    }

    #[test]
    fn appearance_round_trip_preserves_menu_items_and_login_preference() {
        for dark in [None, Some(false), Some(true)] {
            let mut settings = Settings {
                dark,
                launch_at_login: true,
                ..Settings::default()
            };
            settings.set_menu_style("cpu", Some("both"));
            let loaded: Settings =
                serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
            assert_eq!(loaded.dark, dark);
            assert!(loaded.launch_at_login);
            assert_eq!(loaded.menu_items.len(), 1);
            assert_eq!(loaded.menu_items[0].metric, "cpu");
            assert_eq!(loaded.menu_items[0].style, "both");
        }
    }

    #[test]
    fn transparency_defaults_off_for_old_files_and_round_trips() {
        let old: Settings = serde_json::from_str(r#"{"dark":true}"#).unwrap();
        assert_eq!(old.transparency, Transparency::Off);
        assert!(!old.panel_transparency);
        assert_eq!(old.transparency_amount, TRANSPARENCY_DEFAULT);
        let saved: Settings = serde_json::from_str(
            r#"{"transparency":"window","panel_transparency":true,"transparency_amount":70}"#,
        )
        .unwrap();
        assert_eq!(saved.transparency, Transparency::Window);
        assert!(saved.panel_transparency);
        assert_eq!(saved.transparency_amount, 70.);
        let sidebar: Settings = serde_json::from_str(r#"{"transparency":"sidebar"}"#).unwrap();
        assert_eq!(sidebar.transparency, Transparency::Sidebar);
        let again: Settings = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        assert_eq!(again.transparency, Transparency::Window);
    }

    #[test]
    fn transparency_amount_is_clamped_and_reduce_transparency_turns_it_off() {
        let mut settings = Settings {
            transparency_amount: 250.,
            ..Settings::default()
        };
        settings.normalize();
        assert_eq!(settings.transparency_amount, 100.);
        settings.transparency_amount = f64::NAN;
        settings.normalize();
        assert_eq!(settings.transparency_amount, TRANSPARENCY_DEFAULT);
        let on = Settings {
            transparency: Transparency::Window,
            panel_transparency: true,
            ..Settings::default()
        };
        assert_eq!(on.window_transparency(false), Transparency::Window);
        assert!(on.panel_is_transparent(false));
        assert_eq!(on.window_transparency(true), Transparency::Off);
        assert!(!on.panel_is_transparent(true));
        assert!(on.liquid_glass_active(false));
        assert!(!on.liquid_glass_active(true));
        let flat = Settings {
            liquid_glass: false,
            ..Settings::default()
        };
        assert!(!flat.liquid_glass_active(false));
    }

    #[test]
    fn old_settings_files_keep_todays_colors_and_charts() {
        let settings: Settings =
            serde_json::from_str(r#"{"dark":false,"alert_cpu_pct":73}"#).unwrap();
        assert_eq!(settings.colors, ColorMode::Tidegauge);
        assert_eq!(settings.charts, ChartStyle::Filled);
        let defaults = Settings::default();
        assert_eq!(
            (defaults.colors, defaults.charts),
            (ColorMode::Tidegauge, ChartStyle::Filled)
        );
    }

    #[test]
    fn colors_and_charts_round_trip_by_name() {
        let settings: Settings =
            serde_json::from_str(r#"{"colors":"macos","charts":"bars"}"#).unwrap();
        assert_eq!(
            (settings.colors, settings.charts),
            (ColorMode::Macos, ChartStyle::Bars)
        );
        let json = serde_json::to_string(&Settings {
            colors: ColorMode::Calm,
            charts: ChartStyle::Line,
            ..Settings::default()
        })
        .unwrap();
        assert!(json.contains(r#""colors":"calm""#) && json.contains(r#""charts":"line""#));
        let loaded: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(
            (loaded.colors, loaded.charts),
            (ColorMode::Calm, ChartStyle::Line)
        );
    }

    #[test]
    fn default_menu_bar_is_icon_only() {
        let settings = Settings::default();
        assert!(settings.show_app_icon);
        assert!(settings.menu_items.is_empty());
    }

    #[test]
    fn old_settings_keep_defaults_and_metric_changes_do_not_duplicate_items() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"menu_items":[{"metric":"cpu","style":"value"}]}"#).unwrap();
        assert!(settings.show_app_icon);
        settings.set_menu_style("cpu", Some("icon"));
        settings.set_menu_style("cpu", Some("both"));
        assert_eq!(settings.menu_items.len(), 1);
        assert_eq!(settings.menu_items[0].style, "both");
        settings.set_menu_style("cpu", Some("invalid"));
        assert_eq!(settings.menu_items[0].style, "both");
        settings.set_menu_style("cpu", None);
        assert!(settings.menu_items.is_empty());
    }

    #[test]
    fn new_styles_fit_only_the_metrics_they_suit() {
        for (metric, _) in MENU_METRICS {
            for style in ["icon", "value", "graph", "both"] {
                assert!(style_fits(metric, style));
            }
        }
        assert!(style_fits("cpu", "bars") && !style_fits("memory", "bars"));
        for metric in ["cpu", "memory", "disk", "battery"] {
            assert!(style_fits(metric, "pie"));
        }
        assert!(!style_fits("network", "pie") && !style_fits("gpu", "pie") && !style_fits("power", "pie"));
        assert!(style_fits("battery", "gauge") && !style_fits("cpu", "gauge"));
        assert!(!style_fits("cpu", "sparkles"));
        let mut settings = Settings::default();
        settings.set_menu_style("memory", Some("bars"));
        assert!(settings.menu_items.is_empty(), "a style that doesn't fit is refused");
        settings.set_menu_style("cpu", Some("bars"));
        settings.set_menu_style("battery", Some("gauge"));
        assert_eq!(settings.menu_items.len(), 2);
        for (style, _) in MENU_STYLES {
            assert!(localized_style_label(style).is_some(), "{style}");
        }
    }

    #[test]
    fn old_settings_files_load_uncolored_and_new_ones_round_trip() {
        let old: Settings =
            serde_json::from_str(r#"{"menu_items":[{"metric":"cpu","style":"graph"}]}"#).unwrap();
        assert!(!old.menu_colored, "monochrome stays the default");
        assert!(!old.menu_by_load);
        assert_eq!(old.menu_items[0].style, "graph");
        let new = Settings { menu_colored: true, menu_by_load: true, colors: ColorMode::Colorblind, ..Settings::default() };
        let loaded: Settings = serde_json::from_slice(&serde_json::to_vec(&new).unwrap()).unwrap();
        assert!(loaded.menu_colored);
        assert!(loaded.menu_by_load);
        assert_eq!(old.theme, Theme::Graphite, "old files keep the original look");
        let themed = Settings { theme: Theme::Sand, transparency: Transparency::Everything, ..Settings::default() };
        let back: Settings = serde_json::from_slice(&serde_json::to_vec(&themed).unwrap()).unwrap();
        assert_eq!((back.theme, back.transparency), (Theme::Sand, Transparency::Everything));
        assert_eq!(loaded.colors, ColorMode::Colorblind);
        // A style a later version wrote still loads; the menu bar draws it as a value.
        let future: Settings =
            serde_json::from_str(r#"{"menu_items":[{"metric":"cpu","style":"hologram"}]}"#).unwrap();
        assert_eq!(future.menu_items[0].style, "hologram");
    }

    #[test]
    fn settings_round_trip_preserves_other_preferences() {
        let destination = std::env::temp_dir().join(format!(
            "tidegauge-settings-test-{}.json",
            std::process::id()
        ));
        let mut settings = Settings {
            alert_cpu_pct: 73.,
            ..Settings::default()
        };
        settings.set_menu_style("gpu", Some("graph"));
        settings.write_to(&destination).unwrap();
        let loaded: Settings =
            serde_json::from_slice(&std::fs::read(&destination).unwrap()).unwrap();
        assert_eq!(loaded.alert_cpu_pct, 73.);
        assert!(loaded
            .menu_items
            .iter()
            .any(|item| item.metric == "gpu" && item.style == "graph"));
        assert!(!destination.with_extension("json.tmp").exists());
        std::fs::remove_file(destination).unwrap();
    }

    #[test]
    fn cached_settings_follow_saves_and_changes_by_other_processes() {
        let path = std::env::temp_dir().join(format!("tidegauge-settings-cache-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut cache = Cache::default();
        assert_eq!(cache.load(&path, true).alert_cpu_pct, 90., "no file: defaults");
        Settings { alert_cpu_pct: 70., ..Settings::default() }.write_to(&path).unwrap();
        // A missing file was not cached, so the new one is read at once.
        assert_eq!(cache.load(&path, true).alert_cpu_pct, 70.);
        // Another process rewrites it: the recent read is trusted for a moment...
        std::fs::write(&path, br#"{"alert_cpu_pct": 60.5, "padding": "different length"}"#).unwrap();
        assert_eq!(cache.load(&path, true).alert_cpu_pct, 70., "trusted without touching the file");
        // ...but a read that precedes a write, or a read after the trust runs out, sees it.
        assert_eq!(cache.load(&path, false).alert_cpu_pct, 60.5);
        std::fs::write(&path, br#"{"alert_cpu_pct": 55}"#).unwrap();
        std::thread::sleep(TRUST + std::time::Duration::from_millis(50));
        assert_eq!(cache.load(&path, true).alert_cpu_pct, 55.);
        // Saving drops the entry whatever the clock says.
        cache.entry = None;
        assert_eq!(cache.load(&path, true).alert_cpu_pct, 55.);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn app_volumes_persist_and_clear_at_full_volume() {
        let mut s = Settings::default();
        s.set_app_volume("Spotify", 0.35);
        s.set_app_volume("Zoom", 0.0);
        assert_eq!(s.app_volumes.get("Spotify"), Some(&0.35));
        assert_eq!(s.app_volumes.get("Zoom"), Some(&0.0));
        s.set_app_volume("Spotify", 1.0);
        assert!(!s.app_volumes.contains_key("Spotify"));
        let json = serde_json::to_string(&s).unwrap();
        let mut back: Settings = serde_json::from_str(&json).unwrap();
        back.normalize();
        assert_eq!(back.app_volumes.get("Zoom"), Some(&0.0));
    }
}
