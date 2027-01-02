//! Microsoft Defender wraps links in Outlook and Teams, so that they are checked
//! when they are clicked. The address behind stands in one of their parameters.

use url::Url;

use crate::weburl;

/// Outlook, by region, such as `eur01.safelinks.protection.outlook.com`.
const MAIL_HOSTS: [&str; 3] = [
    ".safelinks.protection.outlook.com",
    ".safelinks.protection.office365.us",
    ".safelinks.protection.partner.outlook.cn",
];
const TEAMS_HOST: &str = "statics.teams.cdn.office.net";
const TEAMS_PATH: &str = "/evergreen-assets/safelinks/";

/// The address that a Safe Link leads to. Only for choosing where it opens: what
/// opens is still the Safe Link, or the check would be skipped.
pub fn behind(url: &str) -> Option<String> {
    let host = weburl::host(url)?;
    let parsed = Url::parse(url).ok()?;
    let is_wrapped = MAIL_HOSTS.iter().any(|end| host.ends_with(end))
        || host == TEAMS_HOST && parsed.path().starts_with(TEAMS_PATH);
    if !is_wrapped {
        return None;
    }
    let (_, real) = parsed.query_pairs().find(|(key, _)| key == "url")?;
    let is_web = matches!(weburl::scheme(&real).as_deref(), Some("http" | "https"));
    (is_web && weburl::is_safe(&real) && weburl::host(&real).is_some()).then(|| real.into_owned())
}

/// The host that a link is about, as people know it.
pub fn site(url: &str) -> Option<String> {
    behind(url)
        .and_then(|real| weburl::host(&real))
        .or_else(|| weburl::host(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = "https://github.com/a?b=1&c=2";
    const QUERY: &str = "url=https%3A%2F%2Fgithub.com%2Fa%3Fb%3D1%26c%3D2&data=05%7C&reserved=0";

    #[test]
    fn finds_the_address_behind_links_of_outlook_and_teams() {
        for start in [
            "https://eur01.safelinks.protection.outlook.com/?",
            "https://NAM02.safelinks.protection.outlook.com/ap/t-59584e83/?",
            "https://usg01.safelinks.protection.office365.us/?",
            "https://statics.teams.cdn.office.net/evergreen-assets/safelinks/2/atp-safelinks.html?",
        ] {
            let url = format!("{start}{QUERY}");
            assert_eq!(behind(&url).as_deref(), Some(REAL), "{url}");
            assert_eq!(site(&url).as_deref(), Some("github.com"));
        }
    }

    #[test]
    fn leaves_every_other_link_alone() {
        for url in [
            format!("https://safelinks.protection.outlook.com.evil.test/?{QUERY}"),
            format!("https://evilsafelinks.protection.outlook.com/?{QUERY}"),
            format!("https://statics.teams.cdn.office.net/other/?{QUERY}"),
            "https://eur01.safelinks.protection.outlook.com/?data=1".into(),
            "https://eur01.safelinks.protection.outlook.com/?url=javascript:alert(1)".into(),
            "https://eur01.safelinks.protection.outlook.com/?url=file:///c:/x".into(),
            "about:blank".into(),
        ] {
            assert_eq!(behind(&url), None, "{url}");
        }
        assert_eq!(site("https://a.test/x").as_deref(), Some("a.test"));
        assert_eq!(site("about:blank"), None);
    }
}
