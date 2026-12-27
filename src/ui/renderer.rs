//! The window is drawn with OpenGL. Machines without it (virtual machines, Windows Sandbox, remote
//! desktops, broken drivers) get the software renderer: the first failure is remembered in a
//! marker file, so later launches go straight to it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

const ENV: &str = "SLINT_BACKEND";
const SOFTWARE: &str = "winit-software";

fn marker() -> PathBuf {
    crate::config::app_dir().join("software-renderer")
}

/// Call before any window exists: honours the marker left by an earlier OpenGL failure.
pub fn prepare() {
    if std::env::var_os(ENV).is_none() && marker().exists() {
        std::env::set_var(ENV, SOFTWARE);
    }
}

/// How a window that is about to be created behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    /// On top, without a taskbar button.
    Panel,
    /// The same, and it never takes the focus, not even when it appears.
    Passive,
}

thread_local! {
    static NEXT_KIND: std::cell::Cell<Kind> = const { std::cell::Cell::new(Kind::Normal) };
}

/// Sets up Slint like it does by itself, plus the window kinds of [`create_as`]. Call before any
/// window exists.
pub fn select_backend() {
    use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
    use slint::winit_030::winit::window::WindowLevel;
    let hook = |attributes: slint::winit_030::winit::window::WindowAttributes| match NEXT_KIND.get() {
        Kind::Normal => attributes,
        kind => attributes.with_window_level(WindowLevel::AlwaysOnTop).with_skip_taskbar(true).with_active(kind != Kind::Passive),
    };
    if let Err(err) = slint::BackendSelector::new().with_winit_window_attributes_hook(hook).select() {
        tracing::warn!("window kinds are not available: {err}");
    }
}

/// Creates a window of the given kind.
pub fn create_as<T: slint::ComponentHandle>(kind: Kind, new: impl FnOnce() -> Result<T, slint::PlatformError>) -> Result<T, slint::PlatformError> {
    NEXT_KIND.set(kind);
    let made = new().inspect(|w| {
        let _ = w.window(); // the attributes are read when the window is first asked for
    });
    NEXT_KIND.set(Kind::Normal);
    made
}

/// Whether drawing is (or, after a restart, will be) done in software. Pure part of `is_software`.
fn software_in_use(marker_exists: bool, env: Option<&str>) -> bool {
    env == Some(SOFTWARE) || (env.is_none() && marker_exists)
}

/// True when the app draws with the software renderer, chosen by the user or after an OpenGL failure.
pub fn is_software() -> bool {
    software_in_use(marker().exists(), std::env::var(ENV).ok().as_deref())
}

/// True when this process is drawing in software right now.
pub fn running_software() -> bool {
    std::env::var(ENV).as_deref() == Ok(SOFTWARE)
}

/// Saves the choice for the next start: the marker file is what `prepare` looks for.
pub fn set_software(on: bool) {
    if on {
        let _ = std::fs::create_dir_all(crate::config::app_dir());
        if let Err(err) = std::fs::write(marker(), "Software renderer chosen in Settings (or OpenGL was not available).\n") {
            tracing::warn!("cannot save the renderer choice: {err}");
        }
    } else if let Err(err) = std::fs::remove_file(marker()) {
        if err.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!("cannot clear the renderer choice: {err}");
        }
    }
}

static RESTART: AtomicBool = AtomicBool::new(false);

/// Asks the app to close and start again (to apply the renderer choice). The new process starts
/// from `main`, once this one has released the single-instance lock.
pub fn request_restart() {
    RESTART.store(true, Ordering::SeqCst);
    let _ = slint::quit_event_loop();
}

pub fn restart_requested() -> bool {
    RESTART.load(Ordering::SeqCst)
}

/// Starts the program again, drawing as the saved choice says. Settings opens, as for a manual start.
pub fn restart() {
    let Ok(exe) = std::env::current_exe() else { return };
    let mut cmd = std::process::Command::new(exe);
    if marker().exists() {
        cmd.env(ENV, SOFTWARE);
    } else {
        cmd.env_remove(ENV);
    }
    match cmd.spawn() {
        Ok(_) => tracing::info!("restarted to apply the graphics choice"),
        Err(err) => tracing::error!("cannot restart: {err}"),
    }
}

/// True when the error says the OpenGL context could not be created and software drawing has
/// not been tried yet.
pub fn should_fall_back(error: &str) -> bool {
    error.contains("OpenGL") && std::env::var(ENV).as_deref() != Ok(SOFTWARE)
}

/// Remembers the choice and starts this program again with the software renderer.
pub fn relaunch_with_software() {
    let _ = std::fs::create_dir_all(crate::config::app_dir());
    if let Err(err) = std::fs::write(marker(), "OpenGL was not available; drawing with the software renderer.\n") {
        tracing::warn!("cannot save the renderer choice: {err}");
    }
    let Ok(exe) = std::env::current_exe() else { return };
    match std::process::Command::new(exe).args(std::env::args_os().skip(1)).env(ENV, SOFTWARE).spawn() {
        Ok(_) => tracing::info!("OpenGL is not available: restarted with the software renderer"),
        Err(err) => tracing::error!("cannot restart with the software renderer: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_mode_follows_the_marker_unless_the_environment_decides() {
        assert!(software_in_use(true, None));
        assert!(!software_in_use(false, None));
        assert!(software_in_use(false, Some(SOFTWARE)), "set by the user or by prepare");
        assert!(!software_in_use(true, Some("winit-femtovg")), "an explicit other backend wins");
    }

    #[test]
    fn only_opengl_errors_trigger_the_fallback() {
        assert!(should_fall_back("Cannot create OpenGL context: OS Error"));
        assert!(!should_fall_back("no such file"));
    }
}
