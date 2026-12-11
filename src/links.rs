//! Meeting link extraction (Meet, Zoom, Teams, Webex).

use std::sync::OnceLock;

use regex::Regex;

use crate::model::MeetingLink;

/// A video entry point as given by the calendar API.
pub struct EntryPoint {
    pub uri: String,
    pub code: Option<String>,
}

fn url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"https?://[^\s<>"'\)\]]+"#).unwrap())
}

/// Known service for a URL, by host. None if it is not a meeting service.
pub fn kind_of(url: &str) -> Option<&'static str> {
    let rest = url.split("://").nth(1)?;
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let host = host.split('@').next_back()?;
    let is = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    if host == "meet.google.com" {
        Some("Meet")
    } else if is("zoom.us") || is("zoom.com") || is("zoomgov.com") {
        Some("Zoom")
    } else if host == "teams.microsoft.com" || host == "teams.live.com" || host == "teams.microsoft.us" {
        Some("Teams")
    } else if is("webex.com") {
        Some("Webex")
    } else {
        None
    }
}

/// Text of the popup's join button for a link kind (see `kind_of`).
pub fn button_label(kind: &str) -> String {
    match kind {
        "Meet" => crate::t!("Join Google Meet"),
        "Link" => crate::t!("Open link"),
        k => crate::t!("Join {}", k),
    }
}

/// True for plain web links. Calendar data is untrusted: other schemes (file:, ms-msdt:, custom
/// protocol handlers) would be run by the shell when opened.
pub fn is_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Opens a web link in the default browser. Anything else is refused.
pub fn open(url: &str) {
    if !is_web_url(url) {
        if !url.is_empty() {
            tracing::warn!("refusing to open a non-web link");
        }
        return;
    }
    if let Err(e) = open::that(url) {
        tracing::warn!("cannot open link: {e}");
    }
}

fn clean(url: &str) -> String {
    url.trim_end_matches(['.', ',', ';', ':', '!']).replace("&amp;", "&")
}

/// API entry points first, then the hangout link, then URLs found in location and description.
/// Duplicates (same URL) are dropped; order is preserved.
pub fn extract(entry_points: &[EntryPoint], hangout: &str, location: &str, description: &str) -> Vec<MeetingLink> {
    let mut out: Vec<MeetingLink> = Vec::new();
    let mut push = |url: String, code: Option<String>, known_only: bool| {
        if !is_web_url(&url) || out.iter().any(|l| l.url == url) {
            return;
        }
        match kind_of(&url) {
            Some(kind) => out.push(MeetingLink { kind: kind.into(), url, code }),
            None if !known_only => out.push(MeetingLink { kind: "Link".into(), url, code }),
            None => {}
        }
    };
    for ep in entry_points {
        push(clean(&ep.uri), ep.code.clone(), false);
    }
    push(clean(hangout), None, false);
    for text in [location, description] {
        for m in url_re().find_iter(text) {
            push(clean(m.as_str()), None, true);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(kind_of("https://meet.google.com/abc-defg-hij"), Some("Meet"));
        assert_eq!(kind_of("https://us02web.zoom.us/j/123?pwd=x"), Some("Zoom"));
        assert_eq!(kind_of("https://teams.microsoft.com/l/meetup-join/x"), Some("Teams"));
        assert_eq!(kind_of("https://acme.webex.com/meet/bob"), Some("Webex"));
        assert_eq!(kind_of("https://example.com/zoom.us"), None);
        assert_eq!(kind_of("https://notzoom.us/j/1"), None);
    }

    #[test]
    fn entry_point_and_hangout_dedupe() {
        let ep = [EntryPoint { uri: "https://meet.google.com/abc-defg-hij".into(), code: Some("123".into()) }];
        let l = extract(&ep, "https://meet.google.com/abc-defg-hij", "", "");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].kind, "Meet");
        assert_eq!(l[0].code.as_deref(), Some("123"));
    }

    #[test]
    fn zoom_in_html_description() {
        let d = r#"<p>Join: <a href="https://acme.zoom.us/j/99?pwd=a&amp;b=c">link</a>.</p> docs https://example.com/x"#;
        let l = extract(&[], "", "", d);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].kind, "Zoom");
        assert_eq!(l[0].url, "https://acme.zoom.us/j/99?pwd=a&b=c");
    }

    #[test]
    fn teams_in_location_before_description() {
        let l = extract(&[], "", "https://teams.microsoft.com/l/meetup-join/abc,", "see https://acme.webex.com/meet/x");
        assert_eq!(l.iter().map(|x| x.kind.as_str()).collect::<Vec<_>>(), ["Teams", "Webex"]);
    }

    #[test]
    fn only_web_links_are_kept_and_opened() {
        let ep = [
            EntryPoint { uri: "file:///C:/Windows/System32/calc.exe".into(), code: None },
            EntryPoint { uri: "ms-msdt:/id PCWDiagnostic".into(), code: None },
            EntryPoint { uri: "tel:+391234567".into(), code: None },
            EntryPoint { uri: "HTTPS://meet.google.com/abc-defg-hij".into(), code: None },
        ];
        let l = extract(&ep, "javascript:alert(1)", "", "");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].kind, "Meet");
        assert!(!is_web_url("file:///etc/passwd") && !is_web_url("") && is_web_url("http://a.b"));
    }

    #[test]
    fn none_found() {
        assert!(extract(&[], "", "Room 4", "Agenda: https://example.com/doc").is_empty());
    }
}
