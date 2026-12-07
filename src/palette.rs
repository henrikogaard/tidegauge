//! The ⌘K command bar (FR-20): every page and every Cleanup action, from
//! the keyboard. Typing filters, ↑↓ pick, Return runs, Esc closes. It reads
//! keys itself while open, so it needs no text field.

use crate::cleanup::Level;
use crate::locale::text as l;
use crate::theme as t;
use crate::ui::{Destination, TideGaugeView};
use gpui_kit::prelude::*;
use gpui_kit::*;

#[derive(Clone, Debug, Default)]
pub struct Palette {
    pub query: String,
    pub selected: usize,
}

#[derive(Clone, PartialEq)]
enum Action {
    Go(Destination),
    Rescan,
    CleanUp,
    Level(Level),
    FreeTarget(u64),
    CleanupWorktrees,
    ClearIdleWorktreeBuilds,
    CleanupRecent,
    UninstallApps,
    ScanDisk,
    StorageDuplicates,
    StorageCloud,
    Extensions,
    Security,
    SlowCheck,
    CopyHealthReport,
    KeepAwake(Option<u64>),
    StopKeepAwake,
    Appearance(Option<bool>),
    AudioOutput(u32),
    AudioInput(u32),
    ToggleMicMute(u32, bool),
    ToggleAppMute(u32, f32),
    OpenPort(u16),
    OpenApp(String),
}

struct Command {
    label: String,
    hint: String,
    action: Action,
}

fn commands(view: &TideGaugeView) -> Vec<Command> {
    let mut out: Vec<Command> = crate::ui::every_page(view)
        .into_iter()
        .map(|d| Command { label: d.title().to_string(), hint: l("Page", "Side").into(), action: Action::Go(d) })
        .collect();
    out.push(Command {
        label: l("Why is my Mac slow?", "Hvorfor er Macen min treg?").into(),
        hint: l("Overview", "Oversikt").into(),
        action: Action::SlowCheck,
    });
    out.push(Command {
        label: l("Copy Mac health report", "Kopier helserapport for Mac").into(),
        hint: l("Overview", "Oversikt").into(),
        action: Action::CopyHealthReport,
    });
    let cleanup = l("Cleanup", "Opprydding");
    out.push(Command { label: format!("{cleanup}: {}", l("Rescan", "Skann på nytt")), hint: String::new(), action: Action::Rescan });
    let clean_hint = match crate::cleanup::ready_fresh(1_000_000_000) {
        Some(b) => format!("{} · ⌘⌫", crate::engine::fmt_disk_bytes(b as f64)),
        None => "⌘⌫".into(),
    };
    out.push(Command { label: format!("{cleanup}: {}", l("Clean up…", "Rydd opp …")), hint: clean_hint, action: Action::CleanUp });
    let wt_summary = crate::cleanup::summary_fresh();
    let wt_hint = wt_summary
        .filter(|s| s.merged_worktrees > 0 || s.wt_build_bytes >= 500_000_000)
        .map(|s| {
            if s.merged_worktrees > 0 {
                crate::locale::count(s.merged_worktrees as u64, "merged worktree", "merged worktrees", "flettet arbeidstre", "flettede arbeidstrær")
            } else {
                format!("{} {}", crate::engine::fmt_disk_bytes(s.wt_build_bytes as f64), l("build output", "byggfiler"))
            }
        })
        .unwrap_or_default();
    let wt_build_hint = wt_summary
        .filter(|s| s.wt_build_bytes > 0)
        .map(|s| crate::engine::fmt_disk_bytes(s.wt_build_bytes as f64))
        .unwrap_or_default();
    out.push(Command { label: format!("{cleanup}: {}", l("Worktrees", "Arbeidstrær")), hint: wt_hint, action: Action::CleanupWorktrees });
    out.push(Command {
        label: format!("{cleanup}: {}", l("Clear idle worktree builds…", "Fjern inaktive byggfiler i arbeidstrær …")),
        hint: wt_build_hint,
        action: Action::ClearIdleWorktreeBuilds,
    });
    for gb in [10u64, 20, 50] {
        out.push(Command {
            label: format!("{cleanup}: {} {gb} GB", l("Free up", "Frigjør")),
            hint: String::new(),
            action: Action::FreeTarget(gb),
        });
    }
    out.push(Command { label: format!("{cleanup}: {}", l("Recently removed", "Nylig fjernet")), hint: String::new(), action: Action::CleanupRecent });
    out.push(Command {
        label: l("Uninstall or reset an app", "Avinstaller eller nullstill en app").into(),
        hint: l("Apps & packages", "Apper og pakker").into(),
        action: Action::UninstallApps,
    });
    out.push(Command {
        label: l("Scan entire disk (Macintosh HD)", "Skann hele disken (Macintosh HD)").into(),
        hint: l("Folder sizes", "Mappestørrelser").into(),
        action: Action::ScanDisk,
    });
    out.push(Command {
        label: format!("{}: {}", l("Folder sizes", "Mappestørrelser"), l("Duplicates", "Duplikater")),
        hint: String::new(),
        action: Action::StorageDuplicates,
    });
    out.push(Command {
        label: format!("{}: {}", l("Folder sizes", "Mappestørrelser"), l("Cloud", "Skylagring")),
        hint: String::new(),
        action: Action::StorageCloud,
    });
    out.push(Command {
        label: l("Extensions", "Utvidelser").into(),
        hint: l("Startup", "Oppstart").into(),
        action: Action::Extensions,
    });
    out.push(Command {
        label: l("macOS Security", "macOS-sikkerhet").into(),
        hint: l("Startup", "Oppstart").into(),
        action: Action::Security,
    });
    for lv in [Level::Safe, Level::Balanced, Level::Deep] {
        out.push(Command { label: format!("{cleanup}: {} {}", l("Level", "Nivå"), lv.label()), hint: String::new(), action: Action::Level(lv) });
    }
    let awake = l("Keep awake", "Hold våken");
    if crate::keepawake::status().active {
        out.push(Command { label: format!("{awake}: {}", l("Stop", "Stopp")), hint: String::new(), action: Action::StopKeepAwake });
    } else {
        for (mins, label) in [(15u64, l("15 min", "15 min")), (30, l("30 min", "30 min")), (60, l("1 hour", "1 time"))] {
            out.push(Command { label: format!("{awake}: {label}"), hint: String::new(), action: Action::KeepAwake(Some(mins)) });
        }
    }
    let look = l("Appearance", "Utseende");
    for (dark, label) in [(None, l("System", "System")), (Some(false), l("Light", "Lyst")), (Some(true), l("Dark", "Mørkt"))] {
        out.push(Command { label: format!("{look}: {label}"), hint: String::new(), action: Action::Appearance(dark) });
    }
    // Audio devices, mic mute, and active audio app mute toggles.
    let audio = &view.snap.audio;
    for (id, name) in &audio.outputs {
        if *id != audio.output_id {
            out.push(Command {
                label: format!("{}: {name}", l("Audio output", "Lydutgang")),
                hint: l("Sound", "Lyd").into(),
                action: Action::AudioOutput(*id),
            });
        }
    }
    for (id, name) in &audio.inputs {
        if *id != audio.input.id {
            out.push(Command {
                label: format!("{}: {name}", l("Audio input", "Lydinngang")),
                hint: l("Sound", "Lyd").into(),
                action: Action::AudioInput(*id),
            });
        }
    }
    if audio.input.can_mute {
        let muted = audio.input.muted.unwrap_or(false);
        out.push(Command {
            label: format!(
                "{} {}",
                if muted { l("Unmute", "Slå på lyden") } else { l("Mute", "Demp") },
                l("microphone", "mikrofon")
            ),
            hint: l("Sound", "Lyd").into(),
            action: Action::ToggleMicMute(audio.input.id, !muted),
        });
    }
    for a in &audio.apps {
        let vol = audio.levels.get(&a.object).map(|lv| lv.volume).unwrap_or(1.0);
        let muted = vol <= 0.0;
        out.push(Command {
            label: format!(
                "{} {}",
                if muted { l("Unmute", "Slå på lyden") } else { l("Mute", "Demp") },
                a.name
            ),
            hint: l("Sound", "Lyd").into(),
            action: Action::ToggleAppMute(a.object, if muted { 1.0 } else { 0.0 }),
        });
    }
    // Dynamic: listening ports (open directly in browser) and top running apps.
    for p in view.snap.ports.iter().take(12) {
        out.push(Command {
            label: format!(":{} · {}", p.port, p.name),
            hint: l("Open in browser", "Åpne i nettleser").into(),
            action: Action::OpenPort(p.port),
        });
    }
    let mut apps: Vec<&crate::processes::AppGroup> = view.snap.apps.iter().collect();
    apps.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct));
    for app in apps.into_iter().take(15) {
        out.push(Command {
            label: app.name.clone(),
            hint: l("Apps & processes", "Apper og prosesser").into(),
            action: Action::OpenApp(app.name.clone()),
        });
    }
    out
}

/// Score a candidate label against `query` (lower is better; `None` = no match).
/// Ranks prefix > multi-word substring > ordered fuzzy subsequence match.
fn fuzzy_score(label: &str, query: &str) -> Option<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let hay = label.to_lowercase();
    if hay.starts_with(&q) {
        return Some(0);
    }
    if let Some(pos) = hay.find(&q) {
        return Some(10 + pos);
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.len() > 1 && words.iter().all(|w| hay.contains(w)) {
        return Some(50 + words.iter().filter_map(|w| hay.find(w)).sum::<usize>());
    }
    // Ordered fuzzy subsequence match across non-whitespace query characters.
    let mut chars = q.chars().filter(|c| !c.is_whitespace()).peekable();
    let mut score = 200usize;
    let mut prev_boundary = true;
    let mut last_hit: Option<usize> = None;
    for (idx, ch) in hay.chars().enumerate() {
        if chars.peek() == Some(&ch) {
            chars.next();
            if !prev_boundary {
                score += 6;
            }
            if let Some(prev) = last_hit {
                score += idx.saturating_sub(prev + 1);
            }
            last_hit = Some(idx);
            if chars.peek().is_none() {
                return Some(score);
            }
        }
        prev_boundary = !ch.is_alphanumeric();
    }
    None
}

/// Commands matching `query`, ranked best match first.
fn matching(all: Vec<Command>, query: &str) -> Vec<Command> {
    let mut scored: Vec<(usize, usize, Command)> = all
        .into_iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let s = fuzzy_score(&c.label, query)
                .or_else(|| fuzzy_score(&format!("{} {}", c.label, c.hint), query).map(|s| s + 40))?;
            Some((s, i, c))
        })
        .collect();
    scored.sort_by_key(|(s, i, _)| (*s, *i));
    scored.into_iter().map(|(_, _, c)| c).collect()
}

pub fn toggle(this: &Entity<TideGaugeView>, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.palette = if v.palette.is_some() { None } else { Some(Palette::default()) };
        cx.notify();
    });
}

fn run(this: &Entity<TideGaugeView>, action: Action, window: &mut Window, cx: &mut App) {
    this.update(cx, |v, cx| {
        v.palette = None;
        cx.notify();
    });
    let cleanup = Destination::Tool(crate::tools_panel::Page::Cleanup);
    match action {
        Action::Go(d) => crate::ui::navigate(this, d, cx),
        Action::Rescan => {
            crate::ui::navigate(this, cleanup, cx);
            crate::cleanup_panel::start_scan(this, cx);
        }
        Action::CleanUp => {
            crate::ui::navigate(this, cleanup, cx);
            crate::cleanup_panel::clean_up(this, window, cx);
        }
        Action::Level(lv) => {
            crate::ui::navigate(this, cleanup, cx);
            this.update(cx, |v, cx| {
                v.tools.cleanup.sub = crate::cleanup_panel::SubView::Main;
                v.tools.cleanup.level = lv;
                v.tools.cleanup.target_gb = None;
                v.tools.cleanup.overrides.clear();
                cx.notify();
            });
        }
        Action::FreeTarget(gb) => {
            crate::cleanup_panel::apply_target_gb(this, gb, cx);
        }
        Action::CleanupWorktrees => {
            crate::cleanup_panel::open_worktrees_for_repo(this, None, cx);
        }
        Action::ClearIdleWorktreeBuilds => {
            crate::cleanup_panel::open_worktrees_for_repo(this, None, cx);
            crate::cleanup_panel::clear_all_idle_worktree_builds(this, window, cx);
        }
        Action::CleanupRecent => {
            crate::ui::navigate(this, cleanup, cx);
            this.update(cx, |v, cx| {
                v.tools.cleanup.sub = crate::cleanup_panel::SubView::Recent;
                cx.notify();
            });
            crate::cleanup_panel::refresh_reappeared(this, cx);
        }
        Action::UninstallApps => {
            crate::tools_panel::open_packages_apps(this, cx);
        }
        Action::ScanDisk => {
            crate::tools_panel::scan_disk(this, std::path::PathBuf::from("/"), cx);
        }
        Action::StorageDuplicates => {
            crate::tools_panel::open_storage_mode(this, crate::tools_panel::StorageView::Duplicates, cx);
        }
        Action::StorageCloud => {
            crate::tools_panel::open_storage_mode(this, crate::tools_panel::StorageView::Cloud, cx);
        }
        Action::Extensions => {
            crate::tools_panel::open_startup_tab(this, crate::tools_panel::StartupTab::Extensions, cx);
        }
        Action::Security => {
            crate::tools_panel::open_startup_tab(this, crate::tools_panel::StartupTab::Security, cx);
        }
        Action::SlowCheck => {
            crate::slow_check::run(this, cx);
            crate::ui::navigate(this, Destination::Tab(crate::ui::Tab::Overview), cx);
        }
        Action::CopyHealthReport => {
            crate::slow_check::copy_report(this, cx);
        }
        Action::KeepAwake(mins) => {
            let _ = crate::keepawake::start(mins.map(|m| std::time::Duration::from_secs(m * 60)));
            this.update(cx, |_, cx| cx.notify());
        }
        Action::StopKeepAwake => {
            let _ = crate::keepawake::stop();
            this.update(cx, |_, cx| cx.notify());
        }
        Action::Appearance(dark) => {
            let _ = crate::settings::mutate(|s| s.dark = dark);
            this.update(cx, |_, cx| cx.notify());
        }
        Action::AudioOutput(id) => {
            let res = crate::audio::set_default_device(crate::audio::Direction::Output, id);
            this.update(cx, |v, cx| {
                if let Err(e) = res {
                    v.toast = Some(crate::ui::Toast::new(e, true));
                }
                cx.notify();
            });
        }
        Action::AudioInput(id) => {
            let res = crate::audio::set_default_device(crate::audio::Direction::Input, id);
            this.update(cx, |v, cx| {
                if let Err(e) = res {
                    v.toast = Some(crate::ui::Toast::new(e, true));
                }
                cx.notify();
            });
        }
        Action::ToggleMicMute(id, mute) => {
            let res = crate::audio::set_mute(crate::audio::Direction::Input, id, mute);
            this.update(cx, |v, cx| {
                if res.is_ok() {
                    std::sync::Arc::make_mut(&mut v.snap).audio.input.muted = Some(mute);
                } else if let Err(e) = res {
                    v.toast = Some(crate::ui::Toast::new(e, true));
                }
                cx.notify();
            });
        }
        Action::ToggleAppMute(object, volume) => {
            this.update(cx, |v, cx| crate::controls::request_app_volume(v, cx, object, volume));
        }
        Action::OpenPort(port) => {
            if let Ok(mut child) = std::process::Command::new("/usr/bin/open")
                .arg(format!("http://localhost:{port}"))
                .spawn()
            {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
        }
        Action::OpenApp(name) => {
            let filter = this.read(cx).process_filter.clone();
            filter.update(cx, |i, cx| i.set_value(name.clone(), window, cx));
            this.update(cx, |v, _| {
                v.process_query = name.to_lowercase();
                v.process_recent = false;
                v.only_remaining = false;
            });
            crate::ui::navigate(this, Destination::Apps, cx);
        }
    }
}

/// Handle a key while the bar is open; false when it is closed.
pub fn key(this: &Entity<TideGaugeView>, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    let Some(p) = this.read(cx).palette.clone() else { return false };
    let keys = &event.keystroke;
    if keys.modifiers.platform && keys.key == "k" {
        return false; // the ⌘K handler closes it
    }
    let found = matching(commands(this.read(cx)), &p.query);
    let mut next = p.clone();
    match keys.key.as_str() {
        "escape" => {
            this.update(cx, |v, cx| {
                v.palette = None;
                cx.notify();
            });
            return true;
        }
        "enter" => {
            if let Some(c) = found.get(p.selected.min(found.len().saturating_sub(1))) {
                run(this, c.action.clone(), window, cx);
            }
            return true;
        }
        "down" => next.selected = (p.selected + 1).min(found.len().saturating_sub(1)),
        "up" => next.selected = p.selected.saturating_sub(1),
        "backspace" => {
            next.query.pop();
            next.selected = 0;
        }
        _ => {
            let typed = keys.key_char.clone().filter(|_| !keys.modifiers.platform && !keys.modifiers.control);
            match typed {
                Some(text) if !text.chars().any(char::is_control) => {
                    next.query.push_str(&text);
                    next.selected = 0;
                }
                _ => return !keys.modifiers.platform,
            }
        }
    }
    this.update(cx, |v, cx| {
        v.palette = Some(next);
        cx.notify();
    });
    true
}

pub fn overlay(p: &Palette, view: &TideGaugeView, dark: bool, this: Entity<TideGaugeView>) -> Stateful<Div> {
    let found = matching(commands(view), &p.query);
    let selected = p.selected.min(found.len().saturating_sub(1));
    let close = this.clone();
    let mut list = div().flex().flex_col().py(t::SPACE_1);
    for (i, c) in found.iter().take(12).enumerate() {
        let target = this.clone();
        let action = c.action.clone();
        list = list.child(
            div()
                .id(SharedString::from(format!("palette-{i}")))
                .role(Role::ListBoxOption)
                .aria_selected(i == selected)
                .px(t::SPACE_3)
                .py(t::SPACE_1)
                .mx(t::SPACE_1)
                .rounded(t::RADIUS_CONTROL)
                .flex()
                .justify_between()
                .cursor_pointer()
                .when(i == selected, |d| d.bg(t::card_hi(dark)))
                .child(div().text_size(t::TEXT_ROW).child(c.label.clone()))
                .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).child(c.hint.clone()))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    run(&target, action.clone(), window, cx)
                }),
        );
    }
    if found.is_empty() {
        list = list.child(div().px(t::SPACE_4).py(t::SPACE_2).text_size(t::TEXT_BODY).text_color(t::ink_dim(dark)).child(l("No matching command", "Ingen kommando passer")));
    }
    div()
        .id("palette-scrim")
        .absolute()
        .inset_0()
        .bg(gpui_kit::black().opacity(0.25))
        .flex()
        .justify_center()
        .pt(px(80.))
        .on_click(move |_, _, cx| {
            close.update(cx, |v, cx| {
                v.palette = None;
                cx.notify();
            })
        })
        .child(
            div()
                .id("palette")
                .role(Role::Dialog)
                .aria_label(l("Command bar", "Kommandolinje"))
                .w(px(460.))
                .max_h(px(420.))
                .bg(t::glass_card_fill(dark))
                .rounded(if t::is_liquid_glass() { t::RADIUS_POPOVER } else { t::RADIUS_CARD })
                .border_1()
                .border_color(if t::is_liquid_glass() { t::glass_rim(dark) } else { t::line(dark) })
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(t::SPACE_4)
                        .py(t::SPACE_3)
                        .border_b_1()
                        .border_color(t::glass_border(dark))
                        .text_size(t::TEXT_EMPH)
                        .when(p.query.is_empty(), |d| d.text_color(t::ink_dim(dark)).child(l("Type a page or action…", "Skriv en side eller handling …")))
                        .when(!p.query.is_empty(), |d| d.child(p.query.clone())),
                )
                .child(list),
        )
}

#[cfg(test)]
mod tests {
    use super::{matching, Action, Command};

    fn cmd(label: &str) -> Command {
        Command { label: label.into(), hint: String::new(), action: Action::Rescan }
    }

    #[test]
    fn filters_by_every_word() {
        let all = vec![cmd("Cleanup: Rescan"), cmd("Cleanup: Clean up…"), cmd("CPU")];
        let got: Vec<String> = matching(all, "clean res").into_iter().map(|c| c.label).collect();
        assert_eq!(got, vec!["Cleanup: Rescan"]);
        assert_eq!(matching(vec![cmd("CPU")], "").len(), 1);
    }

    #[test]
    fn fuzzy_subsequence_matches_and_ranks_prefixes_first() {
        let all = vec![
            cmd("Audio output: MacBook Pro Speakers"),
            cmd("MacBook Security"),
            cmd("Cleanup: Recently removed"),
        ];
        let got: Vec<String> = matching(all, "mbps").into_iter().map(|c| c.label).collect();
        assert!(got.iter().any(|l| l.contains("MacBook Pro Speakers")));
        let ranked: Vec<String> = matching(vec![cmd("Open Cleanup"), cmd("Cleanup")], "clean")
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert_eq!(ranked, vec!["Cleanup", "Open Cleanup"]);
    }
}
