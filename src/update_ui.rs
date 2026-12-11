//! Connects the updater to the Settings window.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slint::ComponentHandle;

use crate::config::Config;
use crate::t;
use crate::ui::SettingsWindow;
use crate::update::{self, Release};

type Pending = Arc<Mutex<Vec<Release>>>;

#[derive(Clone)]
struct State {
    pending: Pending,
    busy: Arc<AtomicBool>,
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())
}

fn check(settings: &SettingsWindow, state: &State, manual: bool) {
    if !update::configured() {
        if manual {
            settings.set_update_status(t!("Updates are not available in this build.").into());
        }
        return;
    }
    if state.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    settings.set_update_busy(true);
    if manual {
        settings.set_update_status(t!("Checking...").into());
    }
    let (weak, state) = (settings.as_weak(), state.clone());
    std::thread::spawn(move || {
        let result = runtime().and_then(|rt| rt.block_on(update::check()));
        state.busy.store(false, Ordering::SeqCst);
        match &result {
            Ok(list) => tracing::info!("update check: {} newer release(s)", list.len()),
            Err(err) => tracing::warn!("update check failed: {err}"),
        }
        let _ = weak.upgrade_in_event_loop(move |s| {
            s.set_update_busy(false);
            match result {
                Ok(list) if list.is_empty() => {
                    s.set_update_status(t!("You are up to date.").into());
                    s.set_update_available(false);
                    s.set_update_notes("".into());
                    state.pending.lock().expect("pending lock").clear();
                }
                Ok(list) => {
                    s.set_update_status(t!("Version {} is available.", list[0].tag.trim_start_matches('v')).into());
                    s.set_update_available(true);
                    s.set_update_notes(update::notes_text(&list).into());
                    *state.pending.lock().expect("pending lock") = list;
                }
                Err(err) if manual => s.set_update_status(t!("Check failed: {}", err).into()),
                Err(_) => {}
            }
        });
    });
}

fn install(settings: &SettingsWindow, state: &State) {
    let Some(release) = state.pending.lock().expect("pending lock").first().cloned() else { return };
    if state.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    settings.set_update_busy(true);
    settings.set_update_status(t!("Downloading and verifying...").into());
    let (weak, state) = (settings.as_weak(), state.clone());
    std::thread::spawn(move || {
        let result = runtime().and_then(|rt| rt.block_on(update::download(&release))).and_then(|path| {
            tracing::info!("installer verified, starting {}", path.display());
            update::launch(&path)
        });
        state.busy.store(false, Ordering::SeqCst);
        let _ = weak.upgrade_in_event_loop(move |s| match result {
            Ok(()) => {
                s.set_update_status(t!("Installing... OUTATIME will restart.").into());
                let _ = slint::quit_event_loop();
            }
            Err(err) => {
                tracing::error!("update failed: {err}");
                s.set_update_busy(false);
                s.set_update_status(t!("Update failed: {}", err).into());
            }
        });
    });
}

/// Wires the Updates card, checks shortly after start and then once a day.
pub fn attach(settings: &SettingsWindow, config: Rc<RefCell<Config>>) -> slint::Timer {
    let state = State { pending: Arc::new(Mutex::new(Vec::new())), busy: Arc::new(AtomicBool::new(false)) };
    settings.set_app_version(update::current_version().into());
    settings.set_auto_update(config.borrow().check_updates);
    if !update::configured() {
        settings.set_update_status(t!("Updates are not available in this build.").into());
    }
    {
        let (weak, state) = (settings.as_weak(), state.clone());
        settings.on_check_updates_now(move || {
            if let Some(s) = weak.upgrade() {
                check(&s, &state, true);
            }
        });
    }
    {
        let (weak, state) = (settings.as_weak(), state.clone());
        settings.on_install_update(move || {
            if let Some(s) = weak.upgrade() {
                install(&s, &state);
            }
        });
    }
    let automatic = {
        let (weak, state, config) = (settings.as_weak(), state, config);
        move || {
            if !config.borrow().check_updates {
                return;
            }
            if let Some(s) = weak.upgrade() {
                check(&s, &state, false);
            }
        }
    };
    let first = automatic.clone();
    slint::Timer::single_shot(Duration::from_secs(15), first);
    let daily = slint::Timer::default();
    daily.start(slint::TimerMode::Repeated, Duration::from_secs(24 * 3600), automatic);
    daily
}