//! In-app updates from GitHub Releases.
//!
//! The app lists the repository's releases, shows the notes of the ones newer than the running
//! version, downloads the installer and checks its Ed25519 signature before running it.
//! Nothing is installed without the user clicking "Install".

pub mod ui;

use std::path::PathBuf;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::Deserialize;

/// `owner/name` of the GitHub repository, set at build time. Empty: updates are off.
pub const REPO: &str = env!("OUTATIME_UPDATE_REPO");
/// Base64 of the Ed25519 public key that signs installers.
const PUBLIC_KEY: &str = include_str!("../../assets/update_pubkey.txt");
const MAX_INSTALLER: u64 = 200 * 1024 * 1024;
const MAX_NOTES_CHARS: usize = 6000;

pub fn configured() -> bool {
    !REPO.is_empty()
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// A version like 1.2.3 or 1.2.3-alpha.4. The derived order is the release order: a stable
/// version is newer than any pre-release of the same numbers, and alpha < beta < rc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    /// false for alpha, beta and rc.
    stable: bool,
    /// 0 alpha, 1 beta, 2 rc (always 0 for a stable version).
    stage: u8,
    number: u64,
}

impl Version {
    pub fn is_stable(&self) -> bool {
        self.stable
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    pub notes: String,
    pub installer_name: String,
    pub installer_url: String,
    pub sig_url: String,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

/// "v1.2.3", "1.2.3", "1.2.3-alpha.4", "1.2.3-beta", "1.2.3-rc.1". Anything else is rejected.
pub fn parse_version(text: &str) -> Option<Version> {
    let text = text.trim().trim_start_matches('v');
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    let mut parts = core.split('.');
    let (major, minor, patch) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    if parts.next().is_some() {
        return None;
    }
    let (stable, stage, number) = match pre {
        None => (true, 0, 0),
        Some(pre) => {
            let (name, number) = match pre.split_once('.') {
                Some((name, n)) => (name, n.parse().ok()?),
                None => (pre, 0),
            };
            let stage = match name {
                "alpha" => 0,
                "beta" => 1,
                "rc" => 2,
                _ => return None,
            };
            (false, stage, number)
        }
    };
    Some(Version { major, minor, patch, stable, stage, number })
}

/// Releases newer than `current`, newest first. Drafts, unparsable tags and releases without a
/// signed installer are skipped. Pre-releases (alpha, beta, rc) are offered only to someone
/// already running one. Download links must point at the repository's own release assets.
pub fn newer_releases(json: &str, repo: &str, current: Version) -> Result<Vec<Release>, String> {
    let list: Vec<ApiRelease> = serde_json::from_str(json).map_err(|e| crate::t!("unreadable release list: {}", e))?;
    let prefix = format!("https://github.com/{repo}/releases/download/");
    let mut out: Vec<Release> = list
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = parse_version(&r.tag_name)?;
            if version <= current || ((r.prerelease || !version.is_stable()) && current.is_stable()) {
                return None;
            }
            let installer = r.assets.iter().find(|a| a.name.starts_with("Outatime-Setup-") && a.name.ends_with(".exe"))?;
            let sig = r.assets.iter().find(|a| a.name == format!("{}.sig", installer.name))?;
            if !installer.browser_download_url.starts_with(&prefix) || !sig.browser_download_url.starts_with(&prefix) {
                return None;
            }
            Some(Release {
                version,
                tag: r.tag_name,
                notes: simplify_markdown(r.body.as_deref().unwrap_or("")),
                installer_name: installer.name.clone(),
                installer_url: installer.browser_download_url.clone(),
                sig_url: sig.browser_download_url.clone(),
            })
        })
        .collect();
    out.sort_by_key(|r| std::cmp::Reverse(r.version));
    Ok(out)
}

/// Release notes of every pending version as plain text, newest first.
pub fn notes_text(releases: &[Release]) -> String {
    let mut text = String::new();
    for r in releases {
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&r.tag);
        if !r.notes.is_empty() {
            text.push('\n');
            text.push_str(&r.notes);
        }
    }
    if text.chars().count() > MAX_NOTES_CHARS {
        text = text.chars().take(MAX_NOTES_CHARS).collect::<String>() + "\n...";
    }
    text
}

/// Release notes are untrusted text: keep headings, bullets and plain words, drop everything else.
pub fn simplify_markdown(md: &str) -> String {
    let tags = regex::Regex::new(r"<[^>]*>").expect("valid regex");
    let images = regex::Regex::new(r"!\[[^\]]*\]\([^)]*\)").expect("valid regex");
    let links = regex::Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("valid regex");
    let mut lines: Vec<String> = Vec::new();
    for raw in md.replace("\r\n", "\n").lines() {
        let line = tags.replace_all(raw, "");
        let line = images.replace_all(&line, "");
        let line = links.replace_all(&line, "$1");
        let line = line.replace(['*', '`'], "").replace("__", "");
        let line = line.trim_end();
        let line = if let Some(rest) = line.trim_start().strip_prefix("- ") {
            format!("\u{2022} {}", rest.trim())
        } else if line.trim_start().starts_with('#') {
            line.trim_start().trim_start_matches('#').trim().to_string()
        } else {
            line.to_string()
        };
        if line.is_empty() && lines.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    lines.join("\n").trim().to_string()
}

/// True when `signature_b64` is a valid Ed25519 signature of `data` under `public_key_b64`.
pub fn verify(data: &[u8], signature_b64: &str, public_key_b64: &str) -> bool {
    let (Ok(sig), Ok(key)) = (STANDARD.decode(signature_b64.trim()), STANDARD.decode(public_key_b64.trim())) else {
        return false;
    };
    let (Ok(sig), Ok(key)) = (<[u8; 64]>::try_from(sig.as_slice()), <[u8; 32]>::try_from(key.as_slice())) else {
        return false;
    };
    let Ok(key) = VerifyingKey::from_bytes(&key) else { return false };
    key.verify(data, &Signature::from_bytes(&sig)).is_ok()
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent("Outatime-updater")
        .build()
        .map_err(|e| e.to_string())
}

/// Lists the releases newer than the running version.
pub async fn check() -> Result<Vec<Release>, String> {
    let current = parse_version(current_version()).ok_or("bad app version")?;
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=20");
    let resp = client()?
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| crate::t!("cannot reach GitHub: {}", e))?;
    if !resp.status().is_success() {
        return Err(crate::t!("GitHub answered {}", resp.status()));
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    newer_releases(&body, REPO, current)
}

/// Downloads the installer next to a temp name and returns its path once the signature checks out.
pub async fn download(release: &Release) -> Result<PathBuf, String> {
    let http = client()?;
    let sig = http
        .get(&release.sig_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| crate::t!("cannot download the signature: {}", e))?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let resp = http
        .get(&release.installer_url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| crate::t!("cannot download the installer: {}", e))?;
    if resp.content_length().is_some_and(|n| n > MAX_INSTALLER) {
        return Err(crate::t!("installer is too large"));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_INSTALLER {
        return Err(crate::t!("installer is too large"));
    }
    if !verify(&bytes, &sig, PUBLIC_KEY) {
        return Err(crate::t!("the installer signature is not valid: download discarded"));
    }
    let dir = std::env::temp_dir().join("outatime-update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // The name comes from the release; keep only the file name part.
    let name = std::path::Path::new(&release.installer_name).file_name().ok_or("bad installer name")?;
    let path = dir.join(name);
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Starts the installer silently. The caller quits the app right after.
pub fn launch(installer: &std::path::Path) -> Result<(), String> {
    std::process::Command::new(installer)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"])
        .spawn()
        .map(|_| ())
        .map_err(|e| crate::t!("cannot start the installer: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const REPO_T: &str = "acme/outatime";

    fn v(major: u64, minor: u64, patch: u64) -> Version {
        parse_version(&format!("{major}.{minor}.{patch}")).unwrap()
    }

    fn release_json(tag: &str, extra: &str, host: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","body":"{extra}","draft":false,"prerelease":false,"assets":[
            {{"name":"Outatime-Setup-{tag}.exe","browser_download_url":"{host}/{REPO_T}/releases/download/{tag}/Outatime-Setup-{tag}.exe"}},
            {{"name":"Outatime-Setup-{tag}.exe.sig","browser_download_url":"{host}/{REPO_T}/releases/download/{tag}/Outatime-Setup-{tag}.exe.sig"}}]}}"#
        )
    }

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("v1.2.3"), Some(v(1, 2, 3)));
        assert_eq!(parse_version("0.10.0"), Some(v(0, 10, 0)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("1.2.3-nightly"), None);
        assert_eq!(parse_version("1.2.3-alpha.x"), None);
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
    }

    #[test]
    fn pre_releases_sort_before_the_stable_version() {
        let order = ["0.1.0-alpha.1", "0.1.0-alpha.2", "0.1.0-alpha.10", "0.1.0-beta.1", "0.1.0-rc.1", "0.1.0", "0.1.1-alpha.1", "0.2.0"];
        let parsed: Vec<_> = order.iter().map(|t| parse_version(t).unwrap()).collect();
        assert!(parsed.windows(2).all(|w| w[0] < w[1]), "{order:?}");
        assert!(!parse_version("0.1.0-alpha.1").unwrap().is_stable());
        assert_eq!(parse_version("v0.1.0-alpha.1"), parse_version("0.1.0-alpha.1"));
    }

    #[test]
    fn alpha_users_get_pre_releases_and_stable_users_do_not() {
        let json = format!("[{},{}]", release_json("v0.1.0-alpha.2", "", "https://github.com"), release_json("v0.1.0-alpha.3", "", "https://github.com"));
        let alpha1 = parse_version("0.1.0-alpha.1").unwrap();
        let tags = |cur| newer_releases(&json, REPO_T, cur).unwrap().into_iter().map(|r| r.tag).collect::<Vec<_>>();
        assert_eq!(tags(alpha1), ["v0.1.0-alpha.3", "v0.1.0-alpha.2"]);
        assert!(tags(v(0, 0, 9)).is_empty(), "stable users never see pre-releases");
        let stable = release_json("v0.1.0", "", "https://github.com");
        let json = format!("[{stable}]");
        assert_eq!(newer_releases(&json, REPO_T, alpha1).unwrap().len(), 1, "alpha users move on to the stable release");
    }

    #[test]
    fn lists_only_newer_signed_releases_newest_first() {
        let json = format!(
            "[{},{},{}]",
            release_json("v0.2.0", "a", "https://github.com"),
            release_json("v0.3.0", "b", "https://github.com"),
            release_json("v0.1.0", "old", "https://github.com")
        );
        let list = newer_releases(&json, REPO_T, v(0, 1, 0)).unwrap();
        let tags: Vec<_> = list.iter().map(|r| r.tag.as_str()).collect();
        assert_eq!(tags, ["v0.3.0", "v0.2.0"]);
    }

    #[test]
    fn skips_drafts_flagged_prereleases_unsigned_and_foreign_links() {
        let draft = release_json("v0.2.0", "", "https://github.com").replace("\"draft\":false", "\"draft\":true");
        let pre = release_json("v0.3.0", "", "https://github.com").replace("\"prerelease\":false", "\"prerelease\":true");
        let foreign = release_json("v0.4.0", "", "https://evil.example");
        let unsigned = r#"{"tag_name":"v0.5.0","body":"","assets":[{"name":"Outatime-Setup-v0.5.0.exe","browser_download_url":"https://github.com/acme/outatime/releases/download/v0.5.0/Outatime-Setup-v0.5.0.exe"}]}"#;
        let json = format!("[{draft},{pre},{foreign},{unsigned}]");
        assert!(newer_releases(&json, REPO_T, v(0, 1, 0)).unwrap().is_empty());
        assert!(newer_releases("not json", REPO_T, v(0, 1, 0)).is_err());
    }

    #[test]
    fn notes_lose_markup() {
        let md = "## Fixed\r\n- **Popup** now shows <b>time</b>\r\n- see [docs](https://x.y) ![img](https://x.y/a.png)\r\n\r\n\r\n\r\nDone `ok`";
        assert_eq!(simplify_markdown(md), "Fixed\n\u{2022} Popup now shows time\n\u{2022} see docs\n\nDone ok");
    }

    #[test]
    fn notes_join_newest_first_and_are_capped() {
        let r = |tag: &str, notes: &str| Release {
            version: parse_version(tag).unwrap(),
            tag: tag.into(),
            notes: notes.into(),
            installer_name: String::new(),
            installer_url: String::new(),
            sig_url: String::new(),
        };
        assert_eq!(notes_text(&[r("v0.3.0", "x"), r("v0.2.0", "")]), "v0.3.0\nx\n\nv0.2.0");
        assert!(notes_text(&[r("v0.3.0", &"a".repeat(10_000))]).chars().count() < 6100);
    }

    #[test]
    fn signature_is_checked() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let public = STANDARD.encode(key.verifying_key().to_bytes());
        let data = b"installer bytes";
        let sig = STANDARD.encode(key.sign(data).to_bytes());
        assert!(verify(data, &sig, &public));
        assert!(!verify(b"tampered", &sig, &public));
        let other = STANDARD.encode(SigningKey::from_bytes(&[8u8; 32]).verifying_key().to_bytes());
        assert!(!verify(data, &sig, &other));
        assert!(!verify(data, "garbage", &public));
        assert!(!verify(data, &sig, "garbage"));
    }

    #[test]
    fn embedded_public_key_is_well_formed() {
        let raw = STANDARD.decode(PUBLIC_KEY.trim()).unwrap();
        assert_eq!(raw.len(), 32);
    }
}