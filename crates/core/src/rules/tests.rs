use super::*;

fn rule(kind: RuleKind, pattern: &str, browser: &str) -> Rule {
    Rule {
        kind,
        pattern: pattern.into(),
        browser: browser.into(),
        ..Rule::default()
    }
}

fn find(rules: &[Rule], url: &str, app: Option<&str>) -> Option<usize> {
    CompiledRules::new(rules).find(
        url,
        app.into(),
        &Config::default(),
        sys::local_moment(),
        |_| true,
    )
}

#[test]
fn domain_matches_exact_and_subdomains_only() {
    let r = [rule(RuleKind::Domain, ".Google.com", "b")];
    for ok in ["https://google.com", "http://MAIL.google.com/x"] {
        assert_eq!(find(&r, ok, None), Some(0), "{ok}");
    }
    for no in [
        "https://mygoogle.com",
        "https://google.com.evil.net",
        "https://google.com@evil.net",
        "https://evil.net/google.com",
        "about:blank",
    ] {
        assert_eq!(find(&r, no, None), None, "{no}");
    }
}

#[test]
fn rules_of_a_space_come_first_but_not_around_a_block() {
    let own = |browser: &str| Rule {
        spaces: vec!["home".into()],
        ..rule(RuleKind::Domain, "a.com", browser)
    };
    let shared = |browser: &str| rule(RuleKind::Domain, "a.com", browser);
    let block = || Rule {
        block: true,
        ..shared("")
    };
    for (rules, expected) in [
        (vec![shared("s"), own("o")], 1),
        (vec![block(), own("o")], 0),
        (vec![own("o"), block()], 0),
        (vec![shared("s"), block(), own("o")], 2),
        (vec![shared("s"), block()], 0),
    ] {
        assert_eq!(find(&rules, "https://a.com", None), Some(expected));
    }
    let c = Config::default();
    let rules = [block(), shared("s"), own("o")];
    let anyway = CompiledRules::new(&rules).evaluate_unblocked("https://a.com", None, &c);
    assert_eq!(anyway.rule, Some(2));
}

#[test]
fn rules_for_a_space_wait_for_it() {
    let only_in = |space: &str, browser: &str| Rule {
        spaces: vec![space.into()],
        ..rule(RuleKind::Domain, "a.com", browser)
    };
    let config = |picked: &str| {
        Config {
            spaces: ["work", "play"]
                .map(|id| Space {
                    id: id.into(),
                    ..Space::default()
                })
                .to_vec(),
            space: picked.into(),
            rules: vec![
                only_in("work", "job"),
                only_in("home", "own"),
                rule(RuleKind::Domain, "a.com", "any"),
            ],
            ..Config::default()
        }
        .normalized()
    };
    for (picked, expected) in [("work", 0), ("home", 1), ("", 1), ("play", 2)] {
        let c = config(picked);
        let rules = CompiledRules::new(&c.rules);
        let decision = rules.evaluate("https://a.com", None, &c);
        assert_eq!(decision.rule, Some(expected), "{picked}");
    }
}

#[test]
fn rules_with_times_wait_for_them() {
    let work_hours = Schedule {
        days: vec![1, 2, 3, 4, 5],
        from: "09:00".into(),
        to: "17:00".into(),
        last_day: "2026-12-29".into(),
        ..Schedule::default()
    };
    let timed = Rule {
        schedule: Some(work_hours.clone()),
        ..rule(RuleKind::Domain, "a.com", "job")
    };
    let c = Config::default();
    let rules = CompiledRules::new(&[timed.clone(), rule(RuleKind::Domain, "a.com", "any")]);
    // 2026-12-29 is a Tuesday.
    for (day, hour, expected) in [(29, 10, 0), (29, 18, 1), (27, 10, 1), (30, 10, 1)] {
        let now = Moment {
            date: crate::schedule::date_of(2026, 12, day).unwrap(),
            minute: hour * 60,
        };
        let found = rules
            .evaluate_at("https://a.com", None.into(), &c, now)
            .rule;
        assert_eq!(found, Some(expected), "{day} {hour}");
    }
    // Without a day it would never apply, which is worth saying.
    let never = Rule {
        schedule: Some(Schedule {
            days: Vec::new(),
            ..work_hours
        }),
        ..timed
    };
    assert_eq!(CompiledRules::new(&[never]).errors().len(), 1);
}

#[test]
fn only_a_browser_can_be_private() {
    let private = Rule {
        private: true,
        ..rule(RuleKind::Domain, "a.com", "b")
    };
    let asks = Rule {
        ask: true,
        ..private.clone()
    };
    for (r, expected) in [(private, true), (asks, false)] {
        let decision = CompiledRules::new(&[r]).evaluate("https://a.com", None, &Config::default());
        assert_eq!(decision.is_private, expected);
    }
}

#[test]
fn international_domains_match_in_either_form() {
    let r = [rule(RuleKind::Domain, "bücher.de", "b")];
    for url in ["https://www.BÜCHER.de/", "https://xn--bcher-kva.de"] {
        assert_eq!(find(&r, url, None), Some(0), "{url}");
    }
}

#[test]
fn app_is_case_insensitive_and_exact() {
    let r = [rule(RuleKind::App, "Discord.exe", "b")];
    assert_eq!(find(&r, "https://a.com", Some("discord.EXE")), Some(0));
    assert_eq!(find(&r, "https://a.com", Some("NotDiscord.exe")), None);
    assert_eq!(find(&r, "https://a.com", None), None);
}

#[test]
fn app_domain_needs_both() {
    let r = [Rule {
        app: "Slack.exe".into(),
        domain: "a.com".into(),
        ..rule(RuleKind::AppDomain, "", "b")
    }];
    assert_eq!(find(&r, "https://x.a.com", Some("slack.exe")), Some(0));
    assert_eq!(find(&r, "https://a.com", None), None);
    assert_eq!(find(&r, "https://b.com", Some("slack.exe")), None);
}

#[test]
fn lowest_index_wins_across_every_index_type() {
    let kinds = [
        rule(RuleKind::Regex, r"a\.com", "0"),
        rule(RuleKind::App, "x.exe", "1"),
        rule(RuleKind::Domain, "a.com", "2"),
        rule(RuleKind::Url, "a.com", "3"),
        rule(RuleKind::Domain, "sub.a.com", "4"),
    ];
    // Every rotation matches everything, so index 0 must always win.
    for shift in 0..kinds.len() {
        let mut r = kinds.to_vec();
        r.rotate_left(shift);
        // `Url` does not match a subdomain; the rest do.
        let expected = usize::from(r[0].kind == RuleKind::Url);
        assert_eq!(
            find(&r, "https://sub.a.com/", Some("x.exe")),
            Some(expected)
        );
    }
}

#[test]
fn app_condition_does_not_shadow_later_rules_for_the_same_host() {
    let r = [
        Rule {
            app: "x.exe".into(),
            ..rule(RuleKind::Domain, "a.com", "b")
        },
        rule(RuleKind::Domain, "a.com", "c"),
    ];
    assert_eq!(find(&r, "https://a.com", Some("y.exe")), Some(1));
    assert_eq!(find(&r, "https://a.com", Some("x.exe")), Some(0));
}

#[test]
fn url_prefix_stops_at_a_delimiter() {
    let r = [rule(RuleKind::Url, "github.com/Org", "b")];
    assert_eq!(find(&r, "https://github.com/org/repo", None), Some(0));
    assert_eq!(find(&r, "https://github.com/org?x=1", None), Some(0));
    assert_eq!(find(&r, "https://github.com/organic", None), None);
    let host = [rule(RuleKind::Url, "github.com", "b")];
    assert_eq!(find(&host, "https://github.com.evil.net", None), None);
    assert_eq!(find(&host, "https://github.com@evil.net", None), None);
}

#[test]
fn globs_are_anchored_and_escaped() {
    let r = [rule(RuleKind::Glob, "*.a.com/docs/*", "b")];
    assert_eq!(find(&r, "https://x.a.com/docs/1", None), Some(0));
    assert_eq!(find(&r, "https://x.aXcom/docs/1", None), None);
    assert_eq!(find(&r, "https://x.a.com/other", None), None);
    assert_eq!(find(&r, "https://evil.net/x.a.com/docs/1", None), None);
    assert_eq!(find(&r, "https://evil.net?x.a.com/docs/1", None), None);
    let host = [rule(RuleKind::Glob, "*shop*", "b")];
    assert_eq!(find(&host, "https://myshop.com/cart", None), Some(0));
    assert_eq!(find(&host, "https://a.com/shop", None), None);
    let scheme = [rule(RuleKind::Glob, "http://*/x?z", "b")];
    assert_eq!(find(&scheme, "http://a.com/xyz", None), Some(0));
    assert_eq!(find(&scheme, "https://a.com/xyz", None), None);
}

#[test]
fn broken_rules_are_reported_and_skipped() {
    let r = [
        rule(RuleKind::Regex, "(", "a"),
        rule(RuleKind::Domain, "", "a"),
        rule(RuleKind::Domain, "https://a.com/x", "a"),
        rule(RuleKind::Other("new".into()), "x", "a"),
        Rule {
            protocol: "javascript:".into(),
            ..rule(RuleKind::Protocol, "a.com", "")
        },
        rule(RuleKind::Domain, "a.com", "ok"),
    ];
    let c = CompiledRules::new(&r);
    let bad: Vec<_> = c.errors().iter().map(|e| e.index).collect();
    assert_eq!(bad, [0, 1, 2, 3, 4]);
    assert_eq!(find(&r, "https://a.com", None), Some(5));
}

#[test]
fn disabled_rules_do_not_match() {
    let r = [Rule {
        enabled: false,
        ..rule(RuleKind::Domain, "a.com", "b")
    }];
    assert_eq!(find(&r, "https://a.com", None), None);
}

#[test]
fn evaluate_returns_protocol_or_default() {
    let config = Config {
        default_browser: "def".into(),
        rules: vec![Rule {
            protocol: "steam://openurl/".into(),
            ..rule(RuleKind::Protocol, "s.com", "")
        }],
        ..Config::default()
    };
    let c = CompiledRules::new(&config.rules);
    assert_eq!(
        c.evaluate("https://s.com/1", None, &config).target,
        Target::Protocol("steam://openurl/".into())
    );
    assert_eq!(
        c.evaluate("https://z.com", None, &config),
        Decision {
            target: Target::Browser("def".into()),
            rule: None,
            is_private: false,
        }
    );
}

#[test]
fn protocol_targets_cannot_loop_or_run_script() {
    assert!(validate_protocol("steam://openurl/").is_ok());
    assert!(validate_protocol("spotify:").is_ok());
    for bad in [
        "https://x/?u=",
        "JavaScript:",
        "betterlink://open?url=",
        "file:///",
        "nonsense",
        "",
    ] {
        assert!(validate_protocol(bad).is_err(), "{bad}");
    }
}

#[test]
fn rules_can_name_an_app_or_ask() {
    let mut c = Config::parse(
        r#"{"default_browser":"d","apps":{"steam":{"name":"Steam","sites":["steam.test"],
            "link":"steam://openurl/{url}","always":true}},
            "rules":[{"type":"domain","match":"ask.steam.test","ask":true},
                     {"type":"app","match":"Slack.exe","open_app":"steam"},
                     {"type":"domain","match":"web.steam.test","browser":"b"}]}"#,
    )
    .unwrap();
    let target = |c: &Config, url| CompiledRules::new(&c.rules).evaluate(url, None, c).target;
    let browser = |key: &str| Target::Browser(key.into());
    let steam = Target::App("steam".into());
    assert_eq!(target(&c, "https://ask.steam.test/"), Target::Ask);
    assert_eq!(target(&c, "https://web.steam.test/"), browser("b"));
    assert_eq!(target(&c, "https://steam.test/"), steam);
    assert_eq!(target(&c, "https://other.test/"), browser("d"));
    c.apps["steam"].always = false;
    // "Always in Steam" for Slack must not send all links from Slack there.
    let rules = CompiledRules::new(&c.rules);
    let from_slack = |url| rules.evaluate(url, Some("slack.exe"), &c).target;
    assert_eq!(from_slack("https://steam.test/x"), steam);
    assert_eq!(from_slack("https://other.test/"), browser("d"));
    assert_eq!(target(&c, "https://steam.test/"), browser("d"));
}

#[test]
fn a_safe_link_follows_the_rules_for_the_address_behind_it() {
    const SAFE: &str = "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fgithub.com%2Forg%2Fx&data=1";
    let wrapper = rule(RuleKind::Domain, "outlook.com", "w");
    for about in [
        rule(RuleKind::Domain, "github.com", "b"),
        rule(RuleKind::Url, "github.com/org", "b"),
        rule(RuleKind::Glob, "github.com/*", "b"),
    ] {
        assert_eq!(find(std::slice::from_ref(&about), SAFE, None), Some(0));
        // Rules for Safe Links themselves go on working.
        assert_eq!(find(&[wrapper.clone(), about], SAFE, None), Some(0));
    }
    assert_eq!(
        find(&[wrapper, rule(RuleKind::Domain, "b.com", "b")], SAFE, None),
        Some(0)
    );
}

#[test]
fn a_safe_link_goes_to_a_browser_and_not_past_the_check_to_an_app() {
    let config = Config::parse(
        r#"{"default_browser":"d","apps":{"steam":{"name":"Steam","sites":["steam.test"],
            "link":"steam://openurl/{url}","always":true}},
            "rules":[{"type":"domain","match":"steam.test","open_app":"steam"}]}"#,
    )
    .unwrap();
    let rules = CompiledRules::new(&config.rules);
    let safe = "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fsteam.test%2F1";
    let target = |url| rules.evaluate(url, None, &config).target;
    assert_eq!(target("https://steam.test/1"), Target::App("steam".into()));
    assert_eq!(target(safe), Target::Browser("d".into()));
}

#[test]
fn a_title_tells_windows_of_one_app_apart() {
    let titled = |title: &str, kind, pattern| Rule {
        title: title.into(),
        ..rule(kind, pattern, "b")
    };
    let rules = CompiledRules::new(&[
        titled(" acme ", RuleKind::App, "Slack.exe"),
        titled("Globex", RuleKind::Domain, "a.com"),
        rule(RuleKind::App, "Slack.exe", "c"),
    ]);
    let find = |url, app, title| {
        let source = Source { app, title };
        rules.evaluate(url, source, &Config::default()).rule
    };
    let slack = Some("slack.exe");
    assert_eq!(
        find("https://x.com", slack, Some("general - ACME - Slack")),
        Some(0)
    );
    assert_eq!(
        find("https://x.com", slack, Some("general - Globex - Slack")),
        Some(2)
    );
    assert_eq!(
        find("https://a.com", slack, Some("general - Globex - Slack")),
        Some(1)
    );
    assert_eq!(find("https://a.com", None, Some("Globex")), Some(1));
    // Without a title, only rules that do not ask for one apply.
    assert_eq!(find("https://a.com", slack, None), Some(2));
}
