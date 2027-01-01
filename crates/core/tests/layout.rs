//! A layout comes from a file that may be damaged. Whatever stands in there, the window has to open.
#![cfg(test)]

use proptest::prelude::*;
use tandem_core::*;

fn read(json: &str) -> Layout {
    serde_json::from_str(json).unwrap()
}

#[test]
fn a_new_layout_is_that_of_the_design() {
    let layout = Layout::default();
    assert_eq!(layout.window, None);
    assert_eq!(
        (layout.sidebar.shown, layout.sidebar.width.get()),
        (true, 256)
    );
    assert_eq!(layout.agent_panel.width.get(), 300);
    assert_eq!(layout.divider.get(), 500);
    assert_eq!(layout.focused, Side::Left);
}

#[test]
fn numbers_that_no_screen_has_become_the_nearest_possible_ones() {
    let layout = read(
        r#"{
            "window": {
                "display": null, "x": -9223372036854775808, "y": 9223372036854775807,
                "width": 0, "height": -5, "fills": "Nothing"
            },
            "sidebar": { "shown": false, "width": 2147483648 },
            "agent_panel": { "shown": true, "width": -1 },
            "divider": 1000
        }"#,
    );
    let window = layout.window.unwrap();
    assert_eq!((window.x.get(), window.y.get()), (-100_000, 100_000));
    assert_eq!((window.width.get(), window.height.get()), (1_240, 680));
    assert_eq!(
        (layout.sidebar.shown, layout.sidebar.width.get()),
        (false, 400)
    );
    assert_eq!(layout.agent_panel.width.get(), 260);
    assert_eq!(layout.divider.get(), 800);
}

/// An older version did not write what came later, and a newer one may write more.
#[test]
fn what_is_missing_is_as_at_first_and_what_is_unknown_is_skipped() {
    assert_eq!(read("{}"), Layout::default());
    let layout = read(r#"{ "focused": "Right", "right": 7, "charts": { "shown": true } }"#);
    assert_eq!(layout.focused, Side::Right);
    assert_eq!(layout.on_top(Side::Right), Some(TabId::new(7)));
    assert_eq!(layout.on_top(Side::Left), None);
    assert_eq!(layout.sidebar, Layout::default().sidebar);
}

#[test]
fn what_cannot_be_read_is_as_at_first_and_costs_nothing_else() {
    let damaged = [
        ("window", r#"{ "x": 1 }"#),
        ("window", "7"),
        ("sidebar", r#"{ "shown": false }"#),
        ("sidebar", "null"),
        ("agent_panel", r#"{ "shown": 1, "width": 300 }"#),
        ("divider", "500.5"),
        ("divider", r#""half""#),
        ("divider", "18446744073709551615"),
        ("right", "-1"),
        ("right", r#"{}"#),
        ("focused", r#""Top""#),
        ("folded", r#""prod""#),
        ("folded", "[1, null, {}]"),
    ];
    for (field, value) in damaged {
        let layout = read(&format!(r#"{{ "{field}": {value}, "left": 7 }}"#));
        let expected = Layout {
            left: Some(TabId::new(7)),
            ..Layout::default()
        };
        assert_eq!(layout, expected, "{field}: {value}");
    }
}

/// The rest of the layout is worth more than one name.
#[test]
fn a_folded_group_that_cannot_be_is_left_out_alone() {
    let long = "x".repeat(41);
    let layout = read(&format!(
        r#"{{ "folded": ["Prod", "", "a\nb", "{long}", 5, "gone"], "divider": 300 }}"#
    ));
    assert_eq!(layout.divider.get(), 300);
    assert_eq!(layout.folded.len(), 2, "{:?}", layout.folded);
    let is_folded = |name| layout.is_folded(&GroupName::new(name).unwrap());
    assert!(is_folded("prod"), "in any spelling");
    assert!(is_folded("gone"), "nobody has to have it");
    assert!(!is_folded("test"));
}

proptest! {
    #[test]
    fn no_number_leaves_its_range(number in any::<i64>()) {
        let width: Within<200, 400> = serde_json::from_str(&number.to_string()).unwrap();
        prop_assert_eq!(i64::from(width.get()), number.clamp(200, 400));
    }

    #[test]
    fn a_layout_comes_back_as_it_was(
        place in any::<(i32, i32, i32, i32)>(),
        widths in any::<(i32, i32, i32)>(),
        shown in any::<(bool, bool)>(),
        tabs in any::<(Option<u64>, Option<u64>)>(),
    ) {
        let layout = Layout {
            window: Some(WindowPlace {
                display: Some("8d1f0c52-0000-4000-8000-000000000000".into()),
                x: Within::new(place.0),
                y: Within::new(place.1),
                width: Within::new(place.2),
                height: Within::new(place.3),
                fills: Fills::WholeScreen,
            }),
            sidebar: Panel { shown: shown.0, width: Within::new(widths.0) },
            agent_panel: Panel { shown: shown.1, width: Within::new(widths.1) },
            divider: Within::new(widths.2),
            left: tabs.0.map(TabId::new),
            right: tabs.1.map(TabId::new),
            focused: Side::Right,
            folded: vec![GroupName::new("prod").unwrap(), GroupName::new("Khách hàng").unwrap()],
        };
        let json = serde_json::to_string(&layout).unwrap();
        prop_assert_eq!(read(&json), layout);
    }
}
