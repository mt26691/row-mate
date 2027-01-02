//! The form of a source. `found` and `address` are below it.

mod address;
mod changing;
mod found;
mod leaving;
mod removing;
mod saving;
mod testing;
mod unreadable;

use crate::support::{Given, Opened, config, has_focus};
use gpui_kit::{
    App, ClipboardItem, ElementId, ElementInputHandler, Entity, MouseButton, Role, TestAppContext,
    Window,
    component::{WindowExt, input::InputState},
    test::{TestEventExt, TestInput, TestQueryExt, TestWindowExt},
};
use std::sync::Arc;
use tandem_core::{Environment, Source, SourceConfig};

/// The window with an empty form on top.
fn form(given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    opened.look(cx, |window, cx| window.click("sidebar-add", cx));
    opened
}

/// A form in which everything is filled that is needed. The host is not this computer.
fn filled(given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = form(given, cx);
    for (field, value) in [
        ("form-label", "orders-dev"),
        ("form-host", "db.example.com"),
        ("form-database", "orders"),
        ("form-role", "tester"),
    ] {
        fill(&opened, cx, field, value);
    }
    choose(&opened, cx, Environment::Development);
    opened
}

fn fill(opened: &Opened, cx: &mut TestAppContext, field: &'static str, value: &str) {
    // The field before hears that it was left only when the next frame is drawn, which is before anybody types.
    opened.look(cx, |window, cx| window.click(field, cx));
    opened.look(cx, |window, cx| {
        window.press("secondary-a", cx);
        commit(value, window, cx);
    });
}

/// Text as an input method hands it over, in one piece.
fn commit(text: &str, window: &mut Window, cx: &mut App) {
    let input = focused(window, cx);
    let handler = ElementInputHandler::new(Default::default(), input);
    TestInput::new(handler, window).commit_text(text, cx);
}

fn focused(window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let input = window.focused_input(cx).unwrap();
    input.as_input().unwrap().clone()
}

fn choose(opened: &Opened, cx: &mut TestAppContext, environment: Environment) {
    let at = environment as usize;
    opened.look(cx, |window, cx| window.click(("form-environment", at), cx));
}

/// Goes there with the key that everybody knows, and fails if it leads nowhere near.
fn tab_to(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) {
    let id = id.into();
    for _ in 0..40 {
        window.press("tab", cx);
        assert!(window.focused(cx).is_some(), "the focus is lost");
        let there = window.try_find(id.clone());
        if there.is_some_and(|there| there.focused() == Some(true)) {
            return;
        }
    }
    panic!("no way to {id:?}");
}

/// In place of what is there.
fn paste(opened: &Opened, cx: &mut TestAppContext, field: &'static str, text: &str) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
    opened.look(cx, |window, cx| {
        window.click(field, cx);
        window.press("secondary-a", cx);
        window.press("secondary-v", cx);
    });
}

/// The text in a field.
fn value(opened: &Opened, cx: &mut TestAppContext, field: &'static str) -> String {
    opened.look(cx, |window, _| {
        let value = window.find(field).value().map(str::to_owned);
        value.unwrap_or_default()
    })
}

/// What is said there. `None` if nothing is.
fn says(opened: &Opened, cx: &mut TestAppContext, id: impl Into<ElementId>) -> Option<String> {
    let id = id.into();
    opened.look(cx, |window, _| {
        let said = window.try_find(id)?;
        said.label().map(str::to_owned)
    })
}

/// The fields that are told to be wrong, by what stands below them.
fn marked(opened: &Opened, cx: &mut TestAppContext) -> Vec<&'static str> {
    const FIELDS: [(&str, &str); 10] = [
        ("address", "form-address-note"),
        ("label", "form-label-note"),
        ("environment", "form-environment-note"),
        ("host", "form-host-note"),
        ("port", "form-port-note"),
        ("database", "form-database-note"),
        ("schema", "form-schema-note"),
        ("role", "form-role-note"),
        ("password", "form-password-note"),
        ("tls", "form-tls-note"),
    ];
    opened.look(cx, |window, _| {
        let wrong = |id| {
            let note = window.try_find(id);
            note.is_some_and(|note| note.role() == Some(Role::Alert))
        };
        let wrong = FIELDS.into_iter().filter(|(_, note)| wrong(*note));
        wrong.map(|(field, _)| field).collect()
    })
}

fn environment(opened: &Opened, cx: &mut TestAppContext) -> Option<usize> {
    opened.look(cx, |window, _| {
        (0..4usize).find(|at| {
            let choice = window.find(("form-environment", *at));
            choice.selected() == Some(true)
        })
    })
}

fn sources(opened: &Opened, cx: &mut TestAppContext) -> Vec<Arc<Source>> {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().sources().cloned().collect())
}

/// Whether this text is on the screen or in what a screen reader gets, anywhere in the window.
fn is_anywhere(text: &str, opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| {
        window.elements().iter().any(|element| {
            format!("{element:?}").contains(text)
                || [
                    element.label(),
                    element.value(),
                    element.description(),
                    element.placeholder(),
                ]
                .into_iter()
                .flatten()
                .any(|told| told.contains(text))
        })
    })
}

#[gpui_kit::test]
fn a_source_is_added_with_the_keyboard_alone_and_without_a_test(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    opened.look(cx, |window, cx| {
        tab_to("start-enter", window, cx);
        window.press("enter", cx);
    });
    opened.look(cx, |window, cx| {
        assert!(
            has_focus(window, "form-address"),
            "the cursor is in the form"
        );
        tab_to("form-label", window, cx);
        window.input("orders-dev", cx);
        window.press("tab", cx);
        assert!(has_focus(window, "group"), "which may stay empty");
        window.press("tab", cx);
        window.press("right", cx);
        window.press("right", cx);
        window.press("left", cx);
        tab_to("form-host", window, cx);
        window.input("db.example.com", cx);
        tab_to("form-database", window, cx);
        window.input("orders", cx);
        tab_to("form-role", window, cx);
        window.input("tester", cx);
        tab_to("form-save", window, cx);
        window.press("enter", cx);
    });
    let sources = sources(&opened, cx);
    assert_eq!(sources.len(), 1);
    assert_eq!(**sources[0].name, *"orders-dev");
    assert_eq!(sources[0].environment, Environment::Development);
    let SourceConfig::Postgres(stored) = &sources[0].config else {
        panic!("not PostgreSQL")
    };
    assert_eq!(*stored, config("db.example.com"));
    opened.look(cx, |window, cx| {
        assert!(has_focus(window, "form-save"), "greyed, and once is enough");
        window.press("enter", cx);
        tab_to("form-open", window, cx);
        window.press("enter", cx);
    });
    opened.look(cx, |window, _| {
        assert!(has_focus(window, "editor"));
        assert_eq!(
            window.find("editor-source").label(),
            Some("Source of this tab: orders-dev, Development")
        );
        assert!(
            window.try_find(("tab-form", 1_u64)).is_none(),
            "the form is done"
        );
    });
    assert_eq!(opened.connector.connections(), 0);
}

#[gpui_kit::test]
fn everything_in_the_form_has_a_role_and_a_name(cx: &mut TestAppContext) {
    let opened = filled(Given::new(), cx);
    opened.look(cx, |window, _| {
        for (id, role, name) in [
            ("form-address", Role::UrlInput, "Paste a URL"),
            ("form-label", Role::TextInput, "Label"),
            ("form-host", Role::TextInput, "Host"),
            ("form-port", Role::TextInput, "Port"),
            ("form-database", Role::TextInput, "Database"),
            ("form-schema", Role::TextInput, "Schema"),
            ("form-role", Role::TextInput, "Your role"),
            ("form-password", Role::PasswordInput, "Password"),
            ("form-save", Role::Button, "Save source"),
            ("form-test", Role::Button, "Test connection"),
            ("form-close", Role::Button, "Close without saving"),
        ] {
            let found = window.find(id);
            assert_eq!((found.role(), found.label()), (Some(role), Some(name)));
            assert!(found.visible(), "{id}");
        }
        let environment = window.find(("form-environment", 3usize));
        assert_eq!(environment.role(), Some(Role::RadioButton));
        assert_eq!(environment.label(), Some("Production"));
        for button in window.find_all_by_role(Role::Button) {
            assert!(button.label().is_some(), "{:?} has no name", button.path());
        }
    });
}

#[gpui_kit::test]
fn a_field_is_told_to_be_wrong_when_it_is_left_and_not_before(cx: &mut TestAppContext) {
    let opened = form(Given::new().source("orders-dev"), cx);
    for (field, nonsense, said) in [
        ("form-label", "Orders-Dev", "There is a source"),
        ("form-label", "", "Give it a label"),
        ("form-port", "54x2", "1 to 65535"),
        ("form-port", "0", "1 to 65535"),
        ("form-port", "65536", "1 to 65535"),
        ("form-host", "", "Enter the host"),
        ("form-database", "  ", "Enter the database"),
        ("form-role", "", "Enter your role"),
    ] {
        fill(&opened, cx, field, "x");
        fill(&opened, cx, field, nonsense);
        let name = field.trim_start_matches("form-");
        let is_marked = |cx: &mut _| marked(&opened, cx).contains(&name);
        assert!(!is_marked(cx), "{field} is still being typed");
        opened.look(cx, |window, cx| window.press("tab", cx));
        assert!(is_marked(cx), "{field} {nonsense:?}");
        let note = opened.look(cx, |window, _| {
            let label = window.find(field).label().unwrap().to_owned();
            assert!(label.contains(said), "a screen reader has it at the field");
            window
                .find(ElementId::Name(format!("{field}-note").into()))
                .label()
                .unwrap()
                .to_owned()
        });
        assert!(note.contains(said), "{note}");
        fill(&opened, cx, field, "1");
        assert!(!is_marked(cx), "{field} is being corrected");
    }
}

#[gpui_kit::test]
fn somebody_who_looks_into_another_window_has_not_left_the_field(cx: &mut TestAppContext) {
    let opened = form(Given::new(), cx);
    fill(&opened, cx, "form-port", "54x2");
    opened.leave_window(cx);
    assert_eq!(marked(&opened, cx), [""; 0]);
}

/// What is said at a field moves everything below it, and that while the mouse is down on it.
#[gpui_kit::test]
fn a_press_that_leaves_a_wrong_field_still_hits_what_it_aimed_at(cx: &mut TestAppContext) {
    let opened = form(Given::new(), cx);
    let staging = ("form-environment", 2usize);
    let aim = opened.look(cx, |window, cx| {
        window.click("form-label", cx);
        window.find(staging).bounds().center()
    });
    opened.look(cx, |window, cx| {
        window.pointer_down(aim, MouseButton::Left, cx);
    });
    opened.look(cx, |window, cx| {
        assert!(window.try_find("form-label-note").is_none());
        window.pointer_up(aim, MouseButton::Left, cx);
    });
    assert_eq!(marked(&opened, cx), ["label"]);
    assert_eq!(environment(&opened, cx), Some(2));
}

#[gpui_kit::test]
fn saving_tells_everything_that_is_missing_and_goes_to_the_first(cx: &mut TestAppContext) {
    let opened = form(Given::new(), cx);
    opened.look(cx, |window, cx| window.click("form-save", cx));
    assert_eq!(
        marked(&opened, cx),
        ["label", "environment", "host", "database", "role"]
    );
    opened.look(cx, |window, _| assert!(has_focus(window, "form-label")));
    assert!(sources(&opened, cx).is_empty());
}

#[gpui_kit::test]
fn prod_in_the_label_or_the_host_proposes_production(cx: &mut TestAppContext) {
    const LOCAL: usize = 0;
    const STAGING: usize = 2;
    const PRODUCTION: usize = 3;
    let opened = form(Given::new(), cx);
    assert_eq!(environment(&opened, cx), None, "nobody knows yet");
    fill(&opened, cx, "form-host", "localhost");
    assert_eq!(environment(&opened, cx), Some(LOCAL));
    fill(&opened, cx, "form-host", "db.example.com");
    assert_eq!(environment(&opened, cx), None);
    fill(&opened, cx, "form-host", "PROD-1.example.com");
    assert_eq!(environment(&opened, cx), Some(PRODUCTION));
    let why = says(&opened, cx, "form-environment-note").unwrap();
    assert!(why.contains("because the host contains “prod”"), "{why}");
    fill(&opened, cx, "form-host", "db.example.com");
    fill(&opened, cx, "form-label", "orders-production");
    assert_eq!(environment(&opened, cx), Some(PRODUCTION));
    let why = says(&opened, cx, "form-environment-note").unwrap();
    assert!(why.contains("because the label contains “prod”"), "{why}");

    choose(&opened, cx, Environment::Staging);
    assert_eq!(environment(&opened, cx), Some(STAGING));
    fill(&opened, cx, "form-label", "prod again");
    assert_eq!(
        environment(&opened, cx),
        Some(STAGING),
        "the human has chosen"
    );
    assert_eq!(says(&opened, cx, "form-environment-note"), None);
}

#[gpui_kit::test]
fn who_presses_the_proposed_environment_has_chosen_it(cx: &mut TestAppContext) {
    let opened = form(Given::new(), cx);
    fill(&opened, cx, "form-host", "localhost");
    choose(&opened, cx, Environment::Local);
    fill(&opened, cx, "form-label", "copy of prod");
    assert_eq!(environment(&opened, cx), Some(0));
}

#[gpui_kit::test]
fn tls_follows_the_host_until_the_human_chooses(cx: &mut TestAppContext) {
    let opened = form(Given::new(), cx);
    let tls = |opened: &Opened, cx: &mut TestAppContext| says(opened, cx, "form-tls").unwrap();
    assert_eq!(tls(&opened, cx), "TLS: Verify certificate and host");
    fill(&opened, cx, "form-host", "localhost");
    assert_eq!(tls(&opened, cx), "TLS: Off");
    let means = says(&opened, cx, "form-tls-means").unwrap();
    assert!(means.starts_with("Not encrypted."), "{means}");
    fill(&opened, cx, "form-host", "db.example.com");
    assert_eq!(tls(&opened, cx), "TLS: Verify certificate and host");

    opened.look(cx, |window, cx| {
        tab_to("form-tls", window, cx);
        window.press("enter", cx);
    });
    opened.look(cx, |window, cx| {
        let modes = window.find_all_by_role(Role::MenuItem);
        let names: Vec<_> = modes.iter().filter_map(|mode| mode.label()).collect();
        assert_eq!(names.len(), 4);
        assert!(names[0].starts_with("Verify certificate and host. Nobody can read along, and"));
        assert!(names[1].starts_with("Verify certificate. Nobody can read along."));
        assert!(names[2].starts_with("Encrypt only. Nobody can just read along, but"));
        assert!(names[3].starts_with("Off. Not encrypted."));
        // From the one that counts now, which is the first.
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    assert_eq!(tls(&opened, cx), "TLS: Encrypt only");
    opened.look(cx, |window, _| {
        assert!(
            has_focus(window, "form-tls"),
            "the focus is back at the button"
        );
    });
    fill(&opened, cx, "form-host", "localhost");
    assert_eq!(
        tls(&opened, cx),
        "TLS: Encrypt only",
        "the human has chosen"
    );
}

#[gpui_kit::test]
fn vietnamese_survives_in_every_field(cx: &mut TestAppContext) {
    const TEXT: &str = "Đối soát hoàn tiền";
    let opened = form(Given::new(), cx);
    let fields = [
        "form-label",
        "form-host",
        "form-database",
        "form-schema",
        "form-role",
    ];
    for field in fields {
        fill(&opened, cx, field, TEXT);
    }
    for field in fields {
        assert_eq!(value(&opened, cx, field), TEXT, "{field}");
    }
    fill(&opened, cx, "form-password", TEXT);
    choose(&opened, cx, Environment::Staging);
    opened.look(cx, |window, cx| window.click("form-save", cx));
    let stored = sources(&opened, cx).remove(0);
    assert_eq!(**stored.name, *TEXT);
    let SourceConfig::Postgres(stored) = &stored.config else {
        panic!("not PostgreSQL")
    };
    assert_eq!(stored.host, TEXT);
    assert_eq!(stored.database, TEXT);
    assert_eq!(stored.schema.as_deref(), Some(TEXT));
    assert_eq!(stored.role, TEXT);
}

/// Telex turns `Ddoosi` into `Đối` letter by letter, and nothing of it is final until the end.
#[gpui_kit::test]
fn nothing_disturbs_text_that_is_still_being_composed(cx: &mut TestAppContext) {
    let opened = form(Given::new(), cx);
    fill(&opened, cx, "form-host", "db.example.com");
    opened.look(cx, |window, cx| {
        window.click("form-label", cx);
        window.press("secondary-a", cx);
        let input = focused(window, cx);
        for text in ["D", "Đ", "Đô", "Đôi", "Đối"] {
            let handler = ElementInputHandler::new(Default::default(), input.clone());
            TestInput::new(handler, window).compose_text(None, text, None, cx);
            assert_eq!(window.find("form-label").value(), Some(text));
        }
    });
    // A result that arrives now must not replace what is being written.
    opened.look(cx, |window, _| {
        assert_eq!(window.find("form-label").value(), Some("Đối"));
    });
    opened.look(cx, |window, cx| window.press("tab", cx));
    assert_eq!(value(&opened, cx, "form-label"), "Đối", "leaving keeps it");
}

#[gpui_kit::test]
fn the_password_is_never_told_and_not_copied(cx: &mut TestAppContext) {
    const PASSWORD: &str = "tr0ub4dor";
    let opened = filled(Given::new(), cx);
    fill(&opened, cx, "form-password", PASSWORD);
    cx.write_to_clipboard(ClipboardItem::new_string("before".into()));
    opened.look(cx, |window, cx| {
        for key in ["secondary-a", "secondary-c", "secondary-x"] {
            window.press(key, cx);
        }
    });
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("before"));
    assert!(!is_anywhere(PASSWORD, &opened, cx));
    opened.look(cx, |window, cx| window.click("form-save", cx));
    assert!(!is_anywhere(PASSWORD, &opened, cx));
}

#[gpui_kit::test]
fn closing_the_form_goes_back_to_where_it_was_opened(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.look(cx, |window, cx| window.click(("source", 1u64), cx));
    opened.look(cx, |window, cx| window.click("sidebar-add", cx));
    opened.look(cx, |window, cx| {
        assert_eq!(
            window.find(("status", 0usize)).label(),
            Some("Not saved yet")
        );
        assert_eq!(window.find(("tab-form", 1_u64)).label(), Some("New source"));
        assert_eq!(window.find(("tab-form", 1_u64)).selected(), Some(true));
        window.click("form-close", cx);
    });
    opened.look(cx, |window, _| {
        assert!(has_focus(window, "pane"));
        assert!(window.try_find(("tab-form", 1_u64)).is_none());
    });
}

#[gpui_kit::test]
fn there_is_one_form_and_it_waits_while_another_tab_is_on_top(cx: &mut TestAppContext) {
    let opened = form(Given::new().source("orders-dev"), cx);
    fill(&opened, cx, "form-host", "db.example.com");
    opened.look(cx, |window, cx| window.click(("source", 1u64), cx));
    opened.look(cx, |window, cx| {
        assert!(window.try_find("form").is_none());
        window.click("sidebar-add", cx);
    });
    assert_eq!(value(&opened, cx, "form-host"), "db.example.com");
    opened.look(cx, |window, cx| window.press("ctrl-tab", cx));
    opened.look(cx, |window, cx| {
        assert!(has_focus(window, "editor"));
        window.press("ctrl-tab", cx);
    });
    assert_eq!(value(&opened, cx, "form-host"), "db.example.com");
}
