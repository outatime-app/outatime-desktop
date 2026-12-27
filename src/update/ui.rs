//! Connects the updater to the Settings window.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::store::LockExt;
use std::time::{Duration, Instant};

use slint::ComponentHandle;

use crate::config::Config;
use crate::t;
use crate::ui::{SettingsWindow, TrayPopover};
use crate::update::{self, Release};

type Pending = Arc<Mutex<Vec<Release>>>;

const MIN_SPINNER: Duration = Duration::from_millis(800);

#[derive(Clone)]
struct State {
    pending: Pending,
    busy: Arc<AtomicBool>,
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())
}

fn check(settings: &SettingsWindow, popover: &slint::Weak<TrayPopover>, state: &State, manual: bool) {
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
        settings.set_update_tone(0);
    }
    let (weak, popover, state) = (settings.as_weak(), popover.clone(), state.clone());
    std::thread::spawn(move || {
        let started = Instant::now();
        let result = runtime().and_then(|rt| rt.block_on(update::check()));
        // A fast answer would only flash the spinner, and the click would look ignored.
        if manual {
            std::thread::sleep(MIN_SPINNER.saturating_sub(started.elapsed()));
        }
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
                    s.set_update_tone(1);
                    s.set_update_available(false);
                    crate::ui::samples::set_notes(&s, "");
                    if let Some(p) = popover.upgrade() {
                        p.set_update_text("".into());
                    }
                    state.pending.lock_recover().clear();
                }
                Ok(list) => {
                    s.set_update_status(t!("Version {} is available.", list[0].tag.trim_start_matches('v')).into());
                    s.set_update_tone(2);
                    if let Some(p) = popover.upgrade() {
                        p.set_update_text(t!("Version {} is available", list[0].tag.trim_start_matches('v')).into());
                    }
                    s.set_update_available(true);
                    crate::ui::samples::set_notes(&s, &update::notes_text(&list));
                    *state.pending.lock_recover() = list;
                }
                Err(err) if manual => {
                    s.set_update_status(t!("Check failed: {}", err).into());
                    s.set_update_tone(0);
                }
                Err(_) => {}
            }
        });
    });
}

fn install(settings: &SettingsWindow, state: &State) {
    let Some(release) = state.pending.lock_recover().first().cloned() else { return };
    if state.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    settings.set_update_busy(true);
    settings.set_update_status(t!("Downloading and verifying...").into());
    settings.set_update_tone(0);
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
                s.set_update_tone(0);
            }
        });
    });
}

/// Wires the Updates card, checks shortly after start and then once a day. `just_updated` is set
/// when the installer started this run after an update: Settings opens on General with a note.
pub fn attach(settings: &SettingsWindow, popover: &TrayPopover, config: Rc<RefCell<Config>>, just_updated: bool) -> slint::Timer {
    let state = State { pending: Arc::new(Mutex::new(Vec::new())), busy: Arc::new(AtomicBool::new(false)) };
    settings.set_app_version(update::current_version().into());
    if just_updated {
        settings.invoke_show_updates();
        settings.set_update_notice(t!("Updated to version {}. The update was installed successfully.", update::current_version()).into());
    }
    settings.set_auto_update(config.borrow().check_updates);
    if !update::configured() {
        settings.set_update_status(t!("Updates are not available in this build.").into());
    }
    {
        let (weak, popover, state) = (settings.as_weak(), popover.as_weak(), state.clone());
        settings.on_check_updates_now(move || {
            if let Some(s) = weak.upgrade() {
                check(&s, &popover, &state, true);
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
        let (weak, popover, state, config) = (settings.as_weak(), popover.as_weak(), state, config);
        move || {
            if !config.borrow().check_updates {
                return;
            }
            if let Some(s) = weak.upgrade() {
                check(&s, &popover, &state, false);
            }
        }
    };
    let first = automatic.clone();
    slint::Timer::single_shot(Duration::from_secs(15), first);
    let daily = slint::Timer::default();
    daily.start(slint::TimerMode::Repeated, Duration::from_secs(24 * 3600), automatic);
    daily
}