//! `--cleanup`: run by the uninstaller (after it closed the app) when the user also wants
//! their data removed: sign-in tokens, the start-with-Windows entry, settings, database and logs.

use crate::model::ProviderKind;
use crate::{platform::autostart, config, providers::secrets};

pub fn run() {
    let dir = config::app_dir();
    let db = dir.join("outatime.db");
    if db.exists() {
        let accounts = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .and_then(|conn| {
                let mut stmt = conn.prepare("SELECT provider, email FROM accounts")?;
                let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .unwrap_or_default();
        for (provider, identity) in accounts {
            if let Some(kind) = ProviderKind::parse(&provider) {
                secrets::delete(kind, &identity);
            }
        }
    }
    let _ = autostart::set(false);
    // Only the files the app writes: a custom data folder may hold other things.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let path = entry.path();
            if path.is_dir() && name == "logs" {
                let _ = std::fs::remove_dir_all(&path);
            } else if name == "config.toml" || name.starts_with("config.toml.") || name.starts_with("outatime.db") {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let _ = std::fs::remove_dir(&dir);
}