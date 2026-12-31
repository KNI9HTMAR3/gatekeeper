//! URL validation, host extraction and tracking-parameter removal.

use url::Url;

/// Schemes that may be handed to a browser. Same list as the Python app.
pub const ALLOWED_SCHEMES: [&str; 7] = ["http", "https", "ftp", "file", "about", "chrome", "edge"];
/// Close to the longest command line Windows accepts.
pub const MAX_URL_LEN: usize = 30_000;

/// Scheme of `text` in lower case, if it has a syntactically valid one.
pub fn scheme(text: &str) -> Option<String> {
    let (scheme, _) = text.split_once(':')?;
    let mut chars = scheme.chars();
    let valid = chars.next()?.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then(|| scheme.to_ascii_lowercase())
}

pub fn is_safe(url: &str) -> bool {
    url.len() <= MAX_URL_LEN
        && !url.chars().any(char::is_control)
        && scheme(url).is_some_and(|s| match s.as_str() {
            "file" => is_local_file(url),
            s => ALLOWED_SCHEMES.contains(&s),
        })
}

/// The first web link in `text`, for example in what was just copied.
pub fn find_link(text: &str) -> Option<String> {
    let is_link = |word: &&str| {
        matches!(scheme(word).as_deref(), Some("http" | "https"))
            && is_safe(word)
            && host(word).is_some()
    };
    // On its own, everything belongs to it.
    let whole = Some(text.trim()).filter(|t| !t.contains(char::is_whitespace));
    let words = text.split_whitespace().map(without_punctuation);
    whole
        .into_iter()
        .chain(words)
        .find(is_link)
        .map(str::to_owned)
}

/// A word without what often surrounds a link but is seldom part of it. A closing
/// bracket stays if it was opened in the link, as in `/wiki/Rust_(film)`.
fn without_punctuation(word: &str) -> &str {
    const AROUND: &[char] = &['<', '>', '(', '[', '"', '\'', ',', ';', '.'];
    let mut word = word.trim_start_matches(AROUND);
    loop {
        let shorter = word.trim_end_matches(AROUND);
        let is_unopened = |open: char, close: char| {
            shorter.ends_with(close)
                && shorter.matches(close).count() > shorter.matches(open).count()
        };
        if is_unopened('(', ')') || is_unopened('[', ']') {
            word = &shorter[..shorter.len() - 1];
        } else {
            return shorter;
        }
    }
}

/// Only `file:///C:/...`. A network path would make Windows send the user's
/// credentials to whatever server the link names.
fn is_local_file(url: &str) -> bool {
    let path = &url.as_bytes()["file:".len()..];
    matches!(path, [b'/', b'/', b'/', drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

/// Lower-case host without a trailing dot, as a browser would resolve it.
pub fn host(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = parsed.host_str()?.trim_end_matches('.').to_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Pages that forward to the link in one of their parameters. Those whose main
/// purpose is to warn, such as Safe Links or Steam's link filter, are left out.
const REDIRECTS: [(&str, &str, &str); 6] = [
    ("google.com", "/url", "q"),
    ("google.com", "/url", "url"),
    ("l.facebook.com", "/l.php", "u"),
    ("l.instagram.com", "/", "u"),
    ("youtube.com", "/redirect", "q"),
    ("out.reddit.com", "/", "url"),
];
const MAX_REDIRECTS: usize = 3;

/// The link behind known forwarding pages, or `url` itself.
pub fn skip_redirects(url: &str) -> String {
    let next = |url: &String| redirect_target(url);
    std::iter::successors(Some(url.to_owned()), next)
        .take(MAX_REDIRECTS + 1)
        .last()
        .unwrap_or_default()
}

fn redirect_target(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = host(url)?;
    let host = host.strip_prefix("www.").unwrap_or(&host);
    REDIRECTS
        .iter()
        .filter(|(site, path, _)| *site == host && parsed.path().starts_with(path))
        .find_map(|(_, _, name)| {
            let (_, target) = parsed.query_pairs().find(|(key, _)| key == name)?;
            let is_web = matches!(scheme(&target)?.as_str(), "http" | "https");
            (is_web && is_safe(&target)).then(|| target.into_owned())
        })
}

/// Remove matching query parameters. The rest of the URL is kept byte for byte:
/// re-encoding could break signed links.
pub fn strip_params(url: &str, patterns: &[String]) -> String {
    let (main, fragment) = match url.split_once('#') {
        Some((m, f)) => (m, Some(f)),
        None => (url, None),
    };
    let Some((base, query)) = main.split_once('?') else {
        return url.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair.split('=').next().unwrap_or_default();
            !patterns.iter().any(|p| param_matches(p, name))
        })
        .collect();
    let mut out = base.to_owned();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    out
}

fn param_matches(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.trim().to_lowercase(), name.to_lowercase());
    match pattern.strip_suffix('*') {
        // A lone `*` would silently drop every parameter.
        Some("") => false,
        Some(prefix) => name.starts_with(prefix),
        None => !pattern.is_empty() && name == pattern,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_link_in_copied_text() {
        for (text, expected) in [
            (" https://a.test/x_(y)\r\n", Some("https://a.test/x_(y)")),
            ("see <https://a.test/x>, or", Some("https://a.test/x")),
            ("<https://a.test>", Some("https://a.test")),
            ("a http://b.test. https://c.test", Some("http://b.test")),
            (
                "see https://a.test/Foo_(bar), ok",
                Some("https://a.test/Foo_(bar)"),
            ),
            ("(at [https://a.test/y]).", Some("https://a.test/y")),
            ("hunter2", None),
            ("javascript:alert(1)", None),
            ("file:///C:/x", None),
            ("https://", None),
            ("", None),
        ] {
            assert_eq!(find_link(text).as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn only_allow_listed_schemes_are_safe() {
        for ok in ["http://a", "HTTPS://a", "file:///c:/x", "about:blank"] {
            assert!(is_safe(ok), "{ok}");
        }
        for bad in [
            "file://server/share/x.html",
            "file:////server/share/x.html",
            r"file:\\server\share",
            "file:///x",
            "javascript:alert(1)",
            "data:text/html,x",
            "ms-msdt:/id",
            "-url",
            "--flag=https://a",
            "a.com",
            "",
            "https://a\n--flag",
        ] {
            assert!(!is_safe(bad), "{bad}");
        }
        assert!(!is_safe(&format!("https://{}", "a".repeat(MAX_URL_LEN))));
    }

    #[test]
    fn host_is_what_the_browser_would_visit() {
        assert_eq!(
            host("https://Mail.Google.com:8443/x").unwrap(),
            "mail.google.com"
        );
        assert_eq!(host("https://google.com@evil.net/").unwrap(), "evil.net");
        assert_eq!(host("https://google.com./").unwrap(), "google.com");
        assert_eq!(host("https:\\\\evil.net\\google.com").unwrap(), "evil.net");
        assert!(host("about:blank").is_none());
    }

    #[test]
    fn strips_only_matching_params() {
        let p = ["utm_*".to_owned(), "fbclid".to_owned()];
        let s = |u| strip_params(u, &p);
        assert_eq!(
            s("https://a/?utm_source=x&id=1&UTM_medium=y"),
            "https://a/?id=1"
        );
        assert_eq!(s("https://a/?fbclid=1#frag"), "https://a/#frag");
        assert_eq!(
            s("https://a/?q=a%20b+c&&sig=%2F"),
            "https://a/?q=a%20b+c&&sig=%2F"
        );
        assert_eq!(s("https://a/#?utm_source=x"), "https://a/#?utm_source=x");
        assert_eq!(
            strip_params("https://a/?x=1", &["*".into()]),
            "https://a/?x=1"
        );
    }

    #[test]
    fn known_forwarding_pages_are_skipped() {
        for (url, expected) in [
            (
                "https://www.google.com/url?sa=t&url=https%3A%2F%2Fa.com%2F%3Fx%3D1&ved=2",
                "https://a.com/?x=1",
            ),
            ("https://l.facebook.com/l.php?u=https%3A%2F%2Fa.com&h=x", "https://a.com"),
            (
                "https://l.facebook.com/l.php?u=https%3A%2F%2Fwww.google.com%2Furl%3Fq%3Dhttp%3A%2F%2Fb.com",
                "http://b.com",
            ),
        ] {
            assert_eq!(skip_redirects(url), expected);
        }
        for same in [
            "https://google.com.evil.test/url?q=https://a.com",
            "https://www.google.com/url?q=javascript:alert(1)",
            "https://www.google.com/url?q=file:///c:/x",
            "https://www.google.com/search?q=https://a.com",
            "https://steamcommunity.com/linkfilter/?u=https%3A%2F%2Fa.com",
            "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fa.com",
            "about:blank",
        ] {
            assert_eq!(skip_redirects(same), same);
        }
    }
}
