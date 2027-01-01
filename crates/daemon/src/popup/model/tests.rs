use betterlink_core::route::Request;

use super::*;

fn model(app: Option<&str>) -> Model {
    let config = Config::parse(
        r#"{"browsers":{"a":{"command":"a"},"Work":{"command":"w"},"c":{"command":"c"}},
            "popup_items":[{"browser":"a","shortcut":"1"},{"browser":"gone","shortcut":"9"},
                           {"browser":"Work","shortcut":"w"},{"browser":"c","shortcut":"long"}]}"#,
    )
    .unwrap();
    let pending = Pending {
        request: Request {
            source_app: app.map(Into::into),
            ..Request::default()
        },
        url: "https://Sub.a.com/path?q=1".into(),
        cause: Cause::Click { fallback: false },
        space: None,
    };
    Model::new(&pending, &config, 0)
}

fn browser(key: &str) -> Target {
    Target::Browser(key.into())
}

fn chosen(key: &str) -> Outcome {
    Outcome::Choose(browser(key))
}

fn with_apps(url: &str) -> Model {
    let config = Config::parse(
        r#"{"browsers":{"a":{"command":"chrome.exe"},"b":{"command":"tool.exe"}},
            "popup_items":[{"browser":"a","shortcut":"s"},{"browser":"b","shortcut":"2"}],
            "apps":{"steam":{"name":"Steam","sites":["steam.test"],"link":"steam:{url}"},
                    "mpv":{"name":"mpv","sites":["steam.test/video"],"command":"mpv.exe","shortcut":"v"}}}"#,
    )
    .unwrap();
    let pending = Pending {
        request: Request::default(),
        url: url.into(),
        cause: Cause::Click { fallback: false },
        space: None,
    };
    Model::new(&pending, &config, 0)
}

#[test]
fn apps_show_up_only_for_their_links() {
    let labels = |m: &Model| m.visible().map(|i| i.label.clone()).collect::<Vec<_>>();
    assert_eq!(labels(&with_apps("https://other.test/")), ["A", "B"]);
    let mut m = with_apps("https://steam.test/video/1");
    assert_eq!(labels(&m), ["Open in Steam", "Open in mpv", "A", "B"]);
    // S belongs to a browser, so Steam gets its next letter.
    let keys: Vec<_> = m.visible().filter_map(|i| i.shortcut).collect();
    assert_eq!(keys, ['T', 'V', 'S', '2']);
    let steam = Target::App("steam".into());
    assert_eq!(m.press(Key::Char('T')), Outcome::Choose(steam.clone()));
    m.press(Key::Tab);
    let rule = m.rule_for(&steam).unwrap();
    assert_eq!(
        (rule.open_app.as_str(), rule.browser.as_str()),
        ("steam", "")
    );
}

#[test]
fn a_private_rule_starts_the_popup_with_private_windows() {
    let config = Config::parse(
        r#"{"browsers":{"a":{"command":"tool.exe"},"bank":{"command":"chrome.exe"}},
            "popup_items":[{"browser":"a","shortcut":"1"}]}"#,
    )
    .unwrap();
    let pending = Pending {
        request: Request::default(),
        url: "https://bank.test/".into(),
        cause: Cause::Click { fallback: false },
        space: None,
    };
    // Its browser is offered even if the popup normally leaves it out.
    let mut m = Model::new(&pending, &config, 0).privately("bank", &config);
    assert!(m.is_private);
    assert_eq!((m.len(), m.press(Key::Enter)), (1, chosen("bank")));
    m.press(Key::Private);
    assert_eq!((m.is_private, m.len()), (false, 2));
    // A browser without private windows must not leave an empty popup.
    let m = Model::new(&pending, &config, 0).privately("a", &Config::default());
    assert_eq!((m.is_private, m.len()), (false, 1));
}

fn caused(cause: Cause, url: &str) -> Model {
    let config = Config::parse(
        r#"{"default_browser":"a","spaces":[{"id":"w","name":"Work"}],"space":"w",
            "browsers":{"a":{"command":"a"}},"popup_items":[{"browser":"a","shortcut":"1"}]}"#,
    )
    .unwrap();
    let pending = Pending {
        request: Request::default(),
        url: url.into(),
        cause,
        space: None,
    };
    let rule = Rule {
        spaces: vec!["w".into()],
        ..Rule::default()
    };
    let model = Model::new(&pending, &config, 0);
    match cause {
        Cause::Blocked => model.blocked_by(Some(&rule), &config),
        _ => model,
    }
}

#[test]
fn a_blocked_link_closes_unless_told_otherwise() {
    let mut m = caused(Cause::Blocked, "https://a.test/");
    assert_eq!(
        (m.face(), m.note.as_str()),
        (Face::Note, "Blocked while Work is on")
    );
    // Neither a browser's key nor a hidden command gets past it.
    for key in [
        Key::Char('1'),
        Key::Copy,
        Key::Private,
        Key::Code,
        Key::Filter,
    ] {
        assert_eq!(m.press(key), Outcome::Ignored);
    }
    assert_eq!(m.press(Key::Enter), Outcome::Dismiss);
    assert_eq!(m.press(Key::Escape), Outcome::Dismiss);
    m.press(Key::Tab);
    assert_eq!(m.press(Key::Enter), Outcome::OpenAnyway);
    assert_eq!(m.point_at(1), Outcome::Ignored);
    assert_eq!(m.point_at(2), Outcome::Ignored);
    assert_eq!((m.point_away(), m.button), (Outcome::Redraw, 0));
    m.point_at(1);
    assert_eq!((m.point_at(0), m.button), (Outcome::Redraw, 0));
    assert_eq!(m.point_away(), Outcome::Ignored);
    let config = Config::default();
    let m = m.blocked_by(Some(&Rule::default()), &config);
    assert_eq!(m.note, "Blocked by one of your rules");
}

#[test]
fn without_a_link_there_is_only_a_message() {
    let mut m = caused(Cause::NoLink, "");
    assert_eq!((m.face(), m.buttons()), (Face::Note, &[Button::Close][..]));
    assert_eq!(m.press(Key::Tab), Outcome::Ignored);
    assert_eq!(m.press(Key::Enter), Outcome::Dismiss);
}

#[test]
fn the_code_comes_and_goes_without_opening_anything() {
    let click = Cause::Click { fallback: true };
    let mut m = caused(click, "https://a.test/");
    assert_eq!(m.press(Key::Code), Outcome::Resize);
    assert!(m.code.is_some() && m.was_scanned);
    assert_eq!(m.press(Key::Char('1')), Outcome::Ignored);
    assert_eq!(m.press(Key::Escape), Outcome::Resize);
    assert_eq!(
        (m.face(), m.press(Key::Char('1'))),
        (Face::List, chosen("a"))
    );
    m.press(Key::Code);
    assert_eq!(m.press(Key::Enter), Outcome::Dismiss);
    // Too long: it says so, and the link still counts as unanswered.
    let mut m = caused(click, &format!("https://a.test/{}", "x".repeat(3000)));
    m.press(Key::Code);
    assert!(m.face() == Face::Code && m.code.is_none() && !m.was_scanned);
    assert_eq!(
        caused(click, "file:///C:/x").press(Key::Code),
        Outcome::Ignored
    );
}

#[test]
fn private_leaves_only_browsers_that_can_and_saves_nothing() {
    let mut m = with_apps("https://steam.test/video/1");
    m.press(Key::Tab);
    assert_eq!(m.press(Key::Private), Outcome::Redraw);
    assert_eq!(m.len(), 1);
    assert!(m.rule_for(&browser("a")).is_none() && !m.can_remember(Remember::Domain));
    assert_eq!(m.press(Key::Char('2')), Outcome::Ignored);
    assert_eq!(m.press(Key::Char('S')), chosen("a"));
    m.press(Key::Private);
    assert_eq!(m.len(), 4);
    // None of these browsers has a known private mode.
    assert_eq!(model(None).press(Key::Private), Outcome::Ignored);
}

#[test]
fn builds_from_config_and_skips_missing_browsers() {
    let m = model(None);
    let shortcuts: Vec<_> = m.visible().map(|i| i.shortcut).collect();
    assert_eq!(shortcuts, [Some('1'), Some('W'), None]);
    assert_eq!(
        (m.host.as_str(), m.rest.as_str()),
        ("sub.a.com", "/path?q=1")
    );
}

#[test]
fn shortcuts_and_arrows_choose() {
    let mut m = model(None);
    assert_eq!(m.press(Key::Char('W')), chosen("Work"));
    assert_eq!(m.press(Key::Char('Z')), Outcome::Ignored);
    m.press(Key::Up);
    assert_eq!(m.press(Key::Enter), chosen("c"));
    m.press(Key::Down);
    assert_eq!(m.press(Key::Enter), chosen("a"));
}

#[test]
fn held_keys_cannot_answer_the_next_link() {
    for key in [Key::Enter, Key::Escape, Key::Char('1'), Key::Tab, Key::Copy] {
        assert!(!key.may_repeat(), "{key:?}");
    }
    assert!(Key::Down.may_repeat() && Key::Backspace.may_repeat());
}

#[test]
fn filtering_takes_over_letters_until_escape() {
    let mut m = model(None);
    m.press(Key::Filter);
    assert_eq!(m.press(Key::Char('1')), Outcome::Ignored);
    m.type_char('O');
    assert_eq!(m.len(), 1);
    assert_eq!(m.press(Key::Enter), chosen("Work"));
    m.type_char('z');
    assert_eq!(m.press(Key::Enter), Outcome::Ignored);
    assert_eq!(m.press(Key::Escape), Outcome::Redraw);
    assert_eq!(m.len(), 3);
    assert_eq!(m.press(Key::Escape), Outcome::Dismiss);
}

#[test]
fn tab_cycles_only_what_can_be_remembered() {
    let mut m = model(None);
    m.press(Key::Tab);
    assert_eq!(m.remember, Remember::Domain);
    let rule = m.rule_for(&browser("a")).unwrap();
    assert_eq!(
        (rule.kind, rule.pattern.as_str()),
        (RuleKind::Domain, "sub.a.com")
    );
    m.press(Key::Tab);
    assert_eq!(m.remember, Remember::Off);
    assert!(m.rule_for(&browser("a")).is_none());

    let mut m = model(Some("Slack.exe"));
    m.press(Key::Tab);
    m.press(Key::Tab);
    assert_eq!(m.rule_for(&browser("a")).unwrap().pattern, "Slack.exe");
}

#[test]
fn the_popup_shows_what_the_space_uses() {
    let config = Config::parse(
        r#"{"spaces":[{"id":"w","name":"Work","popup_items":[{"browser":"b","shortcut":"s"},
                       {"browser":"a","shortcut":"1"}],"unused_browsers":["a"]},
                      {"id":"g","name":"Games","unused_apps":["steam"]}],
            "browsers":{"a":{"command":"chrome.exe"},"b":{"command":"tool.exe"}},
            "apps":{"steam":{"name":"Steam","sites":["a.test"],"link":"steam:{url}"}},
            "popup_items":[{"browser":"a","shortcut":"1"},{"browser":"b","shortcut":"2"}]}"#,
    )
    .unwrap();
    let pending = Pending {
        request: Request::default(),
        url: "https://a.test/".into(),
        cause: Cause::Click { fallback: false },
        space: None,
    };
    let within = |id: &str| Model::new(&pending, &config.in_space(id), 0);
    let shown = |id: &str| {
        let m = within(id);
        m.visible()
            .map(|i| (i.label.clone(), i.shortcut))
            .collect::<Vec<_>>()
    };
    let item = |label: &str, key| (label.to_owned(), Some(key));
    let steam = |key| item("Open in Steam", key);
    let (a, b) = (item("A", '1'), item("B", '2'));
    assert_eq!(shown("home"), [steam('S'), a.clone(), b.clone()]);
    // S is taken by a browser there.
    assert_eq!(shown("w"), [steam('T'), item("B", 'S')]);
    assert_eq!(shown("g"), [a, b]);
    assert_eq!(within("w").space.name, "Work");

    // Turning on another space keeps what was chosen, if it can.
    let mut home = within("home");
    home.press(Key::Tab);
    assert_eq!(within("g").after(&home).remember, Remember::Domain);
    home.press(Key::Down);
    home.press(Key::Private);
    assert!(home.is_private);
    let without = within("w").after(&home);
    assert!(!without.is_private);
    assert!(within("g").after(&without).is_private);
    home.press(Key::Code);
    let work = within("w").after(&home);
    assert!(work.face() == Face::Code && work.was_scanned);
}

#[test]
fn a_new_space_is_only_announced() {
    let mut m = caused(Cause::Switched, "");
    assert_eq!((m.face(), m.space.name.as_str()), (Face::Note, "Work"));
    assert_eq!(m.note, "Default browser: A");
    assert!(m.buttons().is_empty());
    assert_eq!(m.press(Key::Enter), Outcome::Ignored);
}
