//! The real application: tray, config, single instance, windows.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use single_instance::SingleInstance;
use slint::ComponentHandle;

use crate::cli::Cli;
use crate::config::{self, Appearance, Config};
use crate::store::{LockExt, Store};
use crate::alerts::Alerts;
use crate::ui::{AlertPopup, Motion, SettingsWindow, Theme, TrayPopover};
use crate::{i18n, platform::{self, autostart, links, logging}, ui::{self, live, prefs, renderer, tray, tray_panel}, alerts::{support, sync_alert}, providers::sync, shortcut, update};

fn apply_theme(settings: &SettingsWindow, popover: &TrayPopover, mode: i32) {
    settings.global::<Theme>().set_mode(mode);
    popover.global::<Theme>().set_mode(mode);
}

/// Why `run` ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Exit {
    Normal,
    /// The window could not get an OpenGL context: start again with the software renderer.
    NeedsSoftwareRenderer,
}

pub fn run(cli: &Cli) -> Exit {
    let _log_guard = logging::init();
    tracing::info!("starting Outatime {}", env!("CARGO_PKG_VERSION"));
    crate::ui::live::log_time_zone();

    let instance = match SingleInstance::new("Outatime.App.SingleInstance") {
        Ok(i) => i,
        Err(err) => {
            tracing::error!("single instance check failed: {err}");
            return Exit::Normal;
        }
    };
    if !instance.is_single() {
        tracing::info!("another instance is already running, exiting");
        // A manual launch brings up the running app's Settings; autostart (--minimized) stays quiet.
        if !cli.minimized {
            platform::wake_running_instance();
        }
        return Exit::Normal;
    }

    let (config, first_run) = Config::load();
    if first_run {
        config.save();
    }
    // Development builds must not register their own executable for autostart on launch.
    // Only an explicit toggle in the settings does that.
    if !cfg!(debug_assertions) && config.start_with_windows != autostart::is_enabled() {
        if let Err(err) = autostart::set(config.start_with_windows) {
            tracing::warn!("cannot update autostart: {err}");
        }
    }

    let store = match Store::open_or_recover(&config::app_dir().join("outatime.db")) {
        Ok(s) => Arc::new(Mutex::new(s)),
        Err(err) => {
            tracing::error!("cannot open the database: {err}");
            return Exit::Normal;
        }
    };
    let source: ui::build::Source = Arc::new(live::LiveSource { store: store.clone() });
    let settings = ui::build::build_settings();
    let popover = ui::build::build_popover(&settings, 0, source.clone());
    platform::setup_popover(&popover);

    let service = Rc::new(sync::start(store.clone(), live::notifier(settings.as_weak(), popover.as_weak(), store.clone(), source.clone())));
    live::attach_settings(&settings, service.clone());
    {
        let (svc, store) = (service.clone(), store.clone());
        popover.on_sync_now(move || {
            let ids: Vec<i64> = store.lock_recover().accounts().unwrap_or_default().iter().map(|a| a.id).collect();
            for id in ids {
                svc.send(sync::Cmd::SyncAccount(id));
            }
        });
    }
    live::refresh_settings(&settings, &store);
    settings.set_start_with_windows(config.start_with_windows);
    settings.set_tray_countdown(config.tray_countdown);
    settings.set_privacy_mode(config.privacy_mode);
    settings.set_support_reminders(config.support_reminders);
    settings.set_sync_notice(config.sync_error_notice);
    settings.on_open_support(|| links::open(support::URL));
    settings.on_open_link(|url| links::open(&url));
    settings.set_graphics_software(renderer::is_software());
    {
        let weak = settings.as_weak();
        settings.on_graphics_changed(move |on| {
            renderer::set_software(on);
            if let Some(s) = weak.upgrade() {
                // Offer the restart only while the saved choice differs from what is running.
                s.set_graphics_restart(on != renderer::running_software());
            }
        });
    }
    settings.on_restart_app(renderer::request_restart);
    popover.set_privacy(config.privacy_mode);
    // Windows with its own animations off starts Outatime calm too.
    let calm = config.reduce_motion || platform::system_reduces_motion();
    settings.set_reduce_motion(calm);
    settings.global::<Motion>().set_reduced(calm);
    popover.global::<Motion>().set_reduced(calm);
    apply_theme(&settings, &popover, config.appearance.to_mode());

    // Autostart passes --minimized: tray only. A normal launch (exe, shortcut) opens Settings.
    let show_settings_at_start = !cli.minimized;
    let config = Rc::new(RefCell::new(config));
    remember_popover_size(&popover, &config);
    // The countdown on the "Next" card and the quiet-hours line change even when no data does.
    let refresh_popover: Rc<dyn Fn()> = {
        let (weak, source, config) = (popover.as_weak(), source.clone(), config.clone());
        Rc::new(move || {
            if let Some(p) = weak.upgrade() {
                ui::build::render_popover(&p, source.as_ref());
                p.set_quiet_text(config.borrow().quiet_summary().into());
            }
        })
    };
    // A hidden popover is not redrawn: it catches up when it is about to be shown.
    {
        let refresh = refresh_popover.clone();
        platform::on_popover_shown(move || refresh());
    }
    let clock = slint::Timer::default();
    {
        let (refresh, weak) = (refresh_popover.clone(), popover.as_weak());
        clock.start(slint::TimerMode::Repeated, Duration::from_secs(30), move || {
            if weak.upgrade().is_some_and(|p| p.window().is_visible()) {
                refresh();
            }
        });
    }
    refresh_popover();
    // The previews in the settings show the same day, and follow the clock while the window is open.
    let refresh_previews: Rc<dyn Fn()> = {
        let (weak, source, config) = (settings.as_weak(), source.clone(), config.clone());
        Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                ui::samples::refresh(&s, source.as_ref(), &config.borrow());
            }
        })
    };
    {
        let refresh = refresh_previews.clone();
        platform::on_window_shown(move || refresh());
    }
    let preview_clock = slint::Timer::default();
    {
        let (refresh, weak) = (refresh_previews.clone(), settings.as_weak());
        preview_clock.start(slint::TimerMode::Repeated, Duration::from_secs(30), move || {
            if weak.upgrade().is_some_and(|s| s.window().is_visible()) {
                refresh();
            }
        });
    }

    // Language: the setting is "system" or a code. Applying it also redraws the text built in Rust.
    type Hook = Rc<dyn Fn()>;
    let relabel_tray: Rc<RefCell<Option<Hook>>> = Rc::new(RefCell::new(None));
    let apply_language: Rc<dyn Fn(&str)> = {
        let (settings, store, refresh_popover, refresh_previews, relabel_tray) = (settings.as_weak(), store.clone(), refresh_popover.clone(), refresh_previews.clone(), relabel_tray.clone());
        Rc::new(move |setting| {
            let code = i18n::resolve(setting);
            i18n::set_current(code);
            if let Err(err) = slint::select_bundled_translation(code) {
                tracing::warn!("cannot select language {code}: {err:?}");
            }
            if let Some(s) = settings.upgrade() {
                s.set_language_options(slint::ModelRc::new(slint::VecModel::from(i18n::options().into_iter().map(Into::into).collect::<Vec<slint::SharedString>>())));
                s.set_language_index(i18n::index_of(setting));
                live::refresh_settings(&s, &store);
            }
            refresh_popover();
            refresh_previews();
            if let Some(relabel) = relabel_tray.borrow().as_ref() {
                relabel();
            }
        })
    };
    apply_language(&config.borrow().language);
    {
        let (weak, config, apply_language) = (settings.as_weak(), config.clone(), apply_language.clone());
        settings.on_language_changed(move |i| {
            let setting = i18n::setting_at(i);
            {
                let mut cfg = config.borrow_mut();
                cfg.language = setting.to_string();
                cfg.save();
            }
            apply_language(setting);
            // The voice speaks another language: its drawing changes too.
            if let Some(s) = weak.upgrade() {
                prefs::draw_sounds(&s, &config.borrow());
            }
        });
    }

    prefs::attach(&settings, config.clone());
    {
        let weak = settings.as_weak();
        // Section 0: appearance and startup (the language stays as chosen); 1: advanced.
        settings.on_restore_general_section(move |section| {
            let Some(s) = weak.upgrade() else { return };
            let d = Config::default();
            match section {
                0 => {
                    s.set_start_with_windows(d.start_with_windows);
                    s.set_tray_countdown(d.tray_countdown);
                    s.set_reduce_motion(d.reduce_motion);
                    s.set_sync_notice(d.sync_error_notice);
                    s.invoke_theme_changed(d.appearance.to_mode());
                    s.invoke_general_changed();
                }
                1 => {
                    s.set_graphics_software(false);
                    s.invoke_graphics_changed(false);
                }
                _ => {}
            }
        });
    }

    let _updates = update::ui::attach(&settings, &popover, config.clone(), cli.updated);

    let alerts = Alerts::new(AlertPopup::new().expect("create alert popup"), store.clone(), config.clone());
    shortcut::ui::attach(&settings, &popover, config.clone(), alerts.clone());
    alerts.set_privacy(config.borrow().privacy_mode);
    let support = support::Support::new(config.clone(), alerts.clone());
    sync_alert::attach(&settings, service.clone(), config.clone());

    // One place that switches privacy mode on or off, from Settings or the tray menu.
    let set_privacy: Rc<dyn Fn(bool)> = {
        let (settings, popover, alerts, config) = (settings.as_weak(), popover.as_weak(), alerts.clone(), config.clone());
        Rc::new(move |on| {
            if let Some(s) = settings.upgrade() {
                s.set_privacy_mode(on);
            }
            if let Some(p) = popover.upgrade() {
                p.set_privacy(on);
                p.set_revealed(false);
            }
            alerts.set_privacy(on);
            let mut cfg = config.borrow_mut();
            cfg.privacy_mode = on;
            cfg.save();
        })
    };
    alerts.popup().global::<Theme>().set_mode(config.borrow().appearance.to_mode());
    alerts.popup().global::<Motion>().set_reduced(settings.get_reduce_motion());
    alerts.tick();
    {
        let a = alerts.clone();
        settings.on_test_alert(move || a.show_test());
        let a = alerts.clone();
        settings.on_test_final_alert(move || a.show_test_final());
    }

    {
        let (settings_weak, popover_weak) = (settings.as_weak(), popover.as_weak());
        let (config, alerts) = (config.clone(), alerts.clone());
        settings.on_theme_changed(move |mode| {
            let (Some(s), Some(p)) = (settings_weak.upgrade(), popover_weak.upgrade()) else { return };
            apply_theme(&s, &p, mode);
            alerts.popup().global::<Theme>().set_mode(mode);
            let mut cfg = config.borrow_mut();
            cfg.appearance = Appearance::from_mode(mode);
            cfg.save();
        });
    }
    {
        let (settings_weak, popover_weak) = (settings.as_weak(), popover.as_weak());
        let (config, set_privacy, alerts) = (config.clone(), set_privacy.clone(), alerts.clone());
        settings.on_general_changed(move || {
            let Some(s) = settings_weak.upgrade() else { return };
            let reduced = s.get_reduce_motion();
            s.global::<Motion>().set_reduced(reduced);
            alerts.popup().global::<Motion>().set_reduced(reduced);
            if let Some(p) = popover_weak.upgrade() {
                p.global::<Motion>().set_reduced(reduced);
            }
            if s.get_privacy_mode() != config.borrow().privacy_mode {
                set_privacy(s.get_privacy_mode());
            }
            let mut cfg = config.borrow_mut();
            let wanted = s.get_start_with_windows();
            if wanted != cfg.start_with_windows {
                if let Err(err) = autostart::set(wanted) {
                    tracing::error!("cannot change autostart: {err}");
                    s.set_start_with_windows(cfg.start_with_windows);
                    return;
                }
            }
            cfg.start_with_windows = wanted;
            cfg.tray_countdown = s.get_tray_countdown();
            cfg.reduce_motion = reduced;
            cfg.check_updates = s.get_auto_update();
            cfg.support_reminders = s.get_support_reminders();
            cfg.sync_error_notice = s.get_sync_notice();
            cfg.save();
        });
    }

    let _tray = match tray::create() {
        Ok(tray) => {
            tracing::info!("tray icon created");
            *relabel_tray.borrow_mut() = Some(tray.relabel.clone());
            let menu_timer = tray::connect(&popover, &settings, alerts.clone(), tray.mute.clone(), tray.privacy.clone(), set_privacy.clone());
            tray_panel::attach(tray_panel::Links {
                icon: tray.icon.clone(),
                store: store.clone(),
                config: config.clone(),
                alerts: alerts.clone(),
                popover: popover.as_weak(),
                settings: settings.as_weak(),
                on_privacy: set_privacy.clone(),
                native: tray.native.clone(),
            });
            let countdown_timer = tray::start_countdown(&tray, store.clone(), config.clone(), alerts.clone());
            Some((tray, menu_timer, countdown_timer))
        }
        Err(err) => {
            // Without a tray icon the app would be unreachable, so keep the settings window open.
            tracing::error!("cannot create tray icon: {err}");
            platform::show_and_focus(settings.window());
            None
        }
    };

    if show_settings_at_start {
        platform::show_and_focus(settings.window());
    }
    {
        let weak = settings.as_weak();
        platform::listen_for_second_launch(move || {
            let _ = weak.upgrade_in_event_loop(|s| platform::show_and_focus(s.window()));
        });
    }

    let mut exit = Exit::Normal;
    if let Err(err) = slint::run_event_loop_until_quit() {
        tracing::error!("event loop failed: {err}");
        if crate::ui::renderer::should_fall_back(&err.to_string()) {
            exit = Exit::NeedsSoftwareRenderer;
        }
    }
    tray_panel::detach();
    drop((service, clock, preview_clock, alerts, support));
    tracing::info!("bye");
    exit
}

/// Apply the saved popover size, and save the size again (after the user stops dragging).
fn remember_popover_size(popover: &TrayPopover, config: &Rc<RefCell<Config>>) {
    let (w, h) = {
        let c = config.borrow();
        (c.popover_width, c.popover_height)
    };
    popover.set_custom_size(w > 0 && h > 0);
    if w > 0 && h > 0 {
        popover.window().set_size(slint::LogicalSize::new(w as f32, h as f32));
    }
    let timer = Rc::new(slint::Timer::default());
    let config = config.clone();
    let weak = popover.as_weak();
    popover.on_size_changed(move |w, h| {
        let (w, h) = (w.round() as u32, h.round() as u32);
        let config = config.clone();
        if let Some(p) = weak.upgrade() {
            p.set_custom_size((w, h) != config::POPOVER_DEFAULT);
        }
        // Resizing reports every few pixels; save once it settles.
        timer.start(slint::TimerMode::SingleShot, Duration::from_millis(600), move || {
            let mut c = config.borrow_mut();
            let size = if (w, h) == config::POPOVER_DEFAULT { (0, 0) } else { (w, h) };
            if (c.popover_width, c.popover_height) != size {
                (c.popover_width, c.popover_height) = size;
                c.save();
            }
        });
    });
}
