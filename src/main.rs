#![cfg_attr(target_os = "macos", allow(non_snake_case))]

mod about;
mod agents;
mod agents_panel;
mod alert_shortcut;
mod alerts;
mod app;
mod attention;
mod app_cpu;
mod app_volume;
mod appearance;
mod audio;
mod battery;
mod baselines;
mod bluetooth;
mod bounded;
mod caches;
mod cleanup;
mod cleanup_panel;
mod clocks;
mod cloud_storage;
mod containers;
mod controls;
mod demand;
mod diagnose;
mod disks;
mod duplicates;
mod engine;
mod extensions;
mod ffi;
mod history;
mod history_browser;
mod gpu_apps;
mod gpu_power;
mod icons;
mod instance;
mod leaks;
mod live_export;
mod keepawake;
mod locale;
#[cfg(test)]
mod locale_guard;
mod login;
mod menu_panel;
mod menu_style;
mod metrics;
mod move_to_applications;
mod named_sensors;
mod sensor_max;
mod network;
mod notifications;
mod packages;
mod palette;
mod ports;
mod ports_panel;
mod processes;
mod process_activity;
mod process_control;
mod process_panel;
mod process_sample;
mod process_signing;
mod projects;
mod sensors;
mod resource_activity;
mod router_ping;
mod security;
mod startup;
mod storage;
mod sunburst;
mod treemap;
mod tools_panel;
mod settings;
mod settings_page;
mod shortcut;
mod slow_check;
mod statusbar;
mod theme;
mod ui;
pub mod updater;
mod widget_export;

use gpui_kit::*;
use std::time::Duration;

actions!(tidegauge, [Quit, CloseWindow]);

fn main() {
    // `tidegauge cleanup …`, `hook …` and `mcp` run without the window or
    // the single-instance lock (FR-25).
    if let Some(code) = cleanup::cli::run(&std::env::args().collect::<Vec<_>>()) {
        std::process::exit(code);
    }
    let _instance = match instance::acquire() {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            eprintln!("Tidegauge is already running. Use its menu-bar item to open it.");
            return;
        }
        Err(error) => {
            eprintln!("Cannot start Tidegauge: {error}");
            return;
        }
    };
    env_logger_init();
    sensors::start();
    disks::start();
    cleanup::auto::start();
    projects::start_nettop();
    router_ping::start();
    app::start_sampler();

    let app = gpui_kit::application().with_assets(icons::TideGaugeAssets::new());

    // A click on the Dock icon, shown while the dashboard is open, brings
    // the dashboard to the front.
    app.on_reopen(|cx| {
        crate::app::dashboard(cx, true);
        crate::app::toggle_panel(cx);
    });
    app.run(|cx| {
        gpui_kit::init(cx);
        // Asked first: the Apple event it reads is only current while the
        // app is still starting.
        let at_login = login::launched_at_login();
        cx.on_app_quit(|_| async {
            crate::keepawake::shutdown();
            // Apps play on their own again.
            crate::app_volume::stop_all();
        })
        .detach();
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        // Like the red button: the dashboard hides, the menu-bar item reopens it.
        cx.bind_keys([KeyBinding::new("cmd-w", CloseWindow, None)]);
        cx.on_action(|_: &CloseWindow, cx| app::hide_dashboard(cx));
        #[cfg(target_os = "macos")]
        {
            // Hide Dock icon & menu bar — we're a status item app.
            use objc2::AllocAnyThread;
            use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage};
            use objc2_foundation::NSData;
            unsafe {
                let application = NSApplication::sharedApplication(
                    objc2_foundation::MainThreadMarker::new_unchecked(),
                );
                application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
                // The packaged app has its icon in the bundle; macOS keeps a
                // full-size copy of one set here (about 24 MB), so only a
                // run outside a bundle sets it.
                let bundled = objc2_foundation::NSBundle::mainBundle()
                    .bundlePath()
                    .to_string()
                    .ends_with(".app");
                if !bundled {
                    let data = NSData::with_bytes(include_bytes!("../assets/logo.svg"));
                    if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
                        application.setApplicationIconImage(Some(&icon));
                    }
                }
            }
            notifications::initialize();
            updater::initialize();
            // Before any window: on yes, the copy in Applications takes over.
            if login::startup_prompts_allowed(at_login) {
                move_to_applications::offer();
            }
        }

        // TIDEGAUGE_HIDDEN=1 starts with the dashboard closed, as after it is
        // closed, so the app's idle cost can be measured. Started by the
        // login item, the dashboard stays closed too: only the menu-bar item
        // shows. The window is not made until it is first wanted.
        if login::opens_dashboard(
            at_login,
            std::env::var_os("TIDEGAUGE_HIDDEN").is_some_and(|v| v == "1"),
        ) {
            app::dashboard(cx, true);
        }

        #[cfg(target_os = "macos")]
        {
            let mut bar = statusbar::StatusBar::new();
            // A shortcut another app has taken since stays off; Settings
            // says so, since what is in effect is read from shortcut::active.
            let _ = shortcut::apply(settings::Settings::load().panel_shortcut.as_deref());
            // Status bar pump: refresh the readouts and handle clicks. It
            // wakes for a click, a new sample or saved settings, and looks
            // anyway every ten seconds (the menu bar may have changed color).
            cx.spawn(async move |cx: &mut AsyncApp| {
                smol::Timer::after(Duration::from_millis(700)).await;
                loop {
                    let _ = cx.update(|cx: &mut App| app::pump_status_bar(&mut bar, cx));
                    // Native menu tracking runs a nested event loop. Release the
                    // GPUI App borrow before allowing other UI tasks to run.
                    if statusbar::SHOW_CONTEXT_MENU.swap(false, std::sync::atomic::Ordering::SeqCst)
                    {
                        statusbar::show_context_menu();
                    }
                    if updater::CHECK_REQUESTED.swap(false, std::sync::atomic::Ordering::SeqCst) {
                        let _ = updater::request_check();
                    }
                    if statusbar::SHOW_ITEM_MENU.swap(false, std::sync::atomic::Ordering::SeqCst) {
                        let _ = cx.update(app::close_popover);
                        statusbar::show_item_menu();
                    }
                    app::PUMP.wait(Duration::from_secs(10)).await;
                }
            })
            .detach();
        }
    });
}

fn env_logger_init() {
    if std::env::var("RUST_LOG").is_ok() {
        let _ = env_logger_impl();
    }
}
fn env_logger_impl() -> anyhow::Result<()> {
    Ok(())
}
