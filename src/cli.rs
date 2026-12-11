//! Command line. Normal runs take no arguments (autostart passes `--minimized`, the installer
//! passes `--updated` after an in-app update).
//! The preview flags show the UI with fake data and can save screenshots.

#[derive(Debug, Default)]
pub struct Cli {
    pub minimized: bool,
    /// Started by the installer right after an in-app update.
    pub updated: bool,
    pub cleanup: bool,
    pub lang: Option<String>,
    pub view: Option<String>,
    pub shot: Option<String>,
    pub tag: String,
    pub page: i32,
    pub theme: i32,
    pub secs: Option<i32>,
    pub freeze: bool,
    pub day: usize,
}

impl Cli {
    pub fn parse() -> Self {
        Self::parse_from(std::env::args().skip(1).collect())
    }

    /// `args` are the arguments after the program name.
    fn parse_from(args: Vec<String>) -> Self {
        let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned());
        Cli {
            minimized: args.iter().any(|a| a == "--minimized"),
            updated: args.iter().any(|a| a == "--updated"),
            cleanup: args.iter().any(|a| a == "--cleanup"),
            lang: value("--lang"),
            view: value("--view"),
            shot: value("--shot"),
            tag: value("--tag").map(|t| format!("-{t}")).unwrap_or_default(),
            page: value("--page").and_then(|v| v.parse().ok()).unwrap_or(0),
            theme: match value("--theme").as_deref() {
                Some("light") => 1,
                Some("dark") => 2,
                _ => 0,
            },
            secs: value("--secs").and_then(|v| v.parse().ok()),
            freeze: args.iter().any(|a| a == "--freeze"),
            day: value("--day").and_then(|v| v.parse().ok()).unwrap_or(0),
        }
    }

    /// Preview mode: fake data, no tray, no single-instance check.
    pub fn is_preview(&self) -> bool {
        self.view.is_some() || self.shot.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cli(args: &[&str]) -> Cli {
        Cli::parse_from(args.iter().map(|a| a.to_string()).collect())
    }

    #[test]
    fn no_arguments_is_a_normal_run() {
        let c = cli(&[]);
        assert!(!c.minimized && !c.cleanup && !c.freeze && !c.is_preview());
        assert_eq!((c.page, c.theme, c.day), (0, 0, 0));
        assert_eq!(c.tag, "");
        assert_eq!(c.secs, None);
    }

    #[test]
    fn autostart_and_uninstaller_flags() {
        assert!(cli(&["--minimized"]).minimized);
        assert!(cli(&["--updated"]).updated && !cli(&["--updated"]).minimized);
        assert!(!cli(&[]).updated);
        assert!(cli(&["--cleanup"]).cleanup);
    }

    #[test]
    fn preview_flags_are_read() {
        let c = cli(&["--view", "popover", "--shot", "a.png", "--tag", "x", "--page", "2", "--theme", "dark", "--secs", "20", "--freeze", "--day", "3", "--lang", "it"]);
        assert!(c.is_preview() && c.freeze);
        assert_eq!(c.view.as_deref(), Some("popover"));
        assert_eq!(c.shot.as_deref(), Some("a.png"));
        assert_eq!(c.tag, "-x");
        assert_eq!((c.page, c.theme, c.secs, c.day), (2, 2, Some(20), 3));
        assert_eq!(c.lang.as_deref(), Some("it"));
    }

    #[test]
    fn theme_names_map_to_numbers() {
        assert_eq!(cli(&["--theme", "light"]).theme, 1);
        assert_eq!(cli(&["--theme", "dark"]).theme, 2);
        assert_eq!(cli(&["--theme", "other"]).theme, 0);
    }

    #[test]
    fn bad_numbers_and_missing_values_fall_back() {
        let c = cli(&["--page", "x", "--secs", "y", "--day", "-1", "--view"]);
        assert_eq!((c.page, c.secs, c.day), (0, None, 0));
        assert_eq!(c.view, None);
    }

    #[test]
    fn a_screenshot_alone_is_preview_mode() {
        assert!(cli(&["--shot", "a.png"]).is_preview());
    }
}
