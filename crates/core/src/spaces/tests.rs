use super::*;
use crate::{config::Browser, schedule::date_of};

/// A day of the week that begins on Monday, 2026-12-28.
fn at(day: i64, hour: u16) -> Moment {
    Moment {
        date: date_of(2026, 12, 27).unwrap() + day,
        minute: hour * 60,
    }
}

fn space(id: &str, from: &str, to: &str) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        schedule: Some(Schedule {
            days: vec![1],
            from: from.into(),
            to: to.into(),
            ..Schedule::default()
        }),
        ..Space::default()
    }
}

fn config(picked: &str) -> Config {
    let spaces = vec![
        space("work", "09:00", "17:00"),
        space("late", "12:00", "20:00"),
    ];
    Config {
        spaces,
        space: picked.into(),
        // In the night before the first day.
        picked_at: at(1, 1).total(),
        ..Config::default()
    }
    .normalized()
}

// The settings window decides the same way: see `spaces.test.ts`.
#[test]
fn the_picked_space_is_on_until_the_next_change() {
    for (picked, since, now, expected) in [
        ("", 0, at(1, 13), "work"),
        ("", 0, at(1, 18), "late"),
        ("", 0, at(2, 13), HOME),
        // Work ends at 17:00.
        ("late", at(1, 13).total(), at(1, 16), "late"),
        (HOME, at(1, 13).total(), at(1, 16), HOME),
        (HOME, at(1, 13).total(), at(1, 17), "late"),
        // Picked as it begins, so that this one does not count.
        (HOME, at(1, 9).total(), at(1, 11), HOME),
        (HOME, at(1, 9).total(), at(1, 12), "work"),
        // Nothing changes until next Monday.
        ("late", at(1, 21).total(), at(7, 23), "late"),
        ("late", at(1, 21).total(), at(8, 9), "work"),
        // From before this was noted, or with a wrong clock.
        ("late", 0, at(2, 13), HOME),
        ("late", at(9, 13).total(), at(2, 13), HOME),
        ("deleted", at(1, 13).total(), at(1, 13), "work"),
    ] {
        let c = Config {
            picked_at: since,
            ..config(picked)
        };
        assert_eq!(c.space_at(now).id, expected, "{picked} {since} {now:?}");
    }
    let timeless = Config {
        spaces: vec![Space {
            id: "x".into(),
            ..Space::default()
        }],
        space: "x".into(),
        ..Config::default()
    };
    assert_eq!(timeless.space_at(at(1, 13)).id, "x");
}

#[test]
fn picking_what_is_on_by_time_is_not_a_pick() {
    let c = config(HOME);
    let work = c.picking("work", at(1, 13));
    assert_eq!((work.space.as_str(), work.picked_at), ("", 0));
    let late = c.picking("late", at(1, 13));
    assert_eq!(late.space, "late");
    assert_eq!(late.space_at(at(1, 13)).id, "late");
    assert_eq!(late.space_at(at(1, 17)).id, "late");
    assert_eq!(late.space_at(at(2, 1)).id, HOME);
}

#[test]
fn a_space_without_a_setting_gets_a_copy_and_goes_its_own_way() {
    let text = r#"{"default_browser": "a", "browsers": {"a": {"command": "a.exe"}, "b": {"command": "b.exe"}},
        "apps": {"x": {"name": "X", "always": true}, "y": {"name": "Y"}},
        "popup_items": [{"browser": "a", "shortcut": "1"}], "popup_enabled": false, "popup_keybind": "Alt",
        "spaces": [{"id": "w", "name": "Work", "unused_apps": ["x"], "unused_browsers": ["b"], "always_apps": ["x", "y"]},
                   {"id": "g", "name": "Games", "popup_keybind": "Ctrl"}]}"#;
    let c = Config::parse(text).unwrap();
    let changed = Config {
        default_browser: "b".into(),
        popup_items: Vec::new(),
        popup_enabled: true,
        popup_keybind: Modifier::Shift,
        apps: indexmap::IndexMap::new(),
        ..c.clone()
    };
    let games = &changed.spaces[1];
    assert_eq!(changed.default_browser_in(games), "a");
    assert_eq!(changed.popup_items_in(games).len(), 1);
    assert!(!changed.is_popup_on_in(games) && changed.is_popup_on_in(&changed.home));
    assert_eq!(changed.popup_key_in(games), Modifier::Ctrl);
    assert_eq!(changed.key_action_in(games), ClickAction::PopupOnly);
    assert!(changed.always_opens("x", games) && !changed.always_opens("y", games));

    let work = &c.spaces[0];
    assert_eq!(c.popup_key_in(work), Modifier::Alt);
    assert!(!c.uses_app("x", work) && c.uses_app("x", &c.home) && c.uses_app("y", work));
    assert!(!c.uses_browser("b", work) && c.uses_browser("b", &c.home));
    // One that is not used opens nothing by itself.
    assert!(!c.always_opens("x", work) && c.always_opens("y", work));
    assert!(c.always_opens("x", &c.home) && !c.always_opens("y", &c.home));
    assert_eq!(Config::parse(&c.to_json()).unwrap(), c);
}

#[test]
fn the_history_knows_a_space_by_id() {
    let work = space("w", "09:00", "17:00");
    let work = Space {
        name: "Work".into(),
        ..work
    };
    assert!(work.has_opened("w") && !work.has_opened("Work") && !work.has_opened(""));
    let home = &config("").home;
    assert!(home.has_opened("") && home.has_opened(HOME) && !home.has_opened("Work"));
}

#[test]
fn a_space_changes_only_what_it_does_differently() {
    let mut c = config("work");
    c.default_browser = "a".into();
    for key in ["a", "b", "c"] {
        c.browsers.insert(key.into(), Browser::default());
    }
    c.popup_items = vec![PopupItem::default()];
    c.spaces[0].default_browser = "b".into();
    c.spaces[0].popup_items = Some(Vec::new());
    c.spaces[0].default_click_action = Some(ClickAction::PopupOnly);
    c.spaces[1].default_browser = "deleted".into();
    let [work, late] = &c.spaces[..] else {
        panic!()
    };
    for (space, browser, items, click) in [
        (work, "b", 0, ClickAction::PopupOnly),
        (late, "a", 0, ClickAction::Rules),
        (&c.home, "a", 1, ClickAction::Rules),
    ] {
        assert_eq!(c.default_browser_in(space), browser);
        assert_eq!(c.popup_items_in(space).len(), items);
        assert_eq!(c.click_action_in(space), click);
    }

    let changed = c.with_default_browser("c", late);
    assert_eq!(changed.spaces[1].default_browser, "c");
    assert_eq!(
        (changed.default_browser.as_str(), &changed.spaces[0]),
        ("a", work)
    );
    let changed = c.with_default_browser("c", &c.home);
    assert_eq!(changed.spaces, c.spaces);
    assert_eq!(changed.default_browser, "c");
}

#[test]
fn knows_when_to_look_again() {
    for (picked, now, expected) in [
        ("", at(1, 8), Some(60)),
        ("", at(1, 9), Some(3 * 60)),
        ("", at(1, 21), Some(12 * 60)),
        // A pick ends then as well.
        ("late", at(1, 8), Some(60)),
    ] {
        assert_eq!(config(picked).minutes_to_change(now), expected, "{now:?}");
    }
    assert_eq!(Config::default().minutes_to_change(at(1, 8)), None);
}

#[test]
fn a_key_goes_through_all_of_them() {
    let next = |id: &str| {
        let spaces = ["work", "late"].map(|id| Space {
            id: id.into(),
            ..Space::default()
        });
        let c = Config {
            spaces: spaces.to_vec(),
            space: id.into(),
            ..Config::default()
        };
        c.next_space().id.clone()
    };
    assert_eq!(
        [next(HOME), next("work"), next("late")],
        ["work", "late", HOME]
    );
    assert_eq!(Config::default().next_space().id, HOME);
}

#[test]
fn every_space_gets_a_look() {
    let c = config("");
    assert_eq!((c.home.name.as_str(), c.home.icon.as_str()), ("Home", HOME));
    assert_eq!(c.spaces[0].icon, "work");
    assert_eq!(c.spaces[1].icon, FALLBACK_ICON);
    let colors: Vec<_> = c.all_spaces().map(|s| s.color.as_str()).collect();
    assert_eq!(colors, ["green", "blue", "violet"]);
    // Anything else in the file must not break the popup.
    let odd = Space {
        icon: "nonsense".into(),
        color: "nonsense".into(),
        ..Space::default()
    };
    assert_eq!(odd.glyph(), '\u{E734}');
    assert_eq!(odd.rgb(Theme::Dark), c.home.rgb(Theme::Dark));
}

/// Relative luminance as in WCAG.
fn luminance(rgb: u32) -> f64 {
    let part = |shift: u32| {
        let c = f64::from((rgb >> shift) & 0xff) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

#[test]
fn colors_can_be_read_and_icons_exist() {
    let contrast = |a: u32, b: u32| {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    assert!(KNOWN.colors.len() >= 7 && KNOWN.icons.len() >= 16);
    for color in KNOWN.colors.keys() {
        let space = Space {
            color: color.clone(),
            ..Space::default()
        };
        // On the surface, and below the text of a button.
        for (theme, others) in [
            (Theme::Dark, [0x14171c, 0x08130d]),
            (Theme::Light, [0xf3f4f6, 0xffffff]),
        ] {
            for other in others {
                let found = contrast(space.rgb(theme), other);
                assert!(found >= 4.5, "{color} {theme:?}: {found:.2}");
            }
        }
    }
    for icon in KNOWN.icons.values() {
        assert!(u32::from_str_radix(icon, 16).is_ok_and(|c| char::from_u32(c).is_some()));
    }
}
