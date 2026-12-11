//! Command line. Normal runs take no arguments (autostart passes `--minimized`).
//! The preview flags show the UI with fake data and can save screenshots.

#[derive(Debug, Default)]
pub struct Cli {
    pub minimized: bool,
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
        let args: Vec<String> = std::env::args().skip(1).collect();
        let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned());
        Cli {
            minimized: args.iter().any(|a| a == "--minimized"),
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
