//! What is said about the source and its password once it was added.

use super::{fill, filled, says, sources, tab_to, value};
use crate::{
    support::{Given, Opened, has_focus},
    tabs::{choose, there},
};
use gpui_kit::{TestAppContext, test::TestWindowExt};
use tandem_core::{Command, SourceConfig, SourceStore};

const PASSWORD: &str = "tr0ub4dor";

fn save(opened: &Opened, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| window.click("form-save", cx));
    opened.settle(cx);
}

#[gpui_kit::test]
fn the_form_says_what_became_of_it_and_is_the_form_of_that_source_now(cx: &mut TestAppContext) {
    let opened = filled(Given::new(), cx);
    save(&opened, cx);
    let added = says(&opened, cx, "form-added").unwrap();
    assert!(
        added.starts_with("orders-dev is in the sidebar."),
        "{added}"
    );
    assert_eq!(
        says(&opened, cx, ("tab-form", 1_u64)).unwrap(),
        "orders-dev"
    );
    assert_eq!(opened.store.sources().unwrap().readable.len(), 1);
    let row = ("source", sources(&opened, cx)[0].id.number());
    opened.look(cx, |window, _| {
        assert_eq!(window.find(row).selected(), Some(true));
        assert_eq!(
            window.find(("status", 0usize)).label(),
            Some("No tab open"),
            "it is saved"
        );
        assert_eq!(window.find("form-save").label(), Some("Save changes"));
        assert_eq!(window.find("form-save").disabled(), Some(true));
    });
    fill(&opened, cx, "form-host", "other.example.com");
    save(&opened, cx);
    let changed = sources(&opened, cx);
    assert_eq!(changed.len(), 1, "it is the same one");
    let SourceConfig::Postgres(config) = &changed[0].config else {
        panic!("not PostgreSQL")
    };
    assert_eq!(config.host, "other.example.com");
    assert_eq!(says(&opened, cx, "form-added").unwrap(), "Saved.");
    opened.click("form-close", cx);
    opened.look(cx, |window, _| {
        assert!(window.try_find("form").is_none());
        assert!(window.try_find(row).is_some());
    });
}

/// Who adds five sources would have five forms to close.
#[gpui_kit::test]
fn the_form_of_an_added_source_makes_room_for_the_next_one(cx: &mut TestAppContext) {
    let opened = filled(Given::new(), cx);
    save(&opened, cx);
    opened.click("sidebar-add", cx);
    assert_eq!(value(&opened, cx, "form-label"), "");
    assert!(!there(&opened, ("tab-form", 1_u64), cx));
    assert!(there(&opened, ("tab-form", 2_u64), cx));

    // One that somebody has changed meanwhile, or opened on purpose, stays.
    let opened = filled(Given::new(), cx);
    save(&opened, cx);
    fill(&opened, cx, "form-schema", "billing");
    opened.click("sidebar-add", cx);
    assert!(there(&opened, ("tab-form", 1_u64), cx));
    let opened = Given::new().source("orders-dev").open(cx);
    opened.click(("source", 1_u64), cx);
    opened.press("secondary-1 shift-f10", cx);
    choose(&opened, "Edit…", cx);
    opened.click("sidebar-add", cx);
    assert!(there(&opened, ("tab-form", 1_u64), cx));
    assert!(there(&opened, ("tab-form", 2_u64), cx));
}

/// Who changes something and then opens a tab would lose it otherwise.
#[gpui_kit::test]
fn a_form_with_changes_stays_when_its_tab_is_opened(cx: &mut TestAppContext) {
    let opened = filled(Given::new(), cx);
    save(&opened, cx);
    fill(&opened, cx, "form-schema", "billing");
    opened.click("form-open", cx);
    opened.look(cx, |window, _| {
        assert!(has_focus(window, "editor"));
        assert!(window.try_find(("tab-form", 1_u64)).is_some());
    });
}

#[gpui_kit::test]
fn a_password_is_kept_in_the_keychain_and_it_says_so(cx: &mut TestAppContext) {
    let opened = filled(Given::new(), cx);
    fill(&opened, cx, "form-password", PASSWORD);
    assert_eq!(
        says(&opened, cx, "form-password-place").unwrap(),
        "Goes to the keychain"
    );
    save(&opened, cx);
    assert_eq!(
        says(&opened, cx, "form-password-place").unwrap(),
        "Kept in the keychain"
    );
    let id = sources(&opened, cx)[0].id;
    assert!(opened.store.has_password(id, PASSWORD));
}

#[gpui_kit::test]
fn a_keychain_that_refuses_is_told_and_can_be_asked_again(cx: &mut TestAppContext) {
    let given = Given::new();
    given.store.lock_keychain(true);
    let opened = filled(given, cx);
    fill(&opened, cx, "form-password", PASSWORD);
    save(&opened, cx);
    assert_eq!(
        says(&opened, cx, "form-password-place").unwrap(),
        "Until you quit"
    );
    let told = says(&opened, cx, "form-password-fate").unwrap();
    assert!(
        told.contains("did not let Tandem use the keychain"),
        "{told}"
    );
    opened.store.lock_keychain(false);
    opened.look(cx, |window, cx| tab_to("form-store", window, cx));
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(
        says(&opened, cx, "form-password-place").unwrap(),
        "Kept in the keychain"
    );
    opened.look(cx, |window, _| {
        assert!(window.try_find("form-store").is_none());
        assert!(has_focus(window, "form-password-row"), "its button is gone");
    });
}

#[gpui_kit::test]
fn a_disk_that_refuses_the_source_is_told(cx: &mut TestAppContext) {
    let given = Given::new();
    given.store.fill_disk(true);
    let opened = filled(given, cx);
    save(&opened, cx);
    let told = says(&opened, cx, "form-added").unwrap();
    assert!(told.contains("could not be written to the disk"), "{told}");
    assert!(opened.store.sources().unwrap().readable.is_empty());
}

/// Two labels could become the same while the form is open.
#[gpui_kit::test]
fn a_label_that_was_taken_in_the_meantime_is_told(cx: &mut TestAppContext) {
    let opened = filled(Given::new(), cx);
    let config = super::config("db.example.com");
    let other = Command::AddSource {
        name: "ORDERS-dev".into(),
        environment: tandem_core::Environment::Local,
        config: SourceConfig::Postgres(config),
        password: None,
        group: None,
    };
    opened.send(cx, other).unwrap();
    save(&opened, cx);
    assert_eq!(super::marked(&opened, cx), ["label"]);
    assert_eq!(sources(&opened, cx).len(), 1);
}

#[gpui_kit::test]
fn the_next_source_gets_an_empty_form(cx: &mut TestAppContext) {
    let opened = filled(Given::new(), cx);
    fill(&opened, cx, "form-password", PASSWORD);
    save(&opened, cx);
    opened.look(cx, |window, cx| window.click("sidebar-add", cx));
    for field in ["form-label", "form-host", "form-role", "form-address"] {
        assert_eq!(super::value(&opened, cx, field), "");
    }
    assert!(says(&opened, cx, "form-password-place").is_none());
    assert_eq!(
        says(&opened, cx, "form-tls").unwrap(),
        "TLS: Verify certificate and host"
    );
}
