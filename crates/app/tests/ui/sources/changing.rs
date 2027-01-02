//! The form of a source that is there already, and of a copy. What becomes of the password is half of it.

use super::{
    address::draft, choose, config, fill, is_anywhere, marked, paste, says, sources, tab_to, value,
};
use crate::{
    sidebar::{FIRST, menu},
    support::{Given, Opened, has_focus},
    tabs::{self, assert_focus, press_button},
};
use gpui_kit::{ElementId, MouseButton, TestAppContext, test::TestWindowExt};
use tandem_core::{
    ConnectCause, Environment, InstanceLink, InstanceName, PasswordState, SessionState, Source,
    SourceConfig, SourceId, SourceStore, Way,
};
use tandem_testkit::{connect_error, script};

const SOURCE: SourceId = SourceId::new(1);
const PASSWORD: &str = "pa55-of-nobody";
const OTHER: &str = "tr0ub4dor";
const WAS_FOR: &str = "The stored password was for tester on localhost:5432.";
const FORM: (&str, u64) = ("tab-form", 1);

fn given() -> Given {
    let given = Given::new()
        .source("billing-replica")
        .password(PASSWORD)
        .tab(1, "check order 8841", "SELECT 1")
        .tab(1, "payments", "SELECT 2");
    given.connector.demand_password(PASSWORD);
    given
}

/// The form that changes the first source.
fn changing(given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Edit…", cx);
    opened
}

fn save(opened: &Opened, cx: &mut TestAppContext) {
    opened.click("form-save", cx);
    opened.settle(cx);
}

fn test(opened: &Opened, cx: &mut TestAppContext) {
    opened.click("form-test", cx);
    opened.settle(cx);
}

fn is_off(id: &'static str, opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| window.find(id).disabled() == Some(true))
}

fn placeholder(opened: &Opened, cx: &mut TestAppContext) -> String {
    opened.look(cx, |window, _| {
        let password = window.find("form-password");
        password.placeholder().unwrap().to_owned()
    })
}

fn state(opened: &Opened, cx: &mut TestAppContext) -> PasswordState {
    sources(opened, cx)[0].password
}

/// Leaves the field that has the focus.
fn leave(opened: &Opened, cx: &mut TestAppContext) {
    opened.press("tab", cx);
}

/// The sentence of the line above the form.
fn line(opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    opened.look(cx, |window, _| {
        window.try_find("form-saved")?;
        let line = window.within("form-saved");
        Some(line.find("line-says").label()?.to_owned())
    })
}

#[gpui_kit::test]
fn the_form_has_everything_but_the_password(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    assert_eq!(says(&opened, cx, FORM).unwrap(), "billing-replica");
    for (field, stored) in [
        ("form-label", "billing-replica"),
        ("form-host", "localhost"),
        ("form-port", "5432"),
        ("form-database", "orders"),
        ("form-schema", ""),
        ("form-role", "tester"),
    ] {
        assert_eq!(value(&opened, cx, field), stored, "{field}");
    }
    assert_eq!(placeholder(&opened, cx), "Stored. Type to replace it");
    assert_eq!(
        says(&opened, cx, "form-password-place").unwrap(),
        "Kept in the keychain"
    );
    assert_eq!(
        says(&opened, cx, "form-password").unwrap(),
        "Password, stored in the keychain, type to replace it"
    );
    assert!(is_off("form-save", &opened, cx));
    assert_eq!(
        says(&opened, cx, "form-unchanged").unwrap(),
        "Nothing is changed yet."
    );
    assert_eq!(says(&opened, cx, "form-close").unwrap(), "Close");
    assert!(!is_anywhere(PASSWORD, &opened, cx));
    assert_focus(&opened, "form-label", cx);
    // Enter would save, and there is nothing to save.
    opened.press("enter", cx);
    assert!(line(&opened, cx).is_none() && says(&opened, cx, "form-added").is_none());
}

#[gpui_kit::test]
fn changes_apply_where_the_source_is_and_nothing_connects(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    fill(&opened, cx, "form-label", "billing-primary");
    choose(&opened, cx, Environment::Production);
    fill(&opened, cx, "form-schema", "billing");
    assert_eq!(
        says(&opened, cx, "form-close").unwrap(),
        "Close without saving"
    );
    save(&opened, cx);
    let source = sources(&opened, cx).remove(0);
    assert_eq!(source.id, SOURCE);
    assert_eq!(**source.name, *"billing-primary");
    assert_eq!(source.environment, Environment::Production);
    let SourceConfig::Postgres(config) = &source.config else {
        panic!("not PostgreSQL")
    };
    assert_eq!(config.schema.as_deref(), Some("billing"));
    assert_eq!(source.password, PasswordState::InKeychain, "it stays");
    assert_eq!(opened.store.sources().unwrap().readable[0], *source);
    assert_eq!(says(&opened, cx, FORM).unwrap(), "billing-primary");
    assert_eq!(says(&opened, cx, "form-added").unwrap(), "Saved.");
    assert!(is_off("form-save", &opened, cx));
    assert_eq!(opened.connector.connections(), 0);
    opened.click("form-close", cx);
    assert_focus(&opened, "pane", cx);
    assert!(!tabs::there(&opened, FORM, cx));
}

#[gpui_kit::test]
fn the_keys_alone_change_a_source(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.press("secondary-1 shift-f10 down down down enter", cx);
    assert_focus(&opened, "form-label", cx);
    opened.look(cx, |window, cx| {
        window.press("secondary-a", cx);
        window.input("billing-primary", cx);
        tab_to("form-save", window, cx);
    });
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(**sources(&opened, cx)[0].name, *"billing-primary");
    // Save is greyed now, and the Tab key goes on from there.
    assert_focus(&opened, "form-save", cx);
    opened.press("enter", cx);
    opened.look(cx, |window, cx| tab_to("form-close", window, cx));
}

#[gpui_kit::test]
fn enter_in_a_field_saves(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    fill(&opened, cx, "form-label", "billing-primary");
    opened.press("enter", cx);
    assert_eq!(**sources(&opened, cx)[0].name, *"billing-primary");
    assert_focus(&opened, "form-label", cx);
}

#[gpui_kit::test]
fn what_is_changed_back_is_not_changed(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    for (field, other, stored) in [
        ("form-label", "x", "billing-replica"),
        // For a server it is the same name.
        ("form-host", "db.example.com", "LocalHost "),
        ("form-port", "5433", "5432"),
        ("form-schema", "billing", ""),
    ] {
        fill(&opened, cx, field, other);
        assert!(!is_off("form-save", &opened, cx), "{field}");
        fill(&opened, cx, field, stored);
        assert!(is_off("form-save", &opened, cx), "{field}");
    }
}

/// The form does not show it. So saving something else must not lose it, and another host must not stay Google's.
#[gpui_kit::test]
fn a_source_stays_the_instance_that_it_was_found_by(cx: &mut TestAppContext) {
    let link = InstanceLink {
        name: InstanceName::CloudSql {
            project: "shop-dev".into(),
            region: "asia-southeast1".into(),
            instance: "billing-db".into(),
        },
        id: Some("2026-11-03T09:00:00Z".into()),
        way: Way::Private,
        certificate: None,
    };
    let instance = |source: &Source| match &source.config {
        SourceConfig::Postgres(config) => config.instance.as_deref().cloned(),
        SourceConfig::BigQuery(_) => None,
    };
    let given = Given::new()
        .source("billing-replica")
        .password(PASSWORD)
        .instance(link.clone());
    given.connector.demand_password(PASSWORD);
    let opened = changing(given, cx);
    assert!(is_off("form-save", &opened, cx));
    fill(&opened, cx, "form-schema", "billing");
    save(&opened, cx);
    assert!(is_off("form-save", &opened, cx));
    let source = sources(&opened, cx).remove(0);
    assert_eq!(instance(&source), Some(link.clone()));
    assert_eq!(source.password, PasswordState::InKeychain);
    test(&opened, cx);
    assert!(says(&opened, cx, "form-connected").is_some());

    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Copy…", cx);
    save(&opened, cx);
    let copy = sources(&opened, cx).remove(1);
    assert_eq!(copy.config, source.config);

    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Edit…", cx);
    fill(&opened, cx, "form-host", "db.example.com");
    leave(&opened, cx);
    assert!(
        says(&opened, cx, "form-password-fate")
            .unwrap()
            .starts_with(WAS_FOR)
    );
    save(&opened, cx);
    let source = sources(&opened, cx).remove(0);
    assert_eq!(source.password, PasswordState::NotGiven);
    let typed = InstanceLink {
        way: Way::ByHand,
        ..link
    };
    assert_eq!(instance(&source), Some(typed));
}

/// On the way from one host to the next there is always another one, so it is told when the field is left.
#[gpui_kit::test]
fn another_host_port_or_role_forgets_the_password_and_says_so_before(cx: &mut TestAppContext) {
    let elsewhere = "Tandem does not send it to another server. Saving forgets it.";
    let another = "Tandem does not send it for another role. Saving forgets it.";
    let opened = changing(given(), cx);
    for (field, other, stored, why) in [
        ("form-host", "db.example.com", "localhost", elsewhere),
        ("form-port", "5433", "5432", elsewhere),
        ("form-role", "somebody", "tester", another),
    ] {
        fill(&opened, cx, field, other);
        assert_eq!(placeholder(&opened, cx), "Stored. Type to replace it");
        assert!(says(&opened, cx, "form-password-fate").is_none(), "{field}");
        leave(&opened, cx);
        assert_eq!(placeholder(&opened, cx), "~/.pgpass is used if empty");
        assert_eq!(
            says(&opened, cx, "form-password-fate").unwrap(),
            format!("{WAS_FOR} {why}")
        );
        assert!(says(&opened, cx, "form-password-place").is_none());
        assert_eq!(
            says(&opened, cx, "form-untested").unwrap(),
            "You can save without testing. Nothing connects until you use the source."
        );
        // At once, because nothing is lost any more.
        fill(&opened, cx, field, stored);
        assert_eq!(placeholder(&opened, cx), "Stored. Type to replace it");
        assert!(says(&opened, cx, "form-password-fate").is_none(), "{field}");
    }
    assert_eq!(state(&opened, cx), PasswordState::InKeychain);

    fill(&opened, cx, "form-host", "db.example.com");
    leave(&opened, cx);
    save(&opened, cx);
    assert_eq!(state(&opened, cx), PasswordState::NotGiven);
    assert!(!opened.store.has_any_password(SOURCE));
    assert_eq!(
        line(&opened, cx).unwrap(),
        "Saved. Tandem has no password for billing-replica now. It asks when you use the source."
    );
    assert!(
        says(&opened, cx, "form-added").is_none(),
        "nothing is said twice"
    );
}

/// A press on a button leaves the cursor where it is, so nobody has said it yet.
#[gpui_kit::test]
fn who_presses_save_at_once_is_told_first(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    fill(&opened, cx, "form-host", "db.example.com");
    save(&opened, cx);
    assert_eq!(state(&opened, cx), PasswordState::InKeychain);
    assert!(
        says(&opened, cx, "form-password-fate")
            .unwrap()
            .starts_with(WAS_FOR)
    );
    assert_focus(&opened, "form-password", cx);
    save(&opened, cx);
    assert_eq!(state(&opened, cx), PasswordState::NotGiven);
}

/// What was fine on one computer would send everything in the open.
#[gpui_kit::test]
fn tls_follows_the_host_if_nobody_has_chosen_it(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    let tls = |cx: &mut TestAppContext| says(&opened, cx, "form-tls").unwrap();
    assert_eq!(tls(cx), "TLS: Off");
    fill(&opened, cx, "form-host", "db.example.com");
    assert_eq!(tls(cx), "TLS: Verify certificate and host");
    fill(&opened, cx, "form-host", "localhost");
    assert!(is_off("form-save", &opened, cx));

    opened.look(cx, |window, cx| tab_to("form-tls", window, cx));
    opened.press("enter", cx);
    opened.press("up enter", cx);
    assert_eq!(tls(cx), "TLS: Encrypt only");
    save(&opened, cx);
    fill(&opened, cx, "form-host", "db.example.com");
    assert_eq!(tls(cx), "TLS: Encrypt only", "the human has chosen");
}

#[gpui_kit::test]
fn a_field_that_is_empty_leads_nowhere_yet(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    for field in ["form-host", "form-port", "form-role"] {
        fill(&opened, cx, field, "");
        leave(&opened, cx);
        assert!(says(&opened, cx, "form-password-fate").is_none(), "{field}");
    }
    assert_eq!(marked(&opened, cx), ["host", "port", "role"]);
}

#[gpui_kit::test]
fn a_new_password_is_for_what_stands_in_the_form(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    fill(&opened, cx, "form-password", OTHER);
    fill(&opened, cx, "form-host", "db.example.com");
    leave(&opened, cx);
    assert!(says(&opened, cx, "form-password-fate").is_none());
    assert_eq!(
        says(&opened, cx, "form-password-place").unwrap(),
        "Goes to the keychain"
    );
    opened.connector.demand_password(OTHER);
    test(&opened, cx);
    assert!(says(&opened, cx, "form-connected").is_some());
    save(&opened, cx);
    assert!(opened.store.has_password(SOURCE, OTHER));
    assert_eq!(state(&opened, cx), PasswordState::InKeychain);
    assert_eq!(placeholder(&opened, cx), "Stored. Type to replace it");
    assert_eq!(says(&opened, cx, "form-added").unwrap(), "Saved.");
    assert!(!is_anywhere(OTHER, &opened, cx));
    // The field is empty again, so the next save sends nothing twice.
    assert!(is_off("form-save", &opened, cx));
}

#[gpui_kit::test]
fn emptying_the_field_brings_the_stored_one_back(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    fill(&opened, cx, "form-password", OTHER);
    assert!(!is_off("form-save", &opened, cx));
    assert!(says(&opened, cx, "form-forget").is_none());
    opened.press("secondary-a backspace", cx);
    assert!(is_off("form-save", &opened, cx));
    assert_eq!(
        says(&opened, cx, "form-password-place").unwrap(),
        "Kept in the keychain"
    );
}

#[gpui_kit::test]
fn a_password_in_an_address_is_the_new_one(cx: &mut TestAppContext) {
    let given = given();
    let address = format!("postgres://tester:{OTHER}@db.example.com/orders");
    let found = draft(config("db.example.com"), Some(OTHER));
    given.connector.on_address(&address, found);
    let opened = changing(given, cx);
    paste(&opened, cx, "form-address", &address);
    opened.settle(cx);
    assert_eq!(value(&opened, cx, "form-host"), "db.example.com");
    assert_eq!(
        value(&opened, cx, "form-label"),
        "billing-replica",
        "it is theirs"
    );
    assert!(says(&opened, cx, "form-password-fate").is_none());
    save(&opened, cx);
    assert!(opened.store.has_password(SOURCE, OTHER));
    assert_eq!(value(&opened, cx, "form-address"), "");
}

#[gpui_kit::test]
fn an_address_without_one_says_what_becomes_of_the_stored_one(cx: &mut TestAppContext) {
    let given = given();
    let address = "postgres://tester@db.example.com/orders";
    let found = draft(config("db.example.com"), None);
    given.connector.on_address(address, found);
    let opened = changing(given, cx);
    paste(&opened, cx, "form-address", address);
    opened.settle(cx);
    assert!(
        says(&opened, cx, "form-password-fate")
            .unwrap()
            .starts_with(WAS_FOR)
    );
}

#[gpui_kit::test]
fn the_password_can_be_forgotten_and_that_can_be_taken_back(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    opened.look(cx, |window, cx| tab_to("form-forget", window, cx));
    opened.press("enter", cx);
    assert_eq!(
        says(&opened, cx, "form-password-fate").unwrap(),
        "Saving forgets the stored password. Then Tandem looks in ~/.pgpass, and asks when you use the source."
    );
    assert!(opened.store.has_password(SOURCE, PASSWORD), "not before");
    assert_focus(&opened, "form-keep-password", cx);
    opened.press("enter", cx);
    assert!(is_off("form-save", &opened, cx));
    assert_focus(&opened, "form-forget", cx);

    opened.click("form-forget", cx);
    save(&opened, cx);
    assert!(!opened.store.has_any_password(SOURCE));
    assert_eq!(state(&opened, cx), PasswordState::NotGiven);
    assert_eq!(
        line(&opened, cx).unwrap(),
        "Saved. Tandem has no password for billing-replica now. It asks when you use the source."
    );
    // A new one ends what the line says.
    fill(&opened, cx, "form-password", OTHER);
    save(&opened, cx);
    assert!(line(&opened, cx).is_none());
    assert_eq!(says(&opened, cx, "form-added").unwrap(), "Saved.");
}

/// The stored password goes only to the server and the role that it was stored for.
#[gpui_kit::test]
fn the_test_uses_the_stored_password_only_for_the_same_login(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    fill(&opened, cx, "form-database", "billing");
    test(&opened, cx);
    assert!(says(&opened, cx, "form-connected").is_some());

    fill(&opened, cx, "form-host", "db.example.com");
    test(&opened, cx);
    assert_eq!(
        says(&opened, cx, "form-password-note").unwrap(),
        "PostgreSQL did not let tester in. Type the password for this server. The stored one was not sent: it was for \
         tester on localhost:5432."
    );
    assert!(
        says(&opened, cx, "form-password-fate").is_none(),
        "nothing is said twice"
    );
    assert_eq!(
        says(&opened, cx, "form-failed").unwrap(),
        "Login refused. You can save the source anyway, then Tandem asks when you use it."
    );
    assert_focus(&opened, "form-password", cx);

    fill(&opened, cx, "form-host", "localhost");
    opened.connector.demand_password(OTHER);
    test(&opened, cx);
    let said = says(&opened, cx, "form-password-note").unwrap();
    assert!(
        said.starts_with("PostgreSQL refused the password that Tandem has for tester."),
        "{said}"
    );
    opened.click("form-forget", cx);
    test(&opened, cx);
    let said = says(&opened, cx, "form-password-note").unwrap();
    assert!(
        said.starts_with("PostgreSQL did not let tester in. Type the password. One in"),
        "{said}"
    );
    assert_eq!(
        state(&opened, cx),
        PasswordState::InKeychain,
        "a test changes nothing"
    );
}

#[gpui_kit::test]
fn a_connection_from_before_is_told_and_can_be_closed(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    let session = |tab: u64, cx: &mut TestAppContext| menu::session(tab, &opened, cx);
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    opened.press("ctrl-tab secondary-enter", cx);
    opened.settle(cx);
    assert_eq!(opened.connector.open_sessions(), 2);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Edit…", cx);
    fill(&opened, cx, "form-label", "billing");
    save(&opened, cx);
    assert!(
        line(&opened, cx).is_none(),
        "they lead where the source does"
    );

    fill(&opened, cx, "form-database", "billing");
    save(&opened, cx);
    assert_eq!(
        line(&opened, cx).unwrap(),
        "Saved. 2 tabs still have a connection from before. Their next run opens a new one by itself."
    );
    assert_eq!(session(1001, cx), Some(SessionState::Outdated));
    opened.look(cx, |window, cx| tab_to("form-connections", window, cx));
    assert_eq!(
        says(&opened, cx, "form-connections").unwrap(),
        "Close both connections"
    );
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(opened.connector.open_sessions(), 0);
    assert!(line(&opened, cx).is_none());
    assert_focus(&opened, "form", cx);
}

#[gpui_kit::test]
fn a_password_that_stayed_in_the_keychain_is_told_with_its_account(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    opened.store.lock_keychain(true);
    opened.click("form-forget", cx);
    save(&opened, cx);
    let program = match cfg!(target_os = "macos") {
        true => "Keychain Access",
        false => "Passwords and Keys",
    };
    let left = format!(
        "The old password is still in the keychain. Tandem does not use it. Delete it in {program}: entry “Tandem”, \
         account 3f00c9/source_1."
    );
    assert_eq!(line(&opened, cx).unwrap(), format!("Saved. {left}"));
    opened.look(cx, |window, cx| tab_to("form-account", window, cx));
    opened.press("enter", cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("3f00c9/source_1"));
    assert_eq!(says(&opened, cx, "form-account").unwrap(), "Copied");

    opened.look(cx, |window, cx| tab_to("form-saved-hide", window, cx));
    opened.press("enter", cx);
    assert!(line(&opened, cx).is_none());
    assert_focus(&opened, "form", cx);
    // Whoever opens the form again has not read it there.
    opened.click("form-close", cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Edit…", cx);
    assert_eq!(line(&opened, cx).unwrap(), left);
    // The next one takes its place.
    opened.store.lock_keychain(false);
    fill(&opened, cx, "form-password", OTHER);
    save(&opened, cx);
    assert!(line(&opened, cx).is_none());
    assert!(opened.store.has_password(SOURCE, OTHER));
}

#[gpui_kit::test]
fn what_the_disk_refused_can_be_saved_again(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    opened.store.fill_disk(true);
    fill(&opened, cx, "form-label", "billing-primary");
    save(&opened, cx);
    let told = says(&opened, cx, "form-added").unwrap();
    assert!(told.contains("could not be written to the disk"), "{told}");
    opened.store.fill_disk(false);
    save(&opened, cx);
    assert_eq!(says(&opened, cx, "form-added").unwrap(), "Saved.");
    assert_eq!(
        **opened.store.sources().unwrap().readable[0].name,
        *"billing-primary"
    );
    assert!(is_off("form-save", &opened, cx));
}

#[gpui_kit::test]
fn a_source_has_one_form_and_a_new_one_has_its_own(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    fill(&opened, cx, "form-label", "half done");
    opened.click("sidebar-add", cx);
    assert_eq!(value(&opened, cx, "form-label"), "");
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Edit…", cx);
    assert_eq!(value(&opened, cx, "form-label"), "half done");
    assert_eq!(says(&opened, cx, FORM).unwrap(), "billing-replica");
    assert_eq!(
        says(&opened, cx, ("tab-form", 2_u64)).unwrap(),
        "New source"
    );
    assert!(!tabs::there(&opened, ("tab-form", 3_u64), cx));
    // Closing one leaves the other.
    opened.click("form-close", cx);
    assert!(!tabs::there(&opened, FORM, cx));
    assert!(tabs::there(&opened, ("tab-form", 2_u64), cx));
}

#[gpui_kit::test]
fn a_copy_has_everything_but_the_password(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Copy…", cx);
    assert_eq!(value(&opened, cx, "form-label"), "billing-replica copy");
    assert_eq!(value(&opened, cx, "form-host"), "localhost");
    assert_eq!(placeholder(&opened, cx), "~/.pgpass is used if empty");
    assert_eq!(
        says(&opened, cx, "form-password-fate").unwrap(),
        "A copy starts without a password, so that none goes to another server by mistake."
    );
    assert!(says(&opened, cx, "form-password-place").is_none());
    assert_focus(&opened, "form-label", cx);
    // It is selected, because nobody keeps this label.
    opened.look(cx, |window, cx| window.input("billing-copy", cx));
    assert_eq!(value(&opened, cx, "form-label"), "billing-copy");
    save(&opened, cx);
    let sources = sources(&opened, cx);
    assert_eq!(sources.len(), 2);
    assert_eq!(**sources[1].name, *"billing-copy");
    assert_eq!(sources[1].config, sources[0].config);
    assert_eq!(sources[1].password, PasswordState::NotGiven);
    assert!(!opened.store.has_any_password(sources[1].id));
    assert!(opened.store.has_password(SOURCE, PASSWORD));
    assert!(
        says(&opened, cx, "form-password-fate").is_none(),
        "it is a copy no more"
    );
}

#[gpui_kit::test]
fn a_second_copy_gets_a_label_of_its_own(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("billing")
        .source("Billing copy")
        .open(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Copy…", cx);
    assert_eq!(value(&opened, cx, "form-label"), "billing copy 2");
}

#[gpui_kit::test]
fn the_question_for_a_password_leads_to_the_role(cx: &mut TestAppContext) {
    let given = given();
    given.connector.demand_password(OTHER);
    let opened = given.open(cx);
    opened.press("secondary-enter", cx);
    opened.settle(cx);
    opened.look(cx, |window, cx| tab_to("password-settings", window, cx));
    opened.press("enter", cx);
    assert_focus(&opened, "form-label", cx);
    assert_eq!(says(&opened, cx, FORM).unwrap(), "billing-replica");
    // The run goes on with what is typed here.
    fill(&opened, cx, "form-password", OTHER);
    save(&opened, cx);
    assert_eq!(opened.connector.open_sessions(), 1);
    assert_focus(&opened, "form-password", cx);
}

#[gpui_kit::test]
fn a_failure_to_connect_leads_to_the_settings(cx: &mut TestAppContext) {
    for (cause, helps) in [
        (ConnectCause::UnknownHost, true),
        (ConnectCause::ClosedPort, true),
        (ConnectCause::UnknownDatabase, true),
        (ConnectCause::UntrustedCertificate, true),
        (ConnectCause::NoFreeSlot, false),
        (ConnectCause::Other, false),
    ] {
        let words = format!("{cause:?}");
        let given = given();
        given
            .connector
            .on_connect(script().fail(connect_error(cause)));
        let opened = given.open(cx);
        opened.press("secondary-enter", cx);
        opened.settle(cx);
        assert!(tabs::there(&opened, "error", cx));
        assert_eq!(tabs::there(&opened, "error-settings", cx), helps, "{words}");
        if helps {
            opened.click("error-settings", cx);
            assert_eq!(says(&opened, cx, FORM).unwrap(), "billing-replica");
            assert_focus(&opened, "form-label", cx);
        }
        cx.quit();
    }
}

/// Nothing of a form may stay behind, also if somebody is writing in it.
#[gpui_kit::test]
fn the_form_goes_with_its_source_and_the_focus_goes_on(cx: &mut TestAppContext) {
    let opened = changing(given(), cx);
    let remove = tandem_core::Command::RemoveSource {
        source: SOURCE,
        leave_password: false,
    };
    opened.send(cx, remove).unwrap();
    opened.settle(cx);
    assert!(!tabs::there(&opened, FORM, cx));
    opened.look(cx, |window, cx| {
        assert!(window.focused(cx).is_some());
        assert!(!has_focus(window, ElementId::from("sidebar-add")));
    });
}

// ---------------------------------------------------------------- production

/// Which one is chosen in the form, and why if nobody has chosen it.
fn environment(opened: &Opened, cx: &mut TestAppContext) -> (Option<usize>, Option<String>) {
    let because = says(opened, cx, "form-environment-note");
    (super::environment(opened, cx), because)
}

const LOCAL: usize = Environment::Local as usize;
const PRODUCTION: usize = Environment::Production as usize;

fn because(field: &str) -> Option<String> {
    Some(format!(
        "Production, because the {field} contains “prod”. Its tabs carry the edge and the word. Choose another if \
         this is wrong."
    ))
}

/// A source that is local, and the form that changes or copies it.
fn local(name: &str, what: &str, cx: &mut TestAppContext) -> Opened {
    let opened = Given::new().source_of(name, Environment::Local).open(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, what, cx);
    assert_eq!(environment(&opened, cx), (Some(LOCAL), None));
    opened
}

#[gpui_kit::test]
fn who_copies_or_changes_a_source_to_production_is_told_and_gets_it(cx: &mut TestAppContext) {
    for what in ["Copy…", "Edit…"] {
        for (field, value, name) in [
            ("form-host", "prod-1.example.com", "host"),
            ("form-label", "billing PROD", "label"),
        ] {
            let opened = local("billing", what, cx);
            fill(&opened, cx, field, value);
            let proposed = (Some(PRODUCTION), because(name));
            assert_eq!(environment(&opened, cx), proposed, "{what} {field}");
            save(&opened, cx);
            let saved = sources(&opened, cx).pop().unwrap();
            assert_eq!(saved.environment, Environment::Production, "{what} {field}");
            assert_eq!(environment(&opened, cx), (Some(PRODUCTION), None));
        }
    }
}

#[gpui_kit::test]
fn an_address_that_leads_to_production_counts_too(cx: &mut TestAppContext) {
    let opened = local("billing", "Edit…", cx);
    let address = "postgres://tester@prod-1.example.com/orders";
    opened
        .connector
        .on_address(address, draft(config("prod-1.example.com"), None));
    paste(&opened, cx, "form-address", address);
    opened.settle(cx);
    assert_eq!(
        environment(&opened, cx),
        (Some(PRODUCTION), because("host"))
    );
}

/// Who calls a source that is local "prod" has said so on purpose.
#[gpui_kit::test]
fn what_said_prod_before_proposes_nothing(cx: &mut TestAppContext) {
    for what in ["Copy…", "Edit…"] {
        let opened = local("copy of prod", what, cx);
        for (field, value) in [
            ("form-port", "5433"),
            ("form-host", "db.example.com"),
            ("form-label", "another prod"),
        ] {
            fill(&opened, cx, field, value);
            assert_eq!(environment(&opened, cx), (Some(LOCAL), None), "{field}");
        }
        // That is news, whatever the label says.
        fill(&opened, cx, "form-host", "prod-1.example.com");
        assert_eq!(
            environment(&opened, cx),
            (Some(PRODUCTION), because("host"))
        );
    }
}

#[gpui_kit::test]
fn who_has_chosen_keeps_what_they_chose(cx: &mut TestAppContext) {
    let opened = local("billing", "Edit…", cx);
    choose(&opened, cx, Environment::Local);
    fill(&opened, cx, "form-host", "prod-1.example.com");
    assert_eq!(environment(&opened, cx), (Some(LOCAL), None));
    save(&opened, cx);
    // And that was on purpose, also for the next change in the same form.
    fill(&opened, cx, "form-port", "5433");
    assert_eq!(environment(&opened, cx), (Some(LOCAL), None));
    save(&opened, cx);
    assert_eq!(sources(&opened, cx)[0].environment, Environment::Local);
}

#[gpui_kit::test]
fn nothing_leaves_production_by_itself(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source_of("billing prod", Environment::Production)
        .open(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Edit…", cx);
    fill(&opened, cx, "form-label", "billing");
    fill(&opened, cx, "form-host", "localhost");
    assert_eq!(environment(&opened, cx), (Some(PRODUCTION), None));
}

/// The source was local all the time.
#[gpui_kit::test]
fn a_host_that_is_changed_back_proposes_nothing_any_more(cx: &mut TestAppContext) {
    let opened = local("billing", "Edit…", cx);
    fill(&opened, cx, "form-host", "prod-1.example.com");
    fill(&opened, cx, "form-host", "localhost");
    assert_eq!(environment(&opened, cx), (Some(LOCAL), None));
    assert!(is_off("form-save", &opened, cx));
}
