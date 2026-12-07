//! The Ports page (D-1, slice 3 of docs/design/ports-and-leftovers.md):
//! every listening port grouped by project, with Stop, Open in browser and
//! Show in Finder, and a warning for dev servers open to the network.

use crate::controls::{button, button_accent};
use crate::engine::{fmt_bytes, Snapshot};
use crate::locale::text as l;
use crate::ports::{Launcher, Listener};
use crate::process_control::{self as control, Force};
use crate::process_panel::Action;
use crate::theme::{self as t, Metric};
use crate::ui::{card, empty_state, icon_img, section_header, sub, TideGaugeView};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::collections::BTreeMap;

/// What Stop does for this listener (D-3).
#[derive(Debug, PartialEq, Eq)]
pub enum StopKind {
    /// A dev server in a project: the guarded dev-server path.
    DevServer,
    /// Another process of yours: SIGTERM after a confirmation.
    Process,
    /// No Stop; the reason is shown instead.
    None(&'static str),
}

pub fn stop_kind(x: &Listener) -> StopKind {
    if let Some(block) = control::blocked(&x.process) {
        return StopKind::None(block.reason());
    }
    match x.launcher {
        Launcher::Docker => StopKind::None(l("Stop it in Docker", "Stopp den i Docker")),
        Launcher::Launchd(_) => StopKind::None(l("launchd starts it again", "launchd starter den igjen")),
        _ if x.dev_server => StopKind::DevServer,
        _ => StopKind::Process,
    }
}

fn open_in_browser(port: u16) {
    if let Ok(mut child) = std::process::Command::new("/usr/bin/open").arg(format!("http://localhost:{port}")).spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn chip(text: String, color: Hsla, dark: bool) -> Div {
    div().px(t::SPACE_2).py(px(1.)).rounded_sm().bg(color.opacity(if dark { 0.22 } else { 0.14 })).text_xs().text_color(color).whitespace_nowrap().child(text)
}

fn row(x: &Listener, dark: bool, this: &Entity<TideGaugeView>) -> Div {
    let accent = Metric::Projects.accent(dark);
    let id = format!("{}-{}", x.process.pid, x.port);
    let port = x.port;
    let mut actions = div().flex().items_center().gap_2().flex_shrink_0().child(button(
        format!("port-open-{id}"),
        l("Open", "Åpne"),
        false,
        dark,
        move |_, _| open_in_browser(port),
    ));
    match stop_kind(x) {
        StopKind::DevServer => {
            let targets = vec![crate::ports::cli::stop_target(x)];
            let view = this.clone();
            actions = actions.child(button_accent(format!("port-stop-{id}"), l("Stop…", "Stopp…"), false, dark, accent, move |window, cx| {
                crate::ui::request_stop(targets.clone(), view.clone(), window, cx)
            }));
        }
        StopKind::Process => {
            let action = Action::Processes { name: format!("{} :{}", x.name, x.port), targets: vec![x.process.clone()], force: Force::Quit };
            let view = this.clone();
            actions = actions.child(button_accent(format!("port-stop-{id}"), l("Stop…", "Stopp…"), false, dark, accent, move |window, cx| {
                crate::process_panel::request(action.clone(), view.clone(), window, cx)
            }));
        }
        StopKind::None(why) => {
            actions = actions.child(div().text_xs().text_color(t::ink_dim(dark)).whitespace_nowrap().child(why));
        }
    }
    let mut title = div()
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .child(div().text_sm().whitespace_nowrap().overflow_hidden().child(x.name.clone()))
        .child(chip(format!(":{}", x.port), accent, dark))
        .child(div().text_xs().text_color(t::ink_dim(dark)).whitespace_nowrap().child(x.binds_text()));
    if x.warn_exposed() {
        title = title.child(chip(l("Open to network", "Åpen mot nettverket").into(), t::warn(dark), dark));
    }
    div()
        .flex()
        .items_center()
        .gap_3()
        .pt(t::SPACE_2)
        .pb(t::SPACE_1)
        .px_1()
        .border_t_1()
        .border_color(t::glass_divider(dark))
        .child(
            div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(title).child(
                div()
                    .text_xs()
                    .text_color(t::ink_dim(dark))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(format!("{} {} · PID {} · {}", l("Started by", "Startet av"), x.launcher.label(), x.process.pid, fmt_bytes(x.process.mem_bytes as f64))),
            ),
        )
        .child(actions)
}

pub fn refresh_containers(this: &Entity<TideGaugeView>, cx: &mut App) {
    if this.read(cx).containers_busy {
        return;
    }
    this.update(cx, |v, cx| {
        v.containers_busy = true;
        cx.notify();
    });
    let this = this.clone();
    cx.spawn(async move |cx| {
        let snap = smol::unblock(crate::containers::snapshot).await;
        this.update(cx, |v, cx| {
            v.containers = Some(snap);
            v.containers_busy = false;
            cx.notify();
        });
    })
    .detach();
}

fn stop_container_action(
    this: &Entity<TideGaugeView>,
    id: String,
    name: String,
    window: &mut Window,
    cx: &mut App,
) {
    let answer = window.prompt(
        PromptLevel::Warning,
        &format!("{} {name}?", l("Stop container", "Stopp container")),
        Some(l(
            "Runs docker stop on this container. Its image and volumes stay untouched.",
            "Kjører docker stop på denne containeren. Bildet og volumene forblir urørt.",
        )),
        &[l("Cancel", "Avbryt"), l("Stop", "Stopp")],
        cx,
    );
    let this = this.clone();
    cx.spawn(async move |cx| {
        if answer.await != Ok(1) {
            return;
        }
        let cid = id.clone();
        let res = smol::unblock(move || crate::containers::stop_container(&cid)).await;
        let fresh = smol::unblock(crate::containers::snapshot).await;
        this.update(cx, |v, cx| {
            v.containers = Some(fresh);
            match res {
                Ok(()) => {
                    v.project_error = Some(format!("{}: {name}", l("Stopped container", "Stoppet container")));
                    v.project_stop_failed = false;
                }
                Err(e) => {
                    v.project_error = Some(e);
                    v.project_stop_failed = true;
                }
            }
            cx.notify();
        });
    })
    .detach();
}

fn containers_section(view: &TideGaugeView, dark: bool, this: &Entity<TideGaugeView>) -> Option<Div> {
    let accent = Metric::Projects.accent(dark);
    if view.containers_busy && view.containers.is_none() {
        return Some(card(dark).child(sub(l("Checking Docker & OrbStack containers…", "Sjekker Docker- og OrbStack-containere…")).text_color(t::ink_dim(dark))));
    }
    let snap = view.containers.as_ref()?;
    if !snap.available {
        return None;
    }
    let reclaim = snap.disk.as_ref().map(|d| d.total_reclaimable()).unwrap_or(0);
    let refresh_target = this.clone();
    let cleanup_target = this.clone();
    let mut header_actions = div().flex().items_center().gap(t::SPACE_2);
    if reclaim >= 50_000_000 {
        header_actions = header_actions.child(button(
            "containers-to-cleanup",
            format!(
                "{} {}",
                crate::engine::fmt_disk_bytes(reclaim as f64),
                l("reclaimable", "kan frigjøres")
            ),
            false,
            dark,
            move |_, cx| crate::tools_panel::open_page(&cleanup_target, crate::tools_panel::Page::Cleanup, cx),
        ));
    }
    header_actions = header_actions.child(button(
        "containers-refresh",
        if view.containers_busy { l("Checking…", "Sjekker …") } else { l("Refresh", "Oppdater") },
        false,
        dark,
        move |_, cx| refresh_containers(&refresh_target, cx),
    ));

    let mut sec = div().flex().flex_col().gap(t::SPACE_2).child(section_header(
        &format!("{} · {}", snap.runtime, l("Containers", "Containere")),
        &crate::locale::count(snap.running.len() as u64, "active container", "active containers", "aktiv container", "aktive containere"),
        dark,
    ));

    let mut box_card = card(dark).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(t::SPACE_3)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(t::TEXT_ROW)
                            .font_weight(FontWeight::MEDIUM)
                            .child(if snap.running.is_empty() {
                                l("No running containers", "Ingen kjørende containere").to_string()
                            } else {
                                format!(
                                    "{} · {}",
                                    snap.runtime,
                                    crate::locale::count(snap.running.len() as u64, "container running", "containers running", "container kjører", "containere kjører")
                                )
                            }),
                    )
                    .when_some(snap.disk.as_ref(), |d, df| {
                        d.child(
                            sub(format!(
                                "{}: {} · {}: {}",
                                l("Images", "Bilder"),
                                crate::engine::fmt_disk_bytes(df.images_bytes as f64),
                                l("Build cache", "Byggbuffer"),
                                crate::engine::fmt_disk_bytes(df.build_cache_bytes as f64)
                            ))
                            .text_color(t::ink_dim(dark)),
                        )
                    }),
            )
            .child(header_actions),
    );
    for c in &snap.running {
        let mut meta_parts = vec![c.image.clone(), c.status.clone()];
        if let Some(cpu) = &c.cpu {
            meta_parts.push(format!("CPU {cpu}"));
        }
        if let Some(mem) = &c.mem {
            meta_parts.push(mem.clone());
        }
        let cid = c.id.clone();
        let cname = c.name.clone();
        let stop_target = this.clone();
        box_card = box_card.child(
            div()
                .flex()
                .items_center()
                .gap(t::SPACE_3)
                .pt(t::SPACE_2)
                .border_t_1()
                .border_color(t::glass_divider(dark))
                .child(icon_img("icons/package.svg", 16.0, accent))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(t::SPACE_2)
                                .child(div().text_size(t::TEXT_ROW).font_weight(FontWeight::MEDIUM).truncate().child(c.name.clone()))
                                .when(!c.ports.is_empty(), |d| {
                                    d.child(div().text_size(t::TEXT_CAPTION).text_color(accent).truncate().child(c.ports.clone()))
                                }),
                        )
                        .child(div().text_size(t::TEXT_SMALL).text_color(t::ink_dim(dark)).truncate().child(meta_parts.join(" · "))),
                )
                .child(button_accent(
                    format!("container-stop-{}", c.id),
                    l("Stop…", "Stopp…"),
                    false,
                    dark,
                    accent,
                    move |window, cx| stop_container_action(&stop_target, cid.clone(), cname.clone(), window, cx),
                )),
        );
    }
    sec = sec.child(box_card);
    Some(sec)
}

fn group_card(
    view: &TideGaugeView,
    s: &Snapshot,
    title: String,
    folder: Option<&str>,
    rows: &[&Listener],
    dark: bool,
    this: &Entity<TideGaugeView>,
) -> Div {
    let accent = Metric::Projects.accent(dark);
    let icon = if folder.is_some() { "icons/folder.svg" } else { "icons/globe.svg" };
    let expanded = folder.is_some() && view.expanded_project.as_deref() == folder;

    // Count unified workspace items for this project folder (agents, leftovers, cleanup).
    let project_agents: Vec<&crate::agents::Session> = folder
        .map(|f| s.agents.iter().filter(|a| a.folder.as_deref() == Some(f)).collect())
        .unwrap_or_default();
    let project_ended = folder
        .map(|f| s.left_running.iter().filter(|e| e.folder.as_deref() == Some(f)).count())
        .unwrap_or(0);
    let (worktrees_n, build_bytes, project_wt_builds) = folder
        .and_then(|f| {
            let scan_arc = view.tools.cleanup.scan.as_ref()?;
            let guard = scan_arc.lock().ok()?;
            let settings = crate::settings::Settings::load();
            let active_days = settings.cleanup_active_days.max(1);
            let now = crate::cleanup::now();
            let mut wt = 0usize;
            let mut build = 0u64;
            let mut wt_builds: Vec<crate::cleanup::Candidate> = Vec::new();
            for c in &guard.candidates {
                let matches = c.paths.iter().any(|p| p.starts_with(f))
                    || matches!(&c.method, crate::cleanup::Method::GitWorktree { main } | crate::cleanup::Method::TrashWorktree { main } if main.to_string_lossy() == f)
                    || c.facts.iter().any(|(k, v)| *k == "main" && v == f);
                if !matches {
                    continue;
                }
                if c.category == crate::cleanup::Category::AgentWorktrees {
                    wt += 1;
                    let idle_wt = crate::cleanup::is_idle_worktree_for_builds(c, active_days, now);
                    if let Some(list) = guard.worktree_builds.get(&c.id) {
                        for b in list {
                            build = build.saturating_add(b.bytes.unwrap_or(0));
                            if idle_wt && b.selectable() && b.bytes.is_some_and(|n| n > 0) {
                                wt_builds.push(b.clone());
                            }
                        }
                    }
                } else if c.category == crate::cleanup::Category::BuildOutput {
                    build = build.saturating_add(c.bytes.unwrap_or(0));
                }
            }
            let wt_builds: Vec<crate::cleanup::Candidate> = crate::cleanup::without_nested(wt_builds.iter().collect())
                .into_iter()
                .cloned()
                .collect();
            Some((wt, build, wt_builds))
        })
        .unwrap_or_else(|| (0, 0, Vec::new()));

    let mut head_left = div()
        .id(SharedString::from(format!("port-group-{}", folder.unwrap_or("other"))))
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap_2()
        .px(t::SPACE_1)
        .py(t::SPACE_1)
        .rounded(t::RADIUS_CONTROL)
        .child(icon_img(icon, 16.0, accent))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(t::SPACE_2)
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(title.clone()))
                        .when(folder.is_some(), |d| {
                            d.child(
                                svg()
                                    .path(if expanded { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" })
                                    .size(px(12.))
                                    .text_color(t::ink_dim(dark)),
                            )
                        })
                        .when(!project_agents.is_empty(), |d| {
                            d.child(chip(
                                crate::locale::count(project_agents.len() as u64, "active agent", "active agents", "aktiv agent", "aktive agenter"),
                                t::accent(dark),
                                dark,
                            ))
                        })
                        .when(worktrees_n > 0, |d| {
                            d.child(chip(
                                crate::locale::count(worktrees_n as u64, "worktree", "worktrees", "arbeidstre", "arbeidstrær"),
                                t::ink_dim(dark),
                                dark,
                            ))
                        })
                        .when(build_bytes > 0, |d| {
                            d.child(chip(crate::engine::fmt_disk_bytes(build_bytes as f64), t::ink_dim(dark), dark))
                        }),
                )
                .when_some(folder, |d, f| d.child(div().text_xs().text_color(t::ink_dim(dark)).whitespace_nowrap().overflow_hidden().child(crate::processes::path_summary(f)))),
        );

    if let Some(f) = folder {
        let dir_owned = f.to_string();
        let target = this.clone();
        head_left = head_left
            .role(Role::Button)
            .aria_expanded(expanded)
            .cursor_pointer()
            .hover(move |d| d.bg(t::glass_hover(dark)))
            .on_click(move |_, _, cx| {
                target.update(cx, |v, cx| {
                    v.expanded_project = if v.expanded_project.as_deref() == Some(dir_owned.as_str()) {
                        None
                    } else {
                        Some(dir_owned.clone())
                    };
                    cx.notify();
                });
            });
    }

    let mut head = div().flex().items_center().gap_2().child(head_left);
    if let Some(f) = folder {
        let path = std::path::PathBuf::from(f);
        head = head.child(button(format!("port-reveal-{f}"), l("Show in Finder", "Vis i Finder"), false, dark, move |_, _| crate::storage::reveal(&path)));
    }

    let mut box_card = card(dark).child(head).children(rows.iter().map(|x| row(x, dark, this)));

    // Unified Per-Project Workspace Drawer when expanded.
    if expanded {
        let proj_dev: Vec<crate::projects::StopTarget> = rows
            .iter()
            .filter(|x| stop_kind(x) == StopKind::DevServer)
            .map(|x| crate::ports::cli::stop_target(x))
            .collect();
        let mut drawer = div()
            .mt(t::SPACE_2)
            .pt(t::SPACE_2)
            .border_t_1()
            .border_color(t::glass_divider(dark))
            .flex()
            .flex_col()
            .gap(t::SPACE_2);

        let mut summary_parts: Vec<String> = Vec::new();
        summary_parts.push(crate::locale::count(rows.len() as u64, "listening port", "listening ports", "lyttende port", "lyttende porter"));
        if !project_agents.is_empty() {
            let ram: u64 = project_agents.iter().map(|a| a.mem_bytes).sum();
            summary_parts.push(format!(
                "{} ({})",
                crate::locale::count(project_agents.len() as u64, "active agent", "active agents", "aktiv agent", "aktive agenter"),
                fmt_bytes(ram as f64)
            ));
        }
        if project_ended > 0 {
            summary_parts.push(crate::locale::count(
                project_ended as u64,
                "ended agent with leftovers",
                "ended agents with leftovers",
                "avsluttet agent med rester",
                "avsluttede agenter med rester",
            ));
        }
        if worktrees_n > 0 {
            summary_parts.push(crate::locale::count(worktrees_n as u64, "worktree", "worktrees", "arbeidstre", "arbeidstrær"));
        }
        if build_bytes > 0 {
            summary_parts.push(format!(
                "{} {}",
                crate::engine::fmt_disk_bytes(build_bytes as f64),
                l("build output", "byggfiler")
            ));
        }
        drawer = drawer.child(
            div()
                .text_size(t::TEXT_SMALL)
                .text_color(t::ink_dim(dark))
                .child(summary_parts.join(" · ")),
        );

        let mut actions = div().flex().flex_wrap().items_center().gap(t::SPACE_2);
        if !proj_dev.is_empty() {
            let stop_target = this.clone();
            actions = actions.child(button_accent(
                format!("proj-stop-{}", folder.unwrap_or("")),
                l("Stop project servers…", "Stopp prosjektservere…"),
                false,
                dark,
                accent,
                move |window, cx| crate::ui::request_stop(proj_dev.clone(), stop_target.clone(), window, cx),
            ));
        }
        if !project_agents.is_empty() || project_ended > 0 {
            let ag_target = this.clone();
            actions = actions.child(button(
                format!("proj-agents-{}", folder.unwrap_or("")),
                l("Open Agents", "Åpne Agenter"),
                false,
                dark,
                move |_, cx| crate::agents_panel::open(&ag_target, cx),
            ));
        }
        if worktrees_n > 0 {
            if let Some(f) = folder {
                let wt_target = this.clone();
                let repo_filter = f.to_string();
                actions = actions.child(button(
                    format!("proj-worktrees-{f}"),
                    l("Worktrees", "Arbeidstrær"),
                    false,
                    dark,
                    move |_, cx| crate::cleanup_panel::open_worktrees_for_repo(&wt_target, Some(repo_filter.clone()), cx),
                ));
            }
        }
        if !project_wt_builds.is_empty() && view.tools.cleanup.cleaning.is_none() && !view.tools.cleanup.scanning() {
            let clear_bytes: u64 = project_wt_builds.iter().filter_map(|b| b.bytes).sum();
            let cb_target = this.clone();
            let proj_title = title.clone();
            let builds = project_wt_builds.clone();
            actions = actions.child(button(
                format!("proj-clear-builds-{}", folder.unwrap_or("")),
                format!(
                    "{} ({})",
                    l("Clear idle builds", "Fjern inaktive bygg"),
                    crate::engine::fmt_disk_bytes(clear_bytes as f64)
                ),
                false,
                dark,
                move |window, cx| crate::cleanup_panel::clear_worktree_builds(&cb_target, proj_title.clone(), builds.clone(), window, cx),
            ));
        }
        let cl_target = this.clone();
        actions = actions.child(button(
            format!("proj-cleanup-{}", folder.unwrap_or("")),
            l("Open Cleanup", "Åpne Opprydding"),
            false,
            dark,
            move |_, cx| crate::tools_panel::open_page(&cl_target, crate::tools_panel::Page::Cleanup, cx),
        ));
        if let Some(f) = folder {
            let st_target = this.clone();
            let dir_path = std::path::PathBuf::from(f);
            actions = actions.child(button(
                format!("proj-storage-{}", f),
                l("Inspect folder size", "Undersøk mappestørrelse"),
                false,
                dark,
                move |_, cx| {
                    st_target.update(cx, |v, cx| {
                        v.tools.scan = Some(crate::storage::start(dir_path.clone()));
                        v.tools.storage_dir = None;
                        v.tools.storage_view = crate::tools_panel::StorageView::Map;
                        cx.notify();
                    });
                    crate::tools_panel::open_page(&st_target, crate::tools_panel::Page::Storage, cx);
                },
            ));
        }
        drawer = drawer.child(actions);
        box_card = box_card.child(drawer);
    }
    box_card
}

/// Listeners by project folder (sorted by folder name), then the rest.
pub fn grouped(ports: &[Listener]) -> (Vec<(String, Vec<&Listener>)>, Vec<&Listener>) {
    let mut by: BTreeMap<String, Vec<&Listener>> = BTreeMap::new();
    let mut other = Vec::new();
    for x in ports {
        match &x.project {
            Some(p) => by.entry(p.clone()).or_default().push(x),
            None => other.push(x),
        }
    }
    let mut groups: Vec<(String, Vec<&Listener>)> = by.into_iter().collect();
    groups.sort_by_key(|(dir, _)| std::path::Path::new(dir).file_name().map(|n| n.to_string_lossy().to_lowercase()));
    (groups, other)
}

/// What "Stop all dev servers…" stops: the rows whose own Stop is the
/// dev-server Stop, so a launchd job or Docker is never in it (D-3).
/// `stop_targets` merges a process listed once per port.
pub fn bulk_targets(ports: &[Listener]) -> Vec<crate::projects::StopTarget> {
    ports.iter().filter(|x| stop_kind(x) == StopKind::DevServer).map(crate::ports::cli::stop_target).collect()
}

pub fn panel(view: &TideGaugeView, s: &Snapshot, dark: bool, this: Entity<TideGaugeView>) -> Div {
    let accent = Metric::Projects.accent(dark);
    let mut c = div().flex().flex_col().gap_4();
    let container_block = containers_section(view, dark, &this);
    if !s.ports_ready {
        // The first frame after opening the page, before the next pass.
        return c
            .child(card(dark).child(sub(l("Reading ports…", "Leser porter…")).text_color(t::ink_dim(dark))))
            .children(container_block);
    }
    if s.ports.is_empty() {
        return c
            .child(empty_state(
                "icons/globe.svg",
                accent,
                l("Nothing is listening", "Ingenting lytter").into(),
                l(
                    "Ports your programs listen on appear here, with their project folder and what started them. Ports owned by macOS or other users are not shown.",
                    "Porter som programmene dine lytter på vises her, med prosjektmappe og hva som startet dem. Porter som eies av macOS eller andre brukere vises ikke.",
                )
                .into(),
                dark,
            ))
            .children(container_block);
    }
    let exposed: Vec<&Listener> = s.ports.iter().filter(|x| x.warn_exposed()).collect();
    if !exposed.is_empty() {
        let list = exposed.iter().map(|x| format!("{} :{}", x.name, x.port)).collect::<Vec<_>>().join(", ");
        c = c.child(
            card(dark).child(
                div().flex().items_start().gap_3().child(icon_img("icons/triangle-alert.svg", 18.0, t::warn(dark))).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(list))
                        .child(sub(crate::ports::exposed_warning()).text_color(t::ink_dim(dark))),
                ),
            ),
        );
    }
    let dev = bulk_targets(&s.ports);
    c = c.child(
        card(dark).child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(icon_img("icons/globe.svg", 20.0, accent))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(crate::locale::count(s.ports.len() as u64, "port", "ports", "port", "porter")))
                        .child(sub(l("Stop asks first, and stops only the process you chose.", "Stopp spør først, og stopper bare prosessen du valgte.")).text_color(t::ink_dim(dark))),
                )
                .when(!dev.is_empty(), |d| {
                    let view = this.clone();
                    d.child(button_accent("ports-stop-dev", l("Stop all dev servers…", "Stopp alle utviklingsservere…"), false, dark, accent, move |window, cx| {
                        crate::ui::request_stop(dev.clone(), view.clone(), window, cx)
                    }))
                }),
        ),
    );
    let (groups, other) = grouped(&s.ports);
    if !groups.is_empty() {
        c = c.child(section_header(l("By project", "Etter prosjekt"), &crate::locale::count(groups.len() as u64, "project", "projects", "prosjekt", "prosjekter"), dark));
        for (dir, rows) in &groups {
            let name = std::path::Path::new(dir).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dir.clone());
            c = c.child(group_card(view, s, name, Some(dir), rows, dark, &this));
        }
    }
    if !other.is_empty() {
        c = c.child(section_header(l("Other programs", "Andre programmer"), &crate::locale::count(other.len() as u64, "port", "ports", "port", "porter"), dark));
        c = c.child(group_card(view, s, l("Not in a project", "Ikke i et prosjekt").into(), None, &other, dark, &this));
    }
    if let Some(cb) = container_block {
        c = c.child(cb);
    }
    c
}

/// "Left running" on the Agents page (FR-4, FR-5): each ended agent
/// session with what it left, one-click cleanup across all ended sessions,
/// Stop all and Dismiss.
pub fn left_running(
    ended: &[crate::ports::ended::Tracked],
    removable_worktrees: usize,
    dark: bool,
    this: Entity<TideGaugeView>,
) -> Div {
    let accent = Metric::Projects.accent(dark);
    let now = crate::metrics::now_unix() as i64;
    let mut c = div().flex().flex_col().gap(t::SPACE_2).child(section_header(
        l("Left running", "Fortsatt i gang"),
        &crate::locale::count(ended.len() as u64, "ended session", "ended sessions", "avsluttet økt", "avsluttede økter"),
        dark,
    ));

    // One-click summary banner across all ended sessions.
    let all_targets: Vec<crate::processes::ProcInfo> = ended
        .iter()
        .flat_map(|t| t.members.iter().map(|m| m.proc_info()))
        .filter(|p| control::blocked(p).is_none())
        .collect();
    if !all_targets.is_empty() || removable_worktrees > 0 {
        let mut parts = vec![crate::locale::count(
            all_targets.len() as u64,
            "leftover process",
            "leftover processes",
            "gjenværende prosess",
            "gjenværende prosesser",
        )];
        if removable_worktrees > 0 {
            parts.push(crate::locale::count(
                removable_worktrees as u64,
                "merged worktree",
                "merged worktrees",
                "flettet arbeidstre",
                "flettede arbeidstrær",
            ));
        }
        let mut banner_actions = div().flex().items_center().gap(t::SPACE_2).flex_shrink_0();
        if !all_targets.is_empty() {
            let action = Action::Processes {
                name: l("ended agent leftovers", "rester fra avsluttede agenter").to_string(),
                targets: all_targets,
                force: Force::Quit,
            };
            let view = this.clone();
            banner_actions = banner_actions.child(button_accent(
                "left-cleanup-all",
                l("Clean up ended agents…", "Rydd opp etter avsluttede agenter…"),
                false,
                dark,
                accent,
                move |window, cx| crate::process_panel::request(action.clone(), view.clone(), window, cx),
            ));
        }
        let wt_target = this.clone();
        banner_actions = banner_actions.child(button(
            "left-open-worktrees",
            l("Review worktrees", "Se over arbeidstrær"),
            false,
            dark,
            move |_, cx| {
                crate::cleanup_panel::open_worktrees_for_repo(&wt_target, None, cx);
            },
        ));
        c = c.child(
            card(dark).child(
                div()
                    .flex()
                    .items_center()
                    .gap(t::SPACE_3)
                    .child(icon_img("icons/bot.svg", 18.0, t::caution(dark)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(t::TEXT_ROW).font_weight(FontWeight::MEDIUM).child(l("Clean up after ended agents", "Rydd opp etter avsluttede agenter")))
                            .child(sub(parts.join(" · ")).text_color(t::ink_dim(dark))),
                    )
                    .child(banner_actions),
            ),
        );
    }
    for t in ended {
        let (pid, start) = t.root_key();
        let folder = t.folder.as_deref().and_then(|f| std::path::Path::new(f).file_name()).map(|n| n.to_string_lossy().into_owned());
        let title = match folder {
            Some(f) => format!("{} · {f}", t.agent),
            None => t.agent.clone(),
        };
        let when = t.ended_at.map(|at| crate::cleanup_panel::ago(at as i64, now)).unwrap_or_default();
        let targets: Vec<_> = t.members.iter().map(|m| m.proc_info()).filter(|p| control::blocked(p).is_none()).collect();
        let mut buttons = div().flex().items_center().gap_2().flex_shrink_0();
        if !targets.is_empty() {
            let action = Action::Processes { name: format!("{} ({})", title, l("left running", "fortsatt i gang")), targets, force: Force::Quit };
            let view = this.clone();
            buttons = buttons.child(button_accent(format!("left-stop-{pid}-{start}"), l("Stop all…", "Stopp alle…"), false, dark, accent, move |window, cx| {
                crate::process_panel::request(action.clone(), view.clone(), window, cx)
            }));
        }
        buttons = buttons.child(button(format!("left-dismiss-{pid}-{start}"), l("Dismiss", "Lukk"), false, dark, move |_, _| crate::ports::ended::forget((pid, start))));
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .child(icon_img("icons/bot.svg", 16.0, accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(title))
                    .child(
                        div().text_xs().text_color(t::ink_dim(dark)).child(format!(
                            "{} {when} · {}",
                            l("Ended", "Avsluttet"),
                            crate::locale::count(t.members.len() as u64, "process still running", "processes still running", "prosess kjører fortsatt", "prosesser kjører fortsatt")
                        )),
                    ),
            )
            .child(buttons);
        let rows = t.members.iter().map(|m| {
            let mut r = div().flex().items_center().gap_2().py(px(2.)).px_1().child(div().text_sm().whitespace_nowrap().child(m.name.clone()));
            for port in &m.ports {
                r = r.child(chip(format!(":{port}"), accent, dark));
            }
            r.child(div().text_xs().text_color(t::ink_dim(dark)).child(format!("PID {}", m.pid)))
        });
        c = c.child(card(dark).child(head).children(rows));
    }
    c
}

#[cfg(test)]
mod tests {
    use super::{grouped, stop_kind, StopKind};
    use crate::ports::{Bind, Launcher, Listener};
    use crate::processes::ProcInfo;

    // Test PIDs are above macOS's highest PID (99998), so even a bug that
    // signalled one could never reach a real process.
    fn listener(pid: i32, port: u16, project: Option<&str>, dev: bool, launcher: Launcher) -> Listener {
        Listener {
            port,
            binds: vec![Bind::of("127.0.0.1".parse().unwrap())],
            process: ProcInfo { pid, ppid: 1, uid: unsafe { libc::getuid() }, comm: "node".into(), exe_path: "/opt/homebrew/bin/node".into(), start_unix: 1_700_000_000., ..Default::default() },
            name: "node".into(),
            project: project.map(str::to_string),
            dev_server: dev,
            launcher,
        }
    }

    #[test]
    fn stop_follows_the_launcher() {
        assert_eq!(stop_kind(&listener(4_000_900, 3000, Some("/a"), true, Launcher::Terminal("Terminal".into()))), StopKind::DevServer);
        assert_eq!(stop_kind(&listener(4_000_900, 3000, None, false, Launcher::App("Spotify".into()))), StopKind::Process);
        assert!(matches!(stop_kind(&listener(4_000_900, 5432, None, false, Launcher::Docker)), StopKind::None(_)));
        assert!(matches!(stop_kind(&listener(4_000_900, 6379, None, false, Launcher::Launchd("homebrew.mxcl.redis".into()))), StopKind::None(_)));
        let mut other_user = listener(4_000_900, 22, None, false, Launcher::Unknown);
        other_user.process.uid = other_user.process.uid.wrapping_add(1);
        assert!(matches!(stop_kind(&other_user), StopKind::None(_)));
    }

    #[test]
    fn stop_all_skips_rows_that_cannot_be_stopped() {
        let ports = [
            listener(4_000_901, 3000, Some("/x/app"), true, Launcher::Terminal("Terminal".into())),
            listener(4_000_902, 3001, Some("/x/app"), true, Launcher::Launchd("com.example.web".into())),
            listener(4_000_903, 3002, Some("/x/app"), true, Launcher::Docker),
            listener(4_000_904, 7000, None, false, Launcher::App("ControlCenter".into())),
        ];
        let pids: Vec<i32> = super::bulk_targets(&ports).iter().map(|t| t.server.pid).collect();
        assert_eq!(pids, vec![4_000_901]);
    }

    #[test]
    fn groups_by_project_name_then_the_rest() {
        let ports = [
            listener(4_000_001, 3000, Some("/x/zeta"), true, Launcher::Unknown),
            listener(4_000_002, 3001, Some("/x/Alpha"), true, Launcher::Unknown),
            listener(4_000_003, 3002, Some("/x/zeta"), true, Launcher::Unknown),
            listener(4_000_004, 7000, None, false, Launcher::App("ControlCenter".into())),
        ];
        let (groups, other) = grouped(&ports);
        assert_eq!(groups.iter().map(|(d, r)| (d.as_str(), r.len())).collect::<Vec<_>>(), vec![("/x/Alpha", 1), ("/x/zeta", 2)]);
        assert_eq!(other.len(), 1);
    }
}
