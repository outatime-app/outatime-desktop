//! OAuth for installed apps: loopback redirect + PKCE. Provider-independent: each provider passes
//! its endpoints in an `OAuthConfig`. Refresh tokens are kept by `secrets`; access tokens only
//! in memory.

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngExt;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::providers::provider::ApiError;

const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

/// Endpoints and client of one OAuth provider.
pub struct OAuthConfig {
    /// Shown in error messages ("Google returned: ...").
    pub name: &'static str,
    pub auth_url: &'static str,
    pub token_url: &'static str,
    pub scopes: &'static str,
    pub client_id: &'static str,
    /// Desktop clients of some providers (Google) have one; public clients (Microsoft) do not.
    pub client_secret: Option<&'static str>,
    /// Extra query parameters of the authorization URL (e.g. `access_type=offline`).
    pub extra_auth_params: &'static [(&'static str, &'static str)],
}

#[derive(Debug, Clone)]
pub struct Tokens {
    pub access_token: String,
    /// On refresh only providers that replace it (Microsoft) send one.
    pub refresh_token: Option<String>,
    pub expires_in: u64,
    /// Space-separated scopes the user granted; empty when the response does not say.
    pub scope: String,
}

// ---- PKCE ----

fn random_string(len: usize) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let mut rng = rand::rng();
    (0..len).map(|_| CHARS[rng.random_range(0..CHARS.len())] as char).collect()
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn auth_url(cfg: &OAuthConfig, redirect: &str, state: &str, challenge: &str, login_hint: Option<&str>) -> String {
    let mut u = url::Url::parse(cfg.auth_url).unwrap();
    {
        let mut q = u.query_pairs_mut();
        q.append_pair("client_id", cfg.client_id)
            .append_pair("redirect_uri", redirect)
            .append_pair("response_type", "code")
            .append_pair("scope", cfg.scopes)
            .append_pair("state", state)
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256");
        for (k, v) in cfg.extra_auth_params {
            q.append_pair(k, v);
        }
        if let Some(h) = login_hint {
            q.append_pair("login_hint", h);
        }
    }
    u.into()
}

/// Query parameters of the first line of an HTTP request ("GET /?code=..&state=.. HTTP/1.1").
fn parse_callback(request: &str) -> Vec<(String, String)> {
    let target = request.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or_default();
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or_default();
    url::form_urlencoded::parse(query.as_bytes()).map(|(k, v)| (k.into_owned(), v.into_owned())).collect()
}

/// The page the browser lands on after sign-in: logo and Paper colors like the app, light or dark
/// with the system. Placeholders in braces are filled in by `page`.
const PAGE: &str = include_str!("auth_page.html");
const PAGE_ICON: &[u8] = include_bytes!("../../assets/icon/icon-128.png");

fn page(ok: bool) -> String {
    let (kind, mark, title) = if ok { ("ok", "&#10003;", crate::t!("Signed in to OUTATIME")) } else { ("fail", "!", crate::t!("Sign-in failed")) };
    PAGE.replace("{LANG}", crate::i18n::current())
        .replace("{KIND}", kind)
        .replace("{MARK}", mark)
        .replace("{ICON}", &base64::engine::general_purpose::STANDARD.encode(PAGE_ICON))
        .replace("{TITLE}", &html_escape(&title))
        .replace("{TIP}", &html_escape(&crate::t!("You can close this tab.")))
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

async fn respond(stream: &mut tokio::net::TcpStream, ok: bool) {
    let body = page(ok);
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Run the browser sign-in. Returns the tokens (with refresh token).
/// Dropping the future cancels the wait and frees the loopback port.
pub async fn login(http: &reqwest::Client, cfg: &OAuthConfig, login_hint: Option<&str>) -> Result<Tokens, String> {
    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| crate::t!("cannot listen locally: {}", e))?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
    let (verifier, state) = (random_string(64), random_string(24));
    open::that(auth_url(cfg, &redirect, &state, &challenge(&verifier), login_hint)).map_err(|e| crate::t!("cannot open the browser: {}", e))?;

    let code = tokio::time::timeout(LOGIN_TIMEOUT, async {
        loop {
            let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 8192];
            let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await {
                Ok(Ok(n)) => n,
                _ => continue,
            };
            let params = parse_callback(&String::from_utf8_lossy(&buf[..n]));
            let get = |k: &str| params.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
            // Ignore stray requests (favicon, scanners) and anything with the wrong state.
            if get("state").as_deref() != Some(state.as_str()) {
                let _ = stream.shutdown().await;
                continue;
            }
            if let Some(err) = get("error") {
                respond(&mut stream, false).await;
                return Err(if err == "access_denied" { crate::t!("Access was denied") } else { crate::t!("{} returned: {}", cfg.name, err) });
            }
            if let Some(code) = get("code") {
                respond(&mut stream, true).await;
                return Ok(code);
            }
            let _ = stream.shutdown().await;
        }
    })
    .await
    .map_err(|_| crate::t!("Sign-in timed out"))??;

    let mut form = vec![
        ("code", code.as_str()),
        ("client_id", cfg.client_id),
        ("redirect_uri", redirect.as_str()),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier.as_str()),
    ];
    if let Some(secret) = cfg.client_secret {
        form.push(("client_secret", secret));
    }
    let resp = http
        .post(cfg.token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| crate::t!("network error: {}", e.without_url()))?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.map_err(|e| crate::t!("bad response: {}", e))?;
    if !status.is_success() {
        return Err(crate::t!("token exchange failed: {}", body["error_description"].as_str().or(body["error"].as_str()).map_or_else(|| crate::t!("unknown error"), str::to_string)));
    }
    Ok(Tokens {
        access_token: body["access_token"].as_str().ok_or("no access token in response")?.to_string(),
        refresh_token: body["refresh_token"].as_str().map(str::to_owned),
        expires_in: body["expires_in"].as_u64().unwrap_or(3600),
        scope: body["scope"].as_str().unwrap_or_default().to_string(),
    })
}

/// Exchange a refresh token for a new access token.
/// `invalid_grant` (revoked or expired) maps to `ReauthRequired`.
pub async fn refresh(http: &reqwest::Client, cfg: &OAuthConfig, refresh_token: &str) -> Result<Tokens, ApiError> {
    let mut form = vec![("client_id", cfg.client_id), ("refresh_token", refresh_token), ("grant_type", "refresh_token")];
    if let Some(secret) = cfg.client_secret {
        form.push(("client_secret", secret));
    }
    let resp = http
        .post(cfg.token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| ApiError::Network(e.without_url().to_string()))?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.map_err(|e| ApiError::Other(crate::t!("bad response: {}", e)))?;
    if status.is_success() {
        return Ok(Tokens {
            access_token: body["access_token"].as_str().ok_or_else(|| ApiError::Other(crate::t!("no access token")))?.to_string(),
            refresh_token: body["refresh_token"].as_str().map(str::to_owned),
            expires_in: body["expires_in"].as_u64().unwrap_or(3600),
            scope: body["scope"].as_str().unwrap_or_default().to_string(),
        });
    }
    match body["error"].as_str() {
        Some("invalid_grant" | "interaction_required" | "consent_required") => Err(ApiError::ReauthRequired),
        _ if status.is_server_error() => Err(ApiError::Http(status.as_u16(), body["error"].as_str().unwrap_or_default().into())),
        e => Err(ApiError::Other(crate::t!("token refresh failed: {}", e.map_or_else(|| crate::t!("unknown error"), str::to_string)))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc7636_example() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn random_strings_are_url_safe_and_distinct() {
        let (a, b) = (random_string(64), random_string(64));
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c)));
    }

    #[test]
    fn callback_parsing() {
        let p = parse_callback("GET /?state=abc&code=4%2F0AX%2Bz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(p.contains(&("state".into(), "abc".into())));
        assert!(p.contains(&("code".into(), "4/0AX+z".into())));
        assert!(parse_callback("GET /favicon.ico HTTP/1.1\r\n").is_empty());
    }

    const TEST_CFG: OAuthConfig = OAuthConfig {
        name: "Test",
        auth_url: "https://auth.example/authorize",
        token_url: "https://auth.example/token",
        scopes: "openid email https://example/calendar.readonly",
        client_id: "cid",
        client_secret: None,
        extra_auth_params: &[("access_type", "offline"), ("prompt", "consent")],
    };

    #[test]
    fn auth_url_has_required_params() {
        let u = url::Url::parse(&auth_url(&TEST_CFG, "http://127.0.0.1:5555", "st", "ch", Some("me@x.com"))).unwrap();
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["access_type"], "offline");
        assert_eq!(q["redirect_uri"], "http://127.0.0.1:5555");
        assert_eq!(q["prompt"], "consent");
        assert_eq!(q["client_id"], "cid");
        assert_eq!(q["login_hint"], "me@x.com");
        assert!(q["scope"].contains("calendar.readonly"));
    }

    #[test]
    fn sign_in_page_is_filled_in_for_both_outcomes() {
        for ok in [true, false] {
            let html = page(ok);
            for placeholder in ["{LANG}", "{KIND}", "{MARK}", "{ICON}", "{TITLE}", "{TIP}"] {
                assert!(!html.contains(placeholder), "{placeholder} left in the page");
            }
            assert!(html.contains(if ok { "class=\"card ok\"" } else { "class=\"card fail\"" }));
        }
    }
}
