//! Finds out where a short link leads, so that the rules for that site apply.
//! Only on request, because it means asking the service that made the link.

use std::{sync::mpsc, thread, time::Duration};

use url::Url;

use crate::{config::ShortLinks, log, update::http, weburl};

/// In all, for a link that leads through several services too. After that the
/// short link opens as it is.
const PATIENCE: Duration = Duration::from_secs(2);
/// Short links can lead to other short links.
const MAX_HOPS: usize = 4;

/// Whether `url` belongs to one of the services in the settings.
fn is_short(url: &str, settings: &ShortLinks) -> bool {
    let Some(host) = weburl::host(url) else {
        return false;
    };
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let has_path = Url::parse(url).is_ok_and(|u| u.path() != "/");
    let is_web = matches!(weburl::scheme(url).as_deref(), Some("http" | "https"));
    let mut sites = settings.sites.iter();
    // The front page of a service is an ordinary page.
    is_web && has_path && sites.any(|site| site.trim().eq_ignore_ascii_case(host))
}

/// Where a short link leads. `None` if it is not one, or if that is not known in
/// time.
pub fn expand(url: &str, settings: &ShortLinks) -> Option<String> {
    if !settings.enabled || !is_short(url, settings) {
        return None;
    }
    let (sender, receiver) = mpsc::channel();
    let (url, settings) = (url.to_owned(), settings.clone());
    thread::spawn(move || {
        // Nobody listens any more if it took too long.
        let _ = sender.send(follow(&url, &settings, ask));
    });
    receiver.recv_timeout(PATIENCE).unwrap_or_else(|_| {
        log::write("a short link took too long");
        None
    })
}

fn ask(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    match http::location(&url) {
        // May be relative to the address asked.
        Ok(target) => target.and_then(|t| url.join(&t).ok()).map(String::from),
        Err(e) => {
            log::write(&format!("a short link could not be looked up: {e}"));
            None
        }
    }
}

/// Only the services in the settings are ever asked, never the site at the end.
fn follow(
    url: &str,
    settings: &ShortLinks,
    ask: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let next = |url: &String| {
        if !is_short(url, settings) {
            return None;
        }
        let target = ask(url)?;
        let is_web = matches!(weburl::scheme(&target).as_deref(), Some("http" | "https"));
        (is_web && weburl::is_safe(&target) && target != *url).then_some(target)
    };
    std::iter::successors(Some(url.to_owned()), next)
        .skip(1)
        .take(MAX_HOPS)
        .last()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn settings(sites: &[&str]) -> ShortLinks {
        ShortLinks {
            enabled: true,
            sites: sites.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn asks_only_known_services_until_the_link_is_no_longer_short() {
        let asked = RefCell::new(Vec::new());
        let run = |url: &str| {
            asked.borrow_mut().clear();
            follow(url, &settings(&["a.sh", "b.sh"]), |url| {
                asked.borrow_mut().push(url.to_owned());
                let target = match url {
                    "https://a.sh/1" => "https://b.sh/2",
                    "https://b.sh/2" => "https://long.test/page",
                    "https://a.sh/file" => "file:///C:/Windows",
                    "https://a.sh/loop" => "https://a.sh/loop",
                    "https://a.sh/app" => "steam://run/1",
                    _ => return None,
                };
                Some(target.to_owned())
            })
        };
        assert_eq!(
            run("https://a.sh/1").as_deref(),
            Some("https://long.test/page")
        );
        assert_eq!(*asked.borrow(), ["https://a.sh/1", "https://b.sh/2"]);
        for same in ["file", "loop", "app", "gone"] {
            assert_eq!(run(&format!("https://a.sh/{same}")), None, "{same}");
        }
        for other in [
            "https://a.sh/",
            "https://x.a.sh/1",
            "https://long.test/a.sh",
            "ftp://a.sh/1",
        ] {
            assert_eq!(run(other), None);
            assert!(asked.borrow().is_empty(), "{other}");
        }
    }

    #[test]
    fn does_nothing_unless_it_is_turned_on() {
        let off = ShortLinks {
            enabled: false,
            ..settings(&["127.0.0.1"])
        };
        assert_eq!(expand("http://127.0.0.1:1/x", &off), None);
        assert!(!ShortLinks::default().enabled);
        assert!(is_short("https://www.bit.ly/x", &ShortLinks::default()));
    }

    #[test]
    fn reads_the_answer_of_a_service_without_going_there() {
        let base = http::tests::serve_redirect("/abc", "https://long.test/a?b=1");
        let short = settings(&["127.0.0.1"]);
        let found = expand(base.join("abc").unwrap().as_str(), &short);
        assert_eq!(found.as_deref(), Some("https://long.test/a?b=1"));
        assert_eq!(expand(base.join("other").unwrap().as_str(), &short), None);
    }
}
