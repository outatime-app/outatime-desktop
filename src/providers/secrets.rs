//! Secrets of connected accounts (refresh tokens, private feed URLs) in the Windows Credential
//! Manager. Nothing secret is written to the database or the logs.

use crate::model::ProviderKind;

const SERVICE: &str = "Outatime";

/// Google entries predate multi-provider support and are keyed by the bare email; keeping that
/// means nobody has to sign in again. Every other provider is prefixed with its name.
fn key(kind: ProviderKind, identity: &str) -> String {
    if kind == ProviderKind::Google {
        identity.to_string()
    } else {
        format!("{}:{identity}", kind.as_str())
    }
}

/// One Credential Manager entry holds 2560 bytes, stored as UTF-16, and Microsoft refresh tokens
/// can be longer. A long secret is split over `key#0`, `key#1`, ... and `key` says how many.
const PART_CHARS: usize = 1200;
const PARTS: &str = "outatime-parts:";

fn read(name: &str) -> Option<String> {
    keyring::Entry::new(SERVICE, name).ok()?.get_password().ok()
}

fn write(name: &str, value: &str) -> Result<(), String> {
    keyring::Entry::new(SERVICE, name).and_then(|e| e.set_password(value)).map_err(|e| e.to_string())
}

fn remove(name: &str) {
    if let Ok(entry) = keyring::Entry::new(SERVICE, name) {
        let _ = entry.delete_credential();
    }
}

fn part_count(head: Option<&str>) -> usize {
    head.and_then(|h| h.strip_prefix(PARTS)).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn split(secret: &str) -> Vec<String> {
    secret.chars().collect::<Vec<_>>().chunks(PART_CHARS).map(|c| c.iter().collect()).collect()
}

pub fn save(kind: ProviderKind, identity: &str, secret: &str) -> Result<(), String> {
    let name = key(kind, identity);
    let old = part_count(read(&name).as_deref());
    let parts = split(secret);
    let used = if parts.len() > 1 { parts.len() } else { 0 };
    if used == 0 {
        write(&name, secret)?;
    } else {
        for (i, part) in parts.iter().enumerate() {
            write(&format!("{name}#{i}"), part)?;
        }
        write(&name, &format!("{PARTS}{used}"))?;
    }
    for i in used..old {
        remove(&format!("{name}#{i}"));
    }
    Ok(())
}

pub fn load(kind: ProviderKind, identity: &str) -> Option<String> {
    let name = key(kind, identity);
    let head = read(&name)?;
    match part_count(Some(&head)) {
        0 => Some(head),
        n => (0..n).map(|i| read(&format!("{name}#{i}"))).collect(),
    }
}

pub fn delete(kind: ProviderKind, identity: &str) {
    let name = key(kind, identity);
    for i in 0..part_count(read(&name).as_deref()) {
        remove(&format!("{name}#{i}"));
    }
    remove(&name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_keeps_the_legacy_key() {
        assert_eq!(key(ProviderKind::Google, "me@x.com"), "me@x.com");
    }

    #[test]
    fn a_long_secret_is_split_and_put_back_together() {
        let secret = "x".repeat(PART_CHARS * 2 + 5);
        let parts = split(&secret);
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.len() <= PART_CHARS));
        assert_eq!(parts.concat(), secret);
        assert_eq!(part_count(Some("outatime-parts:3")), 3);
        assert_eq!(part_count(Some("an ordinary token")), 0);
    }
}
