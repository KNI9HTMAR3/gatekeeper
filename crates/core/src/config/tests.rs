use super::*;

const V1: &str = r#"{
    "browsers": {
        "Work": {"command": "c.exe", "args": ["--profile-directory=Profile 2"]},
        "edge": {"command": "e.exe", "args": [], "future": 1}
    },
    "rules": [
        {"type": "protocol", "browser": "__protocol__", "match": "store.steampowered.com", "protocol": "steam://openurl/"},
        {"type": "app", "match": "Discord.exe", "browser": "Work"}
    ],
    "default_browser": "Work", "popup_keybind": "Ctrl",
    "keybind_click_action": "popup_fallback",
    "popup_items": [{"browser": "Work", "shortcut": "2"}],
    "custom": {"a": 1}
}"#;

#[test]
fn upgrades_v1_and_keeps_unknown_fields() {
    let c = Config::parse(V1).unwrap();
    assert_eq!(c.version, CONFIG_VERSION);
    assert_eq!(c.popup_keybind, Modifier::Ctrl);
    assert_eq!(c.keybind_click_action, ClickAction::PopupFallback);
    assert_eq!(c.default_click_action, ClickAction::Rules);
    assert!(c.popup_enabled && !c.paused);
    assert_eq!(c.rules[0].kind, RuleKind::Protocol);
    assert_eq!(c.rules[0].browser, "");
    assert_eq!(
        (c.rules[0].id.as_str(), c.rules[1].id.as_str()),
        ("r1", "r2")
    );
    assert_eq!(c.extra["custom"]["a"], 1);
    assert_eq!(c.browsers["edge"].extra["future"], 1);
    assert_eq!(c.browsers.keys().collect::<Vec<_>>(), ["Work", "edge"]);
}

#[test]
fn round_trips_without_loss() {
    let c = Config::parse(V1).unwrap();
    assert_eq!(Config::parse(&c.to_json()).unwrap(), c);
}

#[test]
fn migrates_both_legacy_rule_maps_with_domains_first() {
    let c =
        Config::parse(r#"{"browsers":{},"domain_rules":{"a.com":"x"},"rules":{"App.exe":"y"}}"#)
            .unwrap();
    assert_eq!(c.rules[0].kind, RuleKind::Domain);
    assert_eq!(c.rules[0].pattern, "a.com");
    assert_eq!(c.rules[1].kind, RuleKind::App);
    assert_eq!(c.rules[1].browser, "y");
}

#[test]
fn derives_popup_items_when_absent() {
    let c = Config::parse(
        r#"{"browsers":{"b":{"command":"b"},"a":{"command":"a"},"h":{"command":"h","show_in_popup":false}}}"#,
    )
    .unwrap();
    let got: Vec<_> = c
        .popup_items
        .iter()
        .map(|i| (i.browser.as_str(), i.shortcut.as_str()))
        .collect();
    assert_eq!(got, [("a", "1"), ("b", "2")]);
    assert!(!c.to_json().contains("show_in_popup"));
}

#[test]
fn bad_values_fall_back_without_losing_the_rest() {
    let c = Config::parse(
        r#"{"browsers":{"ok":{"command":"x"},"bad":7},"rules":[3,{"type":"app","match":"A"}],
            "popup_keybind":"Hyper","default_click_action":"nope","theme":5,"popup_items":[]}"#,
    )
    .unwrap();
    assert_eq!(c.browsers.len(), 1);
    assert_eq!(c.rules.len(), 1);
    assert_eq!(c.popup_keybind, Modifier::Shift);
    assert_eq!(c.theme, Theme::Dark);
}

#[test]
fn unknown_rule_types_survive() {
    let c = Config::parse(r#"{"rules":[{"type":"quantum","match":"x"}]}"#).unwrap();
    assert_eq!(c.rules[0].kind, RuleKind::Other("quantum".into()));
    assert!(c.to_json().contains("\"quantum\""));
}

#[test]
fn duplicate_rule_ids_are_made_unique() {
    let c = Config::parse(r#"{"rules":[{"id":"r2"},{"id":"r2"},{}]}"#).unwrap();
    let ids: std::collections::HashSet<_> = c.rules.iter().map(|r| &r.id).collect();
    assert_eq!(ids.len(), 3);
}

#[test]
fn accepts_bom_and_rejects_non_objects() {
    assert!(Config::parse("\u{feff}{}").is_ok());
    assert!(matches!(Config::parse("[]"), Err(ConfigError::Corrupt(_))));
    assert!(matches!(Config::parse("{"), Err(ConfigError::Corrupt(_))));
}

#[test]
fn resolve_degrades_from_missing_to_default_to_any() {
    let c = Config::parse(V1).unwrap();
    assert_eq!(c.resolve_browser("edge").unwrap().0, "edge");
    assert_eq!(c.resolve_browser("gone").unwrap().0, "Work");
    let no_default = Config {
        default_browser: "gone".into(),
        popup_items: vec![],
        ..c
    };
    assert_eq!(no_default.resolve_browser("gone").unwrap().0, "Work");
    assert!(Config::default().resolve_browser("x").is_none());
}

#[test]
fn labels_respect_display_name_and_casing() {
    let mut c = Config::parse(V1).unwrap();
    assert_eq!(c.label("chrome_profile_1"), "Chrome Profile 1");
    assert_eq!(c.label("MSI"), "MSI");
    c.browsers["edge"].display_name = "Work".into();
    assert_eq!(c.label("edge"), "Work");
}

#[test]
fn remembering_replaces_the_same_condition_and_goes_first() {
    let c = Config::parse(V1).unwrap();
    let rule = Rule {
        kind: RuleKind::App,
        pattern: "discord.exe".into(),
        browser: "edge".into(),
        ..Rule::default()
    };
    let next = c.with_remembered(rule);
    assert_eq!(next.rules.len(), 2);
    assert_eq!(next.rules[0].browser, "edge");
    assert_eq!(c.rules[1].browser, "Work");
}

#[test]
fn remembering_keeps_rules_that_differ_in_domain_or_regex_case() {
    let rule = |kind, domain: &str, pattern: &str| Rule {
        kind,
        app: "Slack.exe".into(),
        domain: domain.into(),
        pattern: pattern.into(),
        ..Rule::default()
    };
    let c = Config::default()
        .with_remembered(rule(RuleKind::AppDomain, "a.com", ""))
        .with_remembered(rule(RuleKind::AppDomain, "b.com", ""))
        .with_remembered(rule(RuleKind::Regex, "", r"\d"))
        .with_remembered(rule(RuleKind::Regex, "", r"\D"));
    assert_eq!(c.rules.len(), 4);
}

#[test]
fn nested_settings_fall_back_field_by_field() {
    let c = Config::parse(
        r#"{"version":"2","history":{"enabled":false,"max_entries":null},
            "strip_params":{"enabled":7,"params":["x",3]}}"#,
    )
    .unwrap();
    assert!(!c.history.enabled);
    assert_eq!(c.history.max_entries, DEFAULT_HISTORY_LIMIT);
    assert_eq!(c.strip_params.params, ["x"]);
}

#[test]
fn saving_over_partly_unreadable_files_keeps_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let backups = || {
        fs::read_dir(dir.path())
            .unwrap()
            .filter(|f| {
                let name = f.as_ref().unwrap().file_name();
                name.to_string_lossy().contains(".original.")
            })
            .count()
    };
    fs::write(&path, V1).unwrap();
    assert!(!load(&path).unwrap().is_lossy);
    update(&path, Clone::clone).unwrap();
    assert_eq!(backups(), 0);

    fs::write(&path, r#"{"rules":[{"type":"app","enabled":"no"}]}"#).unwrap();
    update(&path, Clone::clone).unwrap();
    update(&path, Clone::clone).unwrap();
    assert_eq!(backups(), 1);
}

#[test]
fn save_detects_outside_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/config.json");
    let c = Config::default();
    let s = save_if_unchanged(&path, &c, 0).unwrap();
    assert_eq!(load(&path).unwrap().stamp, s);
    update(&path, |c| Config {
        paused: true,
        ..c.clone()
    })
    .unwrap();
    assert!(matches!(
        save_if_unchanged(&path, &c, s),
        Err(ConfigError::Conflict)
    ));
    assert!(load(&path).unwrap().config.paused);
}

#[test]
fn corrupt_file_is_moved_aside_only_on_recover() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(&path, "{oops").unwrap();
    assert!(matches!(load(&path), Err(ConfigError::Corrupt(_))));
    assert!(path.exists());
    let backup = load_or_recover(&path).unwrap().1.unwrap();
    assert_eq!(fs::read_to_string(backup).unwrap(), "{oops");
    assert!(!path.exists());
}

#[test]
fn concurrent_updates_are_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::thread::scope(|s| {
        for t in 0..4 {
            let path = &path;
            s.spawn(move || {
                for i in 0..5 {
                    update(path, |c| {
                        c.with_remembered(Rule {
                            pattern: format!("{t}-{i}.com"),
                            ..Rule::default()
                        })
                    })
                    .unwrap();
                }
            });
        }
    });
    assert_eq!(load(&path).unwrap().config.rules.len(), 20);
}

#[test]
fn remembering_an_app_keeps_the_browser_for_other_links() {
    let rule = |browser: &str, open_app: &str| Rule {
        kind: RuleKind::App,
        pattern: "Slack.exe".into(),
        browser: browser.into(),
        open_app: open_app.into(),
        ..Rule::default()
    };
    let c = Config::default()
        .with_remembered(rule("b", ""))
        .with_remembered(rule("", "steam"))
        .with_remembered(rule("", "steam"));
    let targets: Vec<_> = c
        .rules
        .iter()
        .map(|r| (&*r.open_app, &*r.browser))
        .collect();
    assert_eq!(targets, [("steam", ""), ("", "b")]);
}

#[test]
fn apps_survive_a_round_trip_and_bad_ones_are_skipped() {
    let c = Config::parse(
        r#"{"apps":{"x":{"name":"X","sites":["a.com",3],"always":"yes","mine":1},"bad":7}}"#,
    )
    .unwrap();
    assert_eq!(c.apps.len(), 1);
    assert_eq!(c.apps["x"].sites, ["a.com"]);
    assert!(!c.apps["x"].always && !c.apps_found);
    assert_eq!(Config::parse(&c.to_json()).unwrap(), c);
    assert!(!Config::default().to_json().contains("open_app"));
}

#[test]
fn focus_modes_become_spaces() {
    let text = r#"{
        "modes": [
            {"id": "w", "name": "Work", "default_browser": "a", "future": 1,
             "schedule": {"days": [1, 5], "from": "09:00", "to": "17:00"}},
            {"id": "w", "name": "Twin"}, {"name": "New"}
        ],
        "mode": "w",
        "rules": [{"id": "1", "type": "domain", "match": "x.com", "browser": "a", "private": true, "modes": ["w"]}]
    }"#;
    // Nothing is lost, so no copy of the old file has to be kept.
    let (c, is_lossy) = Config::parse_checked(text).unwrap();
    assert!(!is_lossy);
    let ids: Vec<_> = c.spaces.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["w", "s3", "s4"]);
    assert_eq!((c.space.as_str(), c.spaces[0].icon.as_str()), ("w", "work"));
    assert_eq!(c.spaces[0].extra["future"], 1);
    assert!(c.rules[0].private && c.rules[0].spaces == ["w"]);
    assert_eq!(Config::parse(&c.to_json()).unwrap(), c);
    assert!(!c.to_json().contains("mode"));
    let off = Config::parse(r#"{"modes": [{"id": "w"}], "mode": "off"}"#).unwrap();
    assert_eq!(off.space, HOME);
    // Rules without them look the same in the file as before.
    let plain = serde_json::to_string(&Rule::default()).unwrap();
    assert!(!plain.contains("private") && !plain.contains("space") && !plain.contains("sched"));
}

#[test]
fn spaces_keep_what_differs_and_nobody_takes_the_first_ones_place() {
    let text = r#"{
        "home": {"id": "x", "name": "Mine", "color": "pink", "default_browser": "a"},
        "spaces": [{"id": "home", "name": "Fake"},
                   {"id": "w", "name": "Work", "icon": 7, "popup_items": [{"browser": "a", "shortcut": "1"}],
                    "default_click_action": "popup_only"},
                   {"id": "o", "name": "Odd", "popup_items": "all", "default_click_action": "dance"}],
        "rules": [{"id": "1", "type": "domain", "match": "x.com", "browser": "a",
                   "schedule": {"days": [1], "from": "09:00", "to": "10:00", "last_day": "2026-12-31"}}]
    }"#;
    let c = Config::parse(text).unwrap();
    assert_eq!((c.home.id.as_str(), c.home.name.as_str()), (HOME, "Mine"));
    assert_eq!(
        (c.home.color.as_str(), c.home.default_browser.as_str()),
        ("pink", "")
    );
    assert_ne!(c.spaces[0].id, HOME);
    assert_eq!(c.popup_items_in(&c.spaces[1]).len(), 1);
    assert_eq!(c.click_action_in(&c.spaces[1]), ClickAction::PopupOnly);
    assert_eq!(c.spaces[1].icon, "work");
    assert!(
        c.popup_items_in(&c.spaces[2]).is_empty()
            && c.click_action_in(&c.spaces[2]) == ClickAction::Rules
    );
    assert_eq!(c.rules[0].schedule.as_ref().unwrap().last_day, "2026-12-31");
    assert_eq!(Config::parse(&c.to_json()).unwrap(), c);
}

#[test]
fn remembering_respects_rules_for_a_space_or_time() {
    let rule = |browser: &str, spaces: &[&str]| Rule {
        pattern: "x.com".into(),
        browser: browser.into(),
        spaces: spaces.iter().map(|s| (*s).to_owned()).collect(),
        ..Rule::default()
    };
    let remembered = |space: &str, rules: &[Rule]| {
        let c = Config {
            spaces: vec![Space {
                id: "w".into(),
                ..Space::default()
            }],
            space: space.into(),
            rules: rules.to_vec(),
            ..Config::default()
        };
        let next = c.with_remembered(rule("c", &[]));
        let found = next.rules.into_iter().map(|r| (r.browser, r.spaces.len()));
        found.collect::<Vec<_>>()
    };
    let both = [rule("b", &[]), rule("a", &["w"])];
    assert_eq!(
        remembered(HOME, &both),
        [("a".into(), 1), ("c".into(), 1), ("b".into(), 0)]
    );
    // Without a rule of its own, the first space gets one like any other.
    let shared = [rule("b", &[])];
    assert_eq!(
        remembered(HOME, &shared),
        [("c".into(), 1), ("b".into(), 0)]
    );
    // In the space, it is its own rule that the user disagrees with.
    assert_eq!(remembered("w", &both), [("c".into(), 1), ("b".into(), 0)]);
    // A choice there says nothing about the other spaces.
    let shared = [rule("b", &[])];
    assert_eq!(remembered("w", &shared), [("c".into(), 1), ("b".into(), 0)]);

    let timed = |days: &[u8]| Rule {
        schedule: Some(crate::schedule::Schedule {
            days: days.to_vec(),
            from: "00:00".into(),
            to: "00:00".into(),
            ..Default::default()
        }),
        ..rule("t", &[])
    };
    // One for all spaces stays as it is, whatever the time.
    let now = remembered(HOME, &[timed(&[1, 2, 3, 4, 5, 6, 7])]);
    assert_eq!(now, [("t".into(), 0), ("c".into(), 1)]);
    let another_time = remembered(HOME, &[timed(&[])]);
    assert_eq!(another_time, [("t".into(), 0), ("c".into(), 1)]);

    // With only one space there is nothing to tell apart.
    let alone = Config {
        rules: vec![timed(&[1, 2, 3, 4, 5, 6, 7])],
        ..Config::default()
    };
    let next = alone.with_remembered(rule("c", &[]));
    assert_eq!(next.rules.len(), 1);
    assert!(next.rules[0].browser == "c" && next.rules[0].schedule.is_some());
    let next = Config::default().with_remembered(rule("c", &[]));
    assert!(next.rules[0].spaces.is_empty());
}

#[test]
fn the_key_for_copied_links_can_be_turned_off_but_is_on_at_first() {
    let key = |json: &str| Config::parse(json).unwrap().copied_link_key;
    assert_eq!(key("{}"), "Ctrl+Alt+G");
    assert_eq!(key(r#"{"copied_link_key":""}"#), "");
    assert_eq!(key(r#"{"copied_link_key":7}"#), "Ctrl+Alt+G");
    assert!(crate::hotkey::Hotkey::parse(&key("{}")).is_some());
}

#[test]
fn remembering_does_not_get_ahead_of_what_is_blocked() {
    let rule = |kind, pattern: &str, block| Rule {
        kind,
        pattern: pattern.into(),
        block,
        ..Rule::default()
    };
    let c = Config {
        rules: vec![
            rule(RuleKind::Url, "github.com/bad", true),
            rule(RuleKind::Domain, "fun.test", true),
            rule(RuleKind::Domain, "other.test", false),
        ],
        ..Config::default()
    };
    let after = |c: &Config, pattern: &str| {
        let next = c.with_remembered(rule(RuleKind::Domain, pattern, false));
        next.rules.iter().position(|r| r.pattern == pattern)
    };
    assert_eq!(after(&c, "github.com"), Some(1));
    assert_eq!(after(&c, "www.fun.test"), Some(2));
    // Rules for other websites do not matter.
    let sites = Config {
        rules: c.rules[1..].to_vec(),
        ..c
    };
    assert_eq!(after(&sites, "github.com"), Some(0));
}
