//! The window is drawn with OpenGL. Machines without it (virtual machines, Windows Sandbox, remote
//! desktops, broken drivers) get the software renderer: the first failure is remembered in a
//! marker file, so later launches go straight to it.

use std::path::PathBuf;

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
    fn only_opengl_errors_trigger_the_fallback() {
        assert!(should_fall_back("Cannot create OpenGL context: OS Error"));
        assert!(!should_fall_back("no such file"));
    }
}
