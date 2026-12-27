//! Persistent user configuration (`%APPDATA%\Outatime\config.toml`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    /// Value of `Theme.mode` on the UI side: 0 system, 1 light, 2 dark.
    pub fn to_mode(self) -> i32 {
        match self {
            Appearance::System => 0,
            Appearance::Light => 1,
            Appearance::Dark => 2,
        }
    }

    pub fn from_mode(mode: i32) -> Self {
        match mode {
            1 => Appearance::Light,
            2 => Appearance::Dark,
            _ => Appearance::System,
        }
    }
}

/// Which monitors show the alert popup. The order is the order of the Settings segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertScreen {
    #[default]
    Primary,
    All,
    /// The monitor named in `Config::alert_monitor`.
    Choose,
}

/// `index` / `from_index` for an enum with an `ALL` list: the position of a value in a Settings segment control.
macro_rules! segment_index {
    ($t:ty) => {
        impl $t {
            pub fn index(self) -> i32 {
                Self::ALL.iter().position(|&s| s == self).unwrap_or(0) as i32
            }

            pub fn from_index(i: i32) -> Option<Self> {
                usize::try_from(i).ok().and_then(|i| Self::ALL.get(i).copied())
            }
        }
    };
}
segment_index!(AlertScreen);
segment_index!(AlertPosition);
segment_index!(AlertSize);
segment_index!(Sound);
segment_index!(VoiceKind);

impl AlertScreen {
    pub const ALL: [AlertScreen; 3] = [AlertScreen::Primary, AlertScreen::All, AlertScreen::Choose];
}

/// Where the alert popup sits on its monitor. The order is the order of the Settings segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertPosition {
    #[default]
    Center,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl AlertPosition {
    pub const ALL: [AlertPosition; 5] = [AlertPosition::Center, AlertPosition::TopLeft, AlertPosition::TopRight, AlertPosition::BottomLeft, AlertPosition::BottomRight];
}

/// How big the alert popup is. The order is the order of the Settings segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertSize {
    #[default]
    Normal,
    Large,
    Huge,
    /// A different size every time an alert appears.
    Random,
}

impl AlertSize {
    pub const ALL: [AlertSize; 4] = [AlertSize::Normal, AlertSize::Large, AlertSize::Huge, AlertSize::Random];

    /// Scale of the popup relative to its normal size; `roll` is a value in 0..=1 used by `Random`.
    pub fn zoom(self, roll: f32) -> f32 {
        match self {
            AlertSize::Normal => 1.0,
            AlertSize::Large => 1.3,
            AlertSize::Huge => 1.7,
            AlertSize::Random => 0.9 + roll.clamp(0.0, 1.0) * 1.0,
        }
    }
}

/// Voice of the spoken countdown. The order is the order of the Settings segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceKind {
    #[default]
    Female,
    Male,
    /// Hidden among the voices until Settings is unlocked (or it is the chosen one).
    Butler,
}

impl VoiceKind {
    pub const ALL: [VoiceKind; 3] = [VoiceKind::Female, VoiceKind::Male, VoiceKind::Butler];
}

/// Alert sound. The order is the order of the Settings segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    #[default]
    Chirp,
    Chime,
    Pulse,
    Bell,
    Marimba,
    Harp,
    Alarm,
    Sonar,
    Soft,
    Silent,
}

impl Sound {
    pub const ALL: [Sound; 10] = [Sound::Chirp, Sound::Chime, Sound::Pulse, Sound::Bell, Sound::Marimba, Sound::Harp, Sound::Alarm, Sound::Sonar, Sound::Soft, Sound::Silent];
}

/// Missing fields fall back to their defaults, so old config files keep working.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub appearance: Appearance,
    pub start_with_windows: bool,
    pub tray_countdown: bool,
    /// Popups, the popover and the tray tooltip hide event details until the eye is clicked.
    pub privacy_mode: bool,
    /// Turn every fade and transition into an instant change (for older computers).
    pub reduce_motion: bool,
    /// Look for a new release on GitHub at start and once a day.
    pub check_updates: bool,
    /// Show the small "buy me a coffee" note near the tray after many alerts.
    pub support_reminders: bool,
    /// A note near the tray when an account keeps failing to sync.
    pub sync_error_notice: bool,
    /// Alerts shown so far (final alerts and tests not counted); drives the note above.
    pub alerts_total: u32,
    /// The note appears once `alerts_total` reaches this.
    pub support_at: u32,
    /// "system" (follow Windows) or a language code such as "it".
    pub language: String,
    /// Minutes before the start at which an alert appears (one alert per entry).
    pub lead_minutes: Vec<u32>,
    /// Seconds before the start of the final alert; 0 turns it off.
    pub final_alert_secs: u32,
    /// The final alert says how many seconds are left (once, after its sound).
    pub final_voice: bool,
    /// Who speaks the countdown.
    pub final_voice_kind: VoiceKind,
    /// The notification sound plays between the announcements; when false only the voice is heard.
    pub final_voice_sound: bool,
    pub snooze_minutes: u32,
    /// Global shortcuts of the alert, such as "Alt+Enter" (see `shortcut::Combo`). Here and
    /// below, an empty text is a shortcut turned off.
    pub alert_join_key: String,
    pub alert_snooze_key: String,
    pub alert_close_key: String,
    /// Global shortcut that opens (and closes) the tray popover, always active.
    pub popover_key: String,
    /// Global shortcut that opens the Settings window, always active: the popover's with Shift.
    pub settings_key: String,
    /// Global shortcut that joins the meeting running or coming up, always active.
    pub join_next_key: String,
    pub quiet_enabled: bool,
    /// "HH:MM"; the window may cross midnight.
    pub quiet_from: String,
    pub quiet_to: String,
    /// Days with no alerts at all: 0 = Monday ... 6 = Sunday.
    pub quiet_days: Vec<u8>,
    /// Only alert for events that have a meeting link.
    pub only_with_link: bool,
    pub skip_all_day: bool,
    pub skip_declined: bool,
    /// Hold reminders while a full-screen app or a presentation is active (the final alert
    /// still shows).
    pub hold_in_fullscreen: bool,
    pub sound: Sound,
    /// Alerts are heard (sound and voice) also while the PC is locked. The popup shows either way.
    pub sound_when_locked: bool,
    /// Alert volume, 10 to 100 (70 is the level the sounds were tuned to).
    pub volume: u32,
    /// Rise from silence over the first seconds of an alert.
    pub fade_in: bool,
    /// Repeats of an ignored alert get louder after `LOUDER_AFTER_SECS`, by `louder_step` points.
    pub louder: bool,
    pub louder_step: u32,
    /// The final alert uses the settings above; when false it has its own below.
    pub final_same: bool,
    pub final_volume: u32,
    pub final_fade_in: bool,
    pub final_louder: bool,
    pub final_louder_step: u32,
    /// Delays offered by the Postpone menu, in minutes from the click.
    pub postpone_mins: Vec<u32>,
    /// Where alert popups appear.
    pub alert_screen: AlertScreen,
    /// System name of the monitor used when `alert_screen` is "choose".
    pub alert_monitor: String,
    pub alert_position: AlertPosition,
    pub alert_size: AlertSize,
    /// Size of the tray popover in logical pixels; 0 means the default size.
    pub popover_width: u32,
    pub popover_height: u32,
}

/// Default size of the tray popover (logical pixels). Keep in sync with `preferred-width`/`preferred-height` in `ui/tray_popover.slint`.
pub const POPOVER_DEFAULT: (u32, u32) = (410, 600);

impl Default for Config {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            start_with_windows: true,
            tray_countdown: true,
            privacy_mode: false,
            reduce_motion: false,
            check_updates: true,
            support_reminders: true,
            sync_error_notice: true,
            alerts_total: 0,
            support_at: crate::alerts::support::FIRST_AT,
            language: "system".into(),
            lead_minutes: vec![10, 2],
            final_alert_secs: 30,
            final_voice: true,
            final_voice_kind: VoiceKind::Female,
            final_voice_sound: true,
            snooze_minutes: 2,
            alert_join_key: "Alt+Enter".into(),
            alert_snooze_key: "Alt+S".into(),
            alert_close_key: "Alt+C".into(),
            popover_key: "Ctrl+Alt+O".into(),
            join_next_key: "Ctrl+Alt+J".into(),
            settings_key: "Ctrl+Alt+Shift+O".into(),
            quiet_enabled: true,
            quiet_from: "19:00".into(),
            quiet_to: "08:00".into(),
            // Saturday and Sunday: with the nightly window this silences Friday evening to Monday morning.
            quiet_days: vec![5, 6],
            only_with_link: false,
            skip_all_day: true,
            skip_declined: true,
            hold_in_fullscreen: false,
            sound: Sound::Chirp,
            sound_when_locked: false,
            volume: 70,
            fade_in: true,
            louder: true,
            louder_step: 20,
            final_same: true,
            final_volume: 100,
            final_fade_in: false,
            final_louder: false,
            final_louder_step: 20,
            postpone_mins: vec![2, 5, 10],
            alert_screen: AlertScreen::Primary,
            alert_monitor: String::new(),
            alert_position: AlertPosition::Center,
            alert_size: AlertSize::Normal,
            popover_width: 0,
            popover_height: 0,
        }
    }
}

impl Config {
    /// "Quiet hours  19:00 – 08:00" for the popover footer; empty when quiet hours are off.
    pub fn quiet_summary(&self) -> String {
        if self.quiet_enabled {
            format!("{}  {} – {}", crate::t!("Quiet hours"), self.quiet_from, self.quiet_to)
        } else {
            String::new()
        }
    }
}

/// `%APPDATA%\Outatime`, or the folder named by `OUTATIME_DATA_DIR` (tests, portable use).
pub fn app_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("OUTATIME_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("Outatime")
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.toml")
}

/// Volume of one kind of alert (reminders or the final alert).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loudness {
    pub percent: u32,
    pub fade_in: bool,
    pub louder: bool,
    pub step: u32,
}

/// Seconds an alert has to stay ignored before its repeats get louder.
pub const LOUDER_AFTER_SECS: u64 = 30;
pub const VOLUME_MIN: u32 = 10;
pub const VOLUME_MAX: u32 = 100;
/// The "louder" choices, in volume points.
pub const LOUDER_STEPS: [u32; 3] = [10, 20, 30];

impl Loudness {
    /// Volume of a repeat played `ignored_secs` after the alert appeared.
    pub fn repeat_percent(&self, ignored_secs: u64) -> u32 {
        let base = self.percent.clamp(VOLUME_MIN, VOLUME_MAX);
        if self.louder && ignored_secs >= LOUDER_AFTER_SECS {
            // Same rule as the Settings choices: +10, +20 or +30 as far as they fit below 100, or
            // whatever is left when less than 10 points remain.
            let room = VOLUME_MAX - base;
            let allowed = if room >= 10 { (room / 10 * 10).min(self.step) } else { room };
            base + allowed
        } else {
            base
        }
    }
}

impl Config {
    /// Volume settings for reminders, or for the final alert (which may share them).
    pub fn loudness(&self, final_alert: bool) -> Loudness {
        if final_alert && !self.final_same {
            Loudness { percent: self.final_volume, fade_in: self.final_fade_in, louder: self.final_louder, step: self.final_louder_step }
        } else {
            Loudness { percent: self.volume, fade_in: self.fade_in, louder: self.louder, step: self.louder_step }
        }
    }

    /// Parse a config file's text. A field with a bad value falls back to its default and the
    /// other fields are kept; text that is not TOML at all yields the defaults.
    pub fn parse(text: &str) -> Config {
        if let Ok(cfg) = toml::from_str(text) {
            return cfg;
        }
        let Ok(file) = text.parse::<toml::Table>() else {
            tracing::warn!("config is not valid TOML, using defaults");
            return Config::default();
        };
        let mut merged = toml::Table::try_from(Config::default()).unwrap_or_default();
        for (key, value) in file {
            let previous = merged.insert(key.clone(), value);
            if merged.clone().try_into::<Config>().is_err() {
                tracing::warn!("config: bad value for \"{key}\", using its default");
                match previous {
                    Some(p) => merged.insert(key, p),
                    None => merged.remove(&key),
                };
            }
        }
        merged.try_into().unwrap_or_default()
    }

    /// Returns the config and whether this is the first run (no file yet).
    pub fn load_from(path: &Path) -> (Config, bool) {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                if toml::from_str::<Config>(&text).is_err() {
                    // Keep what the user wrote; the next save would overwrite it.
                    let _ = std::fs::copy(path, path.with_extension("toml.bad"));
                }
                (Config::parse(&text), false)
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (Config::default(), true),
            Err(err) => {
                tracing::warn!("cannot read config {}: {err}", path.display());
                (Config::default(), false)
            }
        }
    }

    pub fn load() -> (Config, bool) {
        Self::load_from(&config_path())
    }

    /// Write atomically: temp file first, then rename over the target.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    pub fn save(&self) {
        let path = config_path();
        if let Err(err) = self.save_to(&path) {
            tracing::error!("cannot save config {}: {err}", path.display());
        }
        // Anything the tray icon shows (privacy, quiet hours, countdown) may have changed.
        crate::ui::tray::request_refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_get_louder_only_when_enabled_and_ignored_long_enough() {
        let c = Config { volume: 60, louder: true, louder_step: 20, ..Config::default() };
        let l = c.loudness(false);
        assert_eq!((l.repeat_percent(0), l.repeat_percent(29), l.repeat_percent(30)), (60, 60, 80));
        assert_eq!(Loudness { percent: 95, ..l }.repeat_percent(60), VOLUME_MAX, "never above 100");
        assert_eq!(Loudness { percent: 85, step: 30, ..l }.repeat_percent(60), 95, "only the choices that fit: +10 of the 15 left");
        assert_eq!(Loudness { percent: 80, step: 30, ..l }.repeat_percent(60), 100);
        assert_eq!(Loudness { louder: false, ..l }.repeat_percent(300), 60);
    }

    #[test]
    fn final_alert_shares_the_reminder_volume_unless_separate() {
        let mut c = Config { volume: 40, fade_in: true, final_volume: 90, ..Config::default() };
        assert_eq!(c.loudness(true), c.loudness(false), "synced by default");
        c.final_same = false;
        assert_eq!((c.loudness(true).percent, c.loudness(true).fade_in), (90, false));
        assert_eq!((c.loudness(false).percent, c.loudness(false).fade_in), (40, true));
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("outatime-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("config.toml")
    }

    #[test]
    fn defaults() {
        let cfg = Config::default();
        assert_eq!(cfg.appearance, Appearance::System);
        assert!(cfg.start_with_windows && cfg.tray_countdown);
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let cfg = Config::parse("appearance = \"dark\"\nstart_with_windows = false\n");
        assert_eq!(cfg.appearance, Appearance::Dark);
        assert!(!cfg.start_with_windows);
        assert!(cfg.tray_countdown);
    }

    #[test]
    fn animations_are_on_unless_the_file_says_otherwise() {
        assert!(!Config::default().reduce_motion);
        assert!(!Config::parse("tray_countdown = false\n").reduce_motion);
        assert!(Config::parse("reduce_motion = true\n").reduce_motion);
    }

    #[test]
    fn a_locked_pc_is_silent_unless_the_file_says_otherwise() {
        assert!(!Config::default().sound_when_locked);
        assert!(!Config::parse("volume = 50\n").sound_when_locked, "files from older versions");
        assert!(Config::parse("sound_when_locked = true\n").sound_when_locked);
    }

    #[test]
    fn corrupt_file_gives_defaults() {
        assert_eq!(Config::parse("this is = = not toml"), Config::default());
        assert_eq!(Config::parse("appearance = \"purple\""), Config::default(), "only field is bad: all defaults");
    }

    #[test]
    fn one_bad_field_keeps_the_others() {
        let cfg = Config::parse("appearance = \"purple\"\nstart_with_windows = false\nsnooze_minutes = \"x\"\ntray_countdown = false\n");
        assert_eq!(cfg.appearance, Appearance::System);
        assert_eq!(cfg.snooze_minutes, Config::default().snooze_minutes);
        assert!(!cfg.start_with_windows && !cfg.tray_countdown);
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let cfg = Config::parse("future_option = 3\ntray_countdown = false\n");
        assert!(!cfg.tray_countdown);
    }

    #[test]
    fn first_run_then_roundtrip() {
        let path = temp_path("roundtrip");
        let _ = std::fs::remove_file(&path);
        let (cfg, first) = Config::load_from(&path);
        assert!(first);
        assert_eq!(cfg, Config::default());

        let saved = Config { appearance: Appearance::Light, start_with_windows: false, ..Config::default() };
        saved.save_to(&path).unwrap();
        let (loaded, first) = Config::load_from(&path);
        assert!(!first);
        assert_eq!(loaded, saved);
    }

    #[test]
    fn mode_conversion_roundtrips() {
        for a in [Appearance::System, Appearance::Light, Appearance::Dark] {
            assert_eq!(Appearance::from_mode(a.to_mode()), a);
        }
        assert_eq!(Appearance::from_mode(99), Appearance::System);
    }
}
