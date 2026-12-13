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

pub fn save(kind: ProviderKind, identity: &str, secret: &str) -> Result<(), String> {
    keyring::Entry::new(SERVICE, &key(kind, identity)).and_then(|e| e.set_password(secret)).map_err(|e| e.to_string())
}

pub fn load(kind: ProviderKind, identity: &str) -> Option<String> {
    keyring::Entry::new(SERVICE, &key(kind, identity)).ok()?.get_password().ok()
}

pub fn delete(kind: ProviderKind, identity: &str) {
    if let Ok(entry) = keyring::Entry::new(SERVICE, &key(kind, identity)) {
        let _ = entry.delete_credential();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_keeps_the_legacy_key() {
        assert_eq!(key(ProviderKind::Google, "me@x.com"), "me@x.com");
    }
}
