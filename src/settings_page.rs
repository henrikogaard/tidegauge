//! Settings as a grouped list: a name on the left, one control on the right,
//! and at most one quiet line under the name. Explanations live behind the
//! header's ⓘ.

use crate::controls::{button, button_indexed, segment, segment_group, switch};
use crate::locale::text as l;
use crate::settings::{
    localized_metric_label, localized_style_label, style_fits, ChartStyle, ColorMode, MenuPreset, Settings, MENU_METRICS,
    MENU_STYLES,
};
use crate::theme as t;
use crate::ui::{caption, card, update_preference, Tab, TideGaugeView};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::prelude::*;
use gpui_kit::*;

/// Slider state the settings and sound pages keep between renders.
pub struct Sliders {
    pub cpu: Entity<SliderState>,
    pub mem: Entity<SliderState>,
    /// One app's CPU, which can pass 100 % across cores.
    pub app: Entity<SliderState>,
    /// One app's memory, in GB.
    pub app_memory: Entity<SliderState>,
    /// The chip temperature alert's level, in °C.
    pub chip_temp: Entity<SliderState>,
    /// The low-battery alert's charge level, in %.
    pub battery_low: Entity<SliderState>,
    /// Heavy disk activity, in MB/s.
    pub disk_alert: Entity<SliderState>,
    /// Heavy network activity, in MB/s.
    pub network_alert: Entity<SliderState>,
    /// How see-through the window and the menu-bar panel are, in percent.
    pub transparency: Entity<SliderState>,
    pub volume: Entity<SliderState>,
    /// When the volume was last dragged; the device's reading lags, so the
    /// slider isn't pulled back to it for a moment.
    pub volume_touched: Option<std::time::Instant>,
    /// The input device's (microphone's) volume, kept the same way.
    pub input_volume: Entity<SliderState>,
    pub input_touched: Option<std::time::Instant>,
}

impl Sliders {
    pub fn new(cx: &mut Context<TideGaugeView>) -> Self {
        let settings = Settings::load();
        let threshold = |value: f64| SliderState::new().min(10.).max(100.).step(5.).default_value(value as f32);
        let cpu = cx.new(|_| threshold(settings.alert_cpu_pct));
        let mem = cx.new(|_| threshold(settings.alert_mem_pct));
        let (low, high) = crate::settings::APP_CPU_RANGE;
        let app = cx.new(|_| SliderState::new().min(low as f32).max(high as f32).step(10.).default_value(settings.alert_app_cpu_pct as f32));
        let (low, high) = crate::settings::APP_MEMORY_RANGE;
        let app_memory = cx.new(|_| SliderState::new().min(low as f32).max(high as f32).step(1.).default_value(settings.alert_app_mem_gb as f32));
        let volume = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(50.));
        let input_volume = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(50.));
        let (low, high) = crate::settings::CHIP_TEMP_RANGE;
        let chip_temp = cx.new(|_| SliderState::new().min(low as f32).max(high as f32).step(1.).default_value(settings.alert_temp_c as f32));
        let (low, high) = crate::settings::BATTERY_LOW_RANGE;
        let battery_low = cx.new(|_| SliderState::new().min(low as f32).max(high as f32).step(5.).default_value(settings.alert_battery_low_pct as f32));
        let (low, high) = crate::settings::TRANSPARENCY_RANGE;
        let transparency = cx.new(|_| SliderState::new().min(low as f32).max(high as f32).step(5.).default_value(settings.transparency_amount as f32));
        let (low, high) = crate::settings::DISK_ALERT_RANGE;
        let disk_alert = cx.new(|_| SliderState::new().min(low as f32).max(high as f32).step(10.).default_value(settings.alert_disk_mbps as f32));
        let (low, high) = crate::settings::NETWORK_ALERT_RANGE;
        let network_alert = cx.new(|_| SliderState::new().min(low as f32).max(high as f32).step(1.).default_value(settings.alert_network_mbps as f32));
        let setters: [(&Entity<SliderState>, fn(&mut Settings, f64)); 9] = [
            (&cpu, |s, v| s.alert_cpu_pct = v),
            (&mem, |s, v| s.alert_mem_pct = v),
            (&app, |s, v| s.alert_app_cpu_pct = v),
            (&app_memory, |s, v| s.alert_app_mem_gb = v),
            (&chip_temp, |s, v| s.alert_temp_c = v),
            (&battery_low, |s, v| s.alert_battery_low_pct = v),
            (&transparency, |s, v| s.transparency_amount = v),
            (&disk_alert, |s, v| s.alert_disk_mbps = v),
            (&network_alert, |s, v| s.alert_network_mbps = v),
        ];
        for (state, set) in setters {
            cx.subscribe(state, move |view: &mut TideGaugeView, _, event: &SliderEvent, cx| {
                let value = match event {
                    SliderEvent::Change(value) | SliderEvent::Release(value) => value.end() as f64,
                };
                let saved = crate::settings::mutate(|s| set(s, value));
                view.settings_error = saved.err().map(|_| {
                    l("Settings could not be saved. Try again.", "Innstillingene kunne ikke lagres. Prøv igjen.").to_string()
                });
                cx.notify();
            })
            .detach();
        }
        cx.subscribe(&volume, |view: &mut TideGaugeView, _, event: &SliderEvent, cx| {
            let value = match event {
                SliderEvent::Change(value) | SliderEvent::Release(value) => value.end(),
            };
            view.sliders.volume_touched = Some(std::time::Instant::now());
            let id = view.snap.audio.output_id;
            view.audio_error = crate::audio::set_output_volume(id, value / 100.).err();
            std::sync::Arc::make_mut(&mut view.snap).audio.device_volume = Some(value / 100.);
            cx.notify();
        })
        .detach();
        cx.subscribe(&input_volume, |view: &mut TideGaugeView, _, event: &SliderEvent, cx| {
            let value = match event {
                SliderEvent::Change(value) | SliderEvent::Release(value) => value.end(),
            };
            view.sliders.input_touched = Some(std::time::Instant::now());
            let id = view.snap.audio.input.id;
            view.audio_error = crate::audio::set_volume(crate::audio::Direction::Input, id, value / 100.).err();
            std::sync::Arc::make_mut(&mut view.snap).audio.input.volume = Some(value / 100.);
            cx.notify();
        })
        .detach();
        Self { cpu, mem, app, app_memory, chip_temp, battery_low, disk_alert, network_alert, transparency, volume, volume_touched: None, input_volume, input_touched: None }
    }

    /// Bring the sliders back in line with what is saved or reported, unless
    /// the person is moving them right now.
    pub fn sync(&self, view_volume: Option<f32>, input_volume: Option<f32>, window: &mut Window, cx: &mut App) {
        let settings = Settings::load();
        for (state, value) in [
            (&self.cpu, settings.alert_cpu_pct as f32),
            (&self.mem, settings.alert_mem_pct as f32),
            (&self.app, settings.alert_app_cpu_pct as f32),
            (&self.app_memory, settings.alert_app_mem_gb as f32),
            (&self.chip_temp, settings.alert_temp_c as f32),
            (&self.battery_low, settings.alert_battery_low_pct as f32),
            (&self.transparency, settings.transparency_amount as f32),
            (&self.disk_alert, settings.alert_disk_mbps as f32),
            (&self.network_alert, settings.alert_network_mbps as f32),
        ] {
            if (state.read(cx).value().end() - value).abs() > 0.5 {
                state.update(cx, |s, cx| s.set_value(value, window, cx));
            }
        }
        for (state, touched, reading) in [
            (&self.volume, self.volume_touched, view_volume),
            (&self.input_volume, self.input_touched, input_volume),
        ] {
            let settling = touched.is_some_and(|at| at.elapsed().as_millis() < 1500);
            if let (Some(volume), false) = (reading, settling) {
                let value = volume * 100.;
                if (state.read(cx).value().end() - value).abs() > 0.5 {
                    state.update(cx, |s, cx| s.set_value(value, window, cx));
                }
            }
        }
    }
}

/// A slider drawn in Tidegauge's colours, `width` wide.
pub fn slider(state: &Entity<SliderState>, width: f32, color: Hsla) -> impl IntoElement {
    div().w(px(width)).flex_shrink_0().child(Slider::new(state).bg(color).text_color(gpui_kit::white()))
}

/// One settings row: the name and an optional quiet line on the left, the
/// control on the right.
pub(crate) fn row(name: impl Into<SharedString>, detail: Option<String>, control: impl IntoElement, first: bool, dark: bool) -> Div {
    div()
        .min_h(t::ROW_H)
        .px(t::SPACE_4)
        .py(t::SPACE_2)
        .flex()
        .items_center()
        .gap(t::SPACE_4)
        .when(!first, |d| d.border_t_1().border_color(t::glass_divider(dark)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(t::TEXT_ROW).child(name.into()))
                .when_some(detail, |d, detail| {
                    d.child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).child(detail))
                }),
        )
        .child(div().flex_shrink_0().flex().items_center().gap(t::SPACE_3).child(control))
}

/// The Settings sections in page order, for the jump list and its anchors.
pub const SECTION_COUNT: usize = 5;
pub const ALERTS: usize = 1;

fn section_label(index: usize) -> &'static str {
    match index {
        0 => l("General", "Generelt"),
        1 => l("Alerts", "Varsler"),
        2 => l("Menu bar & panel", "Menylinje og panel"),
        3 => l("Look", "Utseende"),
        _ => l("About", "Om"),
    }
}

/// One scroll anchor per section, tied to the Settings scroll area.
pub fn section_anchors(handle: &ScrollHandle) -> Vec<ScrollAnchor> {
    (0..SECTION_COUNT).map(|_| ScrollAnchor::for_handle(handle.clone())).collect()
}

/// Buttons at the top of Settings that scroll to each section.
fn jump_list(view: &TideGaugeView, dark: bool) -> Div {
    div().flex().flex_wrap().gap(t::SPACE_2).children((0..SECTION_COUNT).map(|i| {
        let anchor = view.section_anchors[i].clone();
        button_indexed(format!("settings-jump-{i}"), section_label(i), false, dark, 0, move |window, cx| {
            anchor.scroll_to(window, cx);
            window.refresh();
        })
    }))
}

/// A section: a heading, then its groups. The anchor is where the jump list
/// scrolls to.
fn section(index: usize, view: &TideGaugeView, groups: Vec<Div>) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("settings-section-{index}")))
        .anchor_scroll(Some(view.section_anchors[index].clone()))
        .flex()
        .flex_col()
        .gap(t::SPACE_4)
        .child(
            div()
                .px(t::SPACE_4)
                .text_size(t::TEXT_EMPH)
                .font_weight(FontWeight::SEMIBOLD)
                .child(section_label(index)),
        )
        .children(groups)
}

/// Rows in a card with no caption of their own, under a section heading.
fn plain_group(rows: Vec<Div>, dark: bool) -> Div {
    card(dark).p_0().gap_0().children(rows)
}

/// A titled group of rows, like a section of macOS System Settings.
pub(crate) fn group(title: &str, rows: Vec<Div>, dark: bool) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t::SPACE_2)
        .child(div().px(t::SPACE_4).child(caption(title, dark)))
        .child(card(dark).p_0().gap_0().children(rows))
}

fn choice(
    id: String,
    label: &'static str,
    aria: String,
    active: bool,
    dark: bool,
    this: Entity<TideGaugeView>,
    change: impl Fn(&mut Settings) + 'static,
) -> impl IntoElement {
    crate::controls::control(
        crate::controls::ControlSpec {
            id,
            label: label.to_string(),
            aria: Some(aria),
            role: Role::RadioButton,
            tab_index: 0,
            selected: active,
            accent: t::accent(dark),
            dark,
            framed: false,
        },
        move |window, cx| update_preference(&this, |settings| change(settings), window, cx),
    )
}

fn preference_switch(
    id: String,
    aria: String,
    on: bool,
    dark: bool,
    this: Entity<TideGaugeView>,
    change: impl Fn(&mut Settings, bool) + 'static,
) -> impl IntoElement {
    switch(id, aria, on, dark, move |window, cx| {
        update_preference(&this, |settings| change(settings, !on), window, cx)
    })
}

/// Save the language and switch to it at once: the next frame, the filter
/// fields and the menu-bar menu all use it.
fn set_language(this: &Entity<TideGaugeView>, value: Option<&'static str>, window: &mut Window, cx: &mut App) {
    let saved = crate::settings::mutate(|s| s.language = value.map(str::to_string));
    crate::locale::set_language(value);
    this.update(cx, |view, cx| {
        view.settings_error = saved.err().map(|_| {
            l("Settings could not be saved. Try again.", "Innstillingene kunne ikke lagres. Prøv igjen.").to_string()
        });
        view.process_filter.update(cx, |input, cx| {
            input.set_placeholder(l("Filter by name or PID", "Filtrer på navn eller PID"), window, cx)
        });
        view.startup_filter.update(cx, |input, cx| {
            input.set_placeholder(l("Filter by app or label", "Filtrer på app eller etikett"), window, cx)
        });
        cx.notify();
    });
}

/// Register the shortcut first and save it only once macOS has taken it, so
/// a shortcut another app holds is never shown as on.
fn set_panel_shortcut(this: &Entity<TideGaugeView>, value: Option<&'static str>, cx: &mut App) {
    // The one in effect before, to put back if this change does not stick.
    let previous = crate::shortcut::active();
    let error = match crate::shortcut::apply(value) {
        Ok(()) => crate::settings::mutate(|s| s.panel_shortcut = value.map(str::to_string)).err().map(|_| {
            let _ = crate::shortcut::apply(previous);
            l("Settings could not be saved. Try again.", "Innstillingene kunne ikke lagres. Prøv igjen.").to_string()
        }),
        Err(error) => {
            let _ = crate::shortcut::apply(previous);
            Some(error)
        }
    };
    this.update(cx, |view, cx| {
        view.settings_error = error;
        cx.notify();
    });
}

pub(crate) fn set_launch_at_login(enabled: bool, this: &Entity<TideGaugeView>, cx: &mut App) {
    let error = match crate::login::set_enabled(enabled) {
        Ok(status) => crate::settings::mutate(|settings| settings.launch_at_login = status.is_registered())
            .err()
            .map(|_| {
                l(
                    "The login setting changed, but its local preference could not be saved.",
                    "Påloggingsinnstillingen ble endret, men kunne ikke lagres lokalt.",
                )
                .to_string()
            }),
        Err(error) => Some(error.to_string()),
    };
    this.update(cx, |view, cx| {
        view.settings_error = error;
        cx.notify();
    });
}

/// The switch for the live JSON file, with its path and a way to show it.
/// Turning it off deletes the file at once.
fn live_file_row(settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let on = settings.live_export_enabled;
    let path = crate::live_export::path();
    let detail = format!(
        "{} {}",
        l(
            "Readings for scripts, updated every 2 seconds, in",
            "Målinger for skript, oppdatert hvert 2. sekund, i"
        ),
        path.display()
    );
    let reveal = (on && path.exists()).then(|| {
        let path = path.clone();
        button(
            "live-file-reveal",
            l("Reveal", "Vis i Finder"),
            false,
            dark,
            move |_, _| crate::storage::reveal(&path),
        )
    });
    let toggle = switch(
        "live-file",
        l(
            "Write live readings to a file",
            "Skriv levende målinger til en fil",
        ),
        on,
        dark,
        move |window, cx| {
            update_preference(&this, |s| s.live_export_enabled = !on, window, cx);
            if on {
                crate::live_export::remove();
            }
        },
    );
    row(
        l(
            "Write live readings to a file",
            "Skriv levende målinger til en fil",
        ),
        Some(detail),
        div()
            .flex()
            .items_center()
            .gap(t::SPACE_3)
            .children(reveal)
            .child(toggle),
        false,
        dark,
    )
}

/// The General rows and the Look rows (appearance, colors, charts).
fn general(view: &TideGaugeView, settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> (Div, Div) {
    let appearance = segment_group("appearance-options", l("Appearance", "Utseende"), dark).children(
        [(None, l("System", "System")), (Some(false), l("Light", "Lyst")), (Some(true), l("Dark", "Mørkt"))]
            .into_iter()
            .enumerate()
            .map(|(i, (value, label))| {
                choice(
                    format!("appearance-{i}"),
                    label,
                    format!("{}: {label}", l("Appearance", "Utseende")),
                    settings.dark == value,
                    dark,
                    this.clone(),
                    move |settings| settings.dark = value,
                )
            }),
    );
    let colors = segment_group("color-options", l("Colors", "Farger"), dark).children(
        [
            (ColorMode::Tidegauge, "Tidegauge"),
            (ColorMode::Macos, l("macOS accent", "macOS-aksentfarge")),
            (ColorMode::Calm, l("Calm", "Rolig")),
            (ColorMode::Colorblind, l("Color-blind safe", "Fargeblindvennlig")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (value, label))| {
            choice(
                format!("colors-{i}"),
                label,
                format!("{}: {label}", l("Colors", "Farger")),
                settings.colors == value,
                dark,
                this.clone(),
                move |settings| settings.colors = value,
            )
        }),
    );
    let themes = segment_group("theme-options", l("Theme", "Tema"), dark).children(
        [
            (crate::settings::Theme::Graphite, l("Graphite", "Grafitt")),
            (crate::settings::Theme::Ocean, l("Ocean", "Hav")),
            (crate::settings::Theme::Sand, l("Sand", "Sand")),
            (crate::settings::Theme::Forest, l("Forest", "Skog")),
            (crate::settings::Theme::Contrast, l("High contrast", "Høy kontrast")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (value, label))| {
            choice(
                format!("theme-{i}"),
                label,
                format!("{}: {label}", l("Theme", "Tema")),
                settings.theme == value,
                dark,
                this.clone(),
                move |settings| settings.theme = value,
            )
        }),
    );
    let charts = segment_group("chart-options", l("Charts", "Diagrammer"), dark).children(
        [
            (ChartStyle::Line, l("Line", "Linje")),
            (ChartStyle::Filled, l("Filled", "Fylt")),
            (ChartStyle::Bars, l("Bars", "Søyler")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (value, label))| {
            choice(
                format!("charts-{i}"),
                label,
                format!("{}: {label}", l("Charts", "Diagrammer")),
                settings.charts == value,
                dark,
                this.clone(),
                move |settings| settings.charts = value,
            )
        }),
    );
    let mut language = segment_group("language-options", l("Language", "Språk"), dark);
    for (i, (value, label)) in [(None, l("System", "System")), (Some("en"), l("English", "English")), (Some("nb"), l("Norsk", "Norsk"))]
        .into_iter()
        .enumerate()
    {
        let target = this.clone();
        language = language.child(segment(
            format!("language-{i}"),
            label,
            settings.language.as_deref() == value,
            dark,
            t::accent(dark),
            move |window, cx| set_language(&target, value, window, cx),
        ));
    }
    let app_cpu = segment_group("app-cpu-options", l("App CPU shown as", "App-CPU vises som"), dark).children(
        [(false, crate::app_cpu::AppCpu::new(1, false).unit()), (true, crate::app_cpu::AppCpu::new(1, true).unit())]
            .into_iter()
            .enumerate()
            .map(|(i, (per_core, label))| {
                choice(
                    format!("app-cpu-{i}"),
                    label,
                    format!("{}: {label}", l("App CPU shown as", "App-CPU vises som")),
                    settings.app_cpu_per_core == per_core,
                    dark,
                    this.clone(),
                    move |settings| settings.app_cpu_per_core = per_core,
                )
            }),
    );
    let mut shortcut = segment_group("shortcut-options", l("Open the panel", "Åpne panelet"), dark);
    let choices = std::iter::once((None, l("Off", "Av"))).chain(crate::shortcut::CHOICES.iter().map(|c| (Some(c.0), c.1)));
    for (i, (value, label)) in choices.enumerate() {
        let target = this.clone();
        shortcut = shortcut.child(segment(
            format!("shortcut-{i}"),
            label,
            crate::shortcut::active() == value,
            dark,
            t::accent(dark),
            move |_, cx| set_panel_shortcut(&target, value, cx),
        ));
    }
    let login = crate::login::status();
    let login_control: AnyElement = if login.can_change() {
        let on = login.is_registered();
        let target = this.clone();
        let aria = format!("{}: {}", l("Launch at login", "Start ved pålogging"), login.control_label());
        switch("launch-at-login", aria, on, dark, move |_, cx| {
            set_launch_at_login(!on, &target, cx)
        })
        .into_any_element()
    } else {
        div()
            .text_size(t::TEXT_BODY)
            .text_color(t::ink_dim(dark))
            .child(l("Unavailable", "Utilgjengelig"))
            .into_any_element()
    };
    let look = plain_group(
        vec![
            row(l("Appearance", "Utseende"), None, appearance, true, dark),
            row(
                l("Theme", "Tema"),
                Some(l("Each theme has a light and a dark version.", "Hvert tema har en lys og en mørk versjon.").into()),
                themes,
                false,
                dark,
            ),
            row(l("Colors", "Farger"), None, colors, false, dark),
            row(l("Charts", "Diagrammer"), None, charts, false, dark),
        ],
        dark,
    );
    let general = plain_group(
        vec![
            row(l("Language", "Språk"), None, language, true, dark),
            row(
                l("App CPU shown as", "App-CPU vises som"),
                Some(l("In every list of apps and processes. 100% of one core is what Activity Monitor shows.", "I alle lister over apper og prosesser. 100 % av én kjerne er det Aktivitetsmonitor viser.").to_string()),
                app_cpu,
                false,
                dark,
            ),
            row(
                l("Open the panel", "Åpne panelet"),
                Some(match crate::shortcut::label(settings.panel_shortcut.as_deref()) {
                    // Saved but not in effect: another app took it while
                    // Tidegauge was not running.
                    Some(saved) if crate::shortcut::active().is_none() => {
                        format!("{saved} {}", l("is used by another app; choose it again or pick another.", "brukes av en annen app; velg den igjen eller velg en annen."))
                    }
                    _ => l("A shortcut that opens the menu-bar panel from any app.", "En snarvei som åpner menylinjepanelet fra hvilken som helst app.").into(),
                }),
                shortcut,
                false,
                dark,
            ),
            row(
                l("Launch at login", "Start ved pålogging"),
                (!login.can_change() || login.needs_approval()).then(|| login.message().to_string()),
                login_control,
                false,
                dark,
            ),
            live_file_row(settings, dark, this.clone()),
            keep_awake_row(view, dark, this),
        ],
        dark,
    );
    (general, look)
}

/// Where the windows are see-through, and by how much. The amount is shared by
/// the dashboard and the menu-bar panel.
fn transparency(view: &TideGaugeView, settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    use crate::settings::Transparency;
    let reduced = crate::appearance::reduce_transparency();
    let wanted =
        settings.transparency != Transparency::Off || settings.panel_transparency || settings.liquid_glass;
    let liquid_detail = if reduced && settings.liquid_glass {
        l("Off while macOS Reduce transparency is on.", "Av så lenge macOS har Reduser gjennomsiktighet på.")
    } else if crate::appearance::supports_liquid_glass() {
        l(
            "Native macOS translucent glass, floating sidebar rail, specular borders, and frosted menu-bar popover.",
            "Ekte gjennomsiktig macOS-glass, svevende sidefelt, lyskanter og frostet menylinjepanel.",
        )
    } else {
        l(
            "Translucent glass styling, floating sidebar rail, specular borders, and frosted menu-bar popover.",
            "Gjennomsiktig glass-stil, svevende sidefelt, lyskanter og frostet menylinjepanel.",
        )
    };
    let liquid_row = row(
        l("Liquid Glass", "Flytende glass"),
        Some(liquid_detail.into()),
        preference_switch(
            "settings-liquid-glass".into(),
            l("Liquid Glass", "Flytende glass").into(),
            settings.liquid_glass,
            dark,
            this.clone(),
            |s, on| s.liquid_glass = on,
        ),
        true,
        dark,
    );
    let window = segment_group("transparency-window-options", l("Main window", "Hovedvindu"), dark).children(
        [
            (Transparency::Off, l("Off", "Av")),
            (Transparency::Sidebar, l("Sidebar only", "Bare sidefeltet")),
            (Transparency::Window, l("Whole window", "Hele vinduet")),
            (Transparency::Everything, l("Everything", "Alt")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (value, label))| {
            choice(
                format!("transparency-window-{i}"),
                label,
                format!("{}: {label}", l("Main window", "Hovedvindu")),
                settings.transparency == value,
                dark,
                this.clone(),
                move |settings| settings.transparency = value,
            )
        }),
    );
    let panel = segment_group("transparency-panel-options", l("Menu-bar panel", "Menylinjepanel"), dark).children(
        [(false, l("Off", "Av")), (true, l("On", "På"))].into_iter().enumerate().map(|(i, (value, label))| {
            choice(
                format!("transparency-panel-{i}"),
                label,
                format!("{}: {label}", l("Menu-bar panel", "Menylinjepanel")),
                settings.panel_transparency == value,
                dark,
                this.clone(),
                move |settings| settings.panel_transparency = value,
            )
        }),
    );
    let mut rows = vec![
        liquid_row,
        row(
            l("Main window", "Hovedvindu"),
            (reduced && wanted).then(|| l("Off while macOS Reduce transparency is on.", "Av så lenge macOS har Reduser gjennomsiktighet på.").to_string()),
            window,
            false,
            dark,
        ),
        row(l("Menu-bar panel", "Menylinjepanel"), None, panel, false, dark),
    ];
    if wanted {
        rows.push(row(
            l("Amount", "Mengde"),
            Some(crate::locale::percent(settings.transparency_amount, 0)),
            slider(&view.sliders.transparency, 140., t::accent(dark)),
            false,
            dark,
        ));
    }
    group(l("Transparency", "Gjennomsiktighet"), rows, dark)
}

/// Keep awake: a switch, and how long it lasts once on.
fn keep_awake_row(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let status = crate::keepawake::status();
    let detail = if status.active {
        Some(match status.remaining {
            Some(remaining) => format!(
                "{} {}:{:02}",
                l("On · ends in", "På · slutter om"),
                remaining.as_secs() / 60,
                remaining.as_secs() % 60
            ),
            None => l("On until you turn it off", "På til du slår den av").into(),
        })
    } else {
        Some(l("Stops the Mac from going to sleep on its own.", "Hindrer at Macen går i dvale av seg selv.").into())
    };
    let start = |minutes: Option<u64>| {
        crate::keepawake::start(minutes.map(|m| std::time::Duration::from_secs(m * 60)))
    };
    let mut durations = segment_group("awake-durations", l("Keep awake for", "Hold våken i"), dark);
    for (minutes, label) in [
        (Some(15), l("15 min", "15 min")),
        (Some(30), l("30 min", "30 min")),
        (Some(60), l("1 hour", "1 time")),
        (None, l("Until stopped", "Frem til stopp")),
    ] {
        let target = this.clone();
        durations = durations.child(segment(
            format!("awake-{minutes:?}"),
            label,
            view.awake_choice == minutes,
            dark,
            t::accent(dark),
            move |_, cx| {
                let active = crate::keepawake::status().active;
                let result = if active { start(minutes) } else { Ok(()) };
                target.update(cx, |v, cx| {
                    v.awake_choice = minutes;
                    v.settings_error = result.err();
                    cx.notify();
                });
            },
        ));
    }
    let on = status.active;
    let choice = view.awake_choice;
    let toggle = switch("keep-awake", l("Keep awake", "Hold våken"), on, dark, move |_, cx| {
        let result = if on { crate::keepawake::stop() } else { start(choice) };
        this.update(cx, |v, cx| {
            v.settings_error = result.err();
            cx.notify();
        });
    });
    row(
        l("Keep awake", "Hold våken"),
        detail,
        div().flex().items_center().gap(t::SPACE_3).child(durations).child(toggle),
        false,
        dark,
    )
    .when_some(status.error, |d, error| d.child(div().text_size(t::TEXT_SMALL).text_color(t::warn(dark)).child(error)))
}

fn alerts(view: &TideGaugeView, settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mbps = |value: f64| format!("{} MB/s", crate::locale::number(value, 0));
    let pct = crate::engine::fmt_pct;
    let rows = vec![
        (
            "cpu",
            "CPU",
            format!("{} {} {}", l("Above", "Over"), pct(settings.alert_cpu_pct), l("for 20 seconds", "i 20 sekunder")),
            Some(&view.sliders.cpu),
            settings.alert_cpu_enabled,
        ),
        (
            "mem",
            l("Memory in use", "Minne i bruk"),
            format!("{} {} {}", l("Above", "Over"), pct(settings.alert_mem_pct), l("for 20 seconds", "i 20 sekunder")),
            Some(&view.sliders.mem),
            settings.alert_mem_enabled,
        ),
        (
            "pressure",
            l("Memory pressure", "Minnepress"),
            l("Warning or critical for 20 seconds", "Advarsel eller kritisk i 20 sekunder").to_string(),
            None,
            settings.alert_pressure_enabled,
        ),
        (
            "disk",
            "Disk",
            format!("{} {} {}", l("Above", "Over"), mbps(settings.alert_disk_mbps), l("for 30 seconds", "i 30 sekunder")),
            Some(&view.sliders.disk_alert),
            settings.alert_disk_enabled,
        ),
        (
            "net",
            l("Network", "Nettverk"),
            format!("{} {} {}", l("Above", "Over"), mbps(settings.alert_network_mbps), l("for 30 seconds", "i 30 sekunder")),
            Some(&view.sliders.network_alert),
            settings.alert_network_enabled,
        ),
        (
            "offline",
            l("Network lost", "Nettverk borte"),
            l("No connection for 10 seconds, and again when it is back", "Ingen tilkobling i 10 sekunder, og igjen når den er tilbake").to_string(),
            None,
            settings.alert_offline_enabled,
        ),
        (
            "app",
            l("Any one app", "Én enkelt app"),
            format!("{} {} {}", l("CPU above", "CPU over"), pct(settings.alert_app_cpu_pct), l("for 5 minutes", "i 5 minutter")),
            Some(&view.sliders.app),
            settings.alert_app_enabled,
        ),
        (
            "app-memory",
            l("Any one app's memory", "Minne for én app"),
            format!("{} {} GB {}", l("Above", "Over"), crate::locale::number(settings.alert_app_mem_gb, 0), l("for 5 minutes", "i 5 minutter")),
            Some(&view.sliders.app_memory),
            settings.alert_app_mem_enabled,
        ),
        (
            "leak",
            l("Memory keeps growing", "Minnet vokser stadig"),
            l("An app gains 1 GB or more, steadily, over 3 hours", "En app øker jevnt med 1 GB eller mer over 3 timer").to_string(),
            None,
            settings.alert_leak_enabled,
        ),
        (
            "low-disk",
            l("Startup disk space", "Plass på oppstartsdisken"),
            l("Under 10 GB free for a minute", "Under 10 GB ledig i ett minutt").to_string(),
            None,
            settings.alert_low_disk_enabled,
        ),
        (
            "chip-temp",
            l("Chip temperature", "Brikketemperatur"),
            format!("{} {} {}", l("Hottest sensor above", "Varmeste sensor over"), crate::engine::fmt_celsius(settings.alert_temp_c), l("for 30 seconds", "i 30 sekunder")),
            Some(&view.sliders.chip_temp),
            settings.alert_temp_enabled,
        ),
        (
            "thermal",
            l("Overheating", "Overoppheting"),
            l("macOS slows the Mac down to cool it", "macOS senker farten for å kjøle Macen").to_string(),
            None,
            settings.alert_thermal_enabled,
        ),
        (
            "disk-health",
            l("Disk health", "Diskhelse"),
            l("An internal disk reports failing health", "En intern disk melder dårlig helse").to_string(),
            None,
            settings.alert_disk_health_enabled,
        ),
        (
            "battery-low",
            l("Low battery", "Lavt batteri"),
            format!("{} {}", l("On battery at or below", "På batteri ved eller under"), pct(settings.alert_battery_low_pct)),
            Some(&view.sliders.battery_low),
            settings.alert_battery_low_enabled,
        ),
        (
            "battery-full",
            l("Battery charged", "Batteriet er ladet"),
            l("Once when charging reaches 100%", "Én gang når ladingen når 100 %").to_string(),
            None,
            settings.alert_battery_full_enabled,
        ),
    ];
    // A Mac that has no battery has nothing to alert about.
    let no_battery = view.snap.battery.confirmed_absent();
    let rows = rows.into_iter().filter(|(key, ..)| !(no_battery && key.starts_with("battery-")));
    group(
        l("Triggers", "Utløsere"),
        rows.enumerate()
            .map(|(i, (key, name, detail, threshold, on))| {
                let control = div()
                    .flex()
                    .items_center()
                    .gap(t::SPACE_4)
                    .when_some(threshold, |d, state| {
                        let metric = match key {
                            "mem" | "app-memory" => t::Metric::Memory,
                            "disk" => t::Metric::Disk,
                            "net" => t::Metric::Network,
                            _ => t::Metric::Cpu,
                        };
                        d.child(slider(state, 140., metric.accent(dark)))
                    })
                    .child(preference_switch(
                        format!("alert-{key}"),
                        format!("{} {name}", l("Alert for", "Varsel for")),
                        on,
                        dark,
                        this.clone(),
                        move |s, value| match key {
                            "cpu" => s.alert_cpu_enabled = value,
                            "mem" => s.alert_mem_enabled = value,
                            "disk" => s.alert_disk_enabled = value,
                            "app" => s.alert_app_enabled = value,
                            "app-memory" => s.alert_app_mem_enabled = value,
                            "leak" => s.alert_leak_enabled = value,
                            "low-disk" => s.alert_low_disk_enabled = value,
                            "thermal" => s.alert_thermal_enabled = value,
                            "pressure" => s.alert_pressure_enabled = value,
                            "chip-temp" => s.alert_temp_enabled = value,
                            "disk-health" => s.alert_disk_health_enabled = value,
                            "battery-low" => s.alert_battery_low_enabled = value,
                            "battery-full" => s.alert_battery_full_enabled = value,
                            "offline" => s.alert_offline_enabled = value,
                            _ => s.alert_network_enabled = value,
                        },
                    ));
                row(name, Some(detail), control, i == 0, dark)
            })
            .collect(),
        dark,
    )
}

/// Pick a Shortcut to run whenever an alert is sent. The menu is the user's
/// own library, read again as the page opens.
fn alert_shortcut(settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    use crate::alert_shortcut as shortcuts;
    shortcuts::refresh_library();
    let library = shortcuts::library();
    let chosen = settings.alert_shortcut.clone();
    let mut names = library.names.clone();
    if let Some(name) = chosen.as_ref().filter(|name| !names.contains(name)) {
        names.insert(0, name.clone());
    }
    let mut detail = if !library.loaded {
        l("Reading your Shortcuts…", "Leser snarveiene dine …").to_string()
    } else if library.failed && names.is_empty() {
        l("Your Shortcuts could not be read.", "Snarveiene dine kunne ikke leses.").to_string()
    } else if names.is_empty() {
        l("No Shortcuts found.", "Fant ingen snarveier.").to_string()
    } else {
        l(
            "Runs with the alert text when any alert is sent, at most every 30 seconds, even if notifications are blocked.",
            "Kjører med varselteksten når et varsel sendes, høyst hvert 30. sekund, også om varsler er blokkert.",
        )
        .to_string()
    };
    if let Some(run) = shortcuts::last_run() {
        let at = crate::history_browser::local_clock(run.at);
        detail.push_str(&match run.outcome {
            Ok(()) => format!(" {} {at}: {}.", l("Last run", "Sist kjørt"), l("ok", "ok")),
            Err(reason) => format!(" {} {at}: {} ({reason}).", l("Last run", "Sist kjørt"), l("failed", "feilet")),
        });
    }
    let mut chips = vec![(None, l("Off", "Av").to_string())];
    chips.extend(names.into_iter().map(|name| (Some(name.clone()), name)));
    let control = div()
        .flex()
        .flex_wrap()
        .justify_end()
        .gap(t::SPACE_2)
        .max_w(px(420.))
        .children(chips.into_iter().enumerate().map(|(i, (value, label))| {
            let this = this.clone();
            segment(
                format!("alert-shortcut-{i}"),
                label.clone(),
                chosen == value,
                dark,
                t::accent(dark),
                move |window, cx| {
                    let value = value.clone();
                    update_preference(&this, move |s| s.alert_shortcut = value, window, cx)
                },
            )
        }));
    group(
        l("Actions", "Handlinger"),
        vec![row(l("Run a Shortcut", "Kjør en snarvei"), Some(detail), control, true, dark)],
        dark,
    )
}

/// Whether alerts can reach the person, and a way to try one.
fn notifications(dark: bool) -> Div {
    use crate::notifications::{self, Permission};
    notifications::refresh_permission(false);
    let permission = notifications::permission();
    let (status, detail) = match permission {
        Permission::Allowed => (l("Allowed", "Tillatt"), l("Alerts appear as banners.", "Varsler vises som bannere.")),
        Permission::NoBanners => (
            l("Allowed, but banners are off", "Tillatt, men bannere er av"),
            l(
                "Alerts are delivered silently. Turn on banners or alerts in System Settings.",
                "Varsler leveres uten å vises. Slå på bannere eller varsler i Systeminnstillinger.",
            ),
        ),
        Permission::NotAsked => (
            l("Not asked yet", "Ikke spurt ennå"),
            l("macOS asks the first time an alert is sent.", "macOS spør første gang et varsel sendes."),
        ),
        Permission::Blocked => (
            l("Blocked", "Blokkert"),
            l("Alerts are dropped until notifications are allowed in System Settings.", "Varsler forkastes til varsler er tillatt i Systeminnstillinger."),
        ),
        Permission::Unavailable => (
            l("Unavailable", "Utilgjengelig"),
            l("Only the installed app can send notifications.", "Bare den installerte appen kan sende varsler."),
        ),
        Permission::Checking => (l("Checking…", "Sjekker …"), ""),
    };
    let action: Option<AnyElement> = match permission {
        Permission::NotAsked => Some(
            button_indexed("notifications-allow", l("Allow notifications", "Tillat varsler"), false, dark, 0, |_, _| {
                notifications::request_permission()
            })
            .into_any_element(),
        ),
        Permission::Blocked | Permission::NoBanners => Some(
            button_indexed(
                "notifications-open-settings",
                l("Open Notification Settings", "Åpne varselinnstillinger"),
                false,
                dark,
                0,
                |_, _| notifications::open_system_settings(),
            )
            .into_any_element(),
        ),
        _ => None,
    };
    let control = div()
        .flex()
        .items_center()
        .gap(t::SPACE_3)
        .child(div().text_size(t::TEXT_BODY).text_color(t::ink_dim(dark)).child(status))
        .children(action);
    let test = button_indexed(
        "notifications-test",
        l("Send test alert", "Send testvarsel"),
        false,
        dark,
        0,
        |_, _| notifications::send_test(),
    );
    group(
        l("Delivery", "Levering"),
        vec![
            row(
                l("Notification permission", "Tillatelse til varsler"),
                (!detail.is_empty()).then(|| detail.to_string()),
                control,
                true,
                dark,
            ),
            row(
                l("Test alert", "Testvarsel"),
                Some(l("Sends a real notification now.", "Sender et ekte varsel nå.").to_string()),
                test,
                false,
                dark,
            ),
        ],
        dark,
    )
}

fn menu_bar(view: &TideGaugeView, settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let has_battery = !view.snap.battery.confirmed_absent();
    let current = settings.menu_preset(has_battery);
    let presets = segment_group("menu-presets", l("Preset", "Forhåndsvalg"), dark).children(
        MenuPreset::ALL.into_iter().enumerate().map(|(i, preset)| {
            choice(
                format!("menu-preset-{i}"),
                preset.label(),
                format!("{}: {}", l("Preset", "Forhåndsvalg"), preset.label()),
                current == Some(preset),
                dark,
                this.clone(),
                move |settings| settings.apply_menu_preset(preset, has_battery),
            )
        }),
    );
    let preset_row = row(
        l("Preset", "Forhåndsvalg"),
        Some(
            match current {
                Some(_) => l("Replaces the readings below.", "Erstatter målingene under."),
                None => l("Your own mix of readings. Pick a preset to replace it.", "Din egen blanding av målinger. Velg et forhåndsvalg for å erstatte den."),
            }
            .to_string(),
        ),
        presets,
        true,
        dark,
    );
    let icon_name = l("Tidegauge icon", "Tidegauge-ikon");
    let mut rows = vec![row(
        icon_name,
        Some(l("Shown even when every reading is off.", "Vises også når alle målinger er av.").into()),
        preference_switch("launcher".into(), icon_name.into(), settings.show_app_icon, dark, this.clone(), |s, on| {
            s.show_app_icon = on
        }),
        false,
        dark,
    )];
    rows.insert(0, preset_row);
    for &(key, _) in MENU_METRICS.iter() {
        let name = localized_metric_label(key).expect("menu metric has a localized label");
        let selected = settings
            .menu_items
            .iter()
            .find(|item| item.metric == key)
            .map(|item| item.style.as_str())
            .unwrap_or("off");
        let choices = std::iter::once(("off", l("Off", "Av"))).chain(
            MENU_STYLES
                .iter()
                .filter(|(style, _)| style_fits(key, style))
                .map(|(style, _)| (*style, localized_style_label(style).expect("menu style has a localized label"))),
        );
        let group = segment_group(format!("settings-{key}"), name, dark).children(choices.enumerate().map(
            |(i, (style, label))| {
                choice(
                    format!("{key}-{style}-{i}"),
                    label,
                    format!("{name}: {label}"),
                    selected == style,
                    dark,
                    this.clone(),
                    move |settings| settings.set_menu_style(key, if style == "off" { None } else { Some(style) }),
                )
            },
        ));
        rows.push(row(name, None, group, false, dark));
    }
    let colors = segment_group("settings-menu-colors", l("Menu-bar colors", "Menylinjefarger"), dark).children(
        [
            ((false, false), l("Monochrome", "Ensfarget")),
            ((false, true), l("By load", "Etter last")),
            ((true, false), l("Colored", "Farget")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, ((colored, by_load), label))| {
            choice(
                format!("menu-colors-{i}"),
                label,
                format!("{}: {label}", l("Menu-bar colors", "Menylinjefarger")),
                settings.menu_colored == colored && (colored || settings.menu_by_load == by_load),
                dark,
                this.clone(),
                move |settings| {
                    settings.menu_colored = colored;
                    settings.menu_by_load = by_load;
                },
            )
        }),
    );
    rows.push(row(
        l("Menu-bar colors", "Menylinjefarger"),
        Some(l(
            "By load stays plain until a reading reaches a warning level. Colored and By load readings turn orange or red at warning levels.",
            "Etter last er ensfarget til en måling når et advarselsnivå. Farget og Etter last blir oransje eller røde ved advarsler.",
        ).into()),
        colors,
        false,
        dark,
    ));
    group(l("Menu bar", "Menylinje"), rows, dark)
}

/// Which tiles the menu-bar panel shows. At least one stays on, so the
/// panel always has a reading.
fn panel_tiles(settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let only_one = crate::settings::offered_tile_count(&settings.panel_tiles, crate::engine::latest().battery.confirmed_absent()) <= 1;
    let tiles = crate::settings::offered_choices(&crate::settings::PANEL_TILES, crate::engine::latest().battery.confirmed_absent());
    let rows = tiles
        .into_iter()
        .enumerate()
        .map(|(i, key)| {
            let enabled = settings.panel_tiles.iter().any(|x| x == key);
            let label = crate::ui::Card::from_key(key).map(|c| c.label()).unwrap_or(key);
            let control: AnyElement = if enabled && only_one {
                div().text_size(t::TEXT_BODY).text_color(t::ink_dim(dark)).child(l("Always shown", "Vises alltid")).into_any_element()
            } else {
                preference_switch(format!("panel-{key}"), format!("{} {label}", l("Show in the panel:", "Vis i panelet:")), enabled, dark, this.clone(), move |s, on| {
                    if !on {
                        s.panel_tiles.retain(|x| x != key);
                    } else if !s.panel_tiles.iter().any(|x| x == key) {
                        s.panel_tiles.push((*key).into());
                    }
                })
                .into_any_element()
            };
            row(label, None, control, i == 0, dark)
        })
        .collect::<Vec<_>>();
    // The two sections below the tiles. A plan that is not updating stays
    // hidden whatever the first switch says.
    let sections = [
        (
            "plans",
            l("AI plans", "AI-abonnementer"),
            Some(l("A plan that is not updating is left out", "Et abonnement som ikke oppdateres, skjules").to_string()),
            settings.panel_show_plans,
        ),
        ("apps", l("Busiest apps", "Mest aktive apper"), None, settings.panel_show_apps),
    ];
    let rows = rows
        .into_iter()
        .chain(sections.into_iter().map(|(key, label, detail, on)| {
            let control = preference_switch(format!("panel-section-{key}"), format!("{} {label}", l("Show in the panel:", "Vis i panelet:")), on, dark, this.clone(), move |s, on| {
                if key == "plans" {
                    s.panel_show_plans = on;
                } else {
                    s.panel_show_apps = on;
                }
            });
            row(label, detail, control, false, dark)
        }))
        .collect();
    group(l("Panel contents", "Innhold i panelet"), rows, dark)
}

fn overview(settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let mut rows = Vec::new();
    let favorites = crate::settings::offered_choices(&crate::settings::FAVORITE_METRICS, crate::engine::latest().battery.confirmed_absent());
    for (i, key) in favorites.into_iter().enumerate() {
        let enabled = settings.favorite_metrics.iter().any(|x| x == key);
        let label = crate::ui::Card::from_key(key).map(|c| c.label()).unwrap_or(key);
        rows.push(row(
            label,
            None,
            preference_switch(format!("favorite-{key}"), format!("{} {label}", l("Show on Overview:", "Vis i oversikten:")), enabled, dark, this.clone(), move |s, on| {
                if !on {
                    s.favorite_metrics.retain(|x| x != key);
                } else if !s.favorite_metrics.iter().any(|x| x == key) {
                    s.favorite_metrics.push((*key).into());
                }
            }),
            i == 0,
            dark,
        ));
    }
    rows.push(row(
        l("Compact layout", "Kompakt oppsett"),
        Some(l("Smaller cards without the extra rows.", "Mindre kort uten de ekstra radene.").into()),
        preference_switch("compact-dashboard".into(), l("Compact layout", "Kompakt oppsett").into(), settings.compact_dashboard, dark, this.clone(), |s, on| {
            s.compact_dashboard = on
        }),
        false,
        dark,
    ));
    let target = this.clone();
    rows.push(row(
        l("Dashboard layout", "Oppsett for oversikten"),
        Some(l("Cards, sidebar order and compact layout. Other settings stay.", "Kort, rekkefølge i sidefeltet og kompakt oppsett. Andre innstillinger beholdes.").to_string()),
        button_indexed("reset-dashboard", l("Reset layout", "Tilbakestill oppsett"), false, dark, 0, move |window, cx| {
            update_preference(&target, Settings::reset_dashboard, window, cx)
        }),
        false,
        dark,
    ));
    group(l("Overview", "Oversikt"), rows, dark)
}

/// The sidebar entries in their saved order, without Projects, which shows
/// inside Agents now. Positions and moves count only these.
fn sidebar_order(tabs: &[String]) -> Vec<String> {
    tabs.iter().filter(|key| *key != "projects").cloned().collect()
}

/// Move `key` one place up or down among the visible entries, swapping it
/// with its visible neighbour wherever that sits in the saved list.
fn move_sidebar_entry(tabs: &mut [String], key: &str, up: bool) {
    let order = sidebar_order(tabs);
    let Some(at) = order.iter().position(|x| x == key) else {
        return;
    };
    let Some(neighbour) = (if up { at.checked_sub(1) } else { (at + 1 < order.len()).then_some(at + 1) }) else {
        return;
    };
    let a = tabs.iter().position(|x| *x == order[at]);
    let b = tabs.iter().position(|x| *x == order[neighbour]);
    if let (Some(a), Some(b)) = (a, b) {
        tabs.swap(a, b);
    }
}

fn sidebar(settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let shown = sidebar_order(&settings.dashboard_tabs);
    let mut order = shown.clone();
    for key in crate::settings::DASHBOARD_TABS {
        if key != "projects" && !order.iter().any(|x| x == key) {
            order.push(key.into());
        }
    }
    let enabled_count = shown.len();
    let mut rows = Vec::new();
    for (row_index, key) in order.into_iter().enumerate() {
        let Some(tab) = Tab::from_key(&key) else {
            continue;
        };
        let position = shown.iter().position(|x| x == &key);
        // Arrows sit in a fixed-width slot so the switches line up; the first
        // row has no up arrow and the last no down arrow.
        let mut arrows = div().w(px(64.)).flex_shrink_0().flex().justify_end().gap(t::SPACE_1);
        if let Some(i) = position {
            for (up, icon, word) in [(true, "icons/arrow-up.svg", l("up", "opp")), (false, "icons/arrow-down.svg", l("down", "ned"))] {
                if (up && i == 0) || (!up && i + 1 >= enabled_count) {
                    continue;
                }
                let move_key = key.clone();
                let target = this.clone();
                arrows = arrows.child(crate::controls::icon_toggle(
                    format!("{}-{key}", if up { "up" } else { "down" }),
                    icon,
                    format!("{} {} {word}", l("Move", "Flytt"), tab.label()),
                    false,
                    dark,
                    move |window, cx| {
                        let move_key = move_key.clone();
                        update_preference(&target, move |s| move_sidebar_entry(&mut s.dashboard_tabs, &move_key, up), window, cx)
                    },
                ));
            }
        }
        let toggle_key = key.clone();
        rows.push(row(
            tab.label(),
            None,
            div().flex().items_center().gap(t::SPACE_3).child(arrows).child(preference_switch(
                format!("show-{key}"),
                format!("{} {}", l("Show in sidebar:", "Vis i sidefeltet:"), tab.label()),
                position.is_some(),
                dark,
                this.clone(),
                move |s, on| {
                    if !on {
                        s.dashboard_tabs.retain(|x| x != &toggle_key);
                    } else if !s.dashboard_tabs.contains(&toggle_key) {
                        s.dashboard_tabs.push(toggle_key.clone());
                    }
                },
            )),
            row_index == 0,
            dark,
        ));
    }
    group(l("Sidebar order", "Rekkefølge i sidefeltet"), rows, dark)
}

/// Settings → General → Cleanup: gh, Downloads, and agent review.
fn cleanup(settings: &Settings, dark: bool, this: Entity<TideGaugeView>) -> Div {
    use crate::cleanup::agent::AgentKind;
    let mut rows = vec![
        row(
            l("Ask GitHub about pull requests", "Spør GitHub om pull-forespørsler"),
            Some(l("Squash and rebase merges are already checked offline with local git. Turn this on to also ask gh when local main is behind.", "Squash- og rebase-flettinger sjekkes allerede frakoblet med lokal git. Slå på for også å spørre gh når lokal main ligger bak.").into()),
            preference_switch("cleanup-gh".into(), l("Ask GitHub about pull requests", "Spør GitHub om pull-forespørsler").into(), settings.cleanup_use_gh, dark, this.clone(), |s, on| s.cleanup_use_gh = on),
            true,
            dark,
        ),
        row(
            l("Include old installers in Downloads", "Ta med gamle installasjonsfiler i Nedlastinger"),
            Some(l("Disk images, packages and zip files older than 30 days. macOS may ask for access to Downloads.", "Diskbilder, pakker og zip-filer eldre enn 30 dager. macOS kan be om tilgang til Nedlastinger.").into()),
            preference_switch("cleanup-downloads".into(), l("Include old installers in Downloads", "Ta med gamle installasjonsfiler i Nedlastinger").into(), settings.cleanup_include_downloads, dark, this.clone(), |s, on| s.cleanup_include_downloads = on),
            false,
            dark,
        ),
    ];
    let current = settings.cleanup_agent.as_deref().and_then(AgentKind::from_key);
    let mut choices = crate::controls::segment_group("cleanup-agent", l("Agent review", "Agentgjennomgang"), dark).child(choice(
        "cleanup-agent-off".into(),
        l("Off", "Av"),
        l("Agent review off", "Agentgjennomgang av").into(),
        current.is_none(),
        dark,
        this.clone(),
        |s| s.cleanup_agent = None,
    ));
    for kind in AgentKind::ALL {
        let installed = kind.find().is_some();
        if !installed && current != Some(kind) {
            continue;
        }
        choices = choices.child(choice(
            format!("cleanup-agent-{}", kind.key()),
            kind.label(),
            kind.label().into(),
            current == Some(kind),
            dark,
            this.clone(),
            move |s| {
                s.cleanup_agent = Some(kind.key().to_string());
                s.cleanup_agent_consent = None;
            },
        ));
    }
    let detail = match current {
        Some(kind) => match kind.find() {
            Some(path) => format!(
                "{} {} · {}",
                l("Runs read-only:", "Kjører skrivebeskyttet:"),
                crate::processes::path_summary(&path.display().to_string()),
                l("the listed paths go to its provider", "de oppførte stiene sendes til leverandøren")
            ),
            None => format!("{} {}", kind.label(), l("is not installed.", "er ikke installert.")),
        },
        None => l("Your own coding agent checks the ticked items and says keep or clean. It can't remove anything.", "Din egen kodeagent sjekker de avkryssede elementene og sier behold eller rydd. Den kan ikke fjerne noe.").into(),
    };
    rows.push(row(l("Ask an agent before cleaning", "Spør en agent før opprydding"), Some(detail), choices, false, dark));
    rows.push(row(
        l("Delete the branch of a removed worktree", "Slett grenen til et fjernet arbeidstre"),
        Some(l("Only the local branch, and only when git agrees it is merged. Remote branches are never touched.", "Bare den lokale grenen, og bare når git er enig i at den er flettet. Eksterne grener røres aldri.").into()),
        preference_switch("cleanup-branches".into(), l("Delete the branch of a removed worktree", "Slett grenen til et fjernet arbeidstre").into(), settings.cleanup_delete_branches, dark, this.clone(), |s, on| s.cleanup_delete_branches = on),
        false,
        dark,
    ));
    rows.push(row(
        l("Remove worktrees once they are merged", "Fjern arbeidstrær når de er flettet"),
        Some(l("Every 30 minutes, without asking: only merged, clean, pushed worktrees no app is using. You get a notification.", "Hvert 30. minutt, uten å spørre: bare flettede, rene og pushede arbeidstrær som ingen app bruker. Du får et varsel.").into()),
        preference_switch("cleanup-after-merge".into(), l("Remove worktrees once they are merged", "Fjern arbeidstrær når de er flettet").into(), settings.cleanup_after_merge, dark, this.clone(), |s, on| s.cleanup_after_merge = on),
        false,
        dark,
    ));
    let mut limits = crate::controls::segment_group("cleanup-limit", l("Free-space limit", "Grense for ledig plass"), dark);
    for gb in [10u32, 20, 50] {
        limits = limits.child(choice(
            format!("cleanup-limit-{gb}"),
            match gb {
                10 => "10 GB",
                20 => "20 GB",
                _ => "50 GB",
            },
            format!("{gb} GB"),
            settings.cleanup_auto_limit_gb == gb,
            dark,
            this.clone(),
            move |s| s.cleanup_auto_limit_gb = gb,
        ));
    }
    rows.push(row(
        l("Clean up by itself when space runs low", "Rydd opp av seg selv når plassen blir lav"),
        Some(l("Under the limit, at most every 30 minutes: only Safe items that go to the Trash and merged worktrees. Never tool cleanups. You get a notification.", "Under grensen, høyst hvert 30. minutt: bare trygge elementer som går til papirkurven, og flettede arbeidstrær. Aldri verktøyopprydding. Du får et varsel.").into()),
        div()
            .flex()
            .items_center()
            .gap(t::SPACE_3)
            .child(limits)
            .child(preference_switch("cleanup-auto".into(), l("Clean up by itself when space runs low", "Rydd opp av seg selv når plassen blir lav").into(), settings.cleanup_auto, dark, this.clone(), |s, on| s.cleanup_auto = on)),
        false,
        dark,
    ));
    rows.push(row(
        l("Also clear old build output", "Fjern også gamle byggresultater"),
        Some(l("When that is not enough: build output of projects untouched for 14 days goes to the Trash, oldest first, until free space is back over the limit.", "Når det ikke er nok: byggresultater fra prosjekter som ikke er rørt på 14 dager går til papirkurven, eldste først, til ledig plass er over grensen igjen.").into()),
        preference_switch("cleanup-auto-build".into(), l("Also clear old build output", "Fjern også gamle byggresultater").into(), settings.cleanup_auto_build, dark, this.clone(), |s, on| s.cleanup_auto_build = on),
        false,
        dark,
    ));
    rows.push(row(
        l("Let agents remove merged worktrees", "La agenter fjerne flettede arbeidstrær"),
        Some(l("Lets `tidegauge cleanup worktrees --apply` and the MCP server remove worktrees that are merged, clean, pushed and unused. Off: they can only list.", "Lar `tidegauge cleanup worktrees --apply` og MCP-serveren fjerne arbeidstrær som er flettet, rene, pushet og ubrukte. Av: de kan bare liste.").into()),
        preference_switch("cleanup-agent-remove".into(), l("Let agents remove merged worktrees", "La agenter fjerne flettede arbeidstrær").into(), settings.cleanup_agent_remove, dark, this.clone(), |s, on| s.cleanup_agent_remove = on),
        false,
        dark,
    ));
    rows.push(row(
        l("Let agents stop dev servers", "La agenter stoppe utviklingsservere"),
        Some(l("Lets the MCP server's stop_port stop a dev server in the agent's own project folder. Off: agents can only ask what is on a port.", "Lar stop_port i MCP-serveren stoppe en utviklingsserver i agentens egen prosjektmappe. Av: agenter kan bare spørre hva som kjører på en port.").into()),
        preference_switch("agents-stop-servers".into(), l("Let agents stop dev servers", "La agenter stoppe utviklingsservere").into(), settings.agents_stop_servers, dark, this.clone(), |s, on| s.agents_stop_servers = on),
        false,
        dark,
    ));
    rows.push(row(
        l("Project folders to scan", "Prosjektmapper som skannes"),
        Some(if settings.cleanup_roots.is_empty() {
            l("Defaults: ~/Dev, ~/Developer, ~/Projects, ~/code and active agent folders.", "Standard: ~/Dev, ~/Developer, ~/Projects, ~/code og aktive agentmapper.").into()
        } else {
            settings
                .cleanup_roots
                .iter()
                .map(|p| crate::processes::path_summary(&p.display().to_string()))
                .collect::<Vec<_>>()
                .join(" · ")
        }),
        {
            let mut controls = div().flex().flex_wrap().items_center().justify_end().gap(t::SPACE_2);
            for (i, p) in settings.cleanup_roots.iter().enumerate() {
                let target = this.clone();
                let rm = p.clone();
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
                controls = controls.child(button(format!("cleanup-root-rm-{i}"), format!("{name} ×"), false, dark, move |window, cx| {
                    let rm = rm.clone();
                    update_preference(&target, move |s| s.cleanup_roots.retain(|x| x != &rm), window, cx);
                }));
            }
            let target = this.clone();
            controls.child(button("cleanup-root-add", l("Add folder…", "Legg til mappe…"), false, dark, move |_, cx| {
                let answer = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(l("Choose a folder with projects", "Velg en mappe med prosjekter").into()),
                });
                let target = target.clone();
                cx.spawn(async move |cx| {
                    if let Ok(Ok(Some(paths))) = answer.await {
                        if let Some(path) = paths.into_iter().next() {
                            let _ = crate::settings::mutate(|s| {
                                if !s.cleanup_roots.contains(&path) {
                                    s.cleanup_roots.push(path);
                                }
                            });
                            let _ = target.update(cx, |_, cx| cx.notify());
                        }
                    }
                })
                .detach();
            }))
        },
        false,
        dark,
    ));
    rows.push(row(
        l("Excluded folders", "Utelatte mapper"),
        Some(if settings.cleanup_excluded_paths.is_empty() {
            l("Cleanup never scans, lists, moves or deletes anything inside excluded folders.", "Opprydding skanner, viser, flytter eller sletter aldri noe i utelatte mapper.").into()
        } else {
            settings
                .cleanup_excluded_paths
                .iter()
                .map(|p| crate::processes::path_summary(&p.display().to_string()))
                .collect::<Vec<_>>()
                .join(" · ")
        }),
        {
            let mut controls = div().flex().flex_wrap().items_center().justify_end().gap(t::SPACE_2);
            for (i, p) in settings.cleanup_excluded_paths.iter().enumerate() {
                let target = this.clone();
                let rm = p.clone();
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
                controls = controls.child(button(format!("cleanup-excl-rm-{i}"), format!("{name} ×"), false, dark, move |window, cx| {
                    let rm = rm.clone();
                    let t2 = target.clone();
                    update_preference(&target, move |s| s.cleanup_excluded_paths.retain(|x| x != &rm), window, cx);
                    t2.update(cx, |v, cx| {
                        v.tools.cleanup.scan = None;
                        cx.notify();
                    });
                }));
            }
            let target = this.clone();
            controls.child(button("cleanup-excl-add", l("Exclude folder…", "Utelat mappe…"), false, dark, move |_, cx| {
                let answer = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(l("Choose a folder to never scan or clean", "Velg en mappe som aldri skal skannes eller ryddes").into()),
                });
                let target = target.clone();
                cx.spawn(async move |cx| {
                    if let Ok(Ok(Some(paths))) = answer.await {
                        if let Some(path) = paths.into_iter().next() {
                            let path = std::fs::canonicalize(&path).unwrap_or(path);
                            let p_for_scan = path.clone();
                            let _ = crate::settings::mutate(|s| {
                                if !s.cleanup_excluded_paths.contains(&path) {
                                    s.cleanup_excluded_paths.push(path);
                                }
                            });
                            let _ = target.update(cx, |v, cx| {
                                if let Some(scan) = &v.tools.cleanup.scan {
                                    let mut s = scan.lock().unwrap();
                                    let ex = [p_for_scan];
                                    s.candidates.retain(|c| !c.paths.iter().any(|p| crate::cleanup::gate::is_excluded(p, &ex)));
                                    s.worktree_builds.retain(|_, list| {
                                        list.retain(|c| !c.paths.iter().any(|p| crate::cleanup::gate::is_excluded(p, &ex)));
                                        !list.is_empty()
                                    });
                                    let st = Settings::load();
                                    crate::cleanup::refresh_summary(&s, st.cleanup_build_idle_days.max(1), st.cleanup_active_days.max(1));
                                }
                                cx.notify();
                            });
                        }
                    }
                })
                .detach();
            }))
        },
        false,
        dark,
    ));
    let reminder = segment_group("cleanup-reminder", l("Quiet cleanup reminder", "Stille oppryddingspåminnelse"), dark).children(
        [
            (crate::settings::CleanupReminder::Off, l("Off", "Av")),
            (crate::settings::CleanupReminder::Weekly, l("Weekly", "Ukentlig")),
            (crate::settings::CleanupReminder::Monthly, l("Monthly", "Månedlig")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (mode, label))| {
            choice(
                format!("cleanup-reminder-{i}"),
                label,
                label.into(),
                settings.cleanup_reminder == mode,
                dark,
                this.clone(),
                move |s| s.cleanup_reminder = mode,
            )
        }),
    );
    rows.push(row(
        l("Quiet cleanup reminder", "Stille oppryddingspåminnelse"),
        Some(l("Scans in the background and sends one notice if at least 10 GB is ready to free. Never deletes on its own.", "Skanner i bakgrunnen og sender ett varsel hvis minst 10 GB er klart til å frigjøres. Sletter aldri av seg selv.").into()),
        reminder,
        false,
        dark,
    ));
    let (hooks, mcp) = crate::cleanup::cli::snippets();
    rows.push(row(
        l("Let your agents ask Tidegauge", "La agentene spørre Tidegauge"),
        Some(l("Copy hooks (SessionStart, PreToolUse, SessionEnd) or an MCP server with worktree, build-output, growth, backup and port tools. Paste into your agent's settings yourself.", "Kopier hooks (SessionStart, PreToolUse, SessionEnd) eller en MCP-server med verktøy for arbeidstrær, byggfiler, vekst, sikkerhetskopier og porter. Lim inn i agentens innstillinger selv.").into()),
        div()
            .flex()
            .gap(t::SPACE_2)
            .child(crate::controls::button("cleanup-copy-hook", l("Copy hook", "Kopier hook"), false, dark, move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(hooks.clone()))
            }))
            .child(crate::controls::button("cleanup-copy-mcp", l("Copy MCP", "Kopier MCP"), false, dark, move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(mcp.clone()))
            })),
        false,
        dark,
    ));
    group(l("Cleanup", "Opprydding"), rows, dark)
}

pub fn panel(view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let settings = Settings::load();
    let (general_rows, look_rows) = general(view, &settings, dark, this.clone());
    div()
        .flex()
        .flex_col()
        .gap(t::SPACE_6)
        .when_some(view.settings_error.clone(), |d, error| {
            d.child(div().text_size(t::TEXT_BODY).text_color(t::warn(dark)).child(error))
        })
        .child(jump_list(view, dark))
        .child(section(
            0,
            view,
            vec![
                general_rows,
                div()
                    .grid()
                    .grid_cols(2)
                    .gap(t::SPACE_4)
                    .items_start()
                    .child(overview(&settings, dark, this.clone()))
                    .child(sidebar(&settings, dark, this.clone())),
                cleanup(&settings, dark, this.clone()),
            ],
        ))
        .child(section(ALERTS, view, vec![notifications(dark), alert_shortcut(&settings, dark, this.clone()), alerts(view, &settings, dark, this.clone())]))
        .child(section(
            2,
            view,
            vec![menu_bar(view, &settings, dark, this.clone()), panel_tiles(&settings, dark, this.clone())],
        ))
        .child(section(3, view, vec![look_rows, transparency(view, &settings, dark, this.clone())]))
        .child(
            div()
                .id("settings-section-4")
                .anchor_scroll(Some(view.section_anchors[4].clone()))
                .child(crate::about::section(dark)),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(t::SPACE_3)
                .child(button_indexed("settings-app-menu", l("App menu", "Appmeny"), false, dark, 0, |_, _| {
                    crate::statusbar::raise(&crate::statusbar::SHOW_CONTEXT_MENU)
                }))
                .child(button_indexed("settings-quit", l("Quit Tidegauge", "Avslutt Tidegauge"), false, dark, 0, |_, cx| cx.quit())),
        )
}

#[cfg(test)]
mod tests {
    use super::move_sidebar_entry;

    #[test]
    fn moving_skips_the_hidden_projects_entry() {
        let mut tabs: Vec<String> = ["cpu", "projects", "history", "bluetooth"].map(String::from).to_vec();
        move_sidebar_entry(&mut tabs, "history", true);
        assert_eq!(tabs, ["history", "projects", "cpu", "bluetooth"], "history passes cpu, not projects");
        move_sidebar_entry(&mut tabs, "bluetooth", false);
        assert_eq!(tabs, ["history", "projects", "cpu", "bluetooth"], "the last visible entry stays last");
    }
}
