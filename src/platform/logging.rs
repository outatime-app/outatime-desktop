//! File logging (`%APPDATA%\Outatime\logs`), plus console output in debug builds.

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;

/// Keep the returned guard alive for the whole run, or buffered lines are lost.
/// Delete log files not written to for `keep_days` days. Returns how many were removed.
pub fn prune(dir: &std::path::Path, keep_days: u64) -> usize {
    let limit = std::time::Duration::from_secs(keep_days * 86_400);
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("outatime.log"))
        .filter(|e| e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > limit))
        .filter(|e| std::fs::remove_file(e.path()).is_ok())
        .count()
}

pub fn init() -> WorkerGuard {
    let dir = crate::config::app_dir().join("logs");
    prune(&dir, 14);
    let (file, guard) = tracing_appender::non_blocking(tracing_appender::rolling::daily(dir, "outatime.log"));
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_writer(file).with_ansi(false))
        .with(cfg!(debug_assertions).then(tracing_subscriber::fmt::layer))
        .init();

    std::panic::set_hook(Box::new(|info| tracing::error!("panic: {info}")));
    guard
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn old_logs_are_removed_and_recent_ones_stay() {
        let dir = std::env::temp_dir().join(format!("outatime-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, days_old: u64| {
            let f = std::fs::File::create(dir.join(name)).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(days_old * 86_400 + 60)).unwrap();
        };
        make("outatime.log.2026-01-01", 40);
        make("outatime.log.2026-12-01", 9);
        make("other.txt", 90);
        assert_eq!(prune(&dir, 14), 1);
        assert!(!dir.join("outatime.log.2026-01-01").exists());
        assert!(dir.join("outatime.log.2026-12-01").exists());
        assert!(dir.join("other.txt").exists(), "only our logs are touched");
        let _ = std::fs::remove_dir_all(&dir);
    }
}