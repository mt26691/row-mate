//! Tests over the whole list of commands. A new screen is covered as soon as it is in `all`.

use super::*;
use gpui_kit::{Keystroke, TestAppContext};
use std::collections::HashSet;

gpui_kit::actions!(tandem_tests, [Planted, Other]);

fn command(id: &'static str, context: &'static str, keys: &'static [&'static str]) -> Command {
    Command {
        id,
        title: "Planted",
        context,
        while_typing: false,
        keys: Keys {
            mac: keys,
            linux: keys,
        },
        action: || Box::new(Planted),
    }
}

/// "ctrl-k ctrl-s" is two keystrokes. Compared as the kit reads them, so the order of ctrl and shift does not matter.
fn strokes(keys: &str) -> Vec<Keystroke> {
    keys.split_whitespace()
        .map(|stroke| Keystroke::parse_with_os(stroke, gpui_kit::OperatingSystem::Linux).unwrap())
        .collect()
}

/// Two commands that can both be meant, and whose keys are the same or where one begins with the other: the shorter one
/// would then wait for a second keystroke. A command of the window can be meant everywhere.
fn clashes(commands: &[&Command], keys: fn(&Keys) -> &'static [&'static str]) -> Vec<String> {
    let all: Vec<_> = commands
        .iter()
        .flat_map(|command| keys(&command.keys).iter().map(move |keys| (command, *keys)))
        .map(|(command, keys)| (command, keys, strokes(keys)))
        .collect();
    let mut clashes = Vec::new();
    for (at, (a, a_keys, a_strokes)) in all.iter().enumerate() {
        for (b, b_keys, b_strokes) in &all[at + 1..] {
            let together = a_strokes.starts_with(b_strokes) || b_strokes.starts_with(a_strokes);
            let both = a.context == b.context || [a.context, b.context].contains(&window::CONTEXT);
            if both && together {
                clashes.push(format!(
                    "{} ({a_keys}) in {} and {} ({b_keys}) in {}",
                    a.id, a.context, b.id, b.context
                ));
            }
        }
    }
    clashes
}

#[test]
fn planted_clashes_are_found() {
    let linux = |keys: &Keys| keys.linux;
    let save = command("save", "Editor", &["ctrl-shift-s"]);
    for keys in [
        &["ctrl-shift-s"][..],
        &["shift-ctrl-s"],
        &["f2", "ctrl-shift-s x"],
    ] {
        let other = command("other", "Editor", keys);
        let found = clashes(&[&save, &other], linux);
        assert_eq!(found.len(), 1, "{keys:?}");
        assert!(found[0].contains("save") && found[0].contains("other"));
    }

    let window = command("window", window::CONTEXT, &["ctrl-shift-s"]);
    assert_eq!(clashes(&[&save, &window], linux).len(), 1);

    let elsewhere = command("elsewhere", "Grid", &["ctrl-shift-s"]);
    let another_key = command("another", "Editor", &["ctrl-s"]);
    assert!(clashes(&[&save, &elsewhere, &another_key], linux).is_empty());
}

#[test]
fn no_two_commands_share_a_key_where_both_can_be_meant() {
    let commands: Vec<_> = all().collect();
    for keys in [|keys: &Keys| keys.mac, |keys: &Keys| keys.linux] {
        assert_eq!(clashes(&commands, keys), Vec::<String>::new());
    }
}

#[test]
fn every_command_has_its_own_id_a_name_and_an_action() {
    let (mut ids, mut names) = (HashSet::new(), HashSet::new());
    for command in all() {
        assert!(ids.insert(command.id), "{} appears twice", command.id);
        assert!(!command.title.is_empty(), "{} has no name", command.id);
        let action = (command.action)().name();
        assert!(names.insert(action), "{action} belongs to two commands");
    }
}

/// The command a key starts, with these contexts around the focus, outermost first.
fn started_by(keys: &str, contexts: &[&str], cx: &mut TestAppContext) -> Option<&'static str> {
    let contexts: Vec<_> = contexts
        .iter()
        .map(|context| gpui_kit::KeyContext::parse(context).unwrap())
        .collect();
    cx.update(|cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        let (bindings, pending) = keymap.bindings_for_input(&strokes(keys), &contexts);
        assert!(!pending, "{keys} waits for another keystroke");
        bindings.first().map(|binding| binding.action().name())
    })
}

/// Every place where the focus can be when this command has to work, outermost context first.
fn places(of: &Command, screens: &[&'static str]) -> Vec<Vec<&'static str>> {
    let mut around = vec![vec![window::CONTEXT]];
    if of.context == window::CONTEXT {
        around.extend(screens.iter().map(|screen| vec![window::CONTEXT, *screen]));
    } else {
        around[0].push(of.context);
    }
    let typing = around.iter().map(|place| [&place[..], &["Input"]].concat());
    let typing: Vec<_> = typing.filter(|_| of.while_typing).collect();
    around.extend(typing);
    around
}

/// One line for each place where a key of these commands starts something else.
fn lost(commands: &[&Command], cx: &mut TestAppContext) -> Vec<String> {
    let screens: Vec<_> = commands
        .iter()
        .map(|command| command.context)
        .filter(|context| *context != window::CONTEXT)
        .collect();
    let mut lost = Vec::new();
    for command in commands {
        for place in places(command, &screens) {
            for keys in command.keys.here() {
                let started = started_by(keys, &place, cx);
                if started != Some((command.action)().name()) {
                    lost.push(format!("{keys} in {place:?} starts {started:?}"));
                }
            }
        }
    }
    lost
}

#[gpui_kit::test]
fn a_command_gets_its_key_from_a_text_field_only_if_it_says_so(cx: &mut TestAppContext) {
    // Both belong to the kit's text field. In the design, one cancels and the other runs a statement.
    for (context, keys) in [(window::CONTEXT, &["ctrl-."]), ("Editor", &["ctrl-enter"])] {
        cx.update(gpui_kit::init);
        let mut planted = command("planted", context, keys);
        let kit = started_by(keys[0], &[window::CONTEXT, "Editor", "Input"], cx);
        assert!(
            kit.is_some(),
            "the kit has let go of {keys:?}, choose another key for this test"
        );

        cx.update(|cx| bind([&planted].into_iter(), cx)).unwrap();
        planted.while_typing = true;
        assert!(!lost(&[&planted], cx).is_empty(), "{keys:?}");
        cx.update(|cx| bind([&planted].into_iter(), cx)).unwrap();
        assert_eq!(lost(&[&planted], cx), Vec::<String>::new());
    }
}

#[gpui_kit::test]
fn every_command_gets_its_keys_wherever_it_has_to_work(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx).unwrap();
    });
    let commands: Vec<_> = all().collect();
    assert_eq!(lost(&commands, cx), Vec::<String>::new());
}

#[gpui_kit::test]
fn keys_that_cannot_be_read_are_refused(cx: &mut TestAppContext) {
    let wrong = command("planted", window::CONTEXT, &["ctrl-nokey-x"]);
    let error = cx.update(|cx| bind([&wrong].into_iter(), cx)).unwrap_err();
    assert!(error.to_string().contains("planted"));
}
