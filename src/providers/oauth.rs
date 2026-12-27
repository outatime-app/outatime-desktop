//! OAuth for installed apps: loopback redirect + PKCE. Provider-independent: each provider passes
//! its endpoints in an `OAuthConfig`. Refresh tokens are kept by `secrets`; access tokens only
//! in memory.

use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngExt;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::providers::provider::{ApiError, Connected, Credential};
use crate::providers::{http, secrets};
use crate::model::ProviderKind;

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

impl Tokens {
    /// A token response; None without an access token.
    fn parse(body: &Value) -> Option<Tokens> {
        Some(Tokens {
            access_token: body["access_token"].as_str()?.to_string(),
            refresh_token: body["refresh_token"].as_str().map(str::to_owned),
            expires_in: body["expires_in"].as_u64().unwrap_or(3600),
            scope: http::text(&body["scope"]),
        })
    }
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

/// The pages of the sign-in in the browser, drawn like the alert and light or dark with the system.
/// Placeholders in braces are filled in by `page`. They ask nothing of the network.
const PAGE: &str = include_str!("auth_page.html");
const PAGE_ICON: &[u8] = include_bytes!("../../assets/svg/mark-on-blue.svg");
const PAGE_FONTS: [(&str, &[u8]); 3] = [
    ("{FONT_CLOCK}", include_bytes!("../../assets/fonts/BarlowCondensed-Bold.ttf")),
    ("{FONT_TEXT}", include_bytes!("../../assets/fonts/Barlow-Regular.ttf")),
    ("{FONT_BOLD}", include_bytes!("../../assets/fonts/Barlow-SemiBold.ttf")),
];

enum Page<'a> {
    /// Opens the provider's page in a tab of its own: a browser lets a page close its tab only if
    /// another page opened it.
    Start { provider: &'a str, url: &'a str },
    Done,
    Failed,
}

fn page(which: &Page) -> String {
    let close = crate::t!("You can close this tab.");
    let (kind, mark, title, sub, tip) = match which {
        Page::Start { .. } => ("start", "M6 6 12 12 6 18M13 6 19 12 13 18", crate::t!("Connect your calendar"), crate::t!("The sign-in opens in a new tab"), crate::t!("Continue in the new tab.")),
        Page::Done => ("ok", "M5 12.5 10 17.5 19.5 7", crate::t!("Signed in"), crate::t!("Go back to OUTATIME to pick your calendars"), close),
        Page::Failed => ("fail", "M12 6V13M12 17.5V17.6", crate::t!("Sign-in failed"), crate::t!("Go back to OUTATIME and try again"), close),
    };
    let (go, href, counting) = match which {
        Page::Start { provider, url } => (crate::t!("Continue with {}", provider), *url, crate::t!("OUTATIME only reads your calendars.")),
        _ => (crate::t!("Close now"), "#", crate::t!("This tab closes by itself.")),
    };
    let now = crate::ui::live::fmt_time(jiff::Timestamp::now().as_second());
    let (clock, suffix) = crate::ui::live::split_time(&now);
    let base64 = &base64::engine::general_purpose::STANDARD;
    let mut html = PAGE.replace("{KIND}", kind).replace("{MARK}", mark).replace("{LANG}", crate::i18n::current());
    for (name, text) in [
        ("{CLOCK}", clock),
        ("{SUFFIX}", suffix),
        ("{TITLE}", &title),
        ("{SUB}", &sub),
        ("{SECS}", &crate::i18n::tr("{} s")),
        ("{UNIT}", &crate::t!("to closing")),
        ("{HREF}", href),
        ("{GO}", &go),
        ("{STAY}", &crate::t!("Keep it open")),
        ("{COUNTING}", &counting),
        ("{TIP}", &tip),
    ] {
        html = html.replace(name, &html_escape(text));
    }
    html = html.replace("{ICON}", &base64.encode(PAGE_ICON));
    for (name, font) in PAGE_FONTS {
        html = html.replace(name, &base64.encode(font));
    }
    html
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

async fn respond(stream: &mut tokio::net::TcpStream, which: &Page<'_>) {
    let body = page(which);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Serves the start page to whoever has its `key`, then waits for the provider to send the browser back
/// with the code.
async fn wait_for_code(listener: &TcpListener, provider: &str, url: &str, key: &str, state: &str) -> Result<String, String> {
    loop {
        let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 8192];
        let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await {
            Ok(Ok(n)) => n,
            _ => continue,
        };
        let params = parse_callback(&String::from_utf8_lossy(&buf[..n]));
        let get = |k: &str| params.iter().find(|(name, _)| name == k).map(|(_, v)| v.clone());
        if get("start").as_deref() == Some(key) {
            respond(&mut stream, &Page::Start { provider, url }).await;
            continue;
        }
        // Ignore stray requests (favicon, scanners) and anything with the wrong state.
        if get("state").as_deref() != Some(state) {
            let _ = stream.shutdown().await;
            continue;
        }
        if let Some(err) = get("error") {
            respond(&mut stream, &Page::Failed).await;
            return Err(if err == "access_denied" { crate::t!("Access was denied") } else { crate::t!("{} returned: {}", provider, err) });
        }
        if let Some(code) = get("code") {
            respond(&mut stream, &Page::Done).await;
            return Ok(code);
        }
        let _ = stream.shutdown().await;
    }
}

/// Run the browser sign-in. Returns the tokens (with refresh token).
/// Dropping the future cancels the wait and frees the loopback port.
pub async fn login(http: &reqwest::Client, cfg: &OAuthConfig, login_hint: Option<&str>) -> Result<Tokens, String> {
    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| crate::t!("cannot listen locally: {}", e))?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
    let (verifier, state, key) = (random_string(64), random_string(24), random_string(24));
    let url = auth_url(cfg, &redirect, &state, &challenge(&verifier), login_hint);
    open::that(format!("{redirect}/?start={key}")).map_err(|e| crate::t!("cannot open the browser: {}", e))?;

    let code = tokio::time::timeout(LOGIN_TIMEOUT, wait_for_code(&listener, cfg.name, &url, &key, &state)).await.map_err(|_| crate::t!("Sign-in timed out"))??;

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
    let body: Value = resp.json().await.map_err(|e| crate::t!("bad response: {}", e))?;
    if !status.is_success() {
        return Err(crate::t!("token exchange failed: {}", body["error_description"].as_str().or(body["error"].as_str()).map_or_else(|| crate::t!("unknown error"), str::to_string)));
    }
    Tokens::parse(&body).ok_or_else(|| "no access token in response".into())
}

/// The last steps of a sign-in, the same for every provider: a reconnect must end on the account it
/// started from (`expect`), and the refresh token is stored. `no_refresh` says what to do without one.
pub fn finish_sign_in(kind: ProviderKind, identity: String, expect: Option<&str>, tokens: Tokens, no_refresh: String) -> Result<Connected, String> {
    if let Some(expected) = expect.filter(|e| *e != identity) {
        return Err(crate::t!("You signed in as {}, but this account is {}.", identity, expected));
    }
    let refresh = tokens.refresh_token.ok_or(no_refresh)?;
    secrets::save(kind, &identity, &refresh).map_err(|e| crate::t!("Cannot store the sign-in securely: {}", e))?;
    Ok(Connected { identity, label: None, credential: Credential::bearer(tokens.access_token, tokens.expires_in) })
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
    let body: Value = resp.json().await.map_err(|e| ApiError::Other(crate::t!("bad response: {}", e)))?;
    if status.is_success() {
        return Tokens::parse(&body).ok_or_else(|| ApiError::Other(crate::t!("no access token")));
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
    fn sign_in_pages_are_filled_in() {
        let placeholder = regex::Regex::new(r"\{[A-Z_]+\}").unwrap();
        let start = Page::Start { provider: "Google", url: "https://auth.example/?a=1&b=\"2" };
        for (which, kind) in [(start, "start"), (Page::Done, "ok"), (Page::Failed, "fail")] {
            let html = page(&which);
            assert!(placeholder.find(&html).is_none(), "{:?} left in the page", placeholder.find(&html));
            assert!(html.contains(&format!("class=\"{kind}\"")));
            assert_eq!(html.contains("href=\"https://auth.example/?a=1&amp;b=&quot;2\""), kind == "start");
        }
    }

    async fn get(port: u16, query: &str) -> String {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(format!("GET /?{query} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_bytes()).await.unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    }

    #[test]
    fn the_start_page_needs_its_key_and_the_code_its_state() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let browser = async {
                assert_eq!(get(port, "start=wrong").await, "");
                assert!(get(port, "start=key").await.contains("https://auth.example/x"));
                assert_eq!(get(port, "state=wrong&code=no").await, "");
                assert!(get(port, "state=st&code=abc").await.contains("class=\"ok\""));
            };
            let (code, ()) = tokio::join!(wait_for_code(&listener, "Test", "https://auth.example/x", "key", "st"), browser);
            assert_eq!(code.unwrap(), "abc");
        });
    }

    /// The whole way through the browser with a pretend provider: run it with
    /// `cargo test sign_in_pages_in_a_browser -- --ignored --nocapture` and open the address it prints.
    #[test]
    #[ignore = "waits for a person with a browser"]
    fn sign_in_pages_in_a_browser() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:8144").await.unwrap();
            let provider = TcpListener::bind("127.0.0.1:8145").await.unwrap();
            println!("http://127.0.0.1:8144/?start=key");
            let pretend = async {
                loop {
                    let (mut s, _) = provider.accept().await.unwrap();
                    let mut buf = [0u8; 4096];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    let body = if buf[..n].starts_with(b"GET /allow") {
                        "<a href='http://127.0.0.1:8144/?state=st&code=abc'>Allow</a> <a href='http://127.0.0.1:8144/?state=st&error=access_denied'>Refuse</a>"
                    } else {
                        "<a href='/allow'>Pretend account</a>"
                    };
                    let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
                }
            };
            let app = async {
                loop {
                    println!("{:?}", wait_for_code(&listener, "Google", "http://127.0.0.1:8145/", "key", "st").await);
                }
            };
            tokio::join!(app, pretend);
        });
    }
}
