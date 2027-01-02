//! What agents can do with a source, in its menu and at its row.

use super::{FIRST, SECOND, menu::entries};
use crate::{
    support::{Given, Opened},
    tabs::{assert_focus, choose, press_button, says},
};
use gpui_kit::{MouseButton, TestAppContext};
use tandem_app::strings::{agents as text, masks};
use tandem_core::{
    AgentMode, ColumnRef, Command, Environment, MaskWish, PasswordChange, RelationRef,
    SourceConfig, SourceId,
};

const DEV: SourceId = SourceId::new(1);
const PRODUCTION: SourceId = SourceId::new(2);

const OFF: &str = "Off. They do not know this source, chosen";
const TURN_OFF: &str = "Off. They do not know this source";
const DRAFT: &str = "Draft. See your tabs and results, run nothing, chosen";
const TURN_TO_DRAFT: &str = "Draft. See your tabs and results, run nothing";

fn given() -> Given {
    Given::new()
        .source("orders-dev")
        .source_of("prod-primary", Environment::Production)
        .tab(1, "refunds today", "SELECT 1")
        .listens(7433)
}

fn off_again(are_masked_again: bool) -> String {
    let (what, then) = text::off_again("orders-dev", are_masked_again);
    format!("{what} {then}")
}

/// What the menu of this source has, and it is closed again.
fn menu_of(
    opened: &Opened,
    source: (&'static str, u64),
    cx: &mut TestAppContext,
) -> Vec<(String, bool)> {
    press_button(opened, source, MouseButton::Right, cx);
    let entries = entries(opened, cx);
    opened.press("escape", cx);
    entries
}

fn choose_in(opened: &Opened, source: (&'static str, u64), entry: &str, cx: &mut TestAppContext) {
    press_button(opened, source, MouseButton::Right, cx);
    choose(opened, entry, cx);
    opened.settle(cx);
}

fn mode(opened: &Opened, source: SourceId, cx: &TestAppContext) -> AgentMode {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().agent_mode(source))
}

fn has(entries: &[(String, bool)], entry: &str) -> Option<bool> {
    let mut entries = entries.iter();
    entries
        .find(|(label, _)| label == entry)
        .map(|(_, can)| *can)
}

#[gpui_kit::test]
fn as_long_as_no_agent_can_come_the_menu_says_nothing_about_them(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    let menu = menu_of(&opened, FIRST, cx);
    assert!(
        !menu.iter().any(|(label, _)| label.contains("gents")),
        "{menu:?}"
    );
}

#[gpui_kit::test]
fn every_source_starts_at_off_and_nothing_is_hidden_then(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    for source in [FIRST, SECOND] {
        let menu = menu_of(&opened, source, cx);
        assert_eq!(has(&menu, OFF), Some(true), "{menu:?}");
        assert_eq!(has(&menu, TURN_TO_DRAFT), Some(true));
        let hide = format!("{}, {}", text::HIDE_WORK, text::LEAVES_SCHEMA);
        assert_eq!(has(&menu, &hide), Some(false), "there is nothing to hide");
        assert_eq!(has(&menu, text::SHOW_MASKED), Some(true));
    }
    assert_eq!(says(&opened, FIRST, cx).as_deref(), Some("orders-dev"));
}

#[gpui_kit::test]
fn a_source_that_agents_see_says_so_in_the_tree_and_hides_what_is_open(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    choose_in(&opened, FIRST, TURN_TO_DRAFT, cx);
    assert_eq!(mode(&opened, DEV, cx), AgentMode::Draft, "nobody asks");
    let row = format!("orders-dev, {}", text::SEEN_IN_DRAFT);
    assert_eq!(says(&opened, FIRST, cx), Some(row));
    let menu = menu_of(&opened, FIRST, cx);
    assert_eq!(has(&menu, DRAFT), Some(true), "{menu:?}");
    assert_eq!(has(&menu, TURN_OFF), Some(true));

    let shares = |opened: &Opened, cx: &TestAppContext| {
        opened
            .desk
            .read_with(cx, |desk, _| desk.workspace().policy(DEV).shares_work)
    };
    let hide = format!("{}, {}", text::HIDE_WORK, text::LEAVES_SCHEMA);
    let hidden = text::is(&hide, text::ON);
    assert!(shares(&opened, cx));
    choose_in(&opened, FIRST, &hide, cx);
    assert!(!shares(&opened, cx));
    choose_in(&opened, FIRST, &hidden, cx);
    assert!(shares(&opened, cx));
}

/// It wrote into them, and would write over what it has not seen.
#[gpui_kit::test]
fn hiding_says_that_it_does_not_reach_the_tabs_of_an_agent(cx: &mut TestAppContext) {
    let given = given().agents(&["Claude Code"]).tab(2, "", "SELECT 2");
    let opened = given.opened_by_agent().open(cx);
    for (source, is_said) in [(FIRST, None), (SECOND, Some(false))] {
        let menu = menu_of(&opened, source, cx);
        assert_eq!(has(&menu, text::THEIR_TABS), is_said, "{menu:?}");
    }
}

#[gpui_kit::test]
fn draft_on_production_asks_first_and_no_is_the_answer_of_a_key_pressed_by_accident(
    cx: &mut TestAppContext,
) {
    let opened = given().open(cx);
    choose_in(&opened, SECOND, TURN_TO_DRAFT, cx);
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Off);
    let question = "Let agents see prod-primary?";
    assert_eq!(
        says(&opened, "agents-question", cx).as_deref(),
        Some(question)
    );
    assert_focus(&opened, "agents-keep-off", cx);
    opened.press("enter", cx);
    assert_eq!(says(&opened, "agents-question", cx), None);
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Off);
    super::assert_on(&opened, SECOND, cx);

    choose_in(&opened, SECOND, TURN_TO_DRAFT, cx);
    opened.click("agents-let-in", cx);
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Draft);
    assert_eq!(says(&opened, "agents-question", cx), None);
    super::assert_on(&opened, SECOND, cx);
}

#[gpui_kit::test]
fn before_the_answer_somebody_can_look_what_is_masked(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    choose_in(&opened, SECOND, TURN_TO_DRAFT, cx);
    opened.click("agents-show-masked", cx);
    assert_eq!(says(&opened, "agents-question", cx), None);
    assert_eq!(
        says(&opened, "masks", cx),
        Some(masks::page("prod-primary"))
    );
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Off);
    // From there the same question leads on.
    opened.click("masks-let-in", cx);
    opened.click("agents-let-in", cx);
    assert_eq!(mode(&opened, PRODUCTION, cx), AgentMode::Draft);
    assert_eq!(says(&opened, "masks-off", cx), None);
}

#[gpui_kit::test]
fn a_source_that_becomes_one_of_production_is_off_again_and_somebody_is_told(
    cx: &mut TestAppContext,
) {
    let opened = given().open(cx);
    choose_in(&opened, FIRST, TURN_TO_DRAFT, cx);
    let change = opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().source(DEV).unwrap();
        Command::ChangeSource {
            source: DEV,
            name: source.name.clone(),
            environment: Environment::Production,
            config: source.config.clone(),
            password: PasswordChange::Keep,
        }
    });
    opened.send(cx, change).unwrap();
    opened.settle(cx);
    assert_eq!(mode(&opened, DEV, cx), AgentMode::Off);
    assert_eq!(says(&opened, "line-says", cx), Some(off_again(false)));
    assert_eq!(
        says(&opened, FIRST, cx).as_deref(),
        Some("orders-dev, Production")
    );
    choose_in(&opened, FIRST, TURN_TO_DRAFT, cx);
    assert!(says(&opened, "agents-question", cx).is_some());
    opened.click("agents-let-in", cx);
    assert_eq!(
        says(&opened, "agents-off", cx),
        None,
        "it is not so any more"
    );
}

/// Whoever lets agents in again must not believe that they get what they got before.
#[gpui_kit::test]
fn what_was_unmasked_is_masked_again_with_another_label_or_address_and_somebody_is_told(
    cx: &mut TestAppContext,
) {
    for is_label in [true, false] {
        for was_seen in [true, false] {
            masked_again(is_label, was_seen, cx);
        }
    }
}

fn masked_again(is_label: bool, was_seen: bool, cx: &mut TestAppContext) {
    let opened = given().open(cx);
    choose_in(&opened, FIRST, TURN_TO_DRAFT, cx);
    let email = ColumnRef {
        relation: RelationRef {
            number: Some(10),
            schema: Some("public".into()),
            name: "customers".into(),
        },
        number: Some(2),
        name: "email".into(),
    };
    let show = Command::SetMasks {
        source: DEV,
        columns: vec![(email, MaskWish::Show)],
        seen: Vec::new(),
    };
    opened.send(cx, show).unwrap();
    if !was_seen {
        // It stays unmasked as long as the source is the same one, also while agents do not see it.
        choose_in(&opened, FIRST, TURN_OFF, cx);
        opened.click("agents-off-hide", cx);
        assert_eq!(says(&opened, "line-says", cx), None);
    }
    let change = opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().source(DEV).unwrap();
        let mut config = source.config.clone();
        let environment = match is_label {
            true => Environment::Staging,
            false => source.environment,
        };
        match &mut config {
            SourceConfig::Postgres(config) if !is_label => config.port += 1,
            SourceConfig::Postgres(_) => {}
            SourceConfig::BigQuery(_) => panic!("not PostgreSQL"),
        }
        Command::ChangeSource {
            source: DEV,
            name: source.name.clone(),
            environment,
            config,
            password: PasswordChange::Keep,
        }
    });
    opened.send(cx, change).unwrap();
    opened.settle(cx);
    assert_eq!(mode(&opened, DEV, cx), AgentMode::Off);
    let expected = match was_seen {
        true => off_again(true),
        false => {
            let (what, then) = text::masked_again("orders-dev");
            format!("{what} {then}")
        }
    };
    assert_eq!(says(&opened, "line-says", cx), Some(expected));
    opened.close_window(cx);
}

#[gpui_kit::test]
fn off_says_what_cannot_be_taken_back_until_somebody_has_read_it(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    choose_in(&opened, FIRST, TURN_TO_DRAFT, cx);
    assert_eq!(says(&opened, "agents-off", cx), None);
    choose_in(&opened, FIRST, TURN_OFF, cx);
    assert_eq!(mode(&opened, DEV, cx), AgentMode::Off);
    assert_eq!(says(&opened, "line-says", cx), Some(off_again(false)));
    opened.click("agents-off-hide", cx);
    assert_eq!(says(&opened, "agents-off", cx), None);
}

/// Otherwise somebody chooses, and the file on the disk says something else after the next start.
#[gpui_kit::test]
fn while_the_rules_cannot_be_read_there_is_nothing_to_choose(cx: &mut TestAppContext) {
    let opened = given().agents_not_readable().open(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    let menu = entries(&opened, cx);
    assert!(
        !menu
            .iter()
            .any(|(label, _)| label.starts_with("Draft") || label == text::SHOW_MASKED),
        "{menu:?}"
    );
    let (what, then) = text::not_readable();
    for words in [what, then] {
        assert_eq!(has(&menu, &words), Some(false), "{menu:?}");
    }
}

#[gpui_kit::test]
fn the_keyboard_alone_turns_it_on_and_off(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.press("secondary-1 shift-f10", cx);
    let at = entries(&opened, cx);
    let at = at.iter().filter(|(_, can)| *can);
    let at = at.map(|(label, _)| label.as_str()).collect::<Vec<_>>();
    let to = at.iter().position(|label| *label == TURN_TO_DRAFT).unwrap();
    for _ in 0..=to {
        opened.press("down", cx);
    }
    opened.press("enter", cx);
    assert_eq!(mode(&opened, DEV, cx), AgentMode::Draft);
    super::assert_on(&opened, FIRST, cx);
}
