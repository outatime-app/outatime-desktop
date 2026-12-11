//! Start with Windows, via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

use auto_launch::{AutoLaunch, AutoLaunchBuilder};

const APP_NAME: &str = "Outatime";

fn build() -> Result<AutoLaunch, String> {
    build_named(APP_NAME)
}

fn build_named(name: &str) -> Result<AutoLaunch, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_str().ok_or("executable path is not valid unicode")?;
    AutoLaunchBuilder::new()
        .set_app_name(name)
        .set_app_path(exe)
        .set_args(&["--minimized"])
        .build()
        .map_err(|e| e.to_string())
}

pub fn is_enabled() -> bool {
    build().and_then(|a| a.is_enabled().map_err(|e| e.to_string())).unwrap_or(false)
}

pub fn set(enabled: bool) -> Result<(), String> {
    apply(&build()?, enabled)
}

fn apply(auto: &AutoLaunch, enabled: bool) -> Result<(), String> {
    if enabled {
        auto.enable().map_err(|e| e.to_string())
    } else {
        auto.disable().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses a throwaway registry value name so the real "Outatime" entry is never touched.
    #[test]
    fn enable_and_disable_roundtrip() {
        let auto = build_named(&format!("Outatime-test-{}", std::process::id())).unwrap();
        apply(&auto, true).unwrap();
        assert!(auto.is_enabled().unwrap());
        apply(&auto, false).unwrap();
        assert!(!auto.is_enabled().unwrap());
    }
}
