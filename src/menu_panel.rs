//! The menu-bar panel: what a left click on the Tidegauge item opens. Four
//! live readings with their recent curve, your AI plans, the busiest apps,
//! and the way into the full window.

use crate::app_cpu::AppCpu;
use crate::engine::{fmt_bytes, fmt_disk_bytes, fmt_pct, fmt_rate, Snapshot};
use crate::locale::text as l;
use crate::processes::AppGroup;
use crate::theme as t;
use crate::ui::{app_icon, Card, Destination, Tab, TideGaugeView};
use gpui_kit::prelude::*;
use gpui_kit::*;

pub const WIDTH: f32 = 340.;
/// The panel's height with the default two rows of tiles plus the quick-controls bar.
const BASE_HEIGHT: f32 = 640.;
/// One row of two tiles, with the gap below it.
const TILE_ROW: f32 = 108.;

/// A section's caption, its card of three rows and the gaps around them.
const SECTION: f32 = 128.;

/// The "ready to free" row and the gap above it.
const READY_ROW: f32 = 48.;

/// What the panel shows, decided once when it opens and kept until it
/// closes. The window's size is fixed at that moment, so the tiles and
/// sections must not come or go while it is open: a section appearing would
/// clip the footer, one vanishing would leave a gap.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    tiles: Vec<String>,
    plans: bool,
    apps: bool,
    /// What the last Cleanup scan found ready, when the row is shown.
    ready: Option<u64>,
    /// True when the ready banner came solely from idle worktree build outputs.
    ready_is_wt_builds: bool,
    /// Fresh `(merged_worktrees, wt_build_bytes)` from the last Cleanup scan.
    wt_summary: Option<(usize, u64)>,
    /// How many ended agent sessions left processes running.
    left_running: usize,
    /// Up to 2 active dev-server listening ports shown in the quick strip.
    ports: usize,
}

impl Layout {
    /// The layout for a panel opened now.
    pub fn now() -> Self {
        let latest = crate::engine::latest();
        let mut layout = Self::new(&crate::settings::Settings::load(), &latest.plans, crate::metrics::now_unix());
        layout.tiles = crate::settings::panel_tiles_shown(&layout.tiles, latest.battery.confirmed_absent());
        layout.ready = ready_to_free();
        layout.wt_summary = crate::cleanup::summary_fresh()
            .filter(|s| s.merged_worktrees > 0 || s.wt_build_bytes >= 1_000_000_000)
            .map(|s| (s.merged_worktrees, s.wt_build_bytes));
        if layout.ready.is_none() {
            if let Some((_, wt_b)) = layout.wt_summary.filter(|(_, b)| *b >= 5_000_000_000) {
                layout.ready = Some(wt_b);
                layout.ready_is_wt_builds = true;
            }
        }
        layout.left_running = latest.left_running.len();
        layout.ports = latest.ports.iter().filter(|p| p.dev_server).count().min(2);
        layout
    }

    fn new(settings: &crate::settings::Settings, plans: &crate::agents::Plans, now: f64) -> Self {
        Layout {
            tiles: settings.panel_tiles.clone(),
            plans: settings.panel_show_plans && !current_plans(plans, now).is_empty(),
            apps: settings.panel_show_apps,
            ready: None,
            ready_is_wt_builds: false,
            wt_summary: None,
            left_running: 0,
            ports: 0,
        }
    }

    /// The panel grows or shrinks by a row for every two tiles beyond or
    /// short of the default four, by a section for each of AI plans and
    /// Busiest apps that it leaves out, and by the Cleanup, ended-agent and ports rows.
    pub fn height(&self) -> f32 {
        let rows = self.tiles.len().max(1).div_ceil(2) as f32;
        let missing = [self.plans, self.apps].iter().filter(|shown| !**shown).count() as f32;
        let ready = if self.ready.is_some() { READY_ROW } else { 0. };
        let left = if self.left_running > 0 { READY_ROW } else { 0. };
        let ports = if self.ports > 0 { READY_ROW } else { 0. };
        BASE_HEIGHT + (rows - 2.) * TILE_ROW - missing * SECTION + ready + left + ports
    }

    /// The plans to draw now: none unless the section was open for, else the
    /// first three shown at this moment.
    fn plans<'a>(&self, plans: &'a crate::agents::Plans, now: f64) -> Vec<&'a crate::agents::Plan> {
        if self.plans {
            current_plans(plans, now)
        } else {
            Vec::new()
        }
    }
}

/// Whether the tile at `index` of `count` takes both columns: the last of an
/// odd number, which would otherwise leave a gap beside it.
fn spans_both_columns(index: usize, count: usize) -> bool {
    count % 2 == 1 && index + 1 == count
}

/// The first three plans worth showing (fetched within the day).
fn current_plans(plans: &crate::agents::Plans, now: f64) -> Vec<&crate::agents::Plan> {
    match plans {
        crate::agents::Plans::Loaded(plans) => crate::agents_panel::current_plans(plans, now).into_iter().take(3).collect(),
        _ => Vec::new(),
    }
}

pub struct MenuPanel {
    layout: Layout,
    snap: std::sync::Arc<Snapshot>,
    main: Entity<TideGaugeView>,
    focus: FocusHandle,
}

impl MenuPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, main: Entity<TideGaugeView>, layout: Layout) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.spawn(async move |this: WeakEntity<MenuPanel>, cx: &mut AsyncApp| loop {
            smol::Timer::after(std::time::Duration::from_millis(1000)).await;
            let alive = cx
                .update(|cx: &mut App| {
                    this.update(cx, |panel, cx| {
                        crate::demand::panel_seen();
                        let fresh = crate::engine::latest();
                        if fresh.at != panel.snap.at {
                            panel.snap = fresh;
                            cx.notify();
                        }
                    })
                    .is_ok()
                });
            if !alive {
                break;
            }
        })
        .detach();
        crate::demand::panel_seen();
        Self { layout, snap: crate::engine::latest(), main, focus }
    }
}

/// Close the panel and show the full window on `to`.
fn open(main: &Entity<TideGaugeView>, to: Destination, cx: &mut App) {
    crate::app::close_popover(cx);
    crate::ui::navigate(main, to, cx);
    crate::app::toggle_panel(cx);
}

/// Whether the panel shows through to the desktop, which macOS's "Reduce
/// transparency" overrides.
pub fn see_through(settings: &crate::settings::Settings) -> bool {
    settings.panel_is_transparent(crate::appearance::reduce_transparency())
}

fn tile(
    card: Card,
    value: String,
    detail: String,
    (points, max): (&[f64], Option<f64>),
    full_width: bool,
    (dark, fill, liquid): (bool, Hsla, bool),
    main: Entity<TideGaugeView>,
) -> impl IntoElement {
    let color = card.color(dark);
    let tab = card.opens();
    let keyboard = main.clone();
    div()
        .id(SharedString::from(format!("panel-{}", card.key())))
        .role(Role::Button)
        .aria_label(SharedString::from(format!("{}: {value}", card.label())))
        .tab_index(0)
        .min_w_0()
        .when(full_width, |d| d.col_span(2))
        .p(t::SPACE_3)
        .rounded(if liquid { t::RADIUS_CARD } else { t::RADIUS_CONTROL })
        .bg(t::glass_metric_tile_fill(dark, color, fill, liquid))
        .border_1()
        .border_color(if liquid {
            t::glass_border(dark)
        } else {
            gpui_kit::transparent_black()
        })
        .shadow(if liquid { t::glass_card_shadows(dark) } else { Vec::new() })
        .focus_visible(move |d| d.border_color(color))
        .hover(move |d| {
            let d = d.bg(t::glass_metric_tile_hover(dark, color, liquid));
            if liquid { d.border_color(color.opacity(0.32)) } else { d }
        })
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap(t::SPACE_1)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(t::TEXT_SMALL).font_weight(FontWeight::MEDIUM).text_color(color).child(card.label()))
                .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).truncate().child(detail)),
        )
        .child(div().text_size(t::TEXT_TITLE).font_weight(FontWeight::BOLD).child(value))
        .child(div().h(px(22.)).child(crate::ui::area_chart(points, 22., color, max)))
        .on_click(move |_, _, cx| open(&main, Destination::Tab(tab), cx))
        .capture_key_down(move |event, window, cx| {
            if crate::controls::is_activation_key(&event.keystroke) {
                window.prevent_default();
                open(&keyboard, Destination::Tab(tab), cx);
                cx.stop_propagation();
            }
        })
}

/// One tile's value, side note, curve and curve top.
fn tile_data(card: Card, s: &Snapshot) -> (String, String, Vec<f64>, Option<f64>) {
    let dash = || "—".to_string();
    match card {
        Card::Tab(Tab::Cpu) => (fmt_pct(s.cpu_pct), crate::locale::count(s.chip.cores as u64, "core", "cores", "kjerne", "kjerner"), s.cpu_hist.pts.clone(), Some(100.)),
        Card::Tab(Tab::Memory) => {
            let pct = s.mem.used as f64 / s.mem.total.max(1) as f64 * 100.;
            (fmt_bytes(s.mem.used as f64), fmt_pct(pct), s.mem_hist.pts.clone(), Some(100.))
        }
        // Download is the reading and its curve (as on Overview); upload is
        // the side note. A total would sit beside "↓" and read as a second,
        // conflicting number.
        Card::Tab(Tab::Network) => (
            format!("↓ {}", fmt_rate(s.net.rate_in)),
            format!("↑ {}", fmt_rate(s.net.rate_out)),
            s.net_in_hist.pts.clone(),
            None,
        ),
        Card::Tab(Tab::Disk) => (
            fmt_rate(s.disk.read_rate + s.disk.write_rate),
            format!("{} {}", fmt_disk_bytes(s.disk.free as f64), l("free", "ledig")),
            sum(&s.disk_r_hist.pts, &s.disk_w_hist.pts),
            None,
        ),
        Card::Tab(Tab::Gpu) => (
            s.gpu.utilization.map(fmt_pct).unwrap_or_else(dash),
            s.gpu.power_w.map(crate::engine::fmt_watts).unwrap_or_default(),
            s.gpu_hist.pts.clone(),
            Some(100.),
        ),
        Card::Tab(Tab::Battery) => (
            s.battery.percent.map(fmt_pct).unwrap_or_else(dash),
            s.battery.health.map(|h| format!("{} {}", l("health", "helse"), fmt_pct(h))).unwrap_or_default(),
            s.batt_hist.pts.clone(),
            Some(100.),
        ),
        Card::Temperature => (
            s.temps.chip.map(crate::engine::fmt_celsius).unwrap_or_else(dash),
            s.temps.ssd.map(|c| format!("SSD {}", crate::engine::fmt_celsius(c))).unwrap_or_default(),
            s.temp_hist.pts.clone(),
            None,
        ),
        Card::Fans => (
            s.fans.iter().filter_map(|f| f.1).reduce(f64::max).map(fmt_pct).unwrap_or_else(dash),
            s.fans.iter().map(|f| f.0).reduce(f64::max).map(|rpm| format!("{rpm:.0} RPM")).unwrap_or_default(),
            s.fan_hist.pts.clone(),
            Some(100.),
        ),
        Card::Power => (
            s.power_w.map(crate::engine::fmt_watts).unwrap_or_else(dash),
            l("whole Mac", "hele Macen").into(),
            s.power_hist.pts.clone(),
            None,
        ),
        Card::Tab(_) => (dash(), String::new(), Vec::new(), None),
    }
}

fn sum(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().enumerate().map(|(i, v)| v + b.get(i).copied().unwrap_or(0.)).collect()
}

fn footer_button(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    dark: bool,
    action: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    footer_control(id, icon, label, true, dark, action)
}

/// A footer action; `show_label` false keeps only the icon on screen (the
/// label still names it for VoiceOver) where the row has no room.
fn footer_control(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    show_label: bool,
    dark: bool,
    action: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let action = std::rc::Rc::new(action);
    let keyboard = action.clone();
    let liquid = t::is_liquid_glass();
    let base = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex()
        .items_center()
        .justify_center()
        .gap(t::SPACE_1)
        .border_1()
        .border_color(if liquid {
            t::glass_border(dark)
        } else {
            gpui_kit::transparent_black()
        })
        .when(liquid, |d| {
            d.rounded_full()
                .bg(if dark {
                    gpui_kit::white().opacity(0.085)
                } else {
                    gpui_kit::white().opacity(0.70)
                })
                .shadow(t::glass_pill_shadows(dark))
        })
        .when(!liquid, |d| d.rounded(t::RADIUS_CONTROL))
        .when(show_label, |d| d.h(t::CONTROL_H).px(t::SPACE_3))
        .when(!show_label, |d| d.size(t::CONTROL_H))
        .focus_visible(move |d| d.border_color(t::accent(dark)))
        .hover(move |d| {
            let d = d.bg(t::glass_hover(dark));
            if liquid { d.border_color(t::glass_rim(dark)) } else { d }
        })
        .cursor_pointer()
        .text_size(t::TEXT_BODY)
        .child(svg().path(icon).size(px(13.)).text_color(t::ink_dim(dark)))
        .when(show_label, |d| d.child(label))
        // An icon alone says its name when the pointer rests on it.
        .when(!show_label, |d| d.tooltip(crate::controls::tip(label, dark)))
        .on_click(move |_, _, cx| action(cx))
        .capture_key_down(move |event, window, cx| {
            if crate::controls::is_activation_key(&event.keystroke) {
                window.prevent_default();
                keyboard(cx);
                cx.stop_propagation();
            }
        });
    base
}

/// The Balanced total of the last Cleanup scan, when it is at least 5 GB
/// and the scan is under a day old.
fn ready_to_free() -> Option<u64> {
    crate::cleanup::ready_fresh(5_000_000_000)
}

impl Render for MenuPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preferences = crate::settings::Settings::load();
        t::sync(&preferences);
        let dark = preferences.dark.unwrap_or(matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ));
        let settings = crate::settings::Settings::load();
        let liquid = settings.liquid_glass_active(crate::appearance::reduce_transparency())
            && settings.theme != crate::settings::Theme::Contrast;
        let alphas = t::panel_alphas(see_through(&settings), settings.transparency_amount);
        // Secondary text in the panel stays readable over its own glass.
        t::set_text_backing(if liquid {
            t::Alphas {
                bg: 0.62,
                sidebar: 1.0,
                card: 0.72,
            }
        } else {
            alphas
        });
        let fill = t::faded(t::card(dark), alphas.card);
        let pocket_radius = if liquid { t::RADIUS_CARD } else { t::RADIUS_CONTROL };
        let pocket_border = if liquid {
            t::glass_border(dark)
        } else {
            gpui_kit::transparent_black()
        };
        let s = &self.snap;
        let main = self.main.clone();
        let layout = &self.layout;
        let cpu = AppCpu::chosen(s.chip.cores);
        let mut busiest: Vec<&AppGroup> = s.apps.iter().filter(|a| a.cpu_pct > 0.).collect();
        busiest.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct));
        let now = crate::metrics::now_unix();
        let plans: Vec<crate::agents_panel::PlanGlance> =
            layout.plans(&s.plans, now).into_iter().map(|p| crate::agents_panel::plan_glance(p, now, dark)).collect();
        let caption = |text: &'static str| {
            div()
                .px(t::SPACE_1)
                .text_size(t::TEXT_CAPTION)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t::ink_dim(dark))
                .child(text.to_uppercase())
        };
        let shell_shadows = if liquid {
            vec![BoxShadow {
                color: gpui_kit::white().opacity(if dark { 0.14 } else { 0.85 }),
                offset: point(px(0.), px(1.)),
                blur_radius: px(1.),
                spread_radius: px(0.),
                inset: true,
            }]
        } else {
            Vec::new()
        };
        div()
            .id("menu-panel")
            .role(Role::Dialog)
            .aria_label("Tidegauge")
            .track_focus(&self.focus)
            .on_key_down(|event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    crate::app::close_popover(cx);
                }
            })
            .size_full()
            .p(t::SPACE_3)
            .flex()
            .flex_col()
            .gap(t::SPACE_3)
            .rounded(if liquid { t::RADIUS_POPOVER } else { t::RADIUS_CARD })
            .border_1()
            .border_color(if liquid { t::glass_rim(dark) } else { t::line(dark) })
            .bg(t::glass_popover_shell(dark, alphas, liquid))
            .shadow(shell_shadows)
            .text_color(t::ink(dark))
            .font_family(".AppleSystemUIFont")
            .font_features(t::tabular())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(t::SPACE_1)
                    .child(div().text_size(t::TEXT_EMPH).font_weight(FontWeight::SEMIBOLD).child("Tidegauge"))
                    .child(
                        div()
                            .text_size(t::TEXT_SMALL)
                            .text_color(t::ink_dim(dark))
                            .child(crate::locale::count(s.app_count as u64, "app", "apps", "app", "apper")),
                    ),
            )
            // Daily quick controls: Keep awake, Mic mute, Audio output switch.
            .child({
                let awake = crate::keepawake::status();
                let awake_active = awake.active;
                let awake_label = if awake_active {
                    match awake.remaining {
                        Some(rem) => format!("{} · {} min", l("Awake", "Våken"), (rem.as_secs() / 60).max(1)),
                        None => l("Awake", "Våken").to_string(),
                    }
                } else {
                    l("Keep awake", "Hold våken").to_string()
                };
                let pill = |id: &'static str, icon: &'static str, label: String, active: bool, accent: Hsla, tip_text: String| {
                    div()
                        .id(id)
                        .role(Role::Button)
                        .aria_label(SharedString::from(label.clone()))
                        .tooltip(crate::controls::tip(tip_text, dark))
                        .tab_index(0)
                        .h(px(28.))
                        .px(t::SPACE_2)
                        .flex()
                        .items_center()
                        .gap(t::SPACE_1)
                        .when(liquid, |d| d.rounded_full().shadow(t::glass_pill_shadows(dark)))
                        .when(!liquid, |d| d.rounded(t::RADIUS_CONTROL))
                        .bg(if active {
                            accent.opacity(if dark { 0.24 } else { 0.16 })
                        } else if liquid {
                            gpui_kit::white().opacity(if dark { 0.085 } else { 0.70 })
                        } else {
                            fill
                        })
                        .border_1()
                        .border_color(if active {
                            accent.opacity(0.60)
                        } else if liquid {
                            t::glass_border(dark)
                        } else {
                            t::line(dark)
                        })
                        .hover(move |d| {
                            let d = d.bg(t::glass_hover(dark));
                            if liquid { d.border_color(t::glass_rim(dark)) } else { d }
                        })
                        .cursor_pointer()
                        .text_size(t::TEXT_SMALL)
                        .child(svg().path(icon).size(px(12.)).flex_shrink_0().text_color(if active { accent } else { t::ink_dim(dark) }))
                        .child(div().truncate().child(label))
                };
                let mut bar = div().flex().items_center().gap(t::SPACE_2);
                bar = bar.child(
                    pill(
                        "panel-quick-awake",
                        "icons/coffee.svg",
                        awake_label,
                        awake_active,
                        t::accent(dark),
                        if awake_active {
                            l("Stop Keep awake", "Stopp Hold våken").into()
                        } else {
                            l("Keep Mac awake for 1 hour", "Hold Macen våken i 1 time").into()
                        },
                    )
                    .flex_shrink_0()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if awake_active {
                            let _ = crate::keepawake::stop();
                        } else {
                            let _ = crate::keepawake::start(Some(std::time::Duration::from_secs(3600)));
                        }
                        cx.notify();
                    })),
                );
                if s.audio.input.can_mute {
                    let muted = s.audio.input.muted.unwrap_or(false);
                    let in_id = s.audio.input.id;
                    bar = bar.child(
                        pill(
                            "panel-quick-mic",
                            "icons/mic.svg",
                            if muted { l("Mic off", "Mik av").into() } else { l("Mic", "Mik").into() },
                            muted,
                            t::caution(dark),
                            if muted { l("Unmute", "Slå på lyden").into() } else { l("Mute", "Demp").into() },
                        )
                        .flex_shrink_0()
                        .on_click(cx.listener(move |panel, _, _, cx| {
                            if crate::audio::set_mute(crate::audio::Direction::Input, in_id, !muted).is_ok() {
                                std::sync::Arc::make_mut(&mut panel.snap).audio.input.muted = Some(!muted);
                                cx.notify();
                            }
                        })),
                    );
                }
                if !s.audio.device_name.is_empty() {
                    let outputs = s.audio.outputs.clone();
                    let cur_id = s.audio.output_id;
                    let can_cycle = outputs.len() > 1;
                    let open_sound = main.clone();
                    let tip = if can_cycle {
                        format!("{} — {}", s.audio.device_name, l("click to switch output", "klikk for å bytte utgang"))
                    } else {
                        s.audio.device_name.clone()
                    };
                    bar = bar.child(
                        pill(
                            "panel-quick-output",
                            "icons/volume-2.svg",
                            s.audio.device_name.clone(),
                            false,
                            t::Metric::Sound.accent(dark),
                            tip,
                        )
                        .flex_1()
                        .min_w_0()
                        .on_click(cx.listener(move |panel, _, _, cx| {
                            if outputs.len() > 1 {
                                let pos = outputs.iter().position(|(id, _)| *id == cur_id).unwrap_or(0);
                                let (next_id, next_name) = &outputs[(pos + 1) % outputs.len()];
                                if crate::audio::set_default_device(crate::audio::Direction::Output, *next_id).is_ok() {
                                    let snap = std::sync::Arc::make_mut(&mut panel.snap);
                                    snap.audio.output_id = *next_id;
                                    snap.audio.device_name = next_name.clone();
                                    cx.notify();
                                }
                            } else {
                                open(&open_sound, Destination::Tab(Tab::Sound), cx);
                            }
                        })),
                    );
                }
                bar
            })
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap(t::SPACE_2)
                    .children({
                        let cards: Vec<Card> = layout.tiles.iter().filter_map(|key| Card::from_key(key)).collect();
                        let count = cards.len();
                        let main = main.clone();
                        cards.into_iter().enumerate().map(move |(i, card)| {
                            let (value, detail, points, max) = tile_data(card, s);
                            tile(card, value, detail, (&points, max), spans_both_columns(i, count), (dark, fill, liquid), main.clone())
                        })
                    })
            )
            .when(!plans.is_empty(), |d| {
                d.child(caption(l("AI plans", "AI-abonnementer"))).child(
                    div()
                        .rounded(pocket_radius)
                        .border_1()
                        .border_color(pocket_border)
                        .bg(t::glass_popover_pocket(dark, fill, liquid))
                        .shadow(if liquid { t::glass_card_shadows(dark) } else { Vec::new() })
                        .p(t::SPACE_1)
                        .flex()
                        .flex_col()
                        .children(plans.into_iter().enumerate().map(|(pi, plan)| {
                            let target = main.clone();
                            div()
                                .id(SharedString::from(format!("panel-plan-{pi}")))
                                .role(Role::Button)
                                .aria_label(SharedString::from(format!("{} {}", plan.name, plan.value)))
                                .h(px(28.))
                                .px(t::SPACE_2)
                                .rounded(t::RADIUS_CONTROL)
                                .cursor_pointer()
                                .hover(move |d| d.bg(t::glass_hover(dark)))
                                .flex()
                                .items_center()
                                .gap(t::SPACE_2)
                                .child(div().size(px(18.)).flex_shrink_0().child(crate::ui::donut(&plan.ring, 18., t::card_hi(dark))))
                                .child(div().flex_1().min_w_0().text_size(t::TEXT_BODY).truncate().text_color(plan.name_color).child(plan.name))
                                .child(div().text_size(t::TEXT_SMALL).text_color(plan.note_color).child(plan.note))
                                .child(
                                    div()
                                        .min_w(px(44.))
                                        .flex_shrink_0()
                                        .flex()
                                        .justify_end()
                                        .text_size(t::TEXT_BODY)
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(plan.color)
                                        .child(plan.value),
                                )
                                .on_click(move |_, _, cx| open(&target, Destination::Agents, cx))
                        })),
                )
            })
            // What the last Cleanup scan found ready, when it is worth a look (FR-17).
            .when_some(layout.ready, |d, bytes| {
                let disk_accent = t::Metric::Disk.accent(dark);
                let ready_bg = if liquid {
                    gpui_kit::linear_gradient(
                        90.,
                        gpui_kit::linear_color_stop(disk_accent.opacity(if dark { 0.20 } else { 0.16 }), 0.),
                        gpui_kit::linear_color_stop(
                            if dark {
                                gpui_kit::white().opacity(0.06)
                            } else {
                                gpui_kit::white().opacity(0.72)
                            },
                            1.,
                        ),
                    )
                } else {
                    fill.into()
                };
                d.child(
                    div()
                        .id("menu-cleanup-ready")
                        .role(Role::Button)
                        .aria_label(SharedString::from(format!("{} {}", crate::engine::fmt_disk_bytes(bytes as f64), l("ready to free", "klar til å frigjøres"))))
                        .tab_index(0)
                        .cursor_pointer()
                        .rounded(pocket_radius)
                        .border_1()
                        .border_color(if liquid {
                            disk_accent.opacity(0.32)
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .bg(ready_bg)
                        .shadow(if liquid { t::glass_card_shadows(dark) } else { Vec::new() })
                        .hover(move |d| {
                            let d = d.bg(disk_accent.opacity(if dark { 0.22 } else { 0.16 }));
                            if liquid { d.border_color(disk_accent.opacity(0.55)) } else { d }
                        })
                        .px(t::SPACE_3)
                        .py(t::SPACE_2)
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
                                .child(svg().path("icons/trash.svg").size(px(12.)).flex_shrink_0().text_color(disk_accent))
                                .child(
                                    div()
                                        .text_size(t::TEXT_BODY)
                                        .truncate()
                                        .child({
                                            if layout.ready_is_wt_builds {
                                                format!(
                                                    "{} {}",
                                                    crate::engine::fmt_disk_bytes(bytes as f64),
                                                    l("worktree build output ready to clear", "byggfiler i arbeidstrær klare til å ryddes")
                                                )
                                            } else {
                                                let mut line = format!("{} {}", crate::engine::fmt_disk_bytes(bytes as f64), l("ready to free", "klar til å frigjøres"));
                                                if let Some((merged, wt_b)) = layout.wt_summary {
                                                    if merged > 0 {
                                                        line = format!(
                                                            "{line} · {}",
                                                            crate::locale::count(merged as u64, "merged worktree", "merged worktrees", "flettet arbeidstre", "flettede arbeidstrær")
                                                        );
                                                    } else if wt_b >= 1_000_000_000 {
                                                        line = format!("{line} · {} {}", crate::engine::fmt_disk_bytes(wt_b as f64), l("build output", "byggfiler"));
                                                    }
                                                }
                                                line
                                            }
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(t::TEXT_SMALL)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t::accent(dark))
                                .child(if layout.ready_is_wt_builds {
                                    l("Worktrees", "Arbeidstrær")
                                } else {
                                    l("Open Cleanup", "Åpne Opprydding")
                                }),
                        )
                        .on_click({
                            let open_wt = layout.ready_is_wt_builds;
                            move |_, _, _| {
                                if open_wt {
                                    crate::statusbar::raise(&crate::statusbar::SHOW_CLEANUP_WORKTREES);
                                } else {
                                    crate::statusbar::raise(&crate::statusbar::SHOW_CLEANUP);
                                }
                            }
                        }),
                )
            })
            .when(layout.left_running > 0, |d| {
                let target = main.clone();
                let summary = crate::locale::count(
                    layout.left_running as u64,
                    "ended agent left processes",
                    "ended agents left processes",
                    "avsluttet agent lot prosesser kjøre",
                    "avsluttede agenter lot prosesser kjøre",
                );
                d.child(
                    div()
                        .id("menu-ended-agents")
                        .role(Role::Button)
                        .aria_label(SharedString::from(summary.clone()))
                        .tab_index(0)
                        .cursor_pointer()
                        .rounded(pocket_radius)
                        .border_1()
                        .border_color(if liquid {
                            t::caution(dark).opacity(0.34)
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .bg(t::glass_popover_pocket(dark, fill, liquid))
                        .hover(move |d| d.bg(t::glass_hover(dark)))
                        .px(t::SPACE_3)
                        .py(t::SPACE_2)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_size(t::TEXT_BODY).text_color(t::caution(dark)).child(summary))
                        .child(div().text_size(t::TEXT_SMALL).text_color(t::accent(dark)).child(l("Open Agents", "Åpne Agenter")))
                        .on_click(move |_, _, cx| open(&target, Destination::Agents, cx)),
                )
            })
            .when(layout.ports > 0, |d| {
                let dev_ports: Vec<_> = s.ports.iter().filter(|p| p.dev_server).take(2).collect();
                let to_ports = main.clone();
                let mut row = div()
                    .rounded(pocket_radius)
                    .border_1()
                    .border_color(pocket_border)
                    .bg(t::glass_popover_pocket(dark, fill, liquid))
                    .px(t::SPACE_3)
                    .py(t::SPACE_2)
                    .flex()
                    .items_center()
                    .gap(t::SPACE_2);
                for (i, p) in dev_ports.iter().enumerate() {
                    let port = p.port;
                    let label = format!(":{} {}", p.port, p.name);
                    row = row.child(
                        div()
                            .id(SharedString::from(format!("menu-port-{i}")))
                            .role(Role::Button)
                            .aria_label(SharedString::from(label.clone()))
                            .tooltip(crate::controls::tip(l("Open in browser", "Åpne i nettleser"), dark))
                            .px(t::SPACE_2)
                            .py(t::SPACE_1)
                            .when(liquid, |d| {
                                d.rounded_full()
                                    .border_1()
                                    .border_color(t::Metric::Projects.accent(dark).opacity(0.28))
                            })
                            .when(!liquid, |d| d.rounded(t::RADIUS_CHIP))
                            .bg(t::Metric::Projects.accent(dark).opacity(0.14))
                            .hover(|d| d.bg(t::Metric::Projects.accent(dark).opacity(0.26)))
                            .cursor_pointer()
                            .text_size(t::TEXT_SMALL)
                            .text_color(t::Metric::Projects.accent(dark))
                            .truncate()
                            .child(label)
                            .on_click(move |_, _, _| {
                                if let Ok(mut child) = std::process::Command::new("/usr/bin/open")
                                    .arg(format!("http://localhost:{port}"))
                                    .spawn()
                                {
                                    std::thread::spawn(move || {
                                        let _ = child.wait();
                                    });
                                }
                            }),
                    );
                }
                row = row.child(div().flex_1()).child(
                    div()
                        .id("menu-ports-all")
                        .role(Role::Button)
                        .aria_label(l("Ports", "Porter"))
                        .px(t::SPACE_2)
                        .py(t::SPACE_1)
                        .when(liquid, |d| d.rounded_full())
                        .when(!liquid, |d| d.rounded(t::RADIUS_CHIP))
                        .hover(move |d| d.bg(t::glass_hover(dark)))
                        .cursor_pointer()
                        .text_size(t::TEXT_SMALL)
                        .text_color(t::accent(dark))
                        .child(l("Ports", "Porter"))
                        .on_click(move |_, _, cx| open(&to_ports, Destination::Tab(Tab::Projects), cx)),
                );
                d.child(row)
            })
            .when(layout.apps, |d| d.child(caption(l("Busiest apps", "Mest aktive apper"))).child(
                div()
                    .rounded(pocket_radius)
                    .border_1()
                    .border_color(pocket_border)
                    .bg(t::glass_popover_pocket(dark, fill, liquid))
                    .shadow(if liquid { t::glass_card_shadows(dark) } else { Vec::new() })
                    .p(t::SPACE_1)
                    .flex()
                    .flex_col()
                    .children(busiest.iter().take(3).enumerate().map(|(i, app)| {
                        let target = main.clone();
                        let keyboard = main.clone();
                        div()
                            .id(SharedString::from(format!("panel-app-{i}")))
                            .role(Role::Button)
                            .aria_label(SharedString::from(format!("{} {}", app.name, cpu.format(app.cpu_pct))))
                            .tab_index(0)
                            .rounded(t::RADIUS_CONTROL)
                            .border_1()
                            .border_color(gpui_kit::transparent_black())
                            .focus_visible(move |d| d.border_color(t::accent(dark)))
                            .capture_key_down(move |event, window, cx| {
                                if crate::controls::is_activation_key(&event.keystroke) {
                                    window.prevent_default();
                                    open(&keyboard, Destination::Apps, cx);
                                    cx.stop_propagation();
                                }
                            })
                            .h(px(28.))
                            .px(t::SPACE_2)
                            .flex()
                            .items_center()
                            .gap(t::SPACE_2)
                            .cursor_pointer()
                            .hover(move |d| d.bg(t::glass_hover(dark)))
                            .child(app_icon(app, dark))
                            .child(div().flex_1().min_w_0().text_size(t::TEXT_BODY).truncate().child(app.name.clone()))
                            .child(div().text_size(t::TEXT_BODY).text_color(t::ink_dim(dark)).child(cpu.format(app.cpu_pct)))
                            .on_click(move |_, _, cx| open(&target, Destination::Apps, cx))
                    })),
            ))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(t::SPACE_1)
                    .child({
                        let main = main.clone();
                        footer_button("panel-open", "icons/layout-dashboard.svg", l("Open Tidegauge", "Åpne Tidegauge"), dark, move |cx| {
                            open(&main, Destination::Tab(Tab::Overview), cx)
                        })
                    })
                    .child(div().flex_1())
                    .child({
                        let main = main.clone();
                        footer_control("panel-slow-check", "icons/stethoscope.svg", l("Why is my Mac slow?", "Hvorfor er Macen min treg?"), false, dark, move |cx| {
                            crate::slow_check::run(&main, cx);
                            open(&main, Destination::Tab(Tab::Overview), cx)
                        })
                    })
                    .when(matches!(crate::updater::availability(), crate::updater::Availability::Available), |d| {
                        d.child(footer_control("panel-updates", "icons/refresh-cw.svg", crate::updater::check_for_updates_title(), false, dark, |cx| {
                            crate::app::close_popover(cx);
                            crate::updater::ask_for_check();
                        }))
                    })
                    .child({
                        let main = main.clone();
                        // Icons only beside the labelled Open button: the
                        // footer has no room for four labels.
                        footer_control("panel-settings", "icons/settings.svg", l("Settings", "Innstillinger"), false, dark, move |cx| {
                            open(&main, Destination::Settings, cx)
                        })
                    })
                    .child(footer_control("panel-quit", "icons/power.svg", l("Quit Tidegauge", "Avslutt Tidegauge"), false, dark, |cx| cx.quit())),
            )
    }
}

#[cfg(test)]
mod tests {
    // Named imports: the UI kit's glob export includes its own `test`.
    use super::{spans_both_columns, Layout, BASE_HEIGHT, READY_ROW, SECTION, TILE_ROW};
    use crate::agents::{Plan, Plans};
    use crate::settings::Settings;

    const NOW: f64 = 100_000.;

    fn plan(provider: &str, age: f64) -> Plan {
        Plan {
            provider: provider.into(),
            plan: None,
            windows: Vec::new(),
            credits: None,
            spent: None,
            account: None,
            fetched_at: Some(NOW - age),
            stale: false,
            failed: false,
        }
    }

    fn settings(tiles: usize, plans: bool, apps: bool) -> Settings {
        Settings {
            panel_tiles: crate::settings::PANEL_TILES.iter().take(tiles).map(|s| (*s).into()).collect(),
            panel_show_plans: plans,
            panel_show_apps: apps,
            ..Settings::default()
        }
    }

    #[test]
    fn only_the_last_tile_of_an_odd_count_takes_the_full_width() {
        for count in 1..=9usize {
            let full: Vec<usize> = (0..count).filter(|i| spans_both_columns(*i, count)).collect();
            if count % 2 == 1 {
                assert_eq!(full, [count - 1], "{count} tiles");
            } else {
                assert!(full.is_empty(), "{count} tiles pair up");
            }
        }
    }

    #[test]
    fn the_height_follows_tile_rows_and_the_sections_left_out() {
        let fresh = Plans::Loaded(vec![plan("claude", 60.)]);
        let height = |tiles, plans, apps| Layout::new(&settings(tiles, plans, apps), &fresh, NOW).height();
        let full = height(4, true, true);
        assert_eq!(full, BASE_HEIGHT);
        assert_eq!(height(5, true, true), height(6, true, true), "an odd last tile shares its row");
        assert_eq!(height(0, true, true), height(1, true, true), "at least one row");
        assert_eq!(height(6, true, true), full + TILE_ROW);
        assert_eq!(height(4, false, true), full - SECTION);
        assert_eq!(height(4, false, false), full - 2. * SECTION);
    }

    #[test]
    fn the_cleanup_row_makes_room_so_the_footer_stays_on_screen() {
        let fresh = Plans::Loaded(vec![plan("claude", 60.)]);
        let mut layout = Layout::new(&settings(4, true, true), &fresh, NOW);
        assert_eq!(layout.height(), BASE_HEIGHT);
        layout.ready = Some(60_000_000_000);
        assert_eq!(layout.height(), BASE_HEIGHT + READY_ROW);
    }

    #[test]
    fn a_plan_older_than_a_day_leaves_no_section() {
        let stale = Plans::Loaded(vec![plan("claude", 90_000.)]);
        let layout = Layout::new(&settings(4, true, true), &stale, NOW);
        assert!(!layout.plans);
        assert_eq!(layout.height(), BASE_HEIGHT - SECTION);
        assert!(Layout::new(&settings(4, true, true), &Plans::Loaded(Vec::new()), NOW).height() < BASE_HEIGHT);
    }

    #[test]
    fn a_plan_that_is_not_updating_still_counts_toward_the_section() {
        let idle = Plans::Loaded(vec![plan("claude", 7200.)]);
        let layout = Layout::new(&settings(4, true, true), &idle, NOW);
        assert!(layout.plans);
        assert_eq!(layout.height(), BASE_HEIGHT);
        assert_eq!(layout.plans(&idle, NOW).len(), 1);
    }

    #[test]
    fn the_layout_stays_as_decided_when_plans_change_while_open() {
        let fresh = Plans::Loaded(vec![plan("claude", 60.), plan("codex", 60.)]);
        let stale = Plans::Loaded(vec![plan("claude", 90_000.)]);

        // Opened with a plan: the section keeps its room and draws nothing
        // once the plan is over a day old; the height never changes.
        let open_with = Layout::new(&settings(4, true, true), &fresh, NOW);
        let height = open_with.height();
        assert_eq!(open_with.plans(&fresh, NOW).len(), 2);
        assert!(open_with.plans(&stale, NOW + 1.).is_empty());
        assert_eq!(open_with.height(), height);

        // Opened without one: a plan appearing later is not drawn, so the
        // footer is never pushed out of the smaller window.
        let open_without = Layout::new(&settings(4, true, true), &stale, NOW);
        assert!(open_without.plans(&fresh, NOW + 1.).is_empty());
        assert_eq!(open_without.height(), BASE_HEIGHT - SECTION);

        // Switched off in Settings: never drawn, whatever the plans do.
        let off = Layout::new(&settings(4, false, true), &fresh, NOW);
        assert!(off.plans(&fresh, NOW).is_empty());

        // At most three, as before.
        let many = Plans::Loaded((0..5).map(|i| plan(&format!("p{i}"), 1.)).collect());
        assert_eq!(Layout::new(&settings(4, true, true), &many, NOW).plans(&many, NOW).len(), 3);
    }
}
