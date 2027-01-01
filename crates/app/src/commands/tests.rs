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

/// Two commands in one context whose keys are the same, or where one begins with the other: the shorter one would then
/// wait for a second keystroke.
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
            if a.context == b.context && together {
                clashes.push(format!(
                    "{} ({a_keys}) and {} ({b_keys}) in {}",
                    a.id, b.id, a.context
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

    let elsewhere = command("elsewhere", "Grid", &["ctrl-shift-s"]);
    let another_key = command("another", "Editor", &["ctrl-s"]);
    assert!(clashes(&[&save, &elsewhere, &another_key], linux).is_empty());
}

#[test]
fn no_two_commands_in_one_context_share_a_key() {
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

#[gpui_kit::test]
fn a_window_command_also_works_while_somebody_types(cx: &mut TestAppContext) {
    // ctrl-. belongs to the kit's text field. In the design it cancels a run.
    let planted = command("planted", window::CONTEXT, &["ctrl-."]);
    cx.update(gpui_kit::init);
    let typing = [window::CONTEXT, "Input"];
    let kit = started_by("ctrl-.", &typing, cx);
    assert!(
        kit.is_some(),
        "the kit has let go of ctrl-., choose another key for this test"
    );

    cx.update(|cx| bind([&planted].into_iter(), cx)).unwrap();
    assert_eq!(started_by("ctrl-.", &typing, cx), Some(Planted.name()));
    assert_eq!(
        started_by("ctrl-.", &[window::CONTEXT], cx),
        Some(Planted.name())
    );
}

#[gpui_kit::test]
fn every_command_gets_its_keys_and_the_kit_takes_none(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx).unwrap();
    });
    for command in all() {
        let mut places = vec![vec![window::CONTEXT, command.context]];
        if command.context == window::CONTEXT {
            places.push(vec![window::CONTEXT, "Input"]);
        }
        for (keys, place) in command
            .keys
            .here()
            .iter()
            .flat_map(|k| places.iter().map(move |p| (k, p)))
        {
            let started = started_by(keys, place, cx);
            assert_eq!(
                started,
                Some((command.action)().name()),
                "{keys} in {place:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn keys_that_cannot_be_read_are_refused(cx: &mut TestAppContext) {
    let wrong = command("planted", window::CONTEXT, &["ctrl-nokey-x"]);
    let error = cx.update(|cx| bind([&wrong].into_iter(), cx)).unwrap_err();
    assert!(error.to_string().contains("planted"));
}
