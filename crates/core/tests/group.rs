//! The name of a group comes from a field that a human typed or pasted into, or from a file.
#![cfg(test)]

use proptest::prelude::*;
use tandem_core::*;

fn name(typed: &str) -> GroupName {
    GroupName::new(typed).unwrap()
}

#[test]
fn what_cannot_be_a_name_says_why() {
    for empty in ["", " ", "\n", "\t \u{a0}"] {
        assert_eq!(GroupName::new(empty), Err(BadGroupName::Empty), "{empty:?}");
    }
    // A line break, no width, text that turns around, a space that is none, and a blank letter.
    for hidden in ['\n', '\r', '\u{200b}', '\u{202e}', '\u{a0}', '\u{3164}'] {
        assert_eq!(
            GroupName::new(&format!("pr{hidden}od")),
            Err(BadGroupName::HiddenCharacter(hidden))
        );
    }
    let longest = "ế".repeat(GroupName::MOST);
    assert_eq!(name(&longest).as_str(), longest, "characters, not bytes");
    assert_eq!(GroupName::new(&(longest + "x")), Err(BadGroupName::TooLong));
}

#[test]
fn a_name_keeps_its_spelling_and_loses_the_space_around_it() {
    assert_eq!(name("  Khách hàng A \n").as_str(), "Khách hàng A");
}

#[test]
fn case_and_the_way_an_accent_is_typed_make_no_other_group() {
    assert!(name("Prod").is_same(&name("PROD")));
    assert!(name("ĐƠN HÀNG").is_same(&name("đơn hàng")));
    assert!(name("ΟΔΟΣ").is_same(&name("οδοσ")));
    assert!(!name("prod").is_same(&name("prod 2")));
    assert_ne!(name("Prod"), name("prod"), "another spelling is a change");
    // Composed, and a letter with two marks behind it.
    assert_eq!(name("test\u{1ebf}"), name("teste\u{302}\u{301}"));
}

/// Sources of the first version were written without this field.
#[test]
fn a_source_from_before_has_no_group() {
    let json = r#"{"id":1,"name":"shop","environment":"Local","password":"NotGiven","config":{"Postgres":{"host":"localhost","port":5432,"database":"shop","role":"reader","schema":null,"tls":"Off","authority":null}}}"#;
    let source: Source = serde_json::from_str(json).unwrap();
    assert_eq!(source.group, None);
}

proptest! {
    /// Otherwise a group would be another one after a restart.
    #[test]
    fn a_name_comes_back_as_it_was(typed in any::<String>()) {
        if let Ok(name) = GroupName::new(&typed) {
            prop_assert_eq!(GroupName::new(name.as_str()), Ok(name.clone()));
            let json = serde_json::to_string(&name).unwrap();
            prop_assert_eq!(serde_json::from_str::<GroupName>(&json).unwrap(), name);
        }
    }
}
