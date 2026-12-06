use crate::cleanup_panel::{checkbox, Check};
use crate::controls::{button, button_destructive, segment, segment_group};
use crate::locale::text as l;
use crate::theme as t;
use crate::ui::{card, empty_state, sub, TideGaugeView};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PackageSort {
    #[default]
    Name,
    Source,
    LeastUsed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StorageView {
    #[default]
    Map,
    List,
    LargeOld,
    Duplicates,
    Cloud,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StorageMapKind {
    #[default]
    Sunburst,
    Treemap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StartupTab {
    #[default]
    Startup,
    Extensions,
    Security,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LargeOldFilter {
    #[default]
    All,
    OlderSixMonths,
    Installers,
    MediaArchives,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivitySort {
    #[default]
    Cpu,
    Disk,
    InterruptWakeups,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Startup,
    Cleanup,
    Activity,
    Baselines,
    Storage,
    Packages,
}
impl Page {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Startup => l("Startup", "Oppstart"),
            Self::Cleanup => l("Cleanup", "Opprydding"),
            Self::Activity => l("Recent activity", "Nylig aktivitet"),
            Self::Baselines => l("Before & after", "Før og etter"),
            Self::Storage => l("Folder sizes", "Mappestørrelser"),
            Self::Packages => l("Apps & packages", "Apper og pakker"),
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Startup => "startup",
            Self::Cleanup => "cleanup",
            Self::Activity => "activity",
            Self::Baselines => "baselines",
            Self::Storage => "storage",
            Self::Packages => "packages",
        }
    }
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::Startup => "icons/power.svg",
            Self::Cleanup => "icons/trash.svg",
            Self::Activity => "icons/activity.svg",
            Self::Baselines => "icons/git-compare-arrows.svg",
            Self::Storage => "icons/folder-tree.svg",
            Self::Packages => "icons/package.svg",
        }
    }
}
pub struct State {
    pub page: Page,
    pub startup: Option<crate::startup::Inventory>,
    pub startup_busy: bool,
    pub startup_tab: StartupTab,
    pub extensions: Option<crate::extensions::Inventory>,
    pub extensions_busy: bool,
    pub security: Option<crate::security::Report>,
    pub security_busy: bool,
    pub message: Option<String>,
    pub baseline: Option<crate::baselines::Summary>,
    pub comparison: Option<crate::baselines::Summary>,
    pub baseline_busy: bool,
    pub baseline_read_failed: bool,
    pub minutes: u32,
    pub activity_sort: ActivitySort,
    pub scan: Option<crate::storage::Scan>,
    pub storage_view: StorageView,
    pub storage_map_kind: StorageMapKind,
    pub storage_sunburst_scale: Option<crate::sunburst::ScaleMode>,
    pub storage_show_aux_disks: bool,
    pub storage_dir: Option<std::path::PathBuf>,
    pub storage_hover_seg: Option<usize>,
    pub storage_hover_center: bool,
    pub storage_hidden_open: bool,
    pub mounted_volumes: Vec<crate::metrics::MountedVolume>,
    pub volumes_loaded: bool,
    pub storage_filter: LargeOldFilter,
    pub dup_scan: Option<crate::duplicates::Scan>,
    pub dup_selected: HashSet<std::path::PathBuf>,
    pub cloud: Option<crate::cloud_storage::Inventory>,
    pub cloud_busy: bool,
    pub cleanup: crate::cleanup_panel::State,
    pub packages: Option<crate::packages::Inventory>,
    pub packages_busy: bool,
    pub package_source: Option<crate::packages::Source>,
    pub package_sort: PackageSort,
    /// Last-opened timestamps (`kMDItemLastUsedDate`) for installed `.app`s.
    pub app_last_used: HashMap<std::path::PathBuf, Option<i64>>,
    /// Lazily measured bundle size & `~/Library` leftovers per inspected `.app`.
    pub app_details: HashMap<std::path::PathBuf, crate::cleanup::uninstall::AppDetails>,
    pub app_inspecting: Option<std::path::PathBuf>,
    /// Leftover paths unchecked by the user for Reset / Uninstall.
    pub app_leftover_excluded: HashSet<std::path::PathBuf>,
    /// How many packages the list shows before "Show more".
    pub package_limit: usize,
    /// The package whose actions are open, by source and path.
    pub package_selected: Option<String>,
    /// How many startup entries the list shows before "Show more".
    pub startup_limit: usize,
    /// The startup entry whose details are open, by its plist path.
    pub startup_selected: Option<std::path::PathBuf>,
    /// Whether Apple's own registrations are listed.
    pub startup_show_apple: bool,
    /// The page whose "skipped" reasons are open.
    pub skipped_open: Option<Page>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            page: Page::Startup,
            startup: None,
            startup_busy: false,
            startup_tab: StartupTab::Startup,
            extensions: None,
            extensions_busy: false,
            security: None,
            security_busy: false,
            message: None,
            baseline: None,
            comparison: None,
            baseline_busy: false,
            baseline_read_failed: false,
            minutes: 5,
            activity_sort: ActivitySort::Cpu,
            scan: None,
            storage_view: StorageView::Map,
            storage_map_kind: StorageMapKind::Sunburst,
            storage_sunburst_scale: None,
            storage_show_aux_disks: false,
            storage_dir: None,
            storage_hover_seg: None,
            storage_hover_center: false,
            storage_hidden_open: false,
            mounted_volumes: Vec::new(),
            volumes_loaded: false,
            storage_filter: LargeOldFilter::All,
            dup_scan: None,
            dup_selected: HashSet::new(),
            cloud: None,
            cloud_busy: false,
            cleanup: Default::default(),
            packages: None,
            packages_busy: false,
            package_source: None,
            package_sort: PackageSort::Name,
            app_last_used: HashMap::new(),
            app_details: HashMap::new(),
            app_inspecting: None,
            app_leftover_excluded: HashSet::new(),
            package_limit: LIST_STEP,
            package_selected: None,
            startup_limit: LIST_STEP,
            startup_selected: None,
            startup_show_apple: false,
            skipped_open: None,
        }
    }
}

pub fn open_page(this: &Entity<TideGaugeView>, page: Page, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.show_tools = true;
        v.show_agents = false;
        v.show_processes = false;
        v.show_settings = false;
        v.tools.page = page;
        v.tools.message = None;
        v.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    });
    match page {
        Page::Startup if this.read(cx).tools.startup.is_none() => refresh_startup(this, cx),
        Page::Baselines => load_baseline(this, cx),
        Page::Cleanup if this.read(cx).tools.cleanup.needs_scan() => crate::cleanup_panel::start_scan(this, cx),
        Page::Storage if !this.read(cx).tools.volumes_loaded => refresh_volumes(this, cx),
        Page::Packages if this.read(cx).tools.packages.is_none() => refresh_packages(this, false, cx),
        _ => {}
    }
}

pub fn refresh_volumes(this: &Entity<TideGaugeView>, cx: &mut App) {
    let this = this.clone();
    cx.spawn(async move |cx| {
        let vols = smol::unblock(crate::metrics::mounted_volumes).await;
        this.update(cx, |v, cx| {
            v.tools.mounted_volumes = vols;
            v.tools.volumes_loaded = true;
            cx.notify();
        });
    })
    .detach();
}

/// Open Folder sizes directly on the Sunburst disk map and start scanning a disk.
pub fn scan_disk(this: &Entity<TideGaugeView>, path: std::path::PathBuf, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.tools.storage_view = StorageView::Map;
        v.tools.storage_map_kind = StorageMapKind::Sunburst;
        cx.notify();
    });
    open_page(this, Page::Storage, cx);
    scan_folder(this, path, cx);
}

/// Open Apps & packages filtered directly to installed Applications (for
/// uninstalling or resetting apps).
pub fn open_packages_apps(this: &Entity<TideGaugeView>, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.tools.package_source = Some(crate::packages::Source::App);
        v.tools.package_limit = LIST_STEP;
        cx.notify();
    });
    open_page(this, Page::Packages, cx);
}

/// Open Folder sizes directly in a specific mode (e.g. Duplicates or Cloud).
pub fn open_storage_mode(this: &Entity<TideGaugeView>, mode: StorageView, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.tools.storage_view = mode;
        cx.notify();
    });
    open_page(this, Page::Storage, cx);
    if mode == StorageView::Cloud && this.read(cx).tools.cloud.is_none() {
        refresh_cloud(this, cx);
    }
}

/// Open Startup directly on a specific sub-tab (Startup items, Extensions, or macOS Security).
pub fn open_startup_tab(this: &Entity<TideGaugeView>, tab: StartupTab, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.tools.startup_tab = tab;
        cx.notify();
    });
    open_page(this, Page::Startup, cx);
    match tab {
        StartupTab::Extensions if this.read(cx).tools.extensions.is_none() => refresh_extensions(this, cx),
        StartupTab::Security if this.read(cx).tools.security.is_none() => refresh_security(this, cx),
        _ => {}
    }
}

pub fn refresh_extensions(this: &Entity<TideGaugeView>, cx: &mut App) {
    if this.read(cx).tools.extensions_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.extensions_busy = true;
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let inv = smol::unblock(crate::extensions::scan).await;
        this.update(cx, |v, cx| {
            v.tools.extensions = Some(inv);
            v.tools.extensions_busy = false;
            cx.notify();
        });
    })
    .detach();
}

pub fn refresh_security(this: &Entity<TideGaugeView>, cx: &mut App) {
    if this.read(cx).tools.security_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.security_busy = true;
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let rep = smol::unblock(crate::security::scan).await;
        this.update(cx, |v, cx| {
            v.tools.security = Some(rep);
            v.tools.security_busy = false;
            cx.notify();
        });
    })
    .detach();
}

pub fn refresh_cloud(this: &Entity<TideGaugeView>, cx: &mut App) {
    if this.read(cx).tools.cloud_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.cloud_busy = true;
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let inv = smol::unblock(crate::cloud_storage::scan).await;
        this.update(cx, |v, cx| {
            v.tools.cloud = Some(inv);
            v.tools.cloud_busy = false;
            cx.notify();
        });
    })
    .detach();
}

pub fn refresh_startup(this: &Entity<TideGaugeView>, cx: &mut App) {
    if this.read(cx).tools.startup_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.startup_busy = true;
        v.tools.startup_limit = LIST_STEP;
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let inventory = smol::unblock(crate::startup::scan).await;
        this.update(cx, |v, cx| {
            v.tools.startup = Some(inventory);
            v.tools.startup_busy = false;
            cx.notify();
        });
    })
    .detach();
}

pub fn panel(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);
    if let Some(msg) = &view.tools.message {
        body = body.child(card(dark).child(sub(msg.clone())));
    }
    body.child(match view.tools.page {
        Page::Startup => startup(view, dark, this.clone()),
        Page::Cleanup => crate::cleanup_panel::panel(view, dark, this.clone()),
        Page::Activity => activity(view, dark, this.clone()),
        Page::Baselines => baselines(view, dark, this.clone()),
        Page::Storage => storage(view, dark, this.clone()),
        Page::Packages => packages(view, dark, this.clone()),
    })
}

/// The header for a tool page: what it is for, its actions, and its notes.
pub(crate) fn chrome(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> crate::ui::PageChrome {
    let page = view.tools.page;
    let (subtitle, actions) = match page {
        Page::Startup => (
            l("Review the legacy launch registrations found on this Mac.", "Se gjennom eldre oppstartsregistreringer funnet på denne Macen."),
            startup_actions(view, dark, this),
        ),
        Page::Cleanup => crate::cleanup_panel::chrome_parts(view, dark, this),
        Page::Activity => (
            l("Recent CPU, disk and wakeup activity for each process.", "Nylig CPU-, disk- og oppvåkningsaktivitet for hver prosess."),
            Vec::new(),
        ),
        Page::Baselines => (
            l("See whether a change made your Mac calmer: measure before, change, measure after.", "Se om en endring gjorde Macen roligere: mål før, endre, mål etter."),
            Vec::new(),
        ),
        Page::Storage => (
            l("Visualize entire disks or find the largest folders and files.", "Visualiser hele disker eller finn de største mappene og filene."),
            storage_actions(view, dark, this),
        ),
        Page::Packages => (
            l("Local app bundles, Homebrew formulae/casks and global npm packages.", "Lokale app-pakker, Homebrew-formler/-casks og globale npm-pakker."),
            package_actions(view, dark, this),
        ),
    };
    crate::ui::PageChrome { subtitle: Some(subtitle.into()), actions, notes: about_notes(page) }
}

/// The caveats for a page, behind the header's ⓘ so the page leads with
/// what it is for.
pub(crate) fn about_notes(page: Page) -> Vec<&'static str> {
    match page {
        Page::Cleanup => crate::cleanup_panel::about_notes(),
        Page::Startup => vec![
            l("Partial inventory of legacy launch registrations. A file is not proof of approval or a running process. Modern app background items and managed items belong in System Settings.", "Delvis oversikt over eldre oppstartsregistreringer. En fil beviser ikke godkjenning eller at prosessen kjører. Moderne bakgrunnselementer og administrerte elementer håndteres i Systeminnstillinger."),
        ],
        Page::Activity => vec![
            l("Time-weighted activity over up to 60 observed seconds per process. No energy score or battery-drain estimate. New, missing or reset counters remain unavailable.", "Tidsvektet aktivitet over inntil 60 observerte sekunder per prosess. Ingen energipoeng eller anslag for batteriforbruk. Nye, manglende eller nullstilte tellere vises som utilgjengelige."),
            l("Interrupt wakeups are reported kernel counts, not energy use. Package-idle wakeups remain unvalidated and unavailable. Denied or new counters show a dash.", "Avbruddsoppvåkninger er rapporterte kjernetellere, ikke energibruk. Oppvåkninger fra pakkehvile er fortsatt uvaliderte og utilgjengelige. Nye tellere eller tellere uten tilgang vises med en strek."),
            l("System processes may deny access. The list is limited to 8,192 sampled processes; the top 80 are shown.", "Systemprosesser kan nekte tilgang. Listen er begrenset til 8 192 målte prosesser; de 80 øverste vises."),
        ],
        Page::Baselines => vec![
            l("Differences are observations, not proof of a speed boost or causation.", "Forskjeller er observasjoner, ikke bevis på høyere hastighet eller årsakssammenheng."),
            l("Samples are held until the next sample only when the gap is at most 30 seconds. No extrapolation through sleep or missing data. A comparison needs 80% coverage on each side. Power-source and thermal context were not recorded; app-level comparisons are not supported.", "Hver måling gjelder frem til neste måling bare når avstanden er høyst 30 sekunder. Ingen fremskriving gjennom dvale eller manglende data. Sammenligning krever 80 % dekning på hver side. Strømkilde og termisk tilstand ble ikke lagret; sammenligning per app støttes ikke."),
        ],
        Page::Storage => vec![
            l("The scan reads metadata only: no deletion or file downloads. Allocated bytes are not reclaimable space: APFS sharing, snapshots and compression affect totals. Virtual mounts and cloud placeholders are skipped; hard links are counted once.", "Skanningen leser bare metadata: ingen sletting eller filnedlasting. Tildelte byte er ikke frigjørbar plass: APFS-deling, øyeblikksbilder og komprimering påvirker summene. Virtuelle monteringer og skyplassholdere hoppes over; harde lenker telles én gang."),
            l("Whole-disk scans are bounded to 4,000,000 entries and folder scans to 500,000 entries (depth 64). On whole disks, hidden space includes macOS purgeable space, APFS snapshots, and folders protected without Full Disk Access.", "Skanning av hele disker er begrenset til 4 000 000 oppføringer og mappeskanninger til 500 000 oppføringer (dybde 64). På hele disker omfatter skjult plass frigjørbar macOS-plass, APFS-øyeblikksbilder og mapper som krever full disktilgang."),
        ],
        Page::Packages => vec![
            l("Refresh is explicit; checking updates may contact package registries. Only detected installations are covered, not every runtime manager or project.", "Oppdatering av listen er manuell; søk etter oppdateringer kan kontakte pakkeregistre. Bare oppdagede installasjoner dekkes, ikke alle kjøremiljøbehandlere eller prosjekter."),
            l("Standalone and protected apps use their own updater or system management. Reveal never uninstalls an app. Managed removals do not search for or delete leftover user data.", "Frittstående og beskyttede apper bruker sin egen oppdateringsfunksjon eller systemadministrasjon. Vis i Finder avinstallerer aldri en app. Pakkefjerning søker ikke etter eller sletter gjenværende brukerdata."),
        ],
    }
}


/// The name to show for a registration: its program's file name, unless the
/// program is a shell or interpreter, which says nothing; then the last part
/// of its label.
fn startup_name(label: &str, executable: Option<&str>) -> String {
    const RUNNERS: [&str; 9] = ["bash", "sh", "zsh", "env", "python3", "python", "node", "ruby", "perl"];
    match executable.and_then(|x| std::path::Path::new(x).file_name()).map(|n| n.to_string_lossy().into_owned()) {
        Some(name) if !RUNNERS.contains(&name.as_str()) => name,
        _ => label.rsplit('.').next().filter(|last| !last.is_empty()).unwrap_or(label).to_string(),
    }
}

/// Who a startup registration belongs to, for grouping: the app bundle its
/// program lives in, else the maker named in its reverse-DNS label. The flag
/// says whether it is part of macOS itself.
fn startup_owner(label: &str, executable: Option<&str>) -> (String, bool) {
    // Only the system's own folders count: /usr/local and /opt hold
    // third-party tools.
    const SYSTEM_DIRS: [&str; 6] = ["/System/", "/usr/bin/", "/usr/sbin/", "/usr/libexec/", "/bin/", "/sbin/"];
    let apple = label.starts_with("com.apple.")
        || executable.is_some_and(|exe| SYSTEM_DIRS.iter().any(|dir| exe.starts_with(dir)));
    if apple {
        return ("Apple".into(), true);
    }
    if let Some(bundle) = executable.and_then(crate::processes::bundle_root) {
        if let Some(stem) = std::path::Path::new(&bundle).file_stem() {
            return (stem.to_string_lossy().into_owned(), false);
        }
    }
    let parts: Vec<&str> = label.split('.').collect();
    let owner = match parts.as_slice() {
        // A capitalised third part is usually the product: dev.orbstack.OrbStack…
        [_, _, product, ..] if product.chars().any(char::is_uppercase) => product.to_string(),
        [_, maker, ..] => {
            let mut chars = maker.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
        }
        _ => label.to_string(),
    };
    (owner, false)
}

fn startup_actions(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Vec<AnyElement> {
    let refresh = this.clone();
    let settings = this.clone();
    let mut actions = vec![button(
        "startup-settings",
        l(
            "Open Login Items Settings",
            "Åpne innstillinger for påloggingsobjekter",
        ),
        false,
        dark,
        move |_, cx| {
            let result = crate::startup::open_settings();
            settings.update(cx, |v, cx| {
                v.tools.message = result.err();
                cx.notify();
            });
        },
    )
    .into_any_element()];
    if !view.tools.startup_busy && !view.tools.extensions_busy && !view.tools.security_busy {
        let tab = view.tools.startup_tab;
        actions.push(
            button(
                "startup-refresh",
                l("Refresh", "Oppdater"),
                false,
                dark,
                move |_, cx| match tab {
                    StartupTab::Startup => refresh_startup(&refresh, cx),
                    StartupTab::Extensions => refresh_extensions(&refresh, cx),
                    StartupTab::Security => refresh_security(&refresh, cx),
                },
            )
            .into_any_element(),
        );
    }
    let login = crate::login::status();
    let login_target = this.clone();
    if login.can_change() && !view.tools.startup_busy {
        let enabled = login.is_registered();
        actions.push(button("startup-own-login",if enabled {l("Disable Tidegauge at login","Slå av Tidegauge ved pålogging")} else {l("Launch Tidegauge at login","Start Tidegauge ved pålogging")},enabled,dark,move |_,cx| {
            let result=crate::login::set_enabled(!enabled).map_err(str::to_string).and_then(|status| {
                crate::settings::mutate(|s|s.launch_at_login=status.is_registered()).map_err(|_|l("Login registration changed, but the local preference could not be saved.","Påloggingsregistreringen ble endret, men den lokale innstillingen kunne ikke lagres.").to_string())
            });
            login_target.update(cx,|v,cx|{v.tools.message=result.err();cx.notify();});
        }).into_any_element());
    }
    actions
}

fn extensions_view(view: &TideGaugeView, dark: bool) -> Div {
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);
    if view.tools.extensions_busy {
        return body.child(sub(l("Scanning installed extensions…", "Skanner installerte utvidelser…")).text_color(t::ink_dim(dark)));
    }
    let Some(inv) = &view.tools.extensions else {
        return body;
    };
    if inv.items.is_empty() {
        return body.child(empty_state(
            "icons/puzzle.svg",
            t::accent(dark),
            l("No extensions found", "Ingen utvidelser funnet").into(),
            l("Checked Quick Look, Spotlight, Safari, Chrome, Arc, Brave and Edge.", "Sjekket Hurtigvisning, Spotlight, Safari, Chrome, Arc, Brave og Edge.").into(),
            dark,
        ));
    }
    body = body.child(
        sub(l(
            "Read-only inventory. Use Reveal to inspect an extension, or remove browser extensions inside the browser.",
            "Skrivebeskyttet oversikt. Bruk Vis i Finder for å inspisere en utvidelse, eller fjern nettleserutvidelser inne i nettleseren.",
        ))
        .text_color(t::ink_dim(dark)),
    );
    for kind in [
        crate::extensions::Kind::Browser,
        crate::extensions::Kind::Safari,
        crate::extensions::Kind::QuickLook,
        crate::extensions::Kind::Spotlight,
    ] {
        let group: Vec<&crate::extensions::ExtensionItem> = inv.items.iter().filter(|i| i.kind == kind).collect();
        if group.is_empty() {
            continue;
        }
        body = body.child(crate::ui::section_header(kind.label(), &group.len().to_string(), dark));
        let mut list = card(dark).p_0().py_1().gap_0();
        for (i, item) in group.iter().enumerate() {
            let path = item.path.clone();
            let detail = match &item.version {
                Some(v) => format!("{} · v{v}", item.host),
                None => item.host.clone(),
            };
            let trailing = vec![
                button(format!("ext-reveal-{kind:?}-{i}"), l("Reveal", "Vis i Finder"), false, dark, move |_, _| {
                    crate::storage::reveal(&path)
                })
                .into_any_element(),
            ];
            list = list.child(crate::ui::list_row(
                format!("ext-{kind:?}-{i}"),
                crate::ui::glyph_tile("icons/puzzle.svg", dark).into_any_element(),
                item.name.clone(),
                Some(detail),
                trailing,
                false,
                dark,
                None,
            ));
        }
        body = body.child(list);
    }
    body
}

fn security_view(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    use crate::security::CheckStatus;
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);
    if view.tools.security_busy {
        return body.child(sub(l("Checking macOS security status…", "Sjekker sikkerhetsstatus i macOS…")).text_color(t::ink_dim(dark)));
    }
    let Some(rep) = &view.tools.security else {
        return body;
    };
    body = body.child(
        sub(l(
            "Read-only status of built-in macOS protections. Tidegauge never changes security settings on its own.",
            "Skrivebeskyttet status for innebygde sikkerhetsfunksjoner i macOS. Tidegauge endrer aldri sikkerhetsinnstillinger på egen hånd.",
        ))
        .text_color(t::ink_dim(dark)),
    );
    let mut list = card(dark).p_0().py_1().gap_0();
    for check in &rep.checks {
        let (icon_path, icon_color, badge, badge_color) = match check.status {
            CheckStatus::On => ("icons/shield-check.svg", t::ok(dark), l("On", "På"), t::ok(dark)),
            CheckStatus::Off => ("icons/shield-alert.svg", t::caution(dark), l("Off", "Av"), t::caution(dark)),
            CheckStatus::Unavailable => ("icons/shield.svg", t::ink_dim(dark), l("Unavailable", "Utilgjengelig"), t::ink_dim(dark)),
        };
        let icon = div()
            .size(px(28.))
            .flex_shrink_0()
            .rounded(t::RADIUS_CONTROL)
            .bg(icon_color.opacity(0.12))
            .flex()
            .items_center()
            .justify_center()
            .child(svg().path(icon_path).size(px(14.)).text_color(icon_color))
            .into_any_element();
        let mut trailing: Vec<AnyElement> = vec![
            crate::ui::chip(badge, Some(badge_color), dark).into_any_element(),
        ];
        if let Some(url) = check.settings_url {
            let target = this.clone();
            trailing.push(
                button(
                    format!("sec-open-{}", check.id),
                    l("Open Settings", "Åpne Innstillinger"),
                    false,
                    dark,
                    move |_, cx| {
                        let res = crate::security::open_settings(url);
                        if let Err(e) = res {
                            target.update(cx, |v, cx| {
                                v.tools.message = Some(e);
                                cx.notify();
                            });
                        }
                    },
                )
                .into_any_element(),
            );
        }
        list = list.child(crate::ui::list_row(
            format!("sec-{}", check.id),
            icon,
            check.name.to_string(),
            Some(check.summary.clone()),
            trailing,
            false,
            dark,
            None,
        ));
    }
    body.child(list)
}

fn startup(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);
    let mut tab_bar = segment_group("startup-subtab", l("Startup & Mac health", "Oppstart og helse"), dark);
    for (tab, label) in [
        (StartupTab::Startup, l("Startup items", "Oppstartselementer")),
        (StartupTab::Extensions, l("Extensions", "Utvidelser")),
        (StartupTab::Security, l("macOS Security", "macOS-sikkerhet")),
    ] {
        let target = this.clone();
        tab_bar = tab_bar.child(segment(
            format!("startup-tab-{tab:?}"),
            label,
            view.tools.startup_tab == tab,
            dark,
            t::accent(dark),
            move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.startup_tab = tab;
                    cx.notify();
                });
                match tab {
                    StartupTab::Startup if target.read(cx).tools.startup.is_none() => refresh_startup(&target, cx),
                    StartupTab::Extensions if target.read(cx).tools.extensions.is_none() => refresh_extensions(&target, cx),
                    StartupTab::Security if target.read(cx).tools.security.is_none() => refresh_security(&target, cx),
                    _ => {}
                }
            },
        ));
    }
    body = body.child(tab_bar);

    match view.tools.startup_tab {
        StartupTab::Extensions => return body.child(extensions_view(view, dark)),
        StartupTab::Security => return body.child(security_view(view, dark, this)),
        StartupTab::Startup => {}
    }

    if view.tools.startup_busy {
        body = body.child(sub(l("Reading startup registrations…", "Leser oppstartsregistreringer…")).text_color(t::ink_dim(dark)));
    }
    let Some(inventory) = &view.tools.startup else {
        return body;
    };
    if !inventory.warnings.is_empty() {
        // A skipped entry is worth knowing, not worth alarming about.
        body = body.child(skipped_note(
            Page::Startup,
            l("Partial list: some registrations were skipped.", "Delvis liste: noen registreringer ble hoppet over.").into(),
            &inventory.warnings,
            view.tools.skipped_open == Some(Page::Startup),
            dark,
            this.clone(),
        ));
    }
    if inventory.entries.is_empty() {
        return body.child(empty_state(
            Page::Startup.icon(),
            t::accent(dark),
            l("No registrations found", "Ingen registreringer funnet").into(),
            l("No registrations found in the inspected locations.", "Ingen registreringer funnet på de undersøkte stedene.").into(),
            dark,
        ));
    }
    let query = view.startup_query.as_str();
    let owned: Vec<(String, bool, &crate::startup::Entry)> = inventory
        .entries
        .iter()
        .map(|e| {
            let (owner, apple) = startup_owner(&e.label, e.executable.as_deref());
            (owner, apple, e)
        })
        .collect();
    let apple_count = owned.iter().filter(|(_, apple, _)| *apple).count();
    let matches = |owner: &str, e: &crate::startup::Entry| {
        query.is_empty()
            || owner.to_lowercase().contains(query)
            || e.label.to_lowercase().contains(query)
            || e.executable.as_deref().is_some_and(|x| x.to_lowercase().contains(query))
    };
    let mut visible: Vec<&(String, bool, &crate::startup::Entry)> = owned
        .iter()
        .filter(|(owner, apple, e)| (view.tools.startup_show_apple || !apple) && matches(owner, e))
        .collect();
    // Third-party groups alphabetically, Apple's own last.
    visible.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())).then_with(|| a.2.label.cmp(&b.2.label)));
    let apple_target = this.clone();
    let show_apple = view.tools.startup_show_apple;
    body = body.child(
        div()
            .flex()
            .items_center()
            .gap(t::SPACE_3)
            .child(
                div()
                    .w(px(260.))
                    .h(t::CONTROL_H)
                    .px(t::SPACE_2)
                    .flex()
                    .items_center()
                    .rounded(t::RADIUS_CONTROL)
                    .border_1()
                    .border_color(t::glass_divider(dark))
                    .text_size(t::TEXT_BODY)
                    .child(gpui_kit::base::input::Input::new(&view.startup_filter)),
            )
            .child(div().flex_1())
            .child(sub(format!("{} ({apple_count})", l("Show Apple's own", "Vis Apples egne"))).text_color(t::ink_dim(dark)))
            .child(crate::controls::switch("startup-apple", l("Show Apple's own registrations", "Vis Apples egne registreringer"), show_apple, dark, move |_, cx| {
                apple_target.update(cx, |v, cx| {
                    v.tools.startup_show_apple = !v.tools.startup_show_apple;
                    v.tools.startup_limit = LIST_STEP;
                    cx.notify();
                });
            })),
    );
    if visible.is_empty() {
        return body.child(empty_state(
            Page::Startup.icon(),
            t::accent(dark),
            l("Nothing matches", "Ingenting passer").into(),
            l("Try another name, or show Apple's own registrations.", "Prøv et annet navn, eller vis Apples egne registreringer.").into(),
            dark,
        ));
    }
    let shown = visible.len().min(view.tools.startup_limit);
    let mut i = 0;
    while i < shown {
        let owner = visible[i].0.clone();
        let group_len = visible[i..].iter().take_while(|(o, ..)| *o == owner).count();
        let take = group_len.min(shown - i);
        body = body.child(crate::ui::section_header(&owner, &group_len.to_string(), dark));
        let mut list = card(dark).p_0().py_1().gap_0();
        for (index, (_, _, entry)) in visible[i..i + take].iter().enumerate() {
            list = startup_row(list, view, entry, i + index, dark, this.clone());
        }
        body = body.child(list);
        i += take;
    }
    if visible.len() > shown {
        let target = this.clone();
        body = body.child(show_more("startup-more", visible.len() - shown, dark, move |cx| {
            target.update(cx, |v, cx| {
                v.tools.startup_limit += LIST_STEP;
                cx.notify();
            });
        }));
    }
    body
}

/// One registration: the program's name, its label underneath, its kind on
/// the right; picking it shows the paths and the change action.
fn startup_row(list: Div, view: &TideGaugeView, entry: &crate::startup::Entry, i: usize, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let selected = view.tools.startup_selected.as_ref() == Some(&entry.path);
    let name = startup_name(&entry.label, entry.executable.as_deref());
    let bundle = entry.executable.as_deref().and_then(crate::processes::bundle_root);
    let icon = match bundle {
        Some(path) => crate::ui::bundle_icon(Some(&path), dark),
        None => crate::ui::glyph_tile("icons/power.svg", dark).into_any_element(),
    };
    let mut trailing: Vec<AnyElement> = Vec::new();
    if let Some(disabled) = entry.disabled {
        trailing.push(
            crate::ui::chip(
                if disabled { l("Disabled override", "Overstyring: deaktivert") } else { l("Enabled override", "Overstyring: aktivert") },
                None,
                dark,
            )
            .into_any_element(),
        );
    }
    if !entry.reason.is_empty() {
        trailing.push(svg().path("icons/triangle-alert.svg").size(px(13.)).text_color(t::caution(dark)).into_any_element());
    }
    trailing.push(
        div()
            .w(px(140.))
            .flex_shrink_0()
            .flex()
            .justify_end()
            .text_size(t::TEXT_SMALL)
            .text_color(t::ink_dim(dark))
            .child(entry.source.clone())
            .into_any_element(),
    );
    let path = entry.path.clone();
    let toggle_target = this.clone();
    let mut list = list.child(crate::ui::list_row(
        format!("startup-{i}"),
        icon,
        name,
        Some(entry.label.clone()),
        trailing,
        selected,
        dark,
        Some(std::rc::Rc::new(move |cx: &mut App| {
            toggle_target.update(cx, |v, cx| {
                v.tools.startup_selected = if v.tools.startup_selected.as_ref() == Some(&path) { None } else { Some(path.clone()) };
                cx.notify();
            });
        })),
    ));
    if selected {
        let mut actions = div().flex().flex_wrap().gap(t::SPACE_2);
        let plist = entry.path.clone();
        actions = actions.child(button(format!("startup-reveal-{i}"), l("Reveal", "Vis i Finder"), false, dark, move |_, _| {
            crate::storage::reveal(&plist)
        }));
        if entry.manageable && !view.tools.startup_busy {
            if let Some(disabled) = entry.disabled {
                let target = this.clone();
                let entry = entry.clone();
                actions = actions.child(button(
                    format!("startup-toggle-{i}"),
                    if disabled { l("Enable…", "Aktiver…") } else { l("Disable…", "Deaktiver…") },
                    false,
                    dark,
                    move |window, cx| startup_change(&target, entry.clone(), !disabled, window, cx),
                ));
            }
        }
        list = list.child(
            crate::ui::row_detail(dark)
                .when(!entry.reason.is_empty(), |d| d.child(div().text_color(t::caution(dark)).child(entry.reason.clone())))
                .child(mono(entry.executable.clone().unwrap_or_else(|| l("Executable unknown", "Ukjent kjørbar fil").into()), dark))
                .child(mono(entry.path.display().to_string(), dark))
                .child(actions),
        );
    }
    list
}

fn startup_change(
    this: &Entity<TideGaugeView>,
    entry: crate::startup::Entry,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if this.read(cx).tools.startup_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.startup_busy = true;
        cx.notify();
    });
    let detail=format!("{}\n{}\n\n{}",entry.label,entry.path.display(),l("Change this registration only. This does not stop a running process. Sign-out/login may be needed; the owning app may recreate its settings.","Endre kun denne registreringen. Dette stopper ikke en kjørende prosess. Utlogging/pålogging kan være nødvendig; appen kan gjenopprette innstillingene."));
    let answer = window.prompt(
        PromptLevel::Warning,
        l(
            "Change startup configuration?",
            "Endre oppstartskonfigurasjon?",
        ),
        Some(&detail),
        &[l("Cancel", "Avbryt"), l("Confirm", "Bekreft")],
        cx,
    );
    let this = this.clone();
    cx.spawn(async move |cx| {
        if answer.await != Ok(1) {
            this.update(cx, |v, cx| {
                v.tools.startup_busy = false;
                cx.notify();
            });
            return;
        }
        let result = smol::unblock(move || crate::startup::set_disabled(&entry, disabled)).await;
        let inventory = smol::unblock(crate::startup::scan).await;
        this.update(cx, |v, cx| {
            v.tools.startup_busy = false;
            v.tools.startup = Some(inventory);
            v.tools.message = Some(match result {
                Ok(()) => l(
                    "Configuration verified. No process was stopped.",
                    "Konfigurasjonen er bekreftet. Ingen prosess ble stoppet.",
                )
                .into(),
                Err(e) => e,
            });
            cx.notify();
        });
    })
    .detach();
}

pub(crate) fn activity(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mut actions = segment_group("activity-sort", l("Sort by", "Sorter etter"), dark);
    for (i, (sort, label)) in [
        (ActivitySort::Cpu, "CPU"),
        (ActivitySort::Disk, l("Disk I/O", "Diskaktivitet")),
        (ActivitySort::InterruptWakeups, l("Wakeups", "Oppvåkninger")),
    ]
    .into_iter()
    .enumerate()
    {
        let target = this.clone();
        actions = actions.child(segment(
            format!("activity-sort-{i}"),
            label,
            view.tools.activity_sort == sort,
            dark,
            t::accent(dark),
            move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.activity_sort = sort;
                    cx.notify();
                });
            },
        ));
    }
    let body = div().flex().flex_col().gap(t::SECTION_GAP).child(div().flex().child(actions));
    let mut rows: Vec<_> = view.snap.resource_activity.iter().collect();
    let metric = |r: &crate::resource_activity::Activity| match view.tools.activity_sort {
        ActivitySort::Cpu => r.cpu,
        ActivitySort::Disk => r.io,
        ActivitySort::InterruptWakeups => r.interrupt_wakeups,
    };
    rows.sort_by(|a, b| {
        metric(b)
            .partial_cmp(&metric(a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.pid.cmp(&b.pid))
    });
    if rows.is_empty() {
        return body.child(empty_state(
            Page::Activity.icon(),
            t::accent(dark),
            l("No process activity yet", "Ingen prosessaktivitet ennå").into(),
            l("Activity appears after the first samples have been collected.", "Aktivitet vises etter at de første målingene er samlet inn.").into(),
            dark,
        ));
    }
    let dash = || String::from("—");
    let cpu = crate::app_cpu::AppCpu::chosen(view.snap.chip.cores);
    let cell = |width: f32, value: String| {
        div()
            .w(px(width))
            .flex_shrink_0()
            .flex()
            .justify_end()
            .text_size(t::TEXT_BODY)
            .child(value)
            .into_any_element()
    };
    // Header cells line up with the row cells: the row's icon and gaps sit
    // in front of the name.
    let mut list = card(dark).p_0().py_1().gap_0().child(
        div()
            .flex()
            .items_center()
            .gap(t::SPACE_3)
            .mx(t::SPACE_2)
            .px(t::SPACE_3)
            .pt(t::SPACE_2)
            .pb(t::SPACE_1)
            .text_size(t::TEXT_CAPTION)
            .text_color(t::ink_dim(dark))
            .child(div().flex_1().child(l("Process", "Prosess").to_uppercase()))
            .child(cell(56., "PID".into()))
            .child(cell(112., cpu.column_header().into()))
            .child(cell(100., l("Disk I/O", "Diskaktivitet").to_uppercase()))
            .child(cell(116., l("Wakeups/s", "Oppvåkninger/s").to_uppercase())),
    );
    for (i, r) in rows.iter().take(80).enumerate() {
        // The kernel's process name stops at 16 characters; the executable's
        // file name is the full name.
        let name = std::path::Path::new(&r.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| r.name.clone());
        let mut meta = crate::processes::path_summary(&r.path);
        // Coverage only matters while it is short of the full minute.
        if r.covered < 59.5 || r.wakeups_covered < 59.5 {
            meta = format!("{meta} · {:.0} {}", r.covered.min(r.wakeups_covered), l("s observed", "s observert"));
        }
        let bundle = crate::processes::bundle_root(&r.path);
        list = list.child(crate::ui::list_row(
            format!("activity-{i}"),
            crate::ui::bundle_icon(bundle.as_deref(), dark),
            if r.own { format!("{name} · Tidegauge") } else { name },
            Some(meta),
            vec![
                cell(56., r.pid.to_string()),
                cell(112., r.cpu.map(|v| cpu.format(v)).unwrap_or_else(dash)),
                cell(100., r.io.map(crate::engine::fmt_rate).unwrap_or_else(dash)),
                cell(116., r.interrupt_wakeups.map(|v| crate::locale::number(v, 1)).unwrap_or_else(dash)),
            ],
            false,
            dark,
            None,
        ));
    }
    body.child(list)
}

fn mono(text: impl Into<String>, dark: bool) -> Div {
    div()
        .text_size(t::TEXT_CAPTION)
        .font_family("Menlo")
        .text_color(t::ink_dim(dark))
        .child(text.into())
}

fn load_baseline(this: &Entity<TideGaugeView>, cx: &mut App) {
    if this.read(cx).tools.baseline_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.baseline_busy = true;
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let result = smol::unblock(crate::baselines::load).await;
        this.update(cx, |v, cx| {
            v.tools.baseline_busy = false;
            match result {
                Ok(s) => {
                    v.tools.baseline_read_failed = false;
                    if let Some(s) = &s {
                        v.tools.minutes = s.minutes;
                    }
                    v.tools.baseline = s;
                }
                Err(e) => {
                    v.tools.baseline_read_failed = true;
                    v.tools.message = Some(e);
                }
            }
            cx.notify();
        });
    })
    .detach();
}

fn capture_baseline(this: &Entity<TideGaugeView>, save: bool, cx: &mut App) {
    if this.read(cx).tools.baseline_busy {
        return;
    }
    if this.read(cx).tools.baseline_read_failed {
        return;
    }
    let minutes = if save {
        this.read(cx).tools.minutes
    } else {
        this.read(cx)
            .tools
            .baseline
            .as_ref()
            .map(|s| s.minutes)
            .unwrap_or(5)
    };
    this.update(cx, |v, cx| {
        v.tools.baseline_busy = true;
        v.tools.message = None;
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let result=smol::unblock(move || {
            let summary=crate::baselines::capture(minutes)?;
            if save {crate::baselines::save(&summary)?;}
            Ok::<_,String>(summary)
        }).await;
        this.update(cx,|v,cx|{v.tools.baseline_busy=false;match result {
            Ok(s) if save=>{v.tools.baseline=Some(s);v.tools.comparison=None;},
            Ok(s)=>{if v.tools.baseline.as_ref().is_some_and(|b|s.start>=b.end) {v.tools.comparison=Some(s);} else {v.tools.message=Some(l("Wait for a full non-overlapping window after the saved baseline before comparing.","Vent på et helt vindu uten overlapp etter det lagrede utgangspunktet før sammenligning.").into());}},
            Err(e)=>v.tools.message=Some(e),
        }cx.notify();});
    }).detach();
}

/// The baseline window picker and save button: step one of Before & after.
fn save_controls(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mut windows = segment_group("baseline-windows", l("Window", "Tidsvindu"), dark);
    for minutes in crate::baselines::WINDOWS {
        let target = this.clone();
        windows = windows.child(segment(
            format!("baseline-window-{minutes}"),
            format!("{minutes} min"),
            view.tools.minutes == minutes,
            dark,
            t::accent(dark),
            move |_, cx| {
                target.update(cx, |v, cx| {
                    if !v.tools.baseline_busy {
                        v.tools.minutes = minutes;
                    }
                    cx.notify();
                });
            },
        ));
    }
    let mut controls = div().flex().items_center().gap(t::SPACE_2).child(windows);
    if !view.tools.baseline_busy && !view.tools.baseline_read_failed {
        let target = this.clone();
        let replacing = view.tools.baseline.is_some();
        controls = controls.child(button(
            "baseline-save",
            if replacing { l("Save again…", "Lagre på nytt…") } else { l("Save the last minutes", "Lagre de siste minuttene") },
            false,
            dark,
            move |window, cx| {
                if target.read(cx).tools.baseline.is_none() {
                    capture_baseline(&target, true, cx);
                    return;
                }
                let answer = window.prompt(
                    PromptLevel::Warning,
                    l("Replace saved baseline?", "Erstatte lagret utgangspunkt?"),
                    Some(l(
                        "Only the saved summary is replaced. History remains unchanged.",
                        "Kun det lagrede sammendraget erstattes. Historikken forblir uendret.",
                    )),
                    &[l("Cancel", "Avbryt"), l("Replace", "Erstatt")],
                    cx,
                );
                let target = target.clone();
                cx.spawn(async move |cx| {
                    if answer.await == Ok(1) {
                        let _ = cx.update(|cx| capture_baseline(&target, true, cx));
                    }
                })
                .detach();
            },
        ));
    }
    controls
}

/// One numbered step: a number badge, a title, one quiet line, and what
/// to do on the right. Done steps show a check instead of the number.
fn step(number: u8, title: &'static str, detail: String, done: bool, control: Option<AnyElement>, dark: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(t::SPACE_3)
        .px(t::SPACE_4)
        .py(t::SPACE_3)
        .when(number > 1, |d| d.border_t_1().border_color(t::glass_divider(dark)))
        .child(
            div()
                .size(px(24.))
                .flex_shrink_0()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(if done { t::ok(dark).opacity(0.16) } else { t::card_hi(dark) })
                .text_size(t::TEXT_BODY)
                .font_weight(FontWeight::SEMIBOLD)
                .when(done, |d| d.child(svg().path("icons/check.svg").size(px(13.)).text_color(t::ok(dark))))
                .when(!done, |d| d.child(number.to_string())),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(t::TEXT_ROW).font_weight(FontWeight::MEDIUM).child(title))
                .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).child(detail)),
        )
        .children(control)
}

fn baselines(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let now = crate::metrics::now_unix();
    let before = view.tools.baseline.as_ref();
    let minutes = before.map(|b| b.minutes).unwrap_or(view.tools.minutes);
    let waited = before.map(|b| (now - b.end).max(0.)).unwrap_or(0.);
    let ready = before.is_some() && waited >= minutes as f64 * 60.;
    let saved_detail = match before {
        Some(b) => format!(
            "{} {} – {} · {} min",
            l("Saved", "Lagret"),
            crate::history_browser::local_time(b.start),
            crate::history_browser::local_time(b.end),
            b.minutes
        ),
        None => l("Saves the average of the last few minutes as your “before”.", "Lagrer gjennomsnittet av de siste minuttene som «før».").into(),
    };
    let change_detail = match before {
        None => l("Then quit an app, change a setting, or whatever you want to test.", "Deretter avslutter du en app, endrer en innstilling eller det du vil teste.").to_string(),
        Some(_) if ready => l("Enough time has passed to compare.", "Det har gått nok tid til å sammenligne.").to_string(),
        Some(_) => format!(
            "{} {} {}",
            l("Use the Mac as usual for", "Bruk Macen som vanlig i"),
            ((minutes as f64 * 60. - waited) / 60.).ceil().max(1.),
            l("more minutes.", "minutter til."),
        ),
    };
    let compare = (before.is_some() && !view.tools.baseline_busy).then(|| {
        let target = this.clone();
        button("baseline-compare", l("Compare with now", "Sammenlign med nå"), ready, dark, move |_, cx| {
            capture_baseline(&target, false, cx)
        })
        .into_any_element()
    });
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP).child(
        card(dark)
            .p_0()
            .gap_0()
            .child(step(1, l("Measure before", "Mål før"), saved_detail, before.is_some(), Some(save_controls(view, dark, this.clone()).into_any_element()), dark))
            .child(step(2, l("Make your change", "Gjør endringen"), change_detail, ready, None, dark))
            .child(step(
                3,
                l("Compare", "Sammenlign"),
                l("Measures an equally long window now and compares the two.", "Måler et like langt vindu nå og sammenligner de to.").into(),
                view.tools.comparison.is_some(),
                compare,
                dark,
            )),
    );
    if view.tools.baseline_busy {
        body = body.child(sub(l("Reading history…", "Leser historikk…")).text_color(t::ink_dim(dark)));
    }
    let (Some(before), Some(after)) = (before, view.tools.comparison.as_ref()) else {
        return body;
    };
    // Before, after and the change per measure, lined up as a table.
    let cell = |width: f32, text: String, color: Hsla| {
        div().w(px(width)).flex_shrink_0().flex().justify_end().text_size(t::TEXT_BODY).text_color(color).child(text)
    };
    let mut table = card(dark).p_0().py_1().gap_0().child(
        div()
            .flex()
            .px(t::SPACE_4)
            .py(t::SPACE_2)
            .text_size(t::TEXT_CAPTION)
            .text_color(t::ink_dim(dark))
            .child(div().flex_1().child(l("Measure", "Måling").to_uppercase()))
            .child(cell(110., l("Before", "Før").to_uppercase(), t::ink_dim(dark)))
            .child(cell(110., l("After", "Etter").to_uppercase(), t::ink_dim(dark)))
            .child(cell(110., l("Change", "Endring").to_uppercase(), t::ink_dim(dark))),
    );
    let seconds = before.minutes as f64 * 60.;
    for (m, a) in before.metrics.iter().zip(after.metrics.iter()) {
        let fmt = |v: Option<f64>, key: &str| v.map(|v| crate::baselines::format(key, v)).unwrap_or_else(|| "—".into());
        let change = crate::baselines::difference(m, a, seconds);
        // Less use is the calmer direction for every measure here.
        let color = match change {
            Some(c) if c <= -5. => t::ok(dark),
            Some(c) if c >= 5. => t::caution(dark),
            _ => t::ink_dim(dark),
        };
        table = table.child(
            div()
                .flex()
                .items_center()
                .px(t::SPACE_4)
                .h(t::ROW_H)
                .child(div().flex_1().text_size(t::TEXT_ROW).child(crate::baselines::label(&m.key)))
                .child(cell(110., fmt(m.mean, &m.key), t::ink(dark)))
                .child(cell(110., fmt(a.mean, &a.key), t::ink(dark)))
                .child(cell(110., change.map(|c| crate::locale::signed_percent(c, 1)).unwrap_or_else(|| "—".into()), color)),
        );
    }
    body.child(crate::ui::section_header(
        l("Result", "Resultat"),
        &format!("{} {}", l("Compared", "Sammenlignet"), crate::history_browser::local_time(after.end)),
        dark,
    ))
    .child(table)
}

fn storage_actions(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Vec<AnyElement> {
    let mut actions: Vec<AnyElement> = Vec::new();
    if view.tools.storage_view == StorageView::Cloud {
        if !view.tools.cloud_busy {
            let target = this.clone();
            actions.push(
                button("cloud-refresh", l("Refresh", "Oppdater"), false, dark, move |_, cx| {
                    refresh_cloud(&target, cx)
                })
                .into_any_element(),
            );
        }
        return actions;
    }
    if view.tools.storage_view == StorageView::Duplicates {
        let dup_running = view
            .tools
            .dup_scan
            .as_ref()
            .is_some_and(|s| !s.progress.lock().unwrap().finished);
        if dup_running {
            if let Some(scan) = &view.tools.dup_scan {
                let cancel = scan.cancel.clone();
                actions.push(
                    button("dup-cancel", l("Cancel scan", "Avbryt skanning"), false, dark, move |_, _| {
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed)
                    })
                    .into_any_element(),
                );
            }
        } else {
            let target = this.clone();
            actions.push(
                button("dup-select", l("Choose folder…", "Velg mappe…"), false, dark, move |_, cx| {
                    let answer = cx.prompt_for_paths(PathPromptOptions {
                        files: false,
                        directories: true,
                        multiple: false,
                        prompt: Some(l("Choose a folder to scan for duplicates", "Velg en mappe å søke etter duplikater i").into()),
                    });
                    let target = target.clone();
                    cx.spawn(async move |cx| {
                        if let Ok(Ok(Some(paths))) = answer.await {
                            if let Some(path) = paths.into_iter().next() {
                                cx.update(|cx| start_dup_scan(&target, path, cx));
                            }
                        }
                    })
                    .detach();
                })
                .into_any_element(),
            );
        }
        return actions;
    }
    let data = view
        .tools
        .scan
        .as_ref()
        .map(|s| s.progress.lock().unwrap().clone());
    if data.as_ref().is_none_or(|d| d.finished) {
        let target = this.clone();
        actions.push(button(
            "storage-select",
            l("Choose folder…", "Velg mappe…"),
            false,
            dark,
            move |_, cx| {
                let answer = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(
                        l("Choose a folder to inspect", "Velg en mappe å undersøke").into(),
                    ),
                });
                let target = target.clone();
                cx.spawn(async move |cx| match answer.await {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            let _ = cx.update(|cx| scan_folder(&target, path, cx));
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        target.update(cx, |v, cx| {
                            v.tools.message = Some(
                                l(
                                    "The folder picker could not be opened.",
                                    "Mappevelgeren kunne ikke åpnes.",
                                )
                                .into(),
                            );
                            cx.notify();
                        });
                    }
                })
                .detach();
            },
        ).into_any_element());
    } else if let Some(scan) = &view.tools.scan {
        let cancel = scan.cancel.clone();
        actions.push(button(
            "storage-cancel",
            l("Cancel scan", "Avbryt skanning"),
            false,
            dark,
            move |_, _| cancel.store(true, std::sync::atomic::Ordering::Relaxed),
        ).into_any_element());
    }
    actions
}

fn scan_folder(this: &Entity<TideGaugeView>, path: std::path::PathBuf, cx: &mut App) {
    let scan = crate::storage::start(path);
    let token = scan.cancel.clone();
    this.update(cx, |v, cx| {
        v.tools.scan = Some(scan);
        v.tools.storage_dir = None;
        v.tools.storage_sunburst_scale = None;
        v.tools.storage_hover_seg = None;
        v.tools.storage_hover_center = false;
        v.tools.storage_hidden_open = false;
        cx.notify();
    });
    let poller = this.clone();
    cx.spawn(async move |cx| loop {
        smol::Timer::after(std::time::Duration::from_millis(250)).await;
        let done = poller.update(cx, |v, cx| {
            let Some(cur) = &v.tools.scan else {
                return true;
            };
            if !std::sync::Arc::ptr_eq(&cur.cancel, &token) {
                return true;
            }
            let finished = cur.progress.lock().unwrap().finished;
            cx.notify();
            finished
        });
        if done {
            break;
        }
    })
    .detach();
}

fn fmt_storage_bytes(bytes: u64, whole_disk: bool) -> String {
    if whole_disk {
        crate::engine::fmt_disk_bytes(bytes as f64)
    } else {
        crate::engine::fmt_bytes(bytes as f64)
    }
}

fn open_full_disk_access_settings() {
    if let Ok(mut child) = std::process::Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn storage_age(mtime: Option<i64>, now: i64) -> Option<String> {
    mtime.map(|ts| crate::cleanup_panel::ago(ts, now))
}

fn trash_storage_file(
    this: &Entity<TideGaugeView>,
    path: std::path::PathBuf,
    bytes: u64,
    window: &mut Window,
    cx: &mut App,
) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let detail = format!(
        "{} · {}\n{}",
        crate::engine::fmt_bytes(bytes as f64),
        crate::processes::path_summary(&path.display().to_string()),
        l(
            "Moves this file to the Trash. You can put it back from Cleanup → Recently removed.",
            "Flytter denne filen til papirkurven. Du kan legge den tilbake fra Opprydding → Nylig fjernet."
        )
    );
    let answer = window.prompt(
        PromptLevel::Warning,
        &format!("{} {name}?", l("Move to Trash", "Flytt til papirkurven")),
        Some(&detail),
        &[l("Cancel", "Avbryt"), l("Move to Trash", "Flytt til papirkurven")],
        cx,
    );
    let target = this.clone();
    cx.spawn(async move |cx| {
        if answer.await != Ok(1) {
            return;
        }
        let p = path.clone();
        let res = smol::unblock(move || {
            let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
                return Err(l("Could not determine the home folder.", "Fant ikke hjemmemappen.").to_string());
            };
            crate::cleanup::gate::validate(&p, &home)?;
            let trashed = crate::move_to_applications::trash_returning_url(&p)?;
            let rec = crate::cleanup::history::Record {
                id: crate::cleanup::history::new_id(&p.display().to_string()),
                removed_at: crate::cleanup::now(),
                title: p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string()),
                category: l("Folder sizes", "Mappestørrelser").to_string(),
                bytes,
                kind: crate::cleanup::history::RecordKind::Trashed,
                paths: vec![crate::cleanup::history::RemovedPath {
                    original: p.clone(),
                    trashed,
                }],
                original_paths: vec![p.clone()],
                restored: false,
                backup_id: None,
                backup_dir: None,
                backup_files: Vec::new(),
            };
            let _ = crate::cleanup::history::append(rec);
            Ok::<(), String>(())
        })
        .await;
        target.update(cx, |v, cx| {
            match res {
                Ok(()) => {
                    if let Some(scan) = &v.tools.scan {
                        if let Ok(mut guard) = scan.progress.lock() {
                            guard.remove_item(&path);
                        }
                    }
                    v.tools.message = Some(format!(
                        "{}: {name}",
                        l("Moved to the Trash", "Flyttet til papirkurven")
                    ));
                }
                Err(e) => {
                    v.tools.message = Some(e);
                }
            }
            cx.notify();
        });
    })
    .detach();
}

/// Folders most people want to look at first, so the page never opens empty.
fn quick_folders() -> Vec<(&'static str, &'static str, std::path::PathBuf)> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    vec![
        ("icons/folder-open.svg", l("Home", "Hjem"), home.clone()),
        ("icons/download.svg", l("Downloads", "Nedlastinger"), home.join("Downloads")),
        ("icons/file-text.svg", l("Documents", "Dokumenter"), home.join("Documents")),
        ("icons/app-window.svg", l("Applications", "Programmer"), std::path::PathBuf::from("/Applications")),
        ("icons/layers.svg", l("Caches", "Bufre"), home.join("Library/Caches")),
    ]
}

fn treemap_palette(dark: bool) -> [Hsla; 7] {
    [
        t::Metric::Disk.accent(dark),
        t::Metric::Memory.accent(dark),
        t::Metric::Cpu.accent(dark),
        t::Metric::Gpu.accent(dark),
        t::Metric::Network.accent(dark),
        t::Metric::Battery.accent(dark),
        t::accent(dark),
    ]
}

fn storage_breadcrumbs(
    root: &std::path::Path,
    root_label: &str,
    current: &std::path::Path,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> Div {
    let mut crumbs: Vec<std::path::PathBuf> = Vec::new();
    let mut cur = current.to_path_buf();
    loop {
        crumbs.push(cur.clone());
        if cur == root {
            break;
        }
        let Some(p) = cur.parent() else { break };
        if !p.starts_with(root) {
            break;
        }
        cur = p.to_path_buf();
    }
    crumbs.reverse();

    let mut row = div().flex().flex_wrap().items_center().gap(t::SPACE_1);
    if current != root {
        if let Some(parent) = current.parent() {
            let parent = parent.to_path_buf();
            let target = this.clone();
            row = row.child(button("storage-up", l("Back", "Tilbake"), false, dark, move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.storage_dir = Some(parent.clone());
                    v.tools.storage_hover_seg = None;
                    v.tools.storage_hover_center = false;
                    v.tools.storage_hidden_open = false;
                    cx.notify();
                });
            }));
        }
    }
    for (idx, p) in crumbs.iter().enumerate() {
        let is_last = idx + 1 == crumbs.len();
        let label = if idx == 0 {
            root_label.to_string()
        } else {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string())
        };
        if idx > 0 {
            row = row.child(div().text_size(t::TEXT_CAPTION).text_color(t::ink_dim(dark)).child("›"));
        }
        if is_last {
            row = row.child(
                div()
                    .px(t::SPACE_2)
                    .py(t::SPACE_1)
                    .text_size(t::TEXT_BODY)
                    .font_weight(FontWeight::MEDIUM)
                    .child(label),
            );
        } else {
            let dest = p.clone();
            let target = this.clone();
            row = row.child(
                div()
                    .id(SharedString::from(format!("storage-crumb-{idx}")))
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .tab_index(0)
                    .px(t::SPACE_2)
                    .py(t::SPACE_1)
                    .rounded(t::RADIUS_CHIP)
                    .hover(|d| d.bg(t::card_hi(dark)))
                    .cursor_pointer()
                    .text_size(t::TEXT_BODY)
                    .text_color(t::ink_dim(dark))
                    .child(label)
                    .on_click(move |_, _, cx| {
                        target.update(cx, |v, cx| {
                            v.tools.storage_dir = Some(dest.clone());
                            v.tools.storage_hover_seg = None;
                            v.tools.storage_hover_center = false;
                            v.tools.storage_hidden_open = false;
                            cx.notify();
                        });
                    }),
            );
        }
    }
    row
}

/// Interactive multi-ring radial sunburst + synchronized DaisyDisk-style
/// right-hand breakdown table.
fn storage_sunburst(
    view: &TideGaugeView,
    d: &crate::storage::Progress,
    current_dir: &std::path::Path,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> Div {
    use crate::sunburst::{self, Hit, SegmentKind, CENTER_FRAC, RING_STOPS};

    let scale = view
        .tools
        .storage_sunburst_scale
        .unwrap_or_else(|| sunburst::default_scale(d));
    let layout = std::rc::Rc::new(sunburst::build(d, current_dir, scale, dark));
    let hovered_seg = view
        .tools
        .storage_hover_seg
        .filter(|i| *i < layout.segments.len());
    let hovered_top = hovered_seg.map(|i| layout.segments[i].top_index);
    let hover_center = view.tools.storage_hover_center;
    let can_go_up = current_dir != d.root;
    let whole_disk = d.whole_disk;

    let current_title = if current_dir == d.root {
        d.root_label()
    } else {
        current_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| current_dir.display().to_string())
    };

    // Center disc text: hovered wedge, or Back indicator on center hover, or total.
    let (center_primary, center_secondary) = if let Some(idx) = hovered_seg {
        let seg = &layout.segments[idx];
        (fmt_storage_bytes(seg.bytes, whole_disk), seg.label.clone())
    } else if hover_center && can_go_up {
        (
            format!("↑ {}", l("Back", "Tilbake")),
            fmt_storage_bytes(layout.center_bytes, whole_disk),
        )
    } else {
        let sub_label = if layout.at_volume_root {
            l("used", "brukt").to_string()
        } else {
            current_title.clone()
        };
        (fmt_storage_bytes(layout.center_bytes, whole_disk), sub_label)
    };

    let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
    let paint_bounds = bounds.clone();
    let paint_layout = layout.clone();
    let move_bounds = bounds.clone();
    let move_layout = layout.clone();
    let move_target = this.clone();
    let leave_target = this.clone();
    let click_bounds = bounds;
    let click_layout = layout.clone();
    let click_target = this.clone();
    let parent_dir = can_go_up.then(|| current_dir.parent().map(|p| p.to_path_buf())).flatten();

    const WHEEL_SIZE: f32 = 340.0;
    let center_diam = (WHEEL_SIZE / 2.0 - 4.0) * CENTER_FRAC * 2.0;

    let wheel = div()
        .id("storage-sunburst-wheel")
        .relative()
        .size(px(WHEEL_SIZE))
        .flex_shrink_0()
        .cursor_pointer()
        .child(
            canvas(
                move |_, _, _| (),
                move |area, _, window, _| {
                    paint_bounds.set(area);
                    let w: f32 = area.size.width.into();
                    let h: f32 = area.size.height.into();
                    let ox: f32 = area.origin.x.into();
                    let oy: f32 = area.origin.y.into();
                    let cx = ox + w / 2.0;
                    let cy = oy + h / 2.0;
                    let outer_r = (w.min(h) / 2.0 - 6.0).max(20.0);
                    let at = |radius: f32, angle: f64| {
                        point(
                            px(cx + radius * angle.cos() as f32),
                            px(cy + radius * angle.sin() as f32),
                        )
                    };
                    let free_base = t::card_hi(dark).opacity(if dark { 0.42 } else { 0.60 });

                    for seg in &paint_layout.segments {
                        let (rf_in, rf_out) = RING_STOPS[seg.depth];
                        let is_hovered = hovered_seg == Some(seg.index);
                        let lift = if is_hovered && seg.kind != SegmentKind::FreeSpace {
                            2.5
                        } else {
                            0.0
                        };
                        let r_in = outer_r * rf_in + 0.75;
                        let r_out = (outer_r * rf_out - 0.75 + lift).max(r_in + 1.0);
                        let r_mid = 0.5 * (r_in + r_out);
                        let raw_sweep = seg.end_angle - seg.start_angle;
                        let half_gap = if seg.kind == SegmentKind::FreeSpace {
                            0.0
                        } else {
                            (0.65 / r_mid as f64).min(raw_sweep * 0.22)
                        };
                        let a0 = seg.start_angle + half_gap;
                        let a1 = seg.end_angle - half_gap;
                        let sweep = a1 - a0;
                        if sweep <= 0.0005 {
                            continue;
                        }

                        let mut color = if seg.kind == SegmentKind::FreeSpace {
                            free_base
                        } else {
                            t::hex(seg.rgb)
                        };
                        if let Some(active) = hovered_seg {
                            if is_hovered {
                                color = color.opacity(1.0);
                            } else if sunburst::is_in_branch(&paint_layout, active, seg.index) {
                                color = color.opacity(0.95);
                            } else {
                                color = color.opacity(if seg.kind == SegmentKind::FreeSpace {
                                    0.22
                                } else {
                                    0.34
                                });
                            }
                        } else if seg.kind != SegmentKind::FreeSpace {
                            color = color.opacity(0.96);
                        }

                        // Draw convex quads so GPUI's fan triangulation stays clean.
                        let steps = (sweep / 0.035).ceil().max(1.0) as usize;
                        for i in 0..steps {
                            let a = a0 + sweep * i as f64 / steps as f64;
                            let b = a0 + sweep * (i + 1) as f64 / steps as f64;
                            let mut quad = Path::new(at(r_out, a));
                            quad.line_to(at(r_out, b));
                            quad.line_to(at(r_in, b));
                            quad.line_to(at(r_in, a));
                            quad.line_to(at(r_out, a));
                            window.paint_path(quad, color);
                        }
                    }
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(center_diam))
                        .rounded_full()
                        .bg(if hover_center && can_go_up {
                            t::card_hi(dark)
                        } else {
                            t::card(dark)
                        })
                        .border_1()
                        .border_color(if hover_center && can_go_up {
                            t::accent(dark).opacity(0.6)
                        } else {
                            t::line(dark)
                        })
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .px(t::SPACE_2)
                        .overflow_hidden()
                        .child(
                            div()
                                .text_size(t::TEXT_ROW)
                                .font_weight(FontWeight::SEMIBOLD)
                                .font_features(t::tabular())
                                .text_color(t::ink(dark))
                                .truncate()
                                .child(center_primary),
                        )
                        .child(
                            div()
                                .max_w_full()
                                .text_size(t::TEXT_CAPTION)
                                .text_color(t::ink_dim(dark))
                                .truncate()
                                .child(center_secondary),
                        ),
                ),
        )
        .on_mouse_move(move |event, _, cx| {
            let area = move_bounds.get();
            let w: f32 = area.size.width.into();
            let h: f32 = area.size.height.into();
            let outer_r = (w.min(h) / 2.0 - 6.0).max(20.0);
            let dx: f32 = f32::from(event.position.x - area.origin.x) - w / 2.0;
            let dy: f32 = f32::from(event.position.y - area.origin.y) - h / 2.0;
            let (new_seg, new_center) = match sunburst::hit_test(&move_layout, dx, dy, outer_r) {
                Hit::Segment(idx) => (Some(idx), false),
                Hit::Center => (None, true),
                Hit::None => (None, false),
            };
            move_target.update(cx, |v, cx| {
                if v.tools.storage_hover_seg != new_seg || v.tools.storage_hover_center != new_center
                {
                    v.tools.storage_hover_seg = new_seg;
                    v.tools.storage_hover_center = new_center;
                    cx.notify();
                }
            });
        })
        .on_hover(move |hovered, _, cx| {
            if !*hovered {
                leave_target.update(cx, |v, cx| {
                    if v.tools.storage_hover_seg.is_some() || v.tools.storage_hover_center {
                        v.tools.storage_hover_seg = None;
                        v.tools.storage_hover_center = false;
                        cx.notify();
                    }
                });
            }
        })
        .on_mouse_down(MouseButton::Left, move |event, _, cx| {
            let area = click_bounds.get();
            let w: f32 = area.size.width.into();
            let h: f32 = area.size.height.into();
            let outer_r = (w.min(h) / 2.0 - 6.0).max(20.0);
            let dx: f32 = f32::from(event.position.x - area.origin.x) - w / 2.0;
            let dy: f32 = f32::from(event.position.y - area.origin.y) - h / 2.0;
            match sunburst::hit_test(&click_layout, dx, dy, outer_r) {
                Hit::Center => {
                    if let Some(parent) = parent_dir.clone() {
                        click_target.update(cx, |v, cx| {
                            v.tools.storage_dir = Some(parent);
                            v.tools.storage_hover_seg = None;
                            v.tools.storage_hover_center = false;
                            v.tools.storage_hidden_open = false;
                            cx.notify();
                        });
                    }
                }
                Hit::Segment(idx) => {
                    let Some(seg) = click_layout.segments.get(idx) else {
                        return;
                    };
                    match seg.kind {
                        SegmentKind::Normal => {
                            if let Some(path) = seg.path.clone() {
                                if seg.is_dir {
                                    click_target.update(cx, |v, cx| {
                                        v.tools.storage_dir = Some(path);
                                        v.tools.storage_hover_seg = None;
                                        v.tools.storage_hover_center = false;
                                        v.tools.storage_hidden_open = false;
                                        cx.notify();
                                    });
                                } else {
                                    crate::storage::reveal(&path);
                                }
                            }
                        }
                        SegmentKind::HiddenSpace => {
                            click_target.update(cx, |v, cx| {
                                v.tools.storage_hidden_open = !v.tools.storage_hidden_open;
                                cx.notify();
                            });
                        }
                        SegmentKind::Smaller => {
                            click_target.update(cx, |v, cx| {
                                v.tools.storage_view = StorageView::List;
                                cx.notify();
                            });
                        }
                        SegmentKind::FreeSpace => {}
                    }
                }
                Hit::None => {}
            }
        });

    // Right-hand synchronized DaisyDisk breakdown table.
    let mut table = div()
        .flex_1()
        .min_w(px(240.))
        .flex()
        .flex_col()
        .gap(t::SPACE_1)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(t::SPACE_3)
                .px(t::SPACE_2)
                .pb(t::SPACE_2)
                .child(
                    div()
                        .text_size(t::TEXT_ROW)
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(current_title),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(t::TEXT_ROW)
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(t::tabular())
                        .child(fmt_storage_bytes(layout.center_bytes, whole_disk)),
                ),
        );

    for (i, row) in layout.legend.iter().enumerate() {
        let is_active = hovered_top == Some(row.segment_index);
        let dot_color = t::hex(row.rgb);
        let label_color = match row.kind {
            SegmentKind::Smaller => t::ink_dim(dark),
            SegmentKind::HiddenSpace => t::hex(row.rgb),
            _ => t::ink(dark),
        };
        let seg_idx = row.segment_index;
        let kind = row.kind;
        let is_dir = row.is_dir;
        let path = row.path.clone();
        let hover_target = this.clone();
        let click_row_target = this.clone();

        table = table.child(
            div()
                .id(SharedString::from(format!("sunburst-legend-{i}")))
                .role(Role::Button)
                .aria_label(format!(
                    "{} {}",
                    row.label,
                    fmt_storage_bytes(row.bytes, whole_disk)
                ))
                .flex()
                .items_center()
                .gap(t::SPACE_2)
                .px(t::SPACE_2)
                .py(t::SPACE_1)
                .rounded(t::RADIUS_CHIP)
                .cursor_pointer()
                .when(is_active, |d| d.bg(t::card_hi(dark)))
                .hover(|d| d.bg(t::card_hi(dark)))
                .child(div().size(px(8.)).flex_shrink_0().rounded_full().bg(dot_color))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(t::TEXT_BODY)
                        .text_color(label_color)
                        .truncate()
                        .child(row.label.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(t::TEXT_BODY)
                        .font_features(t::tabular())
                        .text_color(if row.kind == SegmentKind::Smaller {
                            t::ink_dim(dark)
                        } else {
                            t::ink(dark)
                        })
                        .child(fmt_storage_bytes(row.bytes, whole_disk)),
                )
                .on_hover(move |hovered, _, cx| {
                    hover_target.update(cx, |v, cx| {
                        if *hovered {
                            if v.tools.storage_hover_seg != Some(seg_idx) {
                                v.tools.storage_hover_seg = Some(seg_idx);
                                v.tools.storage_hover_center = false;
                                cx.notify();
                            }
                        } else if v.tools.storage_hover_seg == Some(seg_idx) {
                            v.tools.storage_hover_seg = None;
                            cx.notify();
                        }
                    });
                })
                .on_click(move |_, _, cx| match kind {
                    SegmentKind::Normal => {
                        if let Some(p) = path.clone() {
                            if is_dir {
                                click_row_target.update(cx, |v, cx| {
                                    v.tools.storage_dir = Some(p);
                                    v.tools.storage_hover_seg = None;
                                    v.tools.storage_hover_center = false;
                                    v.tools.storage_hidden_open = false;
                                    cx.notify();
                                });
                            } else {
                                crate::storage::reveal(&p);
                            }
                        }
                    }
                    SegmentKind::HiddenSpace => {
                        click_row_target.update(cx, |v, cx| {
                            v.tools.storage_hidden_open = !v.tools.storage_hidden_open;
                            cx.notify();
                        });
                    }
                    SegmentKind::Smaller => {
                        click_row_target.update(cx, |v, cx| {
                            v.tools.storage_view = StorageView::List;
                            cx.notify();
                        });
                    }
                    SegmentKind::FreeSpace => {}
                }),
        );
    }

    if layout.at_volume_root {
        if let Some(cap) = d.volume_capacity {
            let mut footer = div()
                .mt(t::SPACE_2)
                .pt(t::SPACE_2)
                .border_t_1()
                .border_color(t::glass_divider(dark))
                .flex()
                .flex_col()
                .gap(t::SPACE_1)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(t::SPACE_2)
                        .px(t::SPACE_2)
                        .py(t::SPACE_1)
                        .child(
                            div()
                                .size(px(8.))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(t::ink_dim(dark).opacity(0.65)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(t::TEXT_BODY)
                                .text_color(t::ink_dim(dark))
                                .child(l("free space", "ledig plass")),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(t::TEXT_BODY)
                                .font_features(t::tabular())
                                .text_color(t::ink_dim(dark))
                                .child(fmt_storage_bytes(cap.statfs_free, true)),
                        ),
                );
            if cap.purgeable > 0 {
                footer = footer.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(t::SPACE_2)
                        .px(t::SPACE_2)
                        .py(t::SPACE_1)
                        .child(
                            div()
                                .w(px(8.))
                                .flex_shrink_0()
                                .flex()
                                .justify_center()
                                .text_size(t::TEXT_SMALL)
                                .text_color(t::ink_dim(dark))
                                .child("~"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(t::TEXT_BODY)
                                .text_color(t::ink_dim(dark))
                                .child(l("free + purgeable", "ledig + frigjørbar")),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(t::TEXT_BODY)
                                .font_features(t::tabular())
                                .text_color(t::ink_dim(dark))
                                .child(fmt_storage_bytes(cap.finder_free, true)),
                        ),
                );
            }
            table = table.child(footer);
        }
    }

    let mut wrapper = div().flex().flex_col().gap(t::SPACE_3).child(
        card(dark)
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(t::SPACE_5)
            .child(wheel)
            .child(table),
    );

    if view.tools.storage_hidden_open && layout.at_volume_root {
        let hidden = d.hidden_space();
        let purgeable = d.volume_capacity.map(|c| c.purgeable).unwrap_or(0).min(hidden);
        let protected = hidden.saturating_sub(purgeable);
        let to_cleanup = this.clone();
        let close_target = this;
        wrapper = wrapper.child(
            card(dark)
                .gap(t::SPACE_2)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(t::SPACE_2)
                        .child(
                            div()
                                .text_size(t::TEXT_ROW)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(l("What is hidden space?", "Hva er skjult plass?")),
                        )
                        .child(button(
                            "sunburst-hidden-close",
                            l("Close", "Lukk"),
                            false,
                            dark,
                            move |_, cx| {
                                close_target.update(cx, |v, cx| {
                                    v.tools.storage_hidden_open = false;
                                    cx.notify();
                                });
                            },
                        )),
                )
                .child(
                    sub(l(
                        "Disk blocks that macOS reports as used, outside folders readable by your account. This includes macOS purgeable caches, APFS local snapshots, other users' data, and privacy-protected folders.",
                        "Diskblokker som macOS rapporterer som brukt, utenfor mapper kontoen din kan lese. Dette omfatter frigjørbare macOS-bufre, lokale APFS-øyeblikksbilder, andre brukeres data og personvernbeskyttede mapper.",
                    ))
                    .text_color(t::ink_dim(dark)),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(t::SPACE_2)
                        .when(purgeable > 0, |row| {
                            row.child(crate::ui::chip(
                                format!(
                                    "{}: {}",
                                    l("Purgeable space", "Frigjørbar plass"),
                                    fmt_storage_bytes(purgeable, true)
                                ),
                                Some(t::Metric::Disk.accent(dark)),
                                dark,
                            ))
                        })
                        .when(protected > 0, |row| {
                            row.child(crate::ui::chip(
                                format!(
                                    "{}: {}",
                                    l("Protected & snapshots", "Beskyttet og øyeblikksbilder"),
                                    fmt_storage_bytes(protected, true)
                                ),
                                None,
                                dark,
                            ))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(t::SPACE_2)
                        .pt(t::SPACE_1)
                        .child(button(
                            "sunburst-hidden-cleanup",
                            l("Open Cleanup", "Åpne Opprydding"),
                            false,
                            dark,
                            move |_, cx| open_page(&to_cleanup, Page::Cleanup, cx),
                        ))
                        .child(button(
                            "sunburst-hidden-fda",
                            l("Full Disk Access Settings…", "Innstillinger for full disktilgang…"),
                            false,
                            dark,
                            |_, _| open_full_disk_access_settings(),
                        )),
                ),
        );
    }

    wrapper
}

fn storage_treemap(
    items: &[crate::storage::Item],
    whole_disk: bool,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> Div {
    let top: Vec<&crate::storage::Item> = items.iter().filter(|i| i.allocated > 0).take(24).collect();
    let weights: Vec<(usize, u64)> = top.iter().enumerate().map(|(i, it)| (i, it.allocated)).collect();
    let tiles = crate::treemap::layout(&weights, 2.2);
    let palette = treemap_palette(dark);
    let mut canvas = div()
        .relative()
        .w_full()
        .h(px(280.))
        .rounded(t::RADIUS_CARD)
        .overflow_hidden();
    for (n, tile) in tiles.into_iter().enumerate() {
        let item = top[tile.index];
        let name = item
            .path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| item.path.display().to_string());
        let bytes_str = fmt_storage_bytes(item.allocated, whole_disk);
        let color = palette[n % palette.len()];
        let fill = color.opacity(if dark { 0.24 } else { 0.16 });
        let fill_hover = color.opacity(if dark { 0.36 } else { 0.26 });
        let border = color.opacity(if dark { 0.45 } else { 0.42 });
        let is_dir = item.is_dir;
        let path = item.path.clone();
        let target = this.clone();
        let show_both = tile.w >= 0.12 && tile.h >= 0.18;
        let show_name = tile.w >= 0.08 && tile.h >= 0.10;
        let aria = format!("{name} · {bytes_str}");
        canvas = canvas.child(
            div()
                .absolute()
                .left(relative(tile.x))
                .top(relative(tile.y))
                .w(relative(tile.w))
                .h(relative(tile.h))
                .p(t::SPACE_1)
                .child(
                    div()
                        .id(SharedString::from(format!("storage-tile-{n}")))
                        .role(Role::Button)
                        .aria_label(aria.clone())
                        .tooltip(crate::controls::tip(aria, dark))
                        .size_full()
                        .rounded(t::RADIUS_CONTROL)
                        .border_1()
                        .border_color(border)
                        .bg(fill)
                        .hover(move |d| d.bg(fill_hover))
                        .cursor_pointer()
                        .overflow_hidden()
                        .p(t::SPACE_2)
                        .flex()
                        .flex_col()
                        .justify_between()
                        .when(show_name, |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(t::SPACE_1)
                                    .child(
                                        svg()
                                            .path(if is_dir { "icons/folder-open.svg" } else { "icons/file-text.svg" })
                                            .size(px(12.))
                                            .flex_shrink_0()
                                            .text_color(color),
                                    )
                                    .child(
                                        div()
                                            .text_size(t::TEXT_SMALL)
                                            .font_weight(FontWeight::MEDIUM)
                                            .truncate()
                                            .child(name),
                                    ),
                            )
                        })
                        .when(show_both, |d| {
                            d.child(
                                div()
                                    .text_size(t::TEXT_CAPTION)
                                    .text_color(t::ink_dim(dark))
                                    .truncate()
                                    .child(bytes_str),
                            )
                        })
                        .on_click(move |_, _, cx| {
                            if is_dir {
                                target.update(cx, |v, cx| {
                                    v.tools.storage_dir = Some(path.clone());
                                    cx.notify();
                                });
                            } else {
                                crate::storage::reveal(&path);
                            }
                        }),
                ),
        );
    }
    card(dark).p(t::SPACE_2).gap(t::SPACE_2).child(canvas)
}

/// One found folder or file: its name, metadata, a bar against the largest
/// in the list, its size, and drill-down / Reveal / Trash actions.
#[allow(clippy::too_many_arguments)]
fn size_row(
    i: usize,
    kind: &'static str,
    item: &crate::storage::Item,
    largest: u64,
    now: i64,
    whole_disk: bool,
    can_drill: bool,
    allow_trash: bool,
    first: bool,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> Div {
    let name = item
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| item.path.display().to_string());
    let mut meta_parts: Vec<String> = Vec::new();
    if item.is_dir && item.files > 0 {
        meta_parts.push(crate::locale::count(item.files, "file", "files", "fil", "filer"));
    } else if let Some(parent) = item.path.parent() {
        meta_parts.push(crate::processes::path_summary(&parent.display().to_string()));
    }
    if let Some(age) = storage_age(item.mtime, now) {
        meta_parts.push(age);
    }
    let meta = meta_parts.join(" · ");
    let share = item.allocated as f32 / largest.max(1) as f32;
    let path_reveal = item.path.clone();
    let path_drill = item.path.clone();
    let path_trash = item.path.clone();
    let bytes = item.allocated;
    let drill_target = this.clone();
    let trash_target = this;
    let is_folder = item.is_dir || kind == "folder";

    let left = div()
        .id(SharedString::from(format!("storage-open-{kind}-{i}")))
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(t::SPACE_3)
        .when(can_drill && is_folder, |d| {
            d.role(Role::Button)
                .aria_label(name.clone())
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    drill_target.update(cx, |v, cx| {
                        v.tools.storage_dir = Some(path_drill.clone());
                        v.tools.storage_hover_seg = None;
                        v.tools.storage_hover_center = false;
                        v.tools.storage_hidden_open = false;
                        cx.notify();
                    });
                })
        })
        .child(crate::ui::glyph_tile(if is_folder { "icons/folder-open.svg" } else { "icons/file-text.svg" }, dark))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(t::SPACE_1)
                        .child(div().text_size(t::TEXT_ROW).truncate().child(name))
                        .when(can_drill && is_folder, |d| {
                            d.child(svg().path("icons/chevron-right.svg").size(px(12.)).text_color(t::ink_dim(dark)))
                        }),
                )
                .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).truncate().child(meta)),
        );

    div()
        .flex()
        .items_center()
        .gap(t::SPACE_3)
        .px(t::SPACE_4)
        .min_h(t::ROW_H)
        .py(t::SPACE_1)
        .when(!first, |d| d.border_t_1().border_color(t::glass_divider(dark)))
        .child(left)
        .child(
            div()
                .w(px(110.))
                .h(px(6.))
                .flex_shrink_0()
                .rounded_full()
                .bg(t::card_hi(dark))
                .child(div().h_full().rounded_full().w(relative(share.clamp(0.02, 1.))).bg(t::Metric::Disk.accent(dark))),
        )
        .child(
            div()
                .w(px(76.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .text_size(t::TEXT_ROW)
                .font_weight(FontWeight::MEDIUM)
                .font_features(t::tabular())
                .child(fmt_storage_bytes(item.allocated, whole_disk)),
        )
        .child(button(format!("storage-reveal-{kind}-{i}"), l("Reveal", "Vis i Finder"), false, dark, move |_, _| {
            crate::storage::reveal(&path_reveal)
        }))
        .when(allow_trash && !is_folder, |d| {
            d.child(button_destructive(
                format!("storage-trash-{kind}-{i}"),
                l("Move to Trash…", "Flytt til papirkurven…"),
                dark,
                move |window, cx| trash_storage_file(&trash_target, path_trash.clone(), bytes, window, cx),
            ))
        })
}

fn start_dup_scan(this: &Entity<TideGaugeView>, path: std::path::PathBuf, cx: &mut App) {
    let scan = crate::duplicates::start(path);
    this.update(cx, |v, cx| {
        v.tools.dup_scan = Some(scan);
        v.tools.dup_selected.clear();
        v.tools.message = None;
        cx.notify();
    });
    let poller = this.clone();
    cx.spawn(async move |cx| loop {
        smol::Timer::after(std::time::Duration::from_millis(300)).await;
        let finished = poller.update(cx, |v, cx| {
            let Some(s) = &v.tools.dup_scan else { return true };
            let rep = s.progress.lock().unwrap();
            let done = rep.finished;
            if done && v.tools.dup_selected.is_empty() {
                // Default-tick extra copies (index 1..) while pinning index 0 as Keep.
                for g in &rep.groups {
                    for f in g.files.iter().skip(1) {
                        v.tools.dup_selected.insert(f.path.clone());
                    }
                }
            }
            cx.notify();
            done
        });
        if finished {
            break;
        }
    })
    .detach();
}

fn trash_selected_duplicates(
    this: &Entity<TideGaugeView>,
    paths: Vec<(std::path::PathBuf, u64)>,
    window: &mut Window,
    cx: &mut App,
) {
    if paths.is_empty() {
        return;
    }
    let total_bytes: u64 = paths.iter().map(|(_, b)| *b).sum();
    let detail = format!(
        "{} · {}\n{}",
        crate::locale::count(paths.len() as u64, "duplicate copy", "duplicate copies", "duplikatkopi", "duplikatkopier"),
        crate::engine::fmt_bytes(total_bytes as f64),
        l(
            "Moves selected extra copies to the Trash. At least one copy of every file stays untouched, and you can put them back from Cleanup → Recently removed.",
            "Flytter valgte ekstrakopier til papirkurven. Minst én kopi av hver fil blir liggende, og du kan legge dem tilbake fra Opprydding → Nylig fjernet."
        )
    );
    let answer = window.prompt(
        PromptLevel::Warning,
        &format!("{}?", l("Move duplicates to Trash", "Flytt duplikater til papirkurven")),
        Some(&detail),
        &[l("Cancel", "Avbryt"), l("Move to Trash", "Flytt til papirkurven")],
        cx,
    );
    let target = this.clone();
    cx.spawn(async move |cx| {
        if answer.await != Ok(1) {
            return;
        }
        let items = paths.clone();
        let res = smol::unblock(move || {
            let Some(home) = crate::cleanup::gate::home() else {
                return Err(l("Could not determine the home folder.", "Fant ikke hjemmemappen.").to_string());
            };
            let mut moved = Vec::new();
            let mut removed_records = Vec::new();
            let mut bytes_sum = 0u64;
            for (p, b) in items {
                if crate::cleanup::gate::validate(&p, &home).is_err() {
                    continue;
                }
                if let Ok(trashed) = crate::move_to_applications::trash_returning_url(&p) {
                    bytes_sum = bytes_sum.saturating_add(b);
                    moved.push(p.clone());
                    removed_records.push(crate::cleanup::history::RemovedPath { original: p, trashed });
                }
            }
            if !removed_records.is_empty() {
                let title = crate::locale::count(
                    removed_records.len() as u64,
                    "duplicate file",
                    "duplicate files",
                    "duplikatfil",
                    "duplikatfiler",
                );
                let orig_paths = removed_records.iter().map(|r| r.original.clone()).collect();
                let _ = crate::cleanup::history::append(crate::cleanup::history::Record {
                    id: crate::cleanup::history::new_id("duplicates"),
                    title,
                    category: l("Duplicates", "Duplikater").to_string(),
                    bytes: bytes_sum,
                    removed_at: crate::cleanup::now(),
                    kind: crate::cleanup::history::RecordKind::Trashed,
                    paths: removed_records,
                    original_paths: orig_paths,
                    restored: false,
                    backup_id: None,
                    backup_dir: None,
                    backup_files: Vec::new(),
                });
            }
            Ok::<(Vec<std::path::PathBuf>, u64), String>((moved, bytes_sum))
        })
        .await;
        target.update(cx, |v, cx| {
            match res {
                Ok((moved, bytes)) => {
                    let moved_set: HashSet<std::path::PathBuf> = moved.iter().cloned().collect();
                    for p in &moved {
                        v.tools.dup_selected.remove(p);
                    }
                    if let Some(scan) = &v.tools.dup_scan {
                        if let Ok(mut rep) = scan.progress.lock() {
                            for g in &mut rep.groups {
                                g.files.retain(|f| !moved_set.contains(&f.path));
                            }
                            rep.groups.retain(|g| g.files.len() >= 2);
                        }
                    }
                    v.tools.message = Some(format!(
                        "{}: {} ({})",
                        l("Moved to the Trash", "Flyttet til papirkurven"),
                        crate::locale::count(moved.len() as u64, "file", "files", "fil", "filer"),
                        crate::engine::fmt_bytes(bytes as f64)
                    ));
                }
                Err(e) => v.tools.message = Some(e),
            }
            cx.notify();
        });
    })
    .detach();
}

fn evict_cloud_file_action(
    this: &Entity<TideGaugeView>,
    path: std::path::PathBuf,
    bytes: u64,
    window: &mut Window,
    cx: &mut App,
) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let detail = format!(
        "{} · {}\n{}",
        crate::engine::fmt_bytes(bytes as f64),
        crate::processes::path_summary(&path.display().to_string()),
        l(
            "Removes the local copy to free disk space. Your file stays safely in iCloud Drive and downloads automatically when opened.",
            "Fjerner den lokale kopien for å frigjøre diskplass. Filen blir liggende trygt i iCloud Drive og lastes ned automatisk når du åpner den."
        )
    );
    let answer = window.prompt(
        PromptLevel::Info,
        &format!("{} {name}?", l("Make online-only", "Gjør tilgjengelig kun i skyen")),
        Some(&detail),
        &[l("Cancel", "Avbryt"), l("Make online-only", "Gjør tilgjengelig kun i skyen")],
        cx,
    );
    let target = this.clone();
    cx.spawn(async move |cx| {
        if answer.await != Ok(1) {
            return;
        }
        let p = path.clone();
        let res = smol::unblock(move || crate::cloud_storage::evict_icloud_file(&p)).await;
        target.update(cx, |v, cx| {
            match res {
                Ok(()) => {
                    if let Some(inv) = &mut v.tools.cloud {
                        inv.remove_file(&path);
                    }
                    v.tools.message = Some(format!(
                        "{}: {name} ({})",
                        l("Removed local copy", "Fjernet lokal kopi"),
                        crate::engine::fmt_bytes(bytes as f64)
                    ));
                }
                Err(e) => v.tools.message = Some(e),
            }
            cx.notify();
        });
    })
    .detach();
}

fn duplicates_view(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);
    let rep = view
        .tools
        .dup_scan
        .as_ref()
        .map(|s| s.progress.lock().unwrap().clone());
    let scanning = rep.as_ref().is_some_and(|r| !r.finished);
    if !scanning {
        let mut picks = div().flex().flex_wrap().gap(t::SPACE_2);
        for (i, (icon, label, path)) in quick_folders().into_iter().enumerate() {
            let target = this.clone();
            let selected = rep.as_ref().is_some_and(|r| r.root == path);
            picks = picks.child(
                div()
                    .id(SharedString::from(format!("dup-pick-{i}")))
                    .role(Role::Button)
                    .aria_label(label)
                    .tab_index(0)
                    .h(t::CONTROL_H)
                    .px(t::SPACE_3)
                    .flex()
                    .items_center()
                    .gap(t::SPACE_2)
                    .rounded(t::RADIUS_CONTROL)
                    .border_1()
                    .border_color(if selected { t::accent(dark) } else { t::line(dark) })
                    .when(selected, |d| d.bg(t::accent(dark).opacity(0.12)))
                    .hover(|d| d.bg(t::card_hi(dark)))
                    .cursor_pointer()
                    .text_size(t::TEXT_BODY)
                    .child(svg().path(icon).size(px(13.)).text_color(t::ink_dim(dark)))
                    .child(label)
                    .on_click(move |_, _, cx| start_dup_scan(&target, path.clone(), cx)),
            );
        }
        body = body.child(picks);
    }
    let Some(r) = rep else {
        return body.child(empty_state(
            "icons/copy.svg",
            t::accent(dark),
            l("Find exact duplicate files", "Finn eksakte duplikatfiler").into(),
            l("Pick a folder above to compare files (1 MB or larger) by exact SHA-256 hash. Hard links and cloud placeholders are skipped.", "Velg en mappe over for å sammenligne filer (1 MB eller større) med eksakt SHA-256. Harde lenker og skyplassholdere hoppes over.").into(),
            dark,
        ));
    };
    if let Some(err) = &r.error {
        return body.child(sub(err.clone()).text_color(t::warn(dark)));
    }
    if !r.finished {
        return body.child(
            card(dark).child(
                sub(format!(
                    "{} · {}",
                    l("Scanning for exact duplicates…", "Søker etter eksakte duplikater…"),
                    crate::locale::count(r.scanned_files, "file checked", "files checked", "fil sjekket", "filer sjekket")
                ))
                .text_color(t::ink_dim(dark)),
            ),
        );
    }
    if r.groups.is_empty() {
        return body.child(empty_state(
            "icons/copy.svg",
            t::ok(dark),
            l("No exact duplicates found", "Ingen eksakte duplikater funnet").into(),
            format!(
                "{} · {}",
                crate::processes::path_summary(&r.root.display().to_string()),
                crate::locale::count(r.scanned_files, "file checked", "files checked", "fil sjekket", "filer sjekket")
            ),
            dark,
        ));
    }

    // Collect safely trashable selected copies (strictly enforcing keep-at-least-one per group).
    let mut selected_pairs: Vec<(std::path::PathBuf, u64)> = Vec::new();
    for g in &r.groups {
        if crate::duplicates::can_trash_selection(g, &view.tools.dup_selected) {
            for f in &g.files {
                if view.tools.dup_selected.contains(&f.path) {
                    selected_pairs.push((f.path.clone(), g.bytes));
                }
            }
        }
    }
    let sel_bytes: u64 = selected_pairs.iter().map(|(_, b)| *b).sum();
    let trash_target = this.clone();
    let trash_items = selected_pairs.clone();
    body = body.child(
        card(dark)
            .flex_row()
            .items_center()
            .justify_between()
            .gap(t::SPACE_3)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(t::SPACE_1)
                    .child(
                        div()
                            .text_size(t::TEXT_ROW)
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!(
                                "{} · {} {}",
                                crate::locale::count(r.groups.len() as u64, "duplicate group", "duplicate groups", "duplikatgruppe", "duplikatgrupper"),
                                crate::engine::fmt_bytes(r.total_reclaimable() as f64),
                                l("reclaimable", "kan frigjøres")
                            )),
                    )
                    .child(
                        sub(l(
                            "One original copy in each group stays protected as Keep.",
                            "Én originalkopi i hver gruppe forblir beskyttet som Behold."
                        ))
                        .text_color(t::ink_dim(dark)),
                    ),
            )
            .when(!trash_items.is_empty(), |d| {
                d.child(button_destructive(
                    "dup-trash-all",
                    format!(
                        "{} ({})…",
                        l("Move to Trash", "Flytt til papirkurven"),
                        crate::engine::fmt_bytes(sel_bytes as f64)
                    ),
                    dark,
                    move |window, cx| trash_selected_duplicates(&trash_target, trash_items.clone(), window, cx),
                ))
            }),
    );

    let now = crate::cleanup::now();
    for (gi, g) in r.groups.iter().take(40).enumerate() {
        let checked_in_group = g.files.iter().filter(|f| view.tools.dup_selected.contains(&f.path)).count();
        let mut group_card = card(dark).p_0().py_1().gap_0().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(t::SPACE_4)
                .py(t::SPACE_2)
                .child(
                    div()
                        .text_size(t::TEXT_BODY)
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!(
                            "{} × {} · {}",
                            g.files.len(),
                            crate::engine::fmt_bytes(g.bytes as f64),
                            g.files
                                .first()
                                .and_then(|f| f.path.file_name())
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        )),
                )
                .child(
                    div()
                        .text_size(t::TEXT_CAPTION)
                        .text_color(t::ink_dim(dark))
                        .child(format!("{} {}", l("Hash", "Sjekksum"), g.hash)),
                ),
        );
        for (fi, f) in g.files.iter().enumerate() {
            let is_checked = view.tools.dup_selected.contains(&f.path);
            // Enforce keep-at-least-one invariant: block checking the last unchecked copy.
            let is_last_kept = !is_checked && checked_in_group + 1 >= g.files.len();
            let toggle_path = f.path.clone();
            let reveal_path = f.path.clone();
            let target = this.clone();
            let short = crate::processes::path_summary(&f.path.display().to_string());
            let age = f.mtime.map(|m| crate::cleanup_panel::ago(m, now)).unwrap_or_default();
            let cb = checkbox(
                format!("dup-cb-{gi}-{fi}"),
                short.clone(),
                if is_checked { Check::On } else { Check::Off },
                !is_last_kept,
                is_last_kept.then(|| {
                    l("At least one copy must be kept.", "Minst én kopi må beholdes.").to_string()
                }),
                dark,
                move |_, cx| {
                    target.update(cx, |v, cx| {
                        if !v.tools.dup_selected.remove(&toggle_path) {
                            v.tools.dup_selected.insert(toggle_path.clone());
                        }
                        cx.notify();
                    });
                },
            );
            group_card = group_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(t::SPACE_3)
                    .px(t::SPACE_4)
                    .min_h(t::ROW_H)
                    .py(t::SPACE_1)
                    .border_t_1()
                    .border_color(t::glass_divider(dark))
                    .child(cb)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_size(t::TEXT_ROW).truncate().child(short))
                            .when(!age.is_empty(), |d| {
                                d.child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).child(age))
                            }),
                    )
                    .when(!is_checked, |d| {
                        d.child(crate::ui::chip(l("Keep", "Behold"), Some(t::ok(dark)), dark))
                    })
                    .child(button(format!("dup-reveal-{gi}-{fi}"), l("Reveal", "Vis i Finder"), false, dark, move |_, _| {
                        crate::storage::reveal(&reveal_path)
                    })),
            );
        }
        body = body.child(group_card);
    }
    body
}

fn cloud_view(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);
    if view.tools.cloud_busy {
        return body.child(sub(l("Scanning locally downloaded cloud files…", "Skanner lokalt nedlastede skyfiler…")).text_color(t::ink_dim(dark)));
    }
    let Some(inv) = &view.tools.cloud else {
        return body;
    };
    if let Some(err) = &inv.error {
        return body.child(sub(err.clone()).text_color(t::warn(dark)));
    }
    if inv.providers.is_empty() {
        return body.child(empty_state(
            "icons/cloud.svg",
            t::accent(dark),
            l("No cloud storage folders found", "Ingen skylagringsmapper funnet").into(),
            l("Checked iCloud Drive and ~/Library/CloudStorage.", "Sjekket iCloud Drive og ~/Library/CloudStorage.").into(),
            dark,
        ));
    }

    let mut summary_row = div().flex().flex_wrap().gap(t::SPACE_2);
    for (i, p) in inv.providers.iter().enumerate() {
        let root = p.root.clone();
        summary_row = summary_row.child(
            card(dark)
                .flex_row()
                .items_center()
                .gap(t::SPACE_3)
                .child(crate::ui::glyph_tile("icons/cloud.svg", dark))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(t::TEXT_ROW).font_weight(FontWeight::MEDIUM).child(p.name.clone()))
                        .child(
                            div()
                                .text_size(t::TEXT_SMALL)
                                .text_color(t::ink_dim(dark))
                                .child(format!(
                                    "{} · {}",
                                    crate::engine::fmt_bytes(p.local_bytes as f64),
                                    crate::locale::count(p.local_files, "local file", "local files", "lokal fil", "lokale filer")
                                )),
                        ),
                )
                .child(button(format!("cloud-prov-{i}"), l("Reveal", "Vis i Finder"), false, dark, move |_, _| {
                    crate::storage::reveal(&root)
                })),
        );
    }
    body = body.child(summary_row);

    if inv.files.is_empty() {
        return body.child(empty_state(
            "icons/cloud-off.svg",
            t::ok(dark),
            l("No large local cloud copies found", "Ingen store lokale skykopier funnet").into(),
            l("Files smaller than 1 MB or already online-only are skipped without downloading anything.", "Filer mindre enn 1 MB eller som allerede bare er i skyen hoppes over uten å laste ned noe.").into(),
            dark,
        ));
    }

    let now = crate::cleanup::now();
    let largest = inv.files.iter().map(|f| f.allocated).max().unwrap_or(1);
    body = body.child(crate::ui::section_header(
        l("Largest local cloud files", "Største lokale skyfiler"),
        &format!(
            "{} · {}",
            crate::locale::count(inv.files.len() as u64, "file", "files", "fil", "filer"),
            crate::engine::fmt_bytes(inv.total_local_bytes as f64)
        ),
        dark,
    ));
    let mut list = card(dark).p_0().py_1().gap_0();
    for (i, f) in inv.files.iter().take(60).enumerate() {
        let name = f
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| f.path.display().to_string());
        let age = f.mtime.map(|m| crate::cleanup_panel::ago(m, now)).unwrap_or_default();
        let meta = if age.is_empty() {
            format!("{} · {}", f.provider, crate::processes::path_summary(&f.path.parent().map(|p| p.display().to_string()).unwrap_or_default()))
        } else {
            format!("{} · {age}", f.provider)
        };
        let share = f.allocated as f32 / largest.max(1) as f32;
        let reveal_path = f.path.clone();
        let evict_path = f.path.clone();
        let bytes = f.allocated;
        let target = this.clone();
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(t::SPACE_3)
                .px(t::SPACE_4)
                .min_h(t::ROW_H)
                .py(t::SPACE_1)
                .when(i > 0, |d| d.border_t_1().border_color(t::glass_divider(dark)))
                .child(crate::ui::glyph_tile("icons/cloud.svg", dark))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().text_size(t::TEXT_ROW).truncate().child(name))
                        .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).truncate().child(meta)),
                )
                .child(
                    div()
                        .w(px(100.))
                        .h(px(6.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(t::card_hi(dark))
                        .child(div().h_full().rounded_full().w(relative(share.clamp(0.02, 1.))).bg(t::Metric::Network.accent(dark))),
                )
                .child(
                    div()
                        .w(px(76.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .text_size(t::TEXT_ROW)
                        .font_weight(FontWeight::MEDIUM)
                        .child(crate::engine::fmt_bytes(f.allocated as f64)),
                )
                .child(button(format!("cloud-reveal-{i}"), l("Reveal", "Vis i Finder"), false, dark, move |_, _| {
                    crate::storage::reveal(&reveal_path)
                }))
                .when(f.can_evict, |d| {
                    d.child(button(
                        format!("cloud-evict-{i}"),
                        l("Make online-only…", "Kun i skyen…"),
                        false,
                        dark,
                        move |window, cx| evict_cloud_file_action(&target, evict_path.clone(), bytes, window, cx),
                    ))
                }),
        );
    }
    body.child(list)
}

fn storage(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let data = view
        .tools
        .scan
        .as_ref()
        .map(|s| s.progress.lock().unwrap().clone());
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);

    // Mode switcher is always accessible at top (so Cloud & Duplicates work immediately).
    let mut mode_bar = segment_group("storage-view-mode", l("Storage view", "Lagringsvisning"), dark);
    for (mode, label) in [
        (StorageView::Map, l("Storage Map", "Lagringskart")),
        (StorageView::List, l("List", "Liste")),
        (StorageView::LargeOld, l("Large & old", "Store og gamle")),
        (StorageView::Duplicates, l("Duplicates", "Duplikater")),
        (StorageView::Cloud, l("Cloud", "Skylagring")),
    ] {
        let target = this.clone();
        mode_bar = mode_bar.child(segment(
            format!("storage-mode-{mode:?}"),
            label,
            view.tools.storage_view == mode,
            dark,
            t::accent(dark),
            move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.storage_view = mode;
                    cx.notify();
                });
                if mode == StorageView::Cloud && target.read(cx).tools.cloud.is_none() {
                    refresh_cloud(&target, cx);
                }
            },
        ));
    }
    body = body.child(mode_bar);

    match view.tools.storage_view {
        StorageView::Duplicates => return body.child(duplicates_view(view, dark, this)),
        StorageView::Cloud => return body.child(cloud_view(view, dark, this)),
        _ => {}
    }

    let scanning = data.as_ref().is_some_and(|d| !d.finished);
    let liquid = t::is_liquid_glass();
    if !scanning {
        if !view.tools.mounted_volumes.is_empty() {
            let selected_is_aux = data.as_ref().is_some_and(|d| {
                view.tools
                    .mounted_volumes
                    .iter()
                    .any(|v| v.path == d.root && v.is_auxiliary())
            });
            let show_aux = view.tools.storage_show_aux_disks || selected_is_aux;
            let aux_count = view
                .tools
                .mounted_volumes
                .iter()
                .filter(|v| v.is_auxiliary())
                .count();
            let mut disks_row = div().flex().flex_wrap().items_center().gap(t::SPACE_2);
            for (i, vol) in view.tools.mounted_volumes.iter().enumerate() {
                if vol.is_auxiliary() && !show_aux {
                    continue;
                }
                let target = this.clone();
                let path = vol.path.clone();
                let selected = data.as_ref().is_some_and(|d| d.root == vol.path);
                let used = vol.capacity.used_allocated();
                let total = vol.capacity.total.max(1);
                let frac = (used as f32 / total as f32).clamp(0.02, 1.0);
                let usage = format!(
                    "{} / {}",
                    crate::engine::fmt_disk_bytes(used as f64),
                    crate::engine::fmt_disk_bytes(vol.capacity.total as f64)
                );
                let aria = format!("{} · {}", vol.name, usage);
                disks_row = disks_row.child(
                    div()
                        .id(SharedString::from(format!("storage-disk-{i}")))
                        .role(Role::Button)
                        .aria_label(aria)
                        .tab_index(0)
                        .min_w(px(184.))
                        .px(t::SPACE_3)
                        .py(t::SPACE_2)
                        .flex()
                        .flex_col()
                        .gap(t::SPACE_1)
                        .rounded(if liquid { t::RADIUS_CARD } else { t::RADIUS_CONTROL })
                        .border_1()
                        .border_color(if selected {
                            if liquid { t::glass_rim(dark) } else { t::accent(dark) }
                        } else {
                            t::glass_border(dark)
                        })
                        .bg(if selected {
                            t::glass_active_fill(dark, t::accent(dark), false)
                        } else {
                            t::glass_card_fill(dark)
                        })
                        .shadow(if liquid { t::glass_card_shadows(dark) } else { Vec::new() })
                        .hover(move |d| d.bg(t::glass_hover(dark)))
                        .cursor_pointer()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(t::SPACE_2)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(t::SPACE_2)
                                        .min_w_0()
                                        .child(
                                            svg()
                                                .path("icons/hard-drive.svg")
                                                .size(px(13.))
                                                .flex_shrink_0()
                                                .text_color(if selected {
                                                    t::accent(dark)
                                                } else {
                                                    t::Metric::Disk.accent(dark)
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_size(t::TEXT_BODY)
                                                .font_weight(FontWeight::MEDIUM)
                                                .truncate()
                                                .child(vol.name.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(t::TEXT_CAPTION)
                                        .font_features(t::tabular())
                                        .text_color(t::ink_dim(dark))
                                        .child(usage),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.))
                                .rounded_full()
                                .bg(t::card_hi(dark))
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .w(relative(frac))
                                        .bg(t::Metric::Disk.accent(dark)),
                                ),
                        )
                        .on_click({
                            let (target, path) = (target.clone(), path.clone());
                            move |_, _, cx| scan_folder(&target, path.clone(), cx)
                        })
                        .capture_key_down(move |event, window, cx| {
                            if crate::controls::is_activation_key(&event.keystroke) {
                                window.prevent_default();
                                scan_folder(&target, path.clone(), cx);
                                cx.stop_propagation();
                            }
                        }),
                );
            }
            if aux_count > 0 && !selected_is_aux {
                let toggle_target = this.clone();
                let label = if view.tools.storage_show_aux_disks {
                    l("Hide", "Skjul").to_string()
                } else {
                    format!(
                        "+{}",
                        crate::locale::count(
                            aux_count as u64,
                            "disk image",
                            "disk images",
                            "diskbilde",
                            "diskbilder"
                        )
                    )
                };
                disks_row = disks_row.child(button(
                    "storage-toggle-aux-disks",
                    label,
                    view.tools.storage_show_aux_disks,
                    dark,
                    move |_, cx| {
                        toggle_target.update(cx, |v, cx| {
                            v.tools.storage_show_aux_disks = !v.tools.storage_show_aux_disks;
                            cx.notify();
                        });
                    },
                ));
            }
            body = body.child(disks_row);
        }
        let mut picks = div().flex().flex_wrap().gap(t::SPACE_2);
        for (i, (icon, label, path)) in quick_folders().into_iter().enumerate() {
            let target = this.clone();
            let selected = data.as_ref().is_some_and(|d| d.root == path);
            picks = picks.child(
                div()
                    .id(SharedString::from(format!("storage-pick-{i}")))
                    .role(Role::Button)
                    .aria_label(label)
                    .tab_index(0)
                    .h(t::CONTROL_H)
                    .px(t::SPACE_3)
                    .flex()
                    .items_center()
                    .gap(t::SPACE_2)
                    .when(liquid, |d| d.rounded_full().shadow(t::glass_pill_shadows(dark)))
                    .when(!liquid, |d| d.rounded(t::RADIUS_CONTROL))
                    .border_1()
                    .border_color(if selected {
                        if liquid { t::glass_rim(dark) } else { t::accent(dark) }
                    } else {
                        t::glass_border(dark)
                    })
                    .bg(if selected {
                        t::glass_active_fill(dark, t::accent(dark), false)
                    } else if liquid {
                        if dark {
                            gpui_kit::white().opacity(0.06)
                        } else {
                            gpui_kit::white().opacity(0.72)
                        }
                        .into()
                    } else {
                        gpui_kit::transparent_black().into()
                    })
                    .hover(move |d| d.bg(t::glass_hover(dark)))
                    .cursor_pointer()
                    .text_size(t::TEXT_BODY)
                    .child(svg().path(icon).size(px(13.)).text_color(t::ink_dim(dark)))
                    .child(label)
                    .on_click({
                        let (target, path) = (target.clone(), path.clone());
                        move |_, _, cx| scan_folder(&target, path.clone(), cx)
                    })
                    .capture_key_down(move |event, window, cx| {
                        if crate::controls::is_activation_key(&event.keystroke) {
                            window.prevent_default();
                            scan_folder(&target, path.clone(), cx);
                            cx.stop_propagation();
                        }
                    }),
            );
        }
        body = body.child(picks);
    }
    if let Some(ready) = crate::cleanup::ready_fresh(1_000_000_000) {
        let to_cleanup = this.clone();
        body = body.child(
            card(dark)
                .flex_row()
                .items_center()
                .justify_between()
                .py(t::SPACE_2)
                .child(
                    sub(format!(
                        "{} {} {}",
                        crate::engine::fmt_disk_bytes(ready as f64),
                        l("ready to free", "klar til å frigjøres"),
                        l("in Cleanup.", "i Opprydding.")
                    ))
                    .text_color(t::ink_dim(dark)),
                )
                .child(button("storage-to-cleanup", l("Open Cleanup", "Åpne Opprydding"), false, dark, move |_, cx| {
                    open_page(&to_cleanup, Page::Cleanup, cx)
                })),
        );
    }
    let Some(d) = data else {
        return body.child(empty_state(
            Page::Storage.icon(),
            t::accent(dark),
            l("Pick a disk or folder to visualize", "Velg en disk eller mappe å visualisere").into(),
            l("Click Macintosh HD or an external drive above for a full-disk sunburst map, or pick any folder.", "Klikk Macintosh HD eller en ekstern disk over for et fullstendig diskkart, eller velg en hvilken som helst mappe.").into(),
            dark,
        ));
    };
    let status = if d.error.is_some() {
        l("Scan unavailable", "Skanning utilgjengelig")
    } else if d.cancelled {
        l("Cancelled — partial", "Avbrutt — delvis")
    } else if d.limited || d.errors > 0 || d.skipped > 0 {
        l("Partial inventory", "Delvis oversikt")
    } else if d.finished {
        l("Scan complete", "Skanning fullført")
    } else {
        l("Scanning…", "Skanner…")
    };
    let totals = match crate::storage::observed_totals(&d) {
        Some((files, allocated, _)) => format!(
            "{} · {}",
            crate::locale::count(files, "file", "files", "fil", "filer"),
            fmt_storage_bytes(allocated, d.whole_disk),
        ),
        None => status.to_string(),
    };
    let detail_tip = if d.errors > 0 || d.skipped > 0 {
        Some(format!(
            "{} · {} · {}",
            status,
            crate::locale::count(d.errors, "read error", "read errors", "lesefeil", "lesefeil"),
            crate::locale::count(
                d.skipped,
                "skipped entry",
                "skipped entries",
                "oppføring hoppet over",
                "oppføringer hoppet over"
            )
        ))
    } else {
        Some(status.to_string())
    };
    let current_dir = view
        .tools
        .storage_dir
        .as_ref()
        .filter(|p| p.starts_with(&d.root))
        .cloned()
        .unwrap_or_else(|| d.root.clone());
    let root_label = d.root_label();

    if let Some(error) = &d.error {
        body = body.child(sub(error.clone()).text_color(t::warn(dark)));
    }

    let now = crate::cleanup::now();
    let summary_chip = div()
        .id("storage-scan-summary")
        .text_size(t::TEXT_SMALL)
        .font_features(t::tabular())
        .text_color(t::ink_dim(dark))
        .when_some(detail_tip, |el, tip_text| el.tooltip(crate::controls::tip(tip_text, dark)))
        .child(if !d.finished {
            format!("{status} · {totals}")
        } else if d.errors > 0 {
            format!(
                "{totals} · {}",
                crate::locale::count(d.errors, "read error", "read errors", "lesefeil", "lesefeil")
            )
        } else {
            totals
        });

    match view.tools.storage_view {
        StorageView::Map => {
            let at_volume_root =
                d.whole_disk && current_dir == d.root && d.volume_capacity.is_some();
            let active_scale = view
                .tools
                .storage_sunburst_scale
                .unwrap_or_else(|| crate::sunburst::default_scale(&d));
            let mut map_kind_bar = segment_group("storage-map-kind", l("Map style", "Kartstil"), dark);
            for (kind, label) in [
                (StorageMapKind::Sunburst, l("Sunburst", "Solburst")),
                (StorageMapKind::Treemap, l("Treemap", "Flisekart")),
            ] {
                let target = this.clone();
                map_kind_bar = map_kind_bar.child(segment(
                    format!("storage-map-kind-{kind:?}"),
                    label,
                    view.tools.storage_map_kind == kind,
                    dark,
                    t::accent(dark),
                    move |_, cx| {
                        target.update(cx, |v, cx| {
                            v.tools.storage_map_kind = kind;
                            cx.notify();
                        });
                    },
                ));
            }
            let mut right_controls = div().flex().items_center().gap(t::SPACE_2);
            if view.tools.storage_map_kind == StorageMapKind::Sunburst && at_volume_root {
                let mut scale_bar = segment_group("storage-sunburst-scale", l("Scale", "Skala"), dark);
                for (scale_mode, label) in [
                    (crate::sunburst::ScaleMode::Fill, l("Fill", "Fyll")),
                    (crate::sunburst::ScaleMode::Disk, l("Disk", "Disk")),
                ] {
                    let target = this.clone();
                    scale_bar = scale_bar.child(segment(
                        format!("storage-scale-{scale_mode:?}"),
                        label,
                        active_scale == scale_mode,
                        dark,
                        t::accent(dark),
                        move |_, cx| {
                            target.update(cx, |v, cx| {
                                v.tools.storage_sunburst_scale = Some(scale_mode);
                                v.tools.storage_hover_seg = None;
                                cx.notify();
                            });
                        },
                    ));
                }
                right_controls = right_controls.child(scale_bar);
            }
            right_controls = right_controls.child(map_kind_bar);

            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(t::SPACE_2)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(t::SPACE_2)
                            .child(storage_breadcrumbs(&d.root, &root_label, &current_dir, dark, this.clone()))
                            .child(summary_chip),
                    )
                    .child(right_controls),
            );
            let children = d.children_of(&current_dir);
            if children.is_empty() && !(d.whole_disk && current_dir == d.root && d.volume_capacity.is_some()) {
                body = body.child(empty_state(
                    Page::Storage.icon(),
                    t::accent(dark),
                    if !d.finished {
                        l("Scanning disk…", "Skanner disk…").into()
                    } else {
                        l("Nothing inside this folder", "Ingenting i denne mappen").into()
                    },
                    if !d.finished {
                        l("Top folders will appear here as the scan progresses.", "De største mappene dukker opp her etter hvert som skanningen går.").into()
                    } else {
                        l("Choose a parent folder above or pick another location.", "Velg en overordnet mappe over eller et annet sted.").into()
                    },
                    dark,
                ));
            } else {
                match view.tools.storage_map_kind {
                    StorageMapKind::Sunburst => {
                        body = body.child(storage_sunburst(view, &d, &current_dir, dark, this.clone()));
                    }
                    StorageMapKind::Treemap => {
                        body = body.child(storage_treemap(children, d.whole_disk, dark, this.clone()));
                    }
                }
                if !children.is_empty() {
                    let largest = children.iter().map(|i| i.allocated).max().unwrap_or(1);
                    body = body.child(crate::ui::section_header(
                        l("Contents", "Innhold"),
                        &children.len().min(50).to_string(),
                        dark,
                    ));
                    let mut list = card(dark).p_0().py_1().gap_0();
                    for (i, item) in children.iter().take(50).enumerate() {
                        list = list.child(size_row(
                            i,
                            if item.is_dir { "folder" } else { "file" },
                            item,
                            largest,
                            now,
                            d.whole_disk,
                            d.finished,
                            true,
                            i == 0,
                            dark,
                            this.clone(),
                        ));
                    }
                    body = body.child(list);
                }
            }
        }
        StorageView::List => {
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(t::SPACE_2)
                    .child(storage_breadcrumbs(&d.root, &root_label, &current_dir, dark, this.clone()))
                    .child(summary_chip),
            );
            let children = d.children_of(&current_dir);
            if !children.is_empty() {
                let largest = children.iter().map(|i| i.allocated).max().unwrap_or(1);
                body = body.child(crate::ui::section_header(
                    l("Folders & files", "Mapper og filer"),
                    &children.len().min(50).to_string(),
                    dark,
                ));
                let mut list = card(dark).p_0().py_1().gap_0();
                for (i, item) in children.iter().take(50).enumerate() {
                    list = list.child(size_row(
                        i,
                        if item.is_dir { "folder" } else { "file" },
                        item,
                        largest,
                        now,
                        d.whole_disk,
                        d.finished,
                        true,
                        i == 0,
                        dark,
                        this.clone(),
                    ));
                }
                body = body.child(list);
            }
            if current_dir == d.root && !d.largest.is_empty() {
                let largest = d.largest.iter().map(|i| i.allocated).max().unwrap_or(1);
                body = body.child(crate::ui::section_header(
                    l("Largest files", "Største filer"),
                    &d.largest.len().min(50).to_string(),
                    dark,
                ));
                let mut list = card(dark).p_0().py_1().gap_0();
                for (i, item) in d.largest.iter().take(50).enumerate() {
                    list = list.child(size_row(
                        i,
                        "largest",
                        item,
                        largest,
                        now,
                        d.whole_disk,
                        false,
                        true,
                        i == 0,
                        dark,
                        this.clone(),
                    ));
                }
                body = body.child(list);
            }
        }
        StorageView::LargeOld => {
            let mut filters = segment_group("storage-large-filter", l("Filter files", "Filtrer filer"), dark);
            for (flt, label) in [
                (LargeOldFilter::All, l("All", "Alle")),
                (LargeOldFilter::OlderSixMonths, l("Older than 6 months", "Eldre enn 6 måneder")),
                (LargeOldFilter::Installers, l("Installers", "Installasjonsfiler")),
                (LargeOldFilter::MediaArchives, l("Media & archives", "Media og arkiver")),
            ] {
                let target = this.clone();
                filters = filters.child(segment(
                    format!("storage-flt-{flt:?}"),
                    label,
                    view.tools.storage_filter == flt,
                    dark,
                    t::accent(dark),
                    move |_, cx| {
                        target.update(cx, |v, cx| {
                            v.tools.storage_filter = flt;
                            cx.notify();
                        });
                    },
                ));
            }
            body = body.child(filters);
            let six_months = 180 * 86_400;
            let filtered: Vec<&crate::storage::Item> = d
                .largest
                .iter()
                .filter(|item| match view.tools.storage_filter {
                    LargeOldFilter::All => true,
                    LargeOldFilter::OlderSixMonths => item.mtime.is_some_and(|t| now - t >= six_months),
                    LargeOldFilter::Installers => crate::storage::is_installer(&item.path),
                    LargeOldFilter::MediaArchives => crate::storage::is_media_or_archive(&item.path),
                })
                .collect();
            if filtered.is_empty() {
                body = body.child(empty_state(
                    Page::Storage.icon(),
                    t::accent(dark),
                    l("No matching files", "Ingen treff").into(),
                    l("Try a different filter or scan a broader folder.", "Prøv et annet filter eller skann en større mappe.").into(),
                    dark,
                ));
            } else {
                let largest = filtered.iter().map(|i| i.allocated).max().unwrap_or(1);
                let total_bytes: u64 = filtered.iter().map(|i| i.allocated).sum();
                body = body.child(crate::ui::section_header(
                    l("Large & old files", "Store og gamle filer"),
                    &format!(
                        "{} · {}",
                        crate::locale::count(filtered.len() as u64, "file", "files", "fil", "filer"),
                        fmt_storage_bytes(total_bytes, d.whole_disk)
                    ),
                    dark,
                ));
                let mut list = card(dark).p_0().py_1().gap_0();
                for (i, item) in filtered.iter().take(60).enumerate() {
                    list = list.child(size_row(
                        i,
                        "largeold",
                        item,
                        largest,
                        now,
                        d.whole_disk,
                        false,
                        true,
                        i == 0,
                        dark,
                        this.clone(),
                    ));
                }
                body = body.child(list);
            }
        }
        StorageView::Duplicates | StorageView::Cloud => {}
    }
    body
}

fn refresh_packages(this: &Entity<TideGaugeView>, updates: bool, cx: &mut App) {
    if this.read(cx).tools.packages_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.packages_busy = true;
        v.tools.message = None;
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let (inventory, last_used) = smol::unblock(move || {
            let inv = crate::packages::scan(updates);
            let apps: Vec<std::path::PathBuf> = inv
                .items
                .iter()
                .filter(|p| p.source == crate::packages::Source::App)
                .map(|p| p.path.clone())
                .collect();
            let lu = crate::cleanup::uninstall::last_used_batch(&apps);
            (inv, lu)
        })
        .await;
        this.update(cx, |v, cx| {
            v.tools.packages = Some(inventory);
            v.tools.app_last_used = last_used;
            v.tools.app_details.clear();
            v.tools.app_leftover_excluded.clear();
            v.tools.app_inspecting = None;
            v.tools.packages_busy = false;
            v.tools.package_limit = LIST_STEP;
            cx.notify();
        });
    })
    .detach();
}

fn inspect_app_async(this: &Entity<TideGaugeView>, app_path: std::path::PathBuf, cx: &mut App) {
    if this.read(cx).tools.app_details.contains_key(&app_path)
        || this.read(cx).tools.app_inspecting.as_ref() == Some(&app_path)
    {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.app_inspecting = Some(app_path.clone());
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let p = app_path.clone();
        let details = smol::unblock(move || {
            let home = crate::cleanup::gate::home().unwrap_or_default();
            crate::cleanup::uninstall::inspect_app(&p, &home)
        })
        .await;
        this.update(cx, |v, cx| {
            if v.tools.app_inspecting.as_ref() == Some(&app_path) {
                v.tools.app_inspecting = None;
            }
            v.tools.app_last_used.insert(app_path.clone(), details.last_used);
            v.tools.app_details.insert(app_path, details);
            cx.notify();
        });
    })
    .detach();
}

#[allow(clippy::too_many_arguments)]
fn app_manage_action(
    this: &Entity<TideGaugeView>,
    app_path: std::path::PathBuf,
    app_name: String,
    bundle_id: String,
    selected_leftovers: Vec<std::path::PathBuf>,
    reset_only: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if this.read(cx).tools.packages_busy {
        return;
    }
    let mut lines: Vec<String> = Vec::new();
    if !reset_only {
        lines.push(app_path.display().to_string());
    }
    for p in selected_leftovers.iter().take(10) {
        lines.push(crate::processes::path_summary(&p.display().to_string()));
    }
    if selected_leftovers.len() > 10 {
        lines.push(format!("+ {}", selected_leftovers.len() - 10));
    }
    lines.push(String::new());
    if reset_only {
        lines.push(
            l(
                "The app itself stays installed. Its selected settings, caches and support files go to the Trash, and you can put them back from Cleanup → Recently removed.",
                "Selve appen forblir installert. Valgte innstillinger, bufre og støttefiler flyttes til papirkurven, og du kan legge dem tilbake fra Opprydding → Nylig fjernet.",
            )
            .to_string(),
        );
    } else {
        lines.push(
            l(
                "The app and selected ~/Library items go to the Trash together. You can put them back from Cleanup → Recently removed.",
                "Appen og valgte elementer i ~/Library flyttes til papirkurven sammen. Du kan legge dem tilbake fra Opprydding → Nylig fjernet.",
            )
            .to_string(),
        );
    }
    let title = if reset_only {
        format!("{} {}?", l("Reset", "Nullstill"), app_name)
    } else {
        format!("{} {}?", l("Uninstall", "Avinstaller"), app_name)
    };
    let confirm_btn = if reset_only {
        l("Reset", "Nullstill")
    } else {
        l("Uninstall", "Avinstaller")
    };
    let answer = window.prompt(
        PromptLevel::Warning,
        &title,
        Some(&lines.join("\n")),
        &[l("Cancel", "Avbryt"), confirm_btn],
        cx,
    );
    let this = this.clone();
    cx.spawn(async move |cx| {
        if answer.await != Ok(1) {
            return;
        }
        this.update(cx, |v, cx| {
            v.tools.packages_busy = true;
            v.tools.message = None;
            cx.notify();
        });
        let p = app_path.clone();
        let id = bundle_id.clone();
        let leftovers = selected_leftovers.clone();
        let res = smol::unblock(move || {
            let Some(home) = crate::cleanup::gate::home() else {
                return Err(l("Could not determine the home folder.", "Fant ikke hjemmemappen.").to_string());
            };
            if reset_only {
                crate::cleanup::uninstall::reset_app(&p, &id, &leftovers, &home)
            } else {
                crate::cleanup::uninstall::uninstall_app(&p, &id, &leftovers, &home)
            }
        })
        .await;
        match res {
            Ok(report) => {
                let summary = format!(
                    "{}: {} ({})",
                    if reset_only {
                        l("Reset app data to Trash", "Appdata flyttet til papirkurven")
                    } else {
                        l("Uninstalled to Trash", "Avinstallert til papirkurven")
                    },
                    app_name,
                    crate::engine::fmt_disk_bytes(report.trashed_bytes as f64)
                );
                if reset_only {
                    let p2 = app_path.clone();
                    let fresh = smol::unblock(move || {
                        let home = crate::cleanup::gate::home().unwrap_or_default();
                        crate::cleanup::uninstall::inspect_app(&p2, &home)
                    })
                    .await;
                    this.update(cx, |v, cx| {
                        v.tools.packages_busy = false;
                        v.tools.app_details.insert(app_path, fresh);
                        v.tools.message = Some(summary);
                        cx.notify();
                    });
                } else {
                    let (inventory, last_used) = smol::unblock(|| {
                        let inv = crate::packages::scan(false);
                        let apps: Vec<std::path::PathBuf> = inv
                            .items
                            .iter()
                            .filter(|p| p.source == crate::packages::Source::App)
                            .map(|p| p.path.clone())
                            .collect();
                        let lu = crate::cleanup::uninstall::last_used_batch(&apps);
                        (inv, lu)
                    })
                    .await;
                    this.update(cx, |v, cx| {
                        v.tools.packages_busy = false;
                        v.tools.packages = Some(inventory);
                        v.tools.app_last_used = last_used;
                        v.tools.app_details.remove(&app_path);
                        v.tools.package_selected = None;
                        v.tools.message = Some(summary);
                        cx.notify();
                    });
                }
            }
            Err(e) => {
                this.update(cx, |v, cx| {
                    v.tools.packages_busy = false;
                    v.tools.message = Some(e);
                    cx.notify();
                });
            }
        }
    })
    .detach();
}

fn package_action(
    this: &Entity<TideGaugeView>,
    package: crate::packages::Package,
    remove: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if this.read(cx).tools.packages_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.tools.packages_busy = true;
        cx.notify();
    });
    let detail=format!("{} · {} · {}\n{}\n\n{}\n{}",package.name,package.version,package.source.label(),package.path.display(),
        l("The owning package manager will act on this one item. Dependency changes and lifecycle scripts may run. Removal can break tools that depend on this package; there is no automatic rollback.","Den tilhørende pakkebehandleren utfører handlingen på dette ene elementet. Avhengigheter kan endres og livssyklusskript kjøres. Fjerning kan ødelegge verktøy som avhenger av pakken; det finnes ingen automatisk tilbakerulling."),
        l("No elevated privileges, force removal, data cleanup or project dependencies. A failed or interrupted operation may need repair with the package manager.","Ingen forhøyede rettigheter, tvungen fjerning, dataopprydding eller prosjektavhengigheter. En mislykket eller avbrutt handling kan kreve reparasjon med pakkebehandleren."));
    let answer = window.prompt(
        PromptLevel::Warning,
        if remove {
            l("Remove this package?", "Fjerne denne pakken?")
        } else {
            l("Update this package?", "Oppdatere denne pakken?")
        },
        Some(&detail),
        &[
            l("Cancel", "Avbryt"),
            if remove {
                l("Remove", "Fjern")
            } else {
                l("Update", "Oppdater")
            },
        ],
        cx,
    );
    let this = this.clone();
    cx.spawn(async move |cx| {
        if answer.await != Ok(1) {
            this.update(cx, |v, cx| {
                v.tools.packages_busy = false;
                cx.notify();
            });
            return;
        }
        let result = smol::unblock(move || {
            crate::packages::act(
                &package,
                if remove {
                    crate::packages::Action::Remove
                } else {
                    crate::packages::Action::Update
                },
            )
        })
        .await;
        let inventory = smol::unblock(|| crate::packages::scan(false)).await;
        this.update(cx, |v, cx| {
            v.tools.packages_busy = false;
            v.tools.packages = Some(inventory);
            v.tools.package_limit = LIST_STEP;
            v.tools.message = Some(match result {
                Ok(s) | Err(s) => s,
            });
            cx.notify();
        });
    })
    .detach();
}

fn package_actions(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Vec<AnyElement> {
    let mut actions: Vec<AnyElement> = Vec::new();
    if !view.tools.packages_busy {
        for (updates, label) in [
            (false, l("Refresh installed", "Oppdater installerte")),
            (true, l("Check for updates", "Se etter oppdateringer")),
        ] {
            let target = this.clone();
            actions.push(button(
                format!("packages-refresh-{updates}"),
                label,
                false,
                dark,
                move |_, cx| refresh_packages(&target, updates, cx),
            ).into_any_element());
        }
    }
    actions
}

/// Rows a long list shows at first and adds with each "Show more".
pub(crate) const LIST_STEP: usize = 60;

fn package_key(p: &crate::packages::Package) -> String {
    format!("{:?}:{}:{}", p.source, p.name, p.path.display())
}

fn package_icon(p: &crate::packages::Package, dark: bool) -> AnyElement {
    use crate::packages::Source;
    match p.source {
        Source::App => crate::ui::bundle_icon(p.path.to_str(), dark),
        Source::BrewFormula => crate::ui::glyph_tile("icons/beer.svg", dark).into_any_element(),
        Source::BrewCask => crate::ui::glyph_tile("icons/package.svg", dark).into_any_element(),
        Source::Npm => crate::ui::glyph_tile("icons/hexagon.svg", dark).into_any_element(),
    }
}

/// A newer version than the one installed, when a check found one.
fn newer_version(p: &crate::packages::Package) -> Option<&str> {
    p.latest.as_deref().filter(|latest| *latest != p.version)
}

/// One quiet line saying some items were skipped; clicking it shows why.
fn skipped_note(page: Page, headline: String, reasons: &[String], open: bool, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let keyboard = this.clone();
    let toggle = move |this: &Entity<TideGaugeView>, cx: &mut App| {
        this.update(cx, |v, cx| {
            v.tools.skipped_open = if v.tools.skipped_open == Some(page) { None } else { Some(page) };
            cx.notify();
        });
    };
    div()
        .flex()
        .flex_col()
        .gap(t::SPACE_1)
        .child(
            div()
                .id(SharedString::from(format!("{}-skipped", page.key())))
                .role(Role::Button)
                .aria_label(SharedString::from(headline.clone()))
                .aria_expanded(open)
                .tab_index(0)
                .flex()
                .items_center()
                .gap(t::SPACE_1)
                .cursor_pointer()
                .text_size(t::TEXT_SMALL)
                .text_color(t::ink_dim(dark))
                .hover(|d| d.text_color(t::ink(dark)))
                .child(svg().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).size(px(11.)).text_color(t::ink_dim(dark)))
                .child(headline)
                .on_click({
                    let this = this.clone();
                    move |_, _, cx| toggle(&this, cx)
                })
                .capture_key_down(move |event, window, cx| {
                    if crate::controls::is_activation_key(&event.keystroke) {
                        window.prevent_default();
                        toggle(&keyboard, cx);
                        cx.stop_propagation();
                    }
                }),
        )
        .when(open, |d| {
            d.children(reasons.iter().map(|reason| {
                div().pl(t::SPACE_4).text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).child(reason.clone())
            }))
        })
}

/// "Show more" under a long list: adds another step of rows.
fn show_more(id: &'static str, hidden: usize, dark: bool, add: impl Fn(&mut App) + 'static) -> Div {
    div().flex().justify_center().pt(t::SPACE_1).child(button(
        id,
        format!("{} ({hidden})", l("Show more", "Vis flere")),
        false,
        dark,
        move |_, cx| add(cx),
    ))
}

fn packages(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    use crate::packages::Source;
    let mut body = div().flex().flex_col().gap(t::SECTION_GAP);
    if view.tools.packages_busy {
        body = body.child(sub(l(
            "Working… Other package actions are locked until this finishes.",
            "Arbeider… Andre pakkehandlinger er låst til dette er ferdig.",
        )).text_color(t::ink_dim(dark)));
    }
    let Some(inventory) = &view.tools.packages else {
        return body.child(empty_state(
            Page::Packages.icon(),
            t::accent(dark),
            l("Inventory not loaded", "Oversikten er ikke lastet").into(),
            l(
                "Choose Refresh installed to load the inventory. Nothing has been changed.",
                "Velg Oppdater installerte for å laste oversikten. Ingenting er endret.",
            )
            .into(),
            dark,
        ));
    };
    // Skipped items are worth knowing, not alarming: one quiet line.
    if !inventory.warnings.is_empty() {
        body = body.child(skipped_note(
            Page::Packages,
            crate::locale::count(
                inventory.warnings.len() as u64,
                "item was skipped",
                "items were skipped",
                "element ble hoppet over",
                "elementer ble hoppet over",
            ),
            &inventory.warnings,
            view.tools.skipped_open == Some(Page::Packages),
            dark,
            this.clone(),
        ));
    }
    let mut sources = segment_group("package-sources", l("Package source", "Pakkekilde"), dark);
    for (i, source) in [None, Some(Source::App), Some(Source::BrewFormula), Some(Source::BrewCask), Some(Source::Npm)]
        .into_iter()
        .enumerate()
    {
        let label = source.map(|s| s.label()).unwrap_or(l("All sources", "Alle kilder"));
        let target = this.clone();
        sources = sources.child(segment(
            format!("package-source-{i}"),
            label,
            view.tools.package_source == source,
            dark,
            t::accent(dark),
            move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.package_source = source;
                    v.tools.package_limit = LIST_STEP;
                    cx.notify();
                });
            },
        ));
    }
    let sort = view.tools.package_sort;
    let now = crate::cleanup::now();
    let mut rows: Vec<_> = inventory
        .items
        .iter()
        .filter(|p| view.tools.package_source.is_none_or(|s| p.source == s))
        .collect();
    rows.sort_by(|a, b| {
        // Packages with an update come first unless sorting explicitly by Least used.
        let upd = if sort == PackageSort::LeastUsed {
            std::cmp::Ordering::Equal
        } else {
            newer_version(b).is_some().cmp(&newer_version(a).is_some())
        };
        let primary = match sort {
            PackageSort::Name => std::cmp::Ordering::Equal,
            PackageSort::Source => a.source.label().cmp(b.source.label()),
            PackageSort::LeastUsed => {
                // Apps first, ordered oldest/never-opened first; non-apps after.
                let rank = |p: &crate::packages::Package| -> (u8, i64) {
                    if p.source != Source::App {
                        return (2, i64::MAX);
                    }
                    match view.tools.app_last_used.get(&p.path).copied().flatten() {
                        None => (0, i64::MIN),
                        Some(ts) => (1, ts),
                    }
                };
                rank(a).cmp(&rank(b))
            }
        };
        upd.then(primary)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    let updates = rows.iter().filter(|p| newer_version(p).is_some()).count();
    let mut sort_group = segment_group("package-sort", l("Sort", "Sorter"), dark);
    for (s_opt, label) in [
        (PackageSort::Name, l("Name", "Navn")),
        (PackageSort::Source, l("Source", "Kilde")),
        (PackageSort::LeastUsed, l("Least used", "Minst brukt")),
    ] {
        let target = this.clone();
        sort_group = sort_group.child(segment(
            format!("package-sort-{s_opt:?}"),
            label,
            sort == s_opt,
            dark,
            t::accent(dark),
            move |_, cx| {
                target.update(cx, |v, cx| {
                    v.tools.package_sort = s_opt;
                    cx.notify();
                });
            },
        ));
    }
    body = body.child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(t::SPACE_3)
            .child(sources)
            .child(div().flex_1())
            .child(sort_group),
    );
    body = body.child(crate::ui::section_header(
        &crate::locale::count(rows.len() as u64, "item", "items", "element", "elementer"),
        &if updates > 0 {
            crate::locale::count(updates as u64, "update available", "updates available", "oppdatering tilgjengelig", "oppdateringer tilgjengelig")
        } else {
            String::new()
        },
        dark,
    ));
    let shown = rows.len().min(view.tools.package_limit);
    let mut list = card(dark).p_0().py_1().gap_0();
    for (i, p) in rows.iter().take(shown).enumerate() {
        let key = package_key(p);
        let selected = view.tools.package_selected.as_deref() == Some(key.as_str());
        let toggle_target = this.clone();
        let toggle_key = key.clone();
        let is_app = p.source == Source::App;
        let inspect_path = p.path.clone();
        let mut trailing: Vec<AnyElement> = Vec::new();
        if let Some(latest) = newer_version(p) {
            trailing.push(crate::ui::chip(format!("{} {latest}", l("Update to", "Oppdater til")), Some(t::ok(dark)), dark).into_any_element());
        }
        if is_app {
            if let Some(last_used_opt) = view.tools.app_last_used.get(&p.path) {
                match last_used_opt {
                    Some(ts) => {
                        let age_days = (now - *ts).max(0) / 86_400;
                        let ago_str = crate::cleanup_panel::ago(*ts, now);
                        if age_days >= 90 {
                            trailing.push(
                                crate::ui::chip(
                                    format!("{} · {ago_str}", l("Unused", "Ubrukt")),
                                    Some(t::caution(dark)),
                                    dark,
                                )
                                .into_any_element(),
                            );
                        } else {
                            trailing.push(
                                div()
                                    .flex_shrink_0()
                                    .text_size(t::TEXT_SMALL)
                                    .text_color(t::ink_dim(dark))
                                    .child(format!("{} {ago_str}", l("Opened", "Åpnet")))
                                    .into_any_element(),
                            );
                        }
                    }
                    None => {
                        trailing.push(
                            div()
                                .flex_shrink_0()
                                .text_size(t::TEXT_SMALL)
                                .text_color(t::ink_dim(dark))
                                .child(l("Never opened", "Aldri åpnet"))
                                .into_any_element(),
                        );
                    }
                }
            }
            if let Some(det) = view.tools.app_details.get(&p.path) {
                trailing.push(
                    div()
                        .flex_shrink_0()
                        .text_size(t::TEXT_ROW)
                        .font_weight(FontWeight::MEDIUM)
                        .child(crate::engine::fmt_disk_bytes(det.total_bytes() as f64))
                        .into_any_element(),
                );
            }
        }
        trailing.push(
            div()
                .w(px(120.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .text_size(t::TEXT_SMALL)
                .text_color(t::ink_dim(dark))
                .child(p.source.label())
                .into_any_element(),
        );
        list = list.child(crate::ui::list_row(
            format!("package-{i}"),
            package_icon(p, dark),
            p.name.clone(),
            Some(format!("{} · {}", p.version, crate::processes::path_summary(&p.path.display().to_string()))),
            trailing,
            selected,
            dark,
            Some(std::rc::Rc::new(move |cx: &mut App| {
                let opening = toggle_target.update(cx, |v, cx| {
                    let opening = v.tools.package_selected.as_deref() != Some(toggle_key.as_str());
                    v.tools.package_selected = if opening { Some(toggle_key.clone()) } else { None };
                    cx.notify();
                    opening
                });
                if opening && is_app {
                    inspect_app_async(&toggle_target, inspect_path.clone(), cx);
                }
            })),
        ));
        if selected {
            let mut detail_box = crate::ui::row_detail(dark);
            if !p.reason.is_empty() {
                detail_box = detail_box.child(p.reason.clone());
            }
            let mut actions = div().flex().flex_wrap().items_center().gap(t::SPACE_2);
            if p.path.is_absolute() {
                let path = p.path.clone();
                actions = actions.child(button(format!("package-reveal-{i}"), l("Reveal", "Vis i Finder"), false, dark, move |_, _| {
                    crate::storage::reveal(&path)
                }));
            }
            if is_app {
                if let Some(det) = view.tools.app_details.get(&p.path) {
                    let summary_line = format!(
                        "{}: {} · {}: {}",
                        l("App bundle", "App-pakke"),
                        crate::engine::fmt_disk_bytes(det.app_bytes as f64),
                        l("Library data", "Biblioteksdata"),
                        if det.leftovers.is_empty() {
                            l("none found", "ingen funnet").to_string()
                        } else {
                            format!(
                                "{} ({})",
                                crate::locale::count(det.leftovers.len() as u64, "item", "items", "element", "elementer"),
                                crate::engine::fmt_disk_bytes(det.leftovers_bytes() as f64)
                            )
                        }
                    );
                    detail_box = detail_box.child(sub(summary_line).text_color(t::ink_dim(dark)));
                    if !det.leftovers.is_empty() {
                        let mut left_list = div().flex().flex_col().gap(t::SPACE_1).pt(t::SPACE_1);
                        for (li, item) in det.leftovers.iter().enumerate() {
                            let checked = !view.tools.app_leftover_excluded.contains(&item.path);
                            let toggle_p = item.path.clone();
                            let target = this.clone();
                            let short_path = crate::processes::path_summary(&item.path.display().to_string());
                            let cb = checkbox(
                                format!("pkg-leftover-{i}-{li}"),
                                short_path.clone(),
                                if checked { Check::On } else { Check::Off },
                                !view.tools.packages_busy,
                                None,
                                dark,
                                move |_, cx| {
                                    target.update(cx, |v, cx| {
                                        if !v.tools.app_leftover_excluded.remove(&toggle_p) {
                                            v.tools.app_leftover_excluded.insert(toggle_p.clone());
                                        }
                                        cx.notify();
                                    });
                                },
                            );
                            left_list = left_list.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(t::SPACE_2)
                                    .child(cb)
                                    .child(crate::ui::chip(item.place, None, dark))
                                    .child(div().flex_1().min_w_0().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).truncate().child(short_path))
                                    .child(div().flex_shrink_0().text_size(t::TEXT_SMALL).font_weight(FontWeight::MEDIUM).child(crate::engine::fmt_disk_bytes(item.bytes as f64))),
                            );
                        }
                        detail_box = detail_box.child(left_list);
                    }
                    if let Some(why) = &det.reason {
                        detail_box = detail_box.child(sub(why.clone()).text_color(t::ink_dim(dark)));
                    }
                    if !view.tools.packages_busy && det.can_manage && !det.running {
                        if let Some(bundle_id) = det.bundle_id.clone() {
                            let selected_leftovers: Vec<std::path::PathBuf> = det
                                .leftovers
                                .iter()
                                .filter(|it| !view.tools.app_leftover_excluded.contains(&it.path))
                                .map(|it| it.path.clone())
                                .collect();
                            if !selected_leftovers.is_empty() {
                                let target = this.clone();
                                let app_p = p.path.clone();
                                let app_n = p.name.clone();
                                let bid = bundle_id.clone();
                                let sel = selected_leftovers.clone();
                                actions = actions.child(button(
                                    format!("package-reset-{i}"),
                                    l("Reset app…", "Nullstill app…"),
                                    false,
                                    dark,
                                    move |window, cx| {
                                        app_manage_action(&target, app_p.clone(), app_n.clone(), bid.clone(), sel.clone(), true, window, cx)
                                    },
                                ));
                            }
                            let target = this.clone();
                            let app_p = p.path.clone();
                            let app_n = p.name.clone();
                            actions = actions.child(button_destructive(
                                format!("package-uninstall-{i}"),
                                l("Uninstall…", "Avinstaller…"),
                                dark,
                                move |window, cx| {
                                    app_manage_action(&target, app_p.clone(), app_n.clone(), bundle_id.clone(), selected_leftovers.clone(), false, window, cx)
                                },
                            ));
                        }
                    }
                } else {
                    detail_box = detail_box.child(sub(l("Checking app bundle and ~/Library data…", "Sjekker app-pakke og data i ~/Library…")).text_color(t::ink_dim(dark)));
                }
            }
            if !view.tools.packages_busy {
                for (remove, enabled, label) in [
                    (false, p.can_update, l("Update…", "Oppdater…")),
                    (true, p.can_remove, l("Remove…", "Fjern…")),
                ] {
                    if enabled {
                        let target = this.clone();
                        let package = (*p).clone();
                        actions = actions.child(button(format!("package-act-{i}-{remove}"), label, false, dark, move |window, cx| {
                            package_action(&target, package.clone(), remove, window, cx)
                        }));
                    }
                }
            }
            list = list.child(detail_box.child(actions));
        }
    }
    body = body.child(list);
    if rows.len() > shown {
        let target = this.clone();
        body = body.child(show_more("packages-more", rows.len() - shown, dark, move |cx| {
            target.update(cx, |v, cx| {
                v.tools.package_limit += LIST_STEP;
                cx.notify();
            });
        }));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::{startup_name, startup_owner};

    #[test]
    fn startup_names_skip_shells() {
        assert_eq!(startup_name("com.trycua.spacesd", Some("/bin/bash")), "spacesd");
        assert_eq!(startup_name("com.google.keystone.agent", Some("/Library/Google/GoogleSoftwareUpdate/Agent")), "Agent");
        assert_eq!(startup_name("com.example.thing", None), "thing");
    }

    #[test]
    fn startup_entries_group_by_app_or_maker() {
        let own = |label: &str, exe: Option<&str>| startup_owner(label, exe);
        assert_eq!(
            own("com.microsoft.update.agent", Some("/Library/Application Support/Microsoft/MAU2.0/Microsoft AutoUpdate.app/Contents/MacOS/Microsoft Update Assistant.app/Contents/MacOS/x")),
            ("Microsoft AutoUpdate".into(), false)
        );
        assert_eq!(own("dev.orbstack.OrbStack.privhelper", Some("/Library/PrivilegedHelperTools/dev.orbstack.OrbStack.privhelper")), ("OrbStack".into(), false));
        assert_eq!(own("com.microsoft.update.agent", None), ("Microsoft".into(), false));
        assert_eq!(own("com.apple.AMPArtworkAgent", Some("/System/Library/x")), ("Apple".into(), true));
        assert_eq!(own("helper", Some("/usr/libexec/helper")), ("Apple".into(), true));
        assert_eq!(own("standalone", None), ("standalone".into(), false));
        assert_eq!(
            own("homebrew.mxcl.postgresql", Some("/usr/local/opt/postgresql/bin/postgres")),
            ("Mxcl".into(), false),
            "/usr/local is third-party"
        );
    }
}
