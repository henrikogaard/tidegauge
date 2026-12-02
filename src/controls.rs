//! Dashboard controls share persistence and keyboard behavior with Settings.

use crate::locale::text as l;
use crate::theme as t;
use crate::ui::{
    card, empty_state, section_header, sub, TideGaugeView,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

pub(crate) struct ControlSpec {
    pub id: String,
    pub label: String,
    pub aria: Option<String>,
    pub role: Role,
    pub tab_index: isize,
    pub selected: bool,
    pub accent: Hsla,
    pub dark: bool,
    pub framed: bool,
}

pub(crate) fn control(
    spec: ControlSpec,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = spec.label.clone();
    control_with(spec, label, action)
}

/// Like `control`, with `content` (an icon, say) in place of the text label.
/// `spec.label` still names the control for assistive technology.
fn control_with(
    spec: ControlSpec,
    content: impl IntoElement,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    control_tipped(spec, content, None, action)
}

/// A hover tip in the app's own style: a small card with plain text.
struct Tip {
    text: SharedString,
    dark: bool,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(280.))
            .px(t::SPACE_2)
            .py(t::SPACE_1)
            .rounded(t::RADIUS_CONTROL)
            .border_1()
            .border_color(t::line(self.dark))
            .bg(t::card_hi(self.dark))
            .text_size(t::TEXT_SMALL)
            .text_color(t::ink(self.dark))
            .child(self.text.clone())
    }
}

/// The builder for `.tooltip(..)`: shows `text` after the usual hover delay.
pub(crate) fn tip(
    text: impl Into<SharedString>,
    dark: bool,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tip { text, dark }).into()
    }
}

/// The technical terms that carry a hover tip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Term {
    Pressure,
    Wired,
    Compressed,
    Cached,
    Swap,
    Load,
    Thermal,
    Peak,
}

impl Term {
    /// The term a visible label names, in either language, or `None` for a
    /// plain label. Matches the start of the label (so "Load · 1 min" and
    /// "Memory pressure · from macOS" both count), apart from the thermal
    /// state, which sits inside "macOS thermal state".
    pub(crate) fn of(label: &str) -> Option<Term> {
        let lower = label.trim_start_matches(['-', ' ']).to_lowercase();
        const STARTS: [(&str, Term); 13] = [
            ("pressure", Term::Pressure),
            ("memory pressure", Term::Pressure),
            ("minnepress", Term::Pressure),
            ("wired", Term::Wired),
            ("bundet", Term::Wired),
            ("compressed", Term::Compressed),
            ("komprimert", Term::Compressed),
            ("cached", Term::Cached),
            ("hurtigbufret", Term::Cached),
            ("swap", Term::Swap),
            ("brukt vekselminne", Term::Swap),
            ("load ·", Term::Load),
            ("last ·", Term::Load),
        ];
        if let Some((_, term)) = STARTS.iter().find(|(start, _)| lower.starts_with(start)) {
            return Some(*term);
        }
        if lower.contains("thermal state") || lower.contains("termisk tilstand") {
            return Some(Term::Thermal);
        }
        (lower.starts_with("peak") || lower.starts_with("topp")).then_some(Term::Peak)
    }

    /// One plain sentence about it.
    pub(crate) fn tip(self) -> &'static str {
        match self {
            Term::Pressure => l(
                "How hard macOS is working to find free memory. Green is fine; amber and red mean it is squeezing or swapping.",
                "Hvor hardt macOS må jobbe for å finne ledig minne. Grønt er greit; gult og rødt betyr at det presser eller bruker vekselminne.",
            ),
            Term::Wired => l(
                "Memory macOS keeps for itself and cannot move to disk.",
                "Minne macOS holder av til seg selv og ikke kan flytte til disk.",
            ),
            Term::Compressed => l(
                "Idle memory squeezed to take less room, so the disk is not needed.",
                "Inaktivt minne som er presset sammen for å ta mindre plass, så disken slipper å brukes.",
            ),
            Term::Cached => l(
                "Files kept in memory for speed. macOS frees it at once when an app needs room.",
                "Filer som holdes i minnet for fart. macOS frigjør det med en gang en app trenger plass.",
            ),
            Term::Swap => l(
                "Memory parked on the disk when RAM is full. A lot of it makes the Mac slower.",
                "Minne som er lagt på disken når RAM er full. Mye av det gjør Macen tregere.",
            ),
            Term::Load => l(
                "Programs running or waiting for a turn, averaged over 1, 5 and 15 minutes. Above the core count means a queue.",
                "Programmer som kjører eller venter på tur, som snitt over 1, 5 og 15 minutter. Over antall kjerner betyr kø.",
            ),
            Term::Thermal => l(
                "How hot macOS says the Mac is. Nominal is normal; serious and critical make it slow itself down.",
                "Hvor varm macOS sier at Macen er. Nominell er normalt; alvorlig og kritisk får den til å bremse seg selv.",
            ),
            Term::Peak => l(
                "The highest value seen in this view.",
                "Den høyeste verdien som er sett i denne visningen.",
            ),
        }
    }
}

/// `element` with the hover tip for `label`, if the label is a technical term.
pub(crate) fn tipped(label: &str, dark: bool, element: Div) -> AnyElement {
    match Term::of(label) {
        Some(term) => element
            .id(SharedString::from(format!("tip-{label}")))
            .tooltip(tip(term.tip(), dark))
            .into_any_element(),
        None => element.into_any_element(),
    }
}

/// Every control answers an accessibility press (VoiceOver, Voice Control,
/// automation) by running its action directly. Left to itself, GPUI turns
/// such a press into a mouse click at the control's last drawn centre, which
/// misses a control scrolled out of view and can land on whatever is there.
fn control_tipped(
    spec: ControlSpec,
    content: impl IntoElement,
    tooltip: Option<SharedString>,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let dark = spec.dark;
    let action = std::rc::Rc::new(action);
    let keyboard = action.clone();
    let pressed = action.clone();
    let toggled = matches!(spec.role, Role::RadioButton | Role::Switch);
    let mut base = div()
        .id(SharedString::from(spec.id))
        .role(spec.role)
        .aria_label(SharedString::from(
            spec.aria.unwrap_or_else(|| spec.label.clone()),
        ))
        .tab_index(spec.tab_index)
        .h(t::CONTROL_H)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .px_3()
        .whitespace_nowrap()
        .text_size(t::TEXT_BODY)
        .text_color(if spec.selected {
            spec.accent
        } else {
            t::ink(spec.dark)
        })
        .cursor_pointer()
        .hover(move |d| d.bg(t::glass_hover(dark)));
    if toggled {
        base = base.aria_toggled(if spec.selected {
            Toggled::True
        } else {
            Toggled::False
        });
    }
    let liquid = t::is_liquid_glass();
    if spec.framed {
        base = base
            .when(liquid, |d| d.rounded_full())
            .when(!liquid, |d| d.rounded(t::RADIUS_CONTROL))
            .border_1()
            .border_color(if spec.selected {
                if liquid { spec.accent.opacity(0.55) } else { spec.accent }
            } else {
                t::glass_border(spec.dark)
            })
            .when(liquid && !spec.selected, |d| {
                d.bg(if dark {
                    gpui_kit::white().opacity(0.05)
                } else {
                    gpui_kit::white().opacity(0.68)
                })
                .hover(move |d| d.bg(t::glass_hover(dark)).border_color(t::glass_rim(dark)))
            })
            .when(liquid && spec.selected, |d| d.shadow(t::glass_pill_shadows(dark)))
            .focus_visible(|d| d.border_color(spec.accent));
    } else {
        base = base
            .when(liquid, |d| d.rounded_full())
            .border_1()
            .border_color(if liquid && spec.selected {
                if spec.accent != t::accent(dark) {
                    spec.accent.opacity(0.42)
                } else {
                    t::glass_rim(dark)
                }
            } else {
                t::line(spec.dark).opacity(0.)
            })
            .focus_visible(|d| d.border_color(spec.accent));
    }
    if spec.selected {
        let tinted = spec.accent != t::accent(dark);
        base = base
            .bg(t::glass_active_fill(dark, spec.accent, tinted))
            .when(liquid && !spec.framed, |d| d.shadow(t::glass_pill_shadows(dark)));
    }
    if let Some(text) = tooltip {
        base = base.tooltip(tip(text, dark));
    }
    base.child(content)
        .on_click(move |_, window, cx| action(window, cx))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| pressed(window, cx))
        .capture_key_down(move |event, window, cx| {
            if is_activation_key(&event.keystroke) {
                window.prevent_default();
                keyboard(window, cx);
                cx.stop_propagation();
            }
        })
}

/// An on/off switch: a 34×20 track whose knob slides right when on. The
/// track takes the accent colour when on; Enter or Space flips it.
pub(crate) fn switch(
    id: impl Into<String>,
    aria: impl Into<String>,
    on: bool,
    dark: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let action = std::rc::Rc::new(action);
    let keyboard = action.clone();
    let pressed = action.clone();
    let accent = t::switch_on(dark);
    div()
        .id(SharedString::from(id.into()))
        .role(Role::Switch)
        .aria_label(SharedString::from(aria.into()))
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .tab_index(0)
        .flex_shrink_0()
        .w(px(34.))
        .h(px(20.))
        .p_0p5()
        .rounded_full()
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .bg(if on { accent } else { t::card_hi(dark) })
        .focus_visible(move |d| d.border_color(t::accent(dark)))
        .cursor_pointer()
        .flex()
        .items_center()
        .when(on, |d| d.justify_end())
        .child(
            div()
                .size(px(14.))
                .rounded_full()
                .bg(gpui_kit::white())
                .shadow_sm(),
        )
        .on_click(move |_, window, cx| action(window, cx))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| pressed(window, cx))
        .capture_key_down(move |event, window, cx| {
            if is_activation_key(&event.keystroke) {
                window.prevent_default();
                keyboard(window, cx);
                cx.stop_propagation();
            }
        })
}

pub(crate) fn is_activation_key(keystroke: &Keystroke) -> bool {
    matches!(keystroke.key.as_str(), "enter" | "space") && !keystroke.modifiers.modified()
}

fn spec(
    id: impl Into<String>,
    label: impl Into<String>,
    selected: bool,
    dark: bool,
    accent: Hsla,
) -> ControlSpec {
    ControlSpec {
        id: id.into(),
        label: label.into(),
        aria: None,
        role: Role::Button,
        tab_index: 0,
        selected,
        accent,
        dark,
        framed: true,
    }
}

pub fn button(
    id: impl Into<String>,
    label: impl Into<String>,
    selected: bool,
    dark: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    control(spec(id, label, selected, dark, t::accent(dark)), action)
}

pub fn button_accent(
    id: impl Into<String>,
    label: impl Into<String>,
    selected: bool,
    dark: bool,
    accent: Hsla,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    control(spec(id, label, selected, dark, accent), action)
}

/// A quiet, unframed action in the warning colour, for the harsher of two
/// choices (Force Quit beside Quit).
pub fn button_destructive(
    id: impl Into<String>,
    label: impl Into<String>,
    dark: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label: String = label.into();
    let mut s = spec(id, label.clone(), false, dark, t::warn(dark));
    s.framed = false;
    control_with(s, div().text_color(t::warn(dark)).child(label), action)
}

pub fn button_indexed(
    id: impl Into<String>,
    label: impl Into<String>,
    selected: bool,
    dark: bool,
    tab_index: isize,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let mut s = spec(id, label, selected, dark, t::accent(dark));
    s.tab_index = tab_index;
    control(s, action)
}

pub fn segment(
    id: impl Into<String>,
    label: impl Into<String>,
    selected: bool,
    dark: bool,
    accent: Hsla,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let mut s = spec(id, label, selected, dark, accent);
    s.role = Role::RadioButton;
    s.framed = false;
    control(s, action)
}

pub fn segment_group(id: impl Into<String>, label: impl Into<String>, dark: bool) -> Stateful<Div> {
    let liquid = t::is_liquid_glass();
    div()
        .id(SharedString::from(id.into()))
        .role(Role::RadioGroup)
        .aria_label(SharedString::from(label.into()))
        .tab_group()
        .self_start()
        .flex()
        .items_center()
        .border_1()
        .border_color(t::glass_border(dark))
        .when(liquid, |d| d.rounded_full().bg(t::glass_track_bg(dark)))
        .when(!liquid, |d| d.rounded(t::RADIUS_CONTROL))
        .overflow_hidden()
}

/// An icon-only control for the page header: framed, with the selected tint
/// while what it opens is showing.
pub(crate) fn icon_toggle(
    id: impl Into<String>,
    icon: &'static str,
    aria: impl Into<String>,
    selected: bool,
    dark: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let color = if selected { t::accent(dark) } else { t::ink_dim(dark) };
    let content = svg().path(icon).size(px(14.)).text_color(color);
    let aria: String = aria.into();
    let mut s = spec(id, aria.clone(), selected, dark, t::accent(dark));
    s.role = Role::Button;
    control_tipped(s, content, Some(aria.into()), action)
}

/// While Keep awake is on, Overview says so in one line with a way to stop.
pub fn keep_awake(dark: bool, this: Entity<TideGaugeView>) -> Div {
    let status = crate::keepawake::status();
    let title = match status.remaining {
        Some(remaining) => format!(
            "{} · {}:{:02}",
            l("Keeping awake", "Holder våken"),
            remaining.as_secs() / 60,
            remaining.as_secs() % 60
        ),
        None => l("Keeping awake · until stopped", "Holder våken · frem til stopp").into(),
    };
    card(dark)
        .flex_row()
        .items_center()
        .justify_between()
        .py(t::SPACE_2)
        .child(
            div()
                .flex()
                .items_center()
                .gap(t::SPACE_2)
                .child(svg().path("icons/coffee.svg").size(px(14.)).text_color(t::ink_dim(dark)))
                .child(div().text_size(t::TEXT_ROW).child(title)),
        )
        .child(button("awake-stop", l("Stop", "Stopp"), false, dark, move |_, cx| {
            let result = crate::keepawake::stop();
            this.update(cx, |v, cx| {
                v.settings_error = result.err();
                cx.notify();
            });
        }))
}

pub fn refresh_history(this: &Entity<TideGaugeView>, cx: &mut App) {
    this.update(cx, |view, cx| {
        view.history_request.end = crate::metrics::now_unix();
        view.history_generation += 1;
        view.history_loading = true;
        view.history_loaded_at = Some(std::time::Instant::now());
        let request = view.history_request.clone();
        let generation = view.history_generation;
        cx.spawn(async move |this, cx| {
            let result = smol::unblock(move || crate::history_browser::load(&request)).await;
            let _ = this.update(cx, |view, cx| {
                if view.history_generation == generation {
                    view.history_data = Some(result);
                    view.history_loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    });
}

/// Saves what History shows, every sample rather than the chart's averages,
/// as a CSV file in Downloads and shows it in Finder.
fn export_history(this: Entity<TideGaugeView>, cx: &mut App) {
    let request = this.read(cx).history_request.clone();
    cx.spawn(async move |cx| {
        let result = smol::unblock(move || crate::history_browser::export(&request)).await;
        if let Ok(path) = &result {
            crate::storage::reveal(path);
        }
        this.update(cx, |v, cx| {
            v.toast = Some(crate::ui::Toast::new(
                match &result {
                    Ok(path) => format!(
                        "{} {}",
                        l("Saved in Downloads:", "Lagret i Nedlastinger:"),
                        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                    ),
                    Err(error) => error.clone(),
                },
                result.is_err(),
            ));
            cx.notify();
        });
    })
    .detach();
}

fn change_history(
    this: &Entity<TideGaugeView>,
    cx: &mut App,
    change: impl FnOnce(&mut crate::history_browser::Request),
) {
    this.update(cx, |view, cx| {
        change(&mut view.history_request);
        view.history_app_picker = false;
        cx.notify();
    });
    refresh_history(this, cx);
}

pub fn history_panel(
    view: &TideGaugeView,
    dark: bool,
    this: Entity<TideGaugeView>,
    _cx: &mut Context<TideGaugeView>,
) -> Div {
    use crate::history_browser::{Metric, RANGES};
    let app = view.history_request.app.is_some();
    let accent = match view.history_request.metric {
        Metric::Cpu => t::Metric::Cpu,
        Metric::Memory => t::Metric::Memory,
        Metric::Gpu => t::Metric::Gpu,
        Metric::Battery => t::Metric::Battery,
        Metric::DiskRead | Metric::DiskWrite => t::Metric::Disk,
        Metric::ChipTemp | Metric::SsdTemp | Metric::BatteryTemp => t::Metric::Cpu,
        _ => t::Metric::Network,
    }
    .accent(dark);
    let row_label = |text: &'static str| {
        div()
            .w(px(72.))
            .flex_shrink_0()
            .text_xs()
            .text_color(t::ink_dim(dark))
            .child(text)
    };
    let mut ranges = segment_group("history-ranges", l("Range", "Tidsrom"), dark);
    for (hours, (en, no)) in RANGES {
        let target = this.clone();
        ranges = ranges.child(segment(
            format!("history-{hours}"),
            l(en, no),
            view.history_request.hours == hours,
            dark,
            t::accent(dark),
            move |_, cx| change_history(&target, cx, |r| r.hours = hours),
        ));
    }
    // Temperatures get their own row, so neither row is wider than the
    // narrowest window allows.
    let temperature = |m: &Metric| matches!(m, Metric::ChipTemp | Metric::SsdTemp | Metric::BatteryTemp);
    let mut metrics = segment_group("history-metrics", l("Metric", "Måling"), dark);
    let mut temperatures = segment_group("history-temperatures", l("Temperature", "Temperatur"), dark);
    for &metric in if app {
        &Metric::APP[..]
    } else {
        &Metric::ALL[..]
    } {
        let target = this.clone();
        let group = if temperature(&metric) { &mut temperatures } else { &mut metrics };
        *group = std::mem::replace(group, segment_group("", "", dark)).child(segment(
            format!("history-{metric:?}"),
            metric.label(app),
            view.history_request.metric == metric,
            dark,
            accent,
            move |_, cx| change_history(&target, cx, |r| r.metric = metric),
        ));
    }
    let picker = this.clone();
    let mut panel = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            card(dark)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(row_label(l("Range", "Tidsrom")))
                        .child(ranges),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(row_label(l("Source", "Kilde")))
                        .child(button_accent(
                            "history-app-picker",
                            format!(
                                "{} ▾",
                                view.history_request
                                    .app
                                    .as_deref()
                                    .unwrap_or(l("System", "System"))
                            ),
                            view.history_app_picker,
                            dark,
                            accent,
                            move |_, cx| {
                                picker.update(cx, |v, cx| {
                                    v.history_app_picker = !v.history_app_picker;
                                    cx.notify();
                                });
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(row_label(l("Metric", "Måling")))
                        .child(metrics),
                )
                .when(!app, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(row_label(l("Temperature", "Temperatur")))
                            .child(temperatures),
                    )
                }),
        );
    if view.history_app_picker {
        let mut choices = vec![None];
        if let Some(Ok(data)) = &view.history_data {
            choices.extend(data.apps.iter().cloned().map(Some));
        }
        panel = panel.child(
            card(dark).child(
                div()
                    .id("history-apps")
                    .h(px(180.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(choices.into_iter().enumerate().map(|(i, name)| {
                        let target = this.clone();
                        button_accent(
                            format!("history-app-{i}"),
                            name.as_deref().unwrap_or(l("System", "System")).to_owned(),
                            view.history_request.app == name,
                            dark,
                            accent,
                            move |_, cx| {
                                change_history(&target, cx, |r| {
                                    r.app = name.clone();
                                    if r.app.is_some() && !Metric::APP.contains(&r.metric) {
                                        r.metric = Metric::Cpu;
                                    }
                                });
                            },
                        )
                    })),
            ),
        );
    }
    if view.history_loading {
        panel = panel.child(empty_state(
            "icons/clock.svg",
            accent,
            l("Loading local history…", "Laster lokal historikk…").into(),
            l(
                "Reading only the local database on this Mac.",
                "Leser kun den lokale databasen på denne Macen.",
            )
            .into(),
            dark,
        ));
    } else if let Some(Ok(data)) = &view.history_data {
        let metric = view.history_request.metric;
        let values: Vec<f64> = data.values.iter().flatten().copied().collect();
        if values.is_empty() {
            panel = panel.child(empty_state(
                "icons/clock.svg",
                accent,
                l(
                    "No recorded measurements in this range.",
                    "Ingen registrerte målinger i dette tidsrommet.",
                )
                .into(),
                l(
                    "Missing intervals are gaps, not zero values.",
                    "Manglende intervaller er hull, ikke nullverdier.",
                )
                .into(),
                dark,
            ));
        } else {
            // An app's CPU is stored per core; it is shown in the unit chosen
            // in Settings, like the app lists.
            let app_cpu = (app && metric == Metric::Cpu).then(|| crate::app_cpu::AppCpu::chosen(view.snap.chip.cores));
            let shown: Vec<Option<f64>> = match app_cpu {
                Some(cpu) => data.values.iter().map(|v| v.map(|v| cpu.value(v))).collect(),
                None => data.values.clone(),
            };
            let max = shown
                .iter()
                .flatten()
                .copied()
                .fold(0., f64::max)
                .max(match app_cpu {
                    Some(cpu) => cpu.value(100.),
                    None if !app && metric.unit(app) == "%" => 100.,
                    None => 1.,
                });
            let samples = data.counts.iter().sum::<u64>();
            let unit = metric.unit(app);
            let format_value: std::rc::Rc<dyn Fn(f64) -> String> = std::rc::Rc::new(move |v| match unit {
                "B" => crate::engine::fmt_bytes(v),
                "B/s" => crate::engine::fmt_rate(v),
                "%" => crate::locale::percent(v, 1),
                unit => format!("{} {unit}", crate::locale::number(v, 1)),
            });
            let mut plot = card(dark)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap_3()
                        .child(sub(crate::locale::count(samples, "sample", "samples", "måling", "målinger")))
                        .child(sub(format_value(max))),
                )
                .child(HistoryPlot {
                    id: "history-plot".into(),
                    values: shown.clone(),
                    max,
                    color: accent,
                    height: 180.,
                    start: data.start,
                    end: data.end,
                    hours: view.history_request.hours,
                    format: format_value.clone(),
                    dark,
                })
                .child(sub(format_value(0.)))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap_2()
                        .text_xs()
                        .text_color(t::ink_dim(dark))
                        .child(crate::history_browser::local_time(data.start))
                        .child(l("Local time", "Lokal tid"))
                        .child(crate::history_browser::local_time(data.end)),
                );
            // When recording began inside the range, say when: that, not a
            // fault, is why the left of the plot is empty.
            if let Some(at) = data.recording_began {
                plot = plot.child(
                    sub(format!("{} {}", l("Recorded since", "Registrert siden"), crate::history_browser::local_time(at)))
                        .text_color(t::ink_dim(dark)),
                );
            }
            let target = this.clone();
            panel = panel
                .child(section_header(metric.label(app), app_cpu.map_or(metric.unit(app), |cpu| cpu.unit()), dark))
                .child(plot);
            // Peak spike attribution: top apps at the peak moment + cleanup events in range.
            if let Some(peak) = &data.peak {
                let mut spike_card = card(dark).gap(t::SPACE_2).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(t::SPACE_2)
                        .child(
                            div()
                                .text_size(t::TEXT_ROW)
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!(
                                    "{} {}",
                                    l("Peak at", "Topp kl."),
                                    crate::history_browser::local_time(peak.at)
                                )),
                        )
                        .child(
                            div()
                                .text_size(t::TEXT_ROW)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent)
                                .child(format_value(peak.value)),
                        ),
                );
                if !peak.apps.is_empty() {
                    let app_cpu_fmt = crate::app_cpu::AppCpu::chosen(view.snap.chip.cores);
                    let mut chips = div().flex().flex_wrap().items_center().gap(t::SPACE_2);
                    for (idx, (app_name, val)) in peak.apps.iter().enumerate() {
                        let formatted = match peak.app_metric {
                            Metric::Cpu => app_cpu_fmt.format(*val),
                            Metric::Memory => crate::engine::fmt_bytes(*val),
                            Metric::DiskRead | Metric::Download => crate::engine::fmt_rate(*val),
                            _ => crate::locale::number(*val, 1),
                        };
                        let name_owned = app_name.clone();
                        let pick_target = this.clone();
                        let pick_metric = peak.app_metric;
                        chips = chips.child(button(
                            format!("history-peak-app-{idx}"),
                            format!("{app_name} · {formatted}"),
                            false,
                            dark,
                            move |_, cx| {
                                change_history(&pick_target, cx, |r| {
                                    r.app = Some(name_owned.clone());
                                    r.metric = pick_metric;
                                });
                            },
                        ));
                    }
                    spike_card = spike_card
                        .child(sub(l("Busiest apps at that moment — click an app to inspect its timeline:", "Mest aktive apper i det øyeblikket — klikk en app for å se tidslinjen:")).text_color(t::ink_dim(dark)))
                        .child(chips);
                }
                if !data.cleanup_events.is_empty() {
                    let mut ev_line = div().flex().flex_wrap().items_center().gap(t::SPACE_2).pt(t::SPACE_1);
                    ev_line = ev_line.child(sub(l("Cleanups in this range:", "Oppryddinger i dette tidsrommet:")).text_color(t::ink_dim(dark)));
                    for (ts, title, bytes) in &data.cleanup_events {
                        ev_line = ev_line.child(crate::ui::chip(
                            format!(
                                "{} · {title} ({})",
                                crate::history_browser::local_time(*ts as f64),
                                crate::engine::fmt_disk_bytes(*bytes as f64)
                            ),
                            None,
                            dark,
                        ));
                    }
                    spike_card = spike_card.child(ev_line);
                }
                panel = panel.child(spike_card);
            }
            panel = panel.child(div().flex().child(button(
                "history-export",
                l("Export CSV", "Eksporter CSV"),
                false,
                dark,
                move |_, cx| export_history(target.clone(), cx),
            )));
        }
    } else if let Some(Err(error)) = &view.history_data {
        panel = panel.child(empty_state(
            "icons/clock.svg",
            t::warn(dark),
            l("History unavailable", "Historikk utilgjengelig").into(),
            error.clone(),
            dark,
        ));
    }
    panel
}

pub(crate) fn history_chart(values: &[Option<f64>], max: f64, color: Hsla, height: f32) -> impl IntoElement {
    let values = values.to_vec();
    canvas(
        move |_, _, _| (),
        move |bounds, _, window, _| paint_bars(window, bounds, &values, max, color),
    )
    .w_full()
    .h(px(height))
}

/// One bar per bucket; an empty bucket gets a faint baseline tick, so missing
/// data reads as intentional, not as a layout bug.
fn paint_bars(window: &mut Window, bounds: Bounds<Pixels>, values: &[Option<f64>], max: f64, color: Hsla) {
    let width: f32 = bounds.size.width.into();
    let height: f32 = bounds.size.height.into();
    let ox: f32 = bounds.origin.x.into();
    let oy: f32 = bounds.origin.y.into();
    let step = width / values.len().max(1) as f32;
    for (index, value) in values.iter().enumerate() {
        let left = ox + index as f32 * step;
        let right = left + (step - 1.).max(1.);
        let bottom = oy + height;
        match value {
            Some(value) => {
                let top = bottom - ((*value / max).clamp(0., 1.) as f32 * (height - 2.)).max(1.);
                let mut bar = Path::new(point(px(left), px(bottom)));
                bar.line_to(point(px(left), px(top)));
                bar.line_to(point(px(right), px(top)));
                bar.line_to(point(px(right), px(bottom)));
                bar.line_to(point(px(left), px(bottom)));
                window.paint_path(bar, color.opacity(0.8));
            }
            None => {
                let mut tick = Path::new(point(px(left), px(bottom)));
                tick.line_to(point(px(left), px(bottom - 2.)));
                tick.line_to(point(px(right), px(bottom - 2.)));
                tick.line_to(point(px(right), px(bottom)));
                tick.line_to(point(px(left), px(bottom)));
                window.paint_path(tick, color.opacity(0.12));
            }
        }
    }
}

fn paint_rule(window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: Hsla) {
    window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(w), px(h))), color));
}

/// Which bucket of a history plot the pointer is over, kept between frames.
struct PlotHover {
    index: Option<usize>,
}

/// A history plot: the bars of `history_chart` over light gridlines, with a
/// day tick at each local midnight on 7- and 30-day ranges, and a line with
/// the value and time under the pointer while it is over the plot.
#[derive(IntoElement)]
pub(crate) struct HistoryPlot {
    pub id: String,
    pub values: Vec<Option<f64>>,
    pub max: f64,
    pub color: Hsla,
    pub height: f32,
    /// The range the buckets cover, in Unix seconds.
    pub start: f64,
    pub end: f64,
    pub hours: u32,
    pub format: std::rc::Rc<dyn Fn(f64) -> String>,
    pub dark: bool,
}

impl RenderOnce for HistoryPlot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let HistoryPlot { id, values, max, color, height, start, end, hours, format, dark } = self;
        let hover = window.use_keyed_state(SharedString::from(format!("{id}-hover")), cx, |_, _| PlotHover { index: None });
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let len = values.len();
        let shown = hover.read(cx).index.filter(|i| *i < len);
        let ticks = if hours >= 168 { crate::history_browser::day_ticks(start, end) } else { Vec::new() };
        let readout = shown.map(|index| {
            let value = values[index].map(|v| (*format)(v)).unwrap_or_else(|| l("No data", "Ingen data").into());
            let time = crate::history_browser::local_time(crate::history_browser::bucket_start(start, end, len, index));
            let fraction = (index as f32 + 0.5) / len.max(1) as f32;
            (value, time, fraction)
        });
        let paint_bounds = bounds.clone();
        let move_bounds = bounds.clone();
        let move_hover = hover.clone();
        let leave_hover = hover;
        div()
            .id(SharedString::from(id))
            .relative()
            .w_full()
            .h(px(height))
            .child(
                canvas(
                    move |_, _, _| (),
                    move |area, _, window, _| {
                        paint_bounds.set(area);
                        let width: f32 = area.size.width.into();
                        let h: f32 = area.size.height.into();
                        let ox: f32 = area.origin.x.into();
                        let oy: f32 = area.origin.y.into();
                        let line = t::line(dark);
                        // Quarter lines first, under the bars.
                        for quarter in 1..4 {
                            paint_rule(window, ox, oy + h * quarter as f32 / 4., width, 1., line.opacity(0.5));
                        }
                        paint_bars(window, area, &values, max, color);
                        for fraction in &ticks {
                            let x = ox + width * fraction;
                            paint_rule(window, x, oy, 1., h, line.opacity(0.4));
                            paint_rule(window, x, oy + h - 6., 1., 6., line);
                        }
                    },
                )
                .size_full(),
            )
            .when_some(readout, |d, (value, time, fraction)| {
                let label = div()
                    .absolute()
                    .top(px(2.))
                    .px(t::SPACE_2)
                    .py(t::SPACE_1)
                    .rounded(t::RADIUS_CONTROL)
                    .border_1()
                    .border_color(t::line(dark))
                    .bg(t::card_hi(dark))
                    .text_size(t::TEXT_SMALL)
                    .whitespace_nowrap()
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t::ink(dark)).child(value))
                    .child(div().text_color(t::ink_dim(dark)).child(time));
                // The label sits on the side with room.
                let label = if fraction <= 0.5 {
                    label.left(relative(fraction)).ml(t::SPACE_2)
                } else {
                    label.right(relative(1. - fraction)).mr(t::SPACE_2)
                };
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(relative(fraction))
                        .w(px(1.))
                        .bg(t::ink_dim(dark)),
                )
                .child(label)
            })
            .on_mouse_move(move |event, _, cx| {
                let area = move_bounds.get();
                let x: f32 = (event.position.x - area.origin.x).into();
                let index = crate::history_browser::bucket_at(x, area.size.width.into(), len);
                move_hover.update(cx, |state, cx| {
                    if state.index != index {
                        state.index = index;
                        cx.notify();
                    }
                });
            })
            .on_hover(move |hovered, _, cx| {
                if !*hovered {
                    leave_hover.update(cx, |state, cx| {
                        if state.index.take().is_some() {
                            cx.notify();
                        }
                    });
                }
            })
    }
}

pub fn audio_output(
    audio: &crate::engine::AudioInfo,
    volume_slider: &Entity<gpui_kit::component::slider::SliderState>,
    dark: bool,
    this: Entity<TideGaugeView>,
    pending: bool,
) -> Div {
    let id = audio.output_id;
    let mut controls = div().flex().flex_col().gap_2();
    if pending {
        return controls.child(sub(l("Updating output…", "Oppdaterer lydutgang…")));
    }
    let accent = t::Metric::Sound.accent(dark);
    let mut buttons = div().flex().items_center().gap(t::SPACE_4);
    if audio.can_volume {
        if let Some(volume) = audio.device_volume {
            buttons = buttons
                .child(svg().path("icons/volume-1.svg").size(px(14.)).text_color(t::ink_dim(dark)))
                .child(crate::settings_page::slider(volume_slider, 220., accent))
                .child(
                    div()
                        .w(px(44.))
                        .text_size(t::TEXT_ROW)
                        .font_weight(FontWeight::MEDIUM)
                        .child(crate::engine::fmt_pct(volume as f64 * 100.)),
                );
        }
    }
    if audio.can_mute {
        if let Some(muted) = audio.device_muted {
            let this = this.clone();
            buttons = buttons.child(button_accent(
                "output-mute",
                if muted {
                    l("Unmute", "Slå på lyden")
                } else {
                    l("Mute", "Demp")
                },
                muted,
                dark,
                accent,
                move |_, cx| {
                    audio_action(&this, cx, move || crate::audio::toggle_output_mute(id));
                },
            ));
        }
    }
    controls = controls.child(buttons);
    if audio.outputs.len() > 1 {
        controls = controls.child(device_choice("output", &audio.outputs, id, crate::audio::Direction::Output, dark, accent, this.clone()));
    }
    if !audio.can_volume || !audio.can_mute {
        controls = controls.child(sub(l("This output does not expose all volume/mute controls. Use macOS Sound settings for unsupported controls.", "Denne utgangen støtter ikke alle volum-/dempefunksjoner. Bruk lydinnstillingene i macOS for funksjoner som ikke støttes.")));
    }
    controls
}

/// One button per device; choosing one makes it the default on its side.
fn device_choice(
    key: &'static str,
    devices: &[(u32, String)],
    current: u32,
    direction: crate::audio::Direction,
    dark: bool,
    accent: Hsla,
    this: Entity<TideGaugeView>,
) -> Div {
    div().flex().flex_wrap().gap_2().children(devices.iter().map(|(id, name)| {
        let (id, target) = (*id, this.clone());
        button_accent(format!("{key}-device-{id}"), name.clone(), id == current, dark, accent, move |_, cx| {
            if id != current {
                audio_action(&target, cx, move || crate::audio::set_default_device(direction, id));
            }
        })
    }))
}

/// The input device (microphone): its name, volume, mute and the choice of
/// device. Controls a device lacks are left out and said so.
pub fn audio_input(
    audio: &crate::engine::AudioInfo,
    input_slider: &Entity<gpui_kit::component::slider::SliderState>,
    dark: bool,
    this: Entity<TideGaugeView>,
    pending: bool,
) -> Div {
    use crate::audio::Direction;
    let input = &audio.input;
    let accent = t::Metric::Sound.accent(dark);
    let id = input.id;
    let mut card = crate::ui::card(dark).child(
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(svg().path("icons/mic.svg").size(px(20.)).text_color(accent))
            .child(
                div()
                    .flex_1()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(l("Input device", "Lydinngang")))
                    .child(sub(input.name.clone()).text_color(t::ink_dim(dark))),
            )
            .when(input.muted == Some(true), |d| d.child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(l("Muted", "Dempet")))),
    );
    if id == 0 {
        return card;
    }
    if pending {
        return card.child(sub(l("Updating input…", "Oppdaterer lydinngang…")));
    }
    let mut row = div().flex().items_center().gap(t::SPACE_4);
    if let (true, Some(volume)) = (input.can_volume, input.volume) {
        row = row
            .child(svg().path("icons/mic.svg").size(px(14.)).text_color(t::ink_dim(dark)))
            .child(crate::settings_page::slider(input_slider, 220., accent))
            .child(div().w(px(44.)).text_size(t::TEXT_ROW).font_weight(FontWeight::MEDIUM).child(crate::engine::fmt_pct(volume as f64 * 100.)));
    }
    if let (true, Some(muted)) = (input.can_mute, input.muted) {
        let target = this.clone();
        row = row.child(button_accent("input-mute", if muted { l("Unmute", "Slå på lyden") } else { l("Mute", "Demp") }, muted, dark, accent, move |_, cx| {
            audio_action(&target, cx, move || crate::audio::toggle_mute(Direction::Input, id));
        }));
    }
    card = card.child(row);
    if audio.inputs.len() > 1 {
        card = card.child(device_choice("input", &audio.inputs, id, Direction::Input, dark, accent, this));
    }
    if !input.can_volume || !input.can_mute {
        card = card.child(sub(l("This input does not expose all volume/mute controls. Use macOS Sound settings for unsupported controls.", "Denne inngangen støtter ikke alle volum-/dempefunksjoner. Bruk lydinnstillingene i macOS for funksjoner som ikke støttes.")).text_color(t::ink_dim(dark)));
    }
    card
}

/// The slider state of each app's volume on the Sound page, kept between
/// renders. A state is made the first time an app is listed.
#[derive(Default)]
pub struct AppVolumeSliders {
    states: std::collections::HashMap<u32, Entity<gpui_kit::component::slider::SliderState>>,
    /// When each slider was last moved, so a reading does not pull it back
    /// while it is being dragged.
    touched: std::collections::HashMap<u32, std::time::Instant>,
}

/// Percent step of the app volume sliders and of their arrow keys.
const APP_VOLUME_STEP: f32 = 5.;

/// The volume after an arrow key: one step up or down, kept on the step grid
/// and inside 0–100.
pub(crate) fn nudged_percent(percent: f32, up: bool) -> f32 {
    let steps = percent / APP_VOLUME_STEP;
    let next = if up { steps.floor() + 1. } else { steps.ceil() - 1. };
    (next * APP_VOLUME_STEP).clamp(0., 100.)
}

impl AppVolumeSliders {
    pub fn get(&self, object: u32) -> Option<&Entity<gpui_kit::component::slider::SliderState>> {
        self.states.get(&object)
    }

    /// Make a slider for each listed app and bring the others in line with
    /// the volume Tidegauge holds, unless one is being dragged right now. An
    /// app without a tap plays at 100%.
    pub fn sync(
        &mut self,
        apps: &[crate::engine::AudioApp],
        levels: &std::collections::HashMap<u32, crate::app_volume::Level>,
        window: &mut Window,
        cx: &mut Context<TideGaugeView>,
    ) {
        use gpui_kit::component::slider::{SliderEvent, SliderState};
        self.states.retain(|object, _| apps.iter().any(|a| a.object == *object));
        self.touched.retain(|object, _| self.states.contains_key(object));
        for app in apps {
            let object = app.object;
            let percent = levels.get(&object).map_or(1.0, |l| l.volume) * 100.;
            match self.states.get(&object) {
                Some(state) => {
                    let settling = self.touched.get(&object).is_some_and(|at| at.elapsed().as_millis() < 1500);
                    if !settling && (state.read(cx).value().end() - percent).abs() > 0.5 {
                        state.update(cx, |s, cx| s.set_value(percent, window, cx));
                    }
                }
                None => {
                    let state = cx.new(|_| SliderState::new().min(0.).max(100.).step(APP_VOLUME_STEP).default_value(percent));
                    cx.subscribe(&state, move |view: &mut TideGaugeView, _, event: &SliderEvent, cx| {
                        let value = match event {
                            SliderEvent::Change(value) | SliderEvent::Release(value) => value.end(),
                        };
                        view.app_sliders.touched.insert(object, std::time::Instant::now());
                        request_app_volume(view, cx, object, (value / 100.).clamp(0., 1.));
                    })
                    .detach();
                    self.states.insert(object, state);
                }
            }
        }
    }
}

/// Per-app volume: mute, a slider and the level, plus a meter of the app's
/// own sound while Tidegauge carries it.
pub fn app_volume_controls(
    app: &crate::engine::AudioApp,
    level: Option<crate::app_volume::Level>,
    slider: Option<&Entity<gpui_kit::component::slider::SliderState>>,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> Div {
    let accent = t::Metric::Sound.accent(dark);
    let volume = level.map(|l| l.volume).unwrap_or(1.0);
    let object = app.object;
    let muted = volume <= 0.;
    let mut row = div().flex().items_center().gap_2();
    if let Some(level) = level.filter(|l| l.live) {
        row = row.child(
            div()
                .w(px(48.))
                .h(px(4.))
                .rounded(t::RADIUS_CHIP)
                .bg(t::card_hi(dark))
                .child(div().h_full().rounded(t::RADIUS_CHIP).bg(accent).w(relative(level.peak.clamp(0., 1.)))),
        );
    }
    let target = if muted { 1.0 } else { 0.0 };
    let toggle = this.clone();
    let mut mute = spec(
        format!("app-mute-{object}"),
        if muted { l("Unmute", "Slå på lyden") } else { l("Mute", "Demp") },
        muted,
        dark,
        accent,
    );
    mute.aria = Some(format!("{} {}", if muted { l("Unmute", "Slå på lyden") } else { l("Mute", "Demp") }, app.name));
    row = row.child(control(mute, move |_, cx| {
        toggle.update(cx, |view, cx| request_app_volume(view, cx, object, target));
    }));
    if let Some(slider) = slider {
        let state = slider.clone();
        row = row.child(
            div()
                .id(SharedString::from(format!("app-volume-{object}")))
                .role(Role::Slider)
                .aria_label(SharedString::from(format!("{} {}", app.name, l("volume", "volum"))))
                .tab_index(0)
                .rounded(t::RADIUS_CONTROL)
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .focus_visible(move |d| d.border_color(accent))
                // The kit slider takes only the pointer; the arrows move it
                // one step.
                .capture_key_down(move |event, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if event.keystroke.modifiers.modified() || !matches!(key, "left" | "right") {
                        return;
                    }
                    let percent = nudged_percent(state.read(cx).value().end(), key == "right");
                    state.update(cx, |s, cx| s.set_value(percent, window, cx));
                    this.update(cx, |view, cx| request_app_volume(view, cx, object, percent / 100.));
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(crate::settings_page::slider(slider, 140., accent)),
        );
    }
    row.child(div().w(px(40.)).flex().justify_end().text_size(t::TEXT_ROW).font_weight(FontWeight::MEDIUM).child(crate::engine::fmt_pct(volume as f64 * 100.)))
}

/// Volume changes waiting for an app's worker. Changes to one app are applied
/// one at a time, in order, and only the newest of those that queued up while
/// the worker was busy (a drag, or the first tap waiting on a permission
/// prompt) is applied, so the last value always wins.
#[derive(Default)]
struct Coalescer {
    pending: std::collections::HashMap<u32, f32>,
    running: std::collections::HashSet<u32>,
}

impl Coalescer {
    /// Queue `value` for `key`, replacing one not yet applied. True when no
    /// worker is running for `key`, so the caller must start one.
    fn submit(&mut self, key: u32, value: f32) -> bool {
        self.pending.insert(key, value);
        self.running.insert(key)
    }

    /// The value the worker for `key` applies next. `None` ends the worker.
    fn next(&mut self, key: u32) -> Option<f32> {
        let value = self.pending.remove(&key);
        if value.is_none() {
            self.running.remove(&key);
        }
        value
    }
}

static APP_VOLUME_QUEUE: std::sync::Mutex<Option<Coalescer>> = std::sync::Mutex::new(None);

fn with_queue<R>(f: impl FnOnce(&mut Coalescer) -> R) -> R {
    f(APP_VOLUME_QUEUE.lock().unwrap().get_or_insert_with(Coalescer::default))
}

/// Set an app's volume off the main thread, persist it by app name, and show
/// what Tidegauge holds afterwards, or why it could not.
pub(crate) fn request_app_volume(view: &mut TideGaugeView, cx: &mut Context<TideGaugeView>, object: u32, volume: f32) {
    view.audio_error = None;
    let app_name = view
        .snap
        .audio
        .apps
        .iter()
        .find(|a| a.object == object)
        .map(|a| a.name.clone());
    if !with_queue(|q| q.submit(object, volume)) {
        return; // the running worker will pick this value up
    }
    cx.spawn(async move |this, cx| {
        let (result, levels) = smol::unblock(move || {
            let mut result = Ok(());
            let mut last_vol = None;
            while let Some(volume) = with_queue(|q| q.next(object)) {
                result = crate::app_volume::set_volume(object, volume);
                if result.is_ok() {
                    last_vol = Some(volume);
                }
            }
            if let (Some(name), Some(vol)) = (app_name, last_vol) {
                let _ = crate::settings::mutate(|s| s.set_app_volume(&name, vol));
            }
            (result, crate::app_volume::levels())
        })
        .await;
        let _ = this.update(cx, |view, cx| {
            view.audio_error = result.err();
            std::sync::Arc::make_mut(&mut view.snap).audio.levels = levels;
            cx.notify();
        });
    })
    .detach();
}

fn audio_action(
    this: &Entity<TideGaugeView>,
    cx: &mut App,
    action: impl FnOnce() -> Result<(), String> + Send + 'static,
) {
    this.update(cx, |view, cx| {
        if view.audio_pending {
            return;
        }
        view.audio_pending = true;
        view.audio_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (result, output, input, outputs, inputs) = smol::unblock(move || {
                use crate::audio::Direction;
                (action(), crate::audio::output_state(), crate::audio::device_state(Direction::Input), crate::audio::devices(Direction::Output), crate::audio::devices(Direction::Input))
            })
            .await;
            let _ = this.update(cx, |view, cx| {
                view.audio_pending = false;
                view.audio_error = result.err();
                let audio = &mut std::sync::Arc::make_mut(&mut view.snap).audio;
                audio.output_id = output.id;
                audio.device_name = output.name;
                audio.device_volume = output.volume;
                audio.device_muted = output.muted;
                audio.can_volume = output.can_volume;
                audio.can_mute = output.can_mute;
                audio.input = input;
                audio.outputs = outputs;
                audio.inputs = inputs;
                cx.notify();
            });
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use super::{is_activation_key, nudged_percent, Coalescer};

    #[test]
    fn a_busy_worker_applies_only_the_newest_value_and_in_order() {
        let mut q = Coalescer::default();
        assert!(q.submit(7, 0.9), "the first change starts a worker");
        assert!(!q.submit(7, 0.5) && !q.submit(7, 0.2), "later ones wait for it");
        assert_eq!(q.next(7), Some(0.2), "the intermediate values are dropped");
        assert!(!q.submit(7, 1.0), "the worker is still running");
        assert_eq!(q.next(7), Some(1.0), "the final value wins");
        assert_eq!(q.next(7), None);
        assert!(q.submit(7, 0.4), "once it has ended, the next change starts a new worker");
    }

    #[test]
    fn apps_are_queued_separately() {
        let mut q = Coalescer::default();
        assert!(q.submit(1, 0.1) && q.submit(2, 0.2));
        assert_eq!(q.next(2), Some(0.2));
        assert_eq!(q.next(1), Some(0.1));
    }

    #[test]
    fn arrow_keys_move_an_app_volume_one_step_inside_zero_to_hundred() {
        assert_eq!(nudged_percent(50., true), 55.);
        assert_eq!(nudged_percent(50., false), 45.);
        assert_eq!(nudged_percent(33., true), 35., "off-grid values land on the grid");
        assert_eq!(nudged_percent(100., true), 100.);
        assert_eq!(nudged_percent(0., false), 0.);
        assert_eq!(nudged_percent(33., false), 30.);
        assert_eq!(nudged_percent(2., false), 0.);
    }
    use gpui_kit::Keystroke;

    #[test]
    fn activation_key_matches_unmodified_enter_and_space() {
        for key in ["enter", "space"] {
            let stroke = Keystroke::parse(key).unwrap();
            assert!(is_activation_key(&stroke), "{key} must activate");
        }
    }

    #[test]
    fn activation_key_rejects_modified_and_other_keys() {
        for key in [
            "shift-enter",
            "shift-space",
            "cmd-enter",
            "ctrl-space",
            "alt-space",
            "tab",
            "a",
            "escape",
        ] {
            let stroke = Keystroke::parse(key).unwrap();
            assert!(!is_activation_key(&stroke), "{key} must not activate");
        }
    }
}

#[cfg(test)]
mod tip_tests {
    use super::Term;

    #[test]
    fn technical_labels_in_both_languages_have_a_tip() {
        for (label, term) in [
            ("Memory pressure · from macOS", Term::Pressure),
            ("Pressure", Term::Pressure),
            ("Minnepress · fra macOS", Term::Pressure),
            ("Wired", Term::Wired),
            ("Bundet", Term::Wired),
            ("Compressed", Term::Compressed),
            ("Komprimert", Term::Compressed),
            ("Cached", Term::Cached),
            ("Hurtigbufret", Term::Cached),
            ("Swap used", Term::Swap),
            ("Brukt vekselminne", Term::Swap),
            ("Load · 1 min", Term::Load),
            ("Last · 1 / 5 / 15 min", Term::Load),
            ("Thermal state", Term::Thermal),
            ("macOS thermal state: Nominal", Term::Thermal),
            ("Termisk tilstand fra macOS", Term::Thermal),
            ("Peak", Term::Peak),
            ("Topp", Term::Peak),
            ("- - peak in view", Term::Peak),
            ("- - topp i visningen", Term::Peak),
        ] {
            assert_eq!(Term::of(label), Some(term), "{label}");
            assert!(!term.tip().is_empty());
        }
    }

    #[test]
    fn plain_labels_have_no_tip() {
        for label in ["App", "Free", "Ledig", "Cores", "Loading local history…", "Average", "Used"] {
            assert_eq!(Term::of(label), None, "{label}");
        }
    }
}
