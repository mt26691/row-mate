//! What needs the kit's own editor: composing a syllable, and comparing both texts after every step. Everything else is
//! tested from outside, in `tests/ui/editor.rs`.

use super::*;
use crate::support::{Given, Opened};
use gpui_kit::{
    ElementInputHandler, TestAppContext,
    test::{TestInput, TestWindowExt},
};
use std::ops::Range;
use tandem_core::{Rope, SourceId, TextEdit};
use tandem_testkit::Gate;

/// One tab without the rest of the window.
struct Alone {
    editor: Entity<Editor>,
}

impl Render for Alone {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Editor::handle_commands(&self.editor, div())
            .size_full()
            .child(self.editor.clone())
    }
}

struct Opening {
    window: Opened,
    editor: Entity<Editor>,
    tab: TabId,
}

impl Opening {
    fn with(text: &str, cx: &mut TestAppContext) -> Self {
        Self::given(Given::new(), text, cx)
    }

    fn given(given: Given, text: &str, cx: &mut TestAppContext) -> Self {
        let text = text.to_owned();
        let (tell, told) = std::sync::mpsc::channel();
        let window = given
            .source("orders-dev")
            .open_with(cx, move |desk, window, cx| {
                let open = Command::OpenTab {
                    source: SourceId::new(1),
                    title: None,
                    text: text.as_str().into(),
                };
                desk.update(cx, |desk, cx| desk.send(open, cx)).unwrap();
                let tab = desk.read(cx).workspace().tabs()[0].id;
                let editor = cx.new(|cx| Editor::new(desk, tab, window, cx));
                window.focus(&editor.focus_handle(cx), cx);
                tell.send((editor.clone(), tab)).unwrap();
                cx.new(|_| Alone { editor })
            });
        let (editor, tab) = told.recv().unwrap();
        Self {
            window,
            editor,
            tab,
        }
    }

    /// Presses a key, writes or composes, and compares the texts.
    fn act(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App)) {
        self.window.look(cx, act);
        self.window.look(cx, |_, cx| {
            let (shown, kept) = (self.shown(cx), self.kept(cx));
            assert_eq!(shown, kept, "the texts differ");
        });
    }

    fn press(&self, cx: &mut TestAppContext, key: &str) {
        self.act(cx, |window, cx| window.press(key, cx));
    }

    fn compose(&self, cx: &mut TestAppContext, preedit: &str) {
        let state = self.editor.read_with(cx, |editor, _| editor.state.clone());
        let end = preedit.encode_utf16().count();
        self.act(cx, |window, cx| {
            input(state, window, cx).compose_text(None, preedit, Some(end..end), cx);
        });
    }

    fn commit(&self, cx: &mut TestAppContext, text: &str) {
        let state = self.editor.read_with(cx, |editor, _| editor.state.clone());
        self.act(cx, |window, cx| {
            input(state, window, cx).commit_text(text, cx);
        });
    }

    fn shown(&self, cx: &App) -> String {
        self.editor.read(cx).state.read(cx).text().to_string()
    }

    fn kept(&self, cx: &App) -> String {
        let workspace = self.editor.read(cx).desk.read(cx).workspace();
        workspace.tab(self.tab).unwrap().text.to_string()
    }

    fn text(&self, cx: &mut TestAppContext) -> String {
        self.window.look(cx, |_, cx| self.shown(cx))
    }

    /// An edit of somebody else, such as an agent from S4 on.
    fn edit_from_outside(&self, cx: &mut TestAppContext, range: (usize, usize), text: &str) {
        let edit = self.window.desk.read_with(cx, |desk, _| Command::EditTab {
            tab: self.tab,
            base_revision: desk.workspace().tab(self.tab).unwrap().revision,
            edits: vec![TextEdit {
                range: TextRange::new(range.0, range.1),
                text: text.into(),
            }],
        });
        self.window.send(cx, edit).unwrap();
    }

    /// The text that was last sent as a run, and what of it.
    fn last_run(&self, cx: &mut TestAppContext) -> Option<(String, RunTarget)> {
        self.window.look(cx, |_, cx| {
            let run = newest_run(self.window.desk.read(cx).workspace(), self.tab)?;
            Some((run.text.to_string(), run.target))
        })
    }

    fn marked(&self, cx: &mut TestAppContext) -> Option<String> {
        self.window.look(cx, |_, cx| {
            let marked = self.editor.read(cx).statements.marked()?;
            Some(self.shown(cx)[Range::from(marked)].to_owned())
        })
    }

    fn refused(&self, cx: &mut TestAppContext) -> Option<String> {
        self.editor.read_with(cx, |editor, _| {
            editor.refused.as_ref().map(ToString::to_string)
        })
    }
}

fn input<'a>(state: Entity<EditorState>, window: &'a mut Window, cx: &mut App) -> TestInput<'a> {
    let bounds = state.read(cx).input_bounds();
    TestInput::new(ElementInputHandler::new(bounds, state), window)
}

#[gpui_kit::test]
fn letters_that_are_still_composed_are_in_the_workspace_too(cx: &mut TestAppContext) {
    let tab = Opening::with("", cx);
    // Telex writes `tiếng` letter by letter into the preedit.
    for preedit in ["t", "ti", "tie", "tiê", "tiên", "tiêng", "tiếng"] {
        tab.compose(cx, preedit);
    }
    tab.commit(cx, "tiếng");
    assert_eq!(tab.text(cx), "tiếng");
    tab.press(cx, "ctrl-z");
    assert_eq!(tab.text(cx), "", "one step back takes the whole syllable");
}

#[gpui_kit::test]
fn a_composition_that_is_given_up_leaves_nothing_behind(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT 1", cx);
    tab.press(cx, "ctrl-end");
    tab.compose(cx, " chào");
    tab.compose(cx, "");
    assert_eq!(tab.text(cx), "SELECT 1");
}

#[gpui_kit::test]
fn run_sends_the_letters_that_are_still_composed_once(cx: &mut TestAppContext) {
    let gate = Gate::new();
    let given = Given::new();
    let tab = Opening::given(given, "SELECT 'chào", cx);
    tab.press(cx, "ctrl-end");
    tab.compose(cx, " cậu'");
    tab.press(cx, "ctrl-enter");
    let sent = "SELECT 'chào cậu'";
    let target = RunTarget::AtCursor(sent.len());
    assert_eq!(tab.last_run(cx), Some((sent.to_owned(), target)));
    assert_eq!(tab.refused(cx), None);
    // The input method knows nothing of the run and sends what it has.
    tab.commit(cx, " cậu'");
    assert_eq!(tab.text(cx), sent);
    drop(gate);
}

#[gpui_kit::test]
fn tools_that_correct_with_backspace_work(cx: &mut TestAppContext) {
    let tab = Opening::with("", cx);
    // They take the letter back and write another one: `a`, `a` becomes `â`.
    for (backspaces, letter) in [(0, "c"), (0, "a"), (1, "â"), (1, "ậ"), (0, "u")] {
        for _ in 0..backspaces {
            tab.press(cx, "backspace");
        }
        tab.act(cx, |window, cx| window.input(letter, cx));
    }
    assert_eq!(tab.text(cx), "cậu");
}

#[gpui_kit::test]
fn an_edit_of_somebody_else_is_taken_over(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT 1;\nSELECT 2;", cx);
    tab.press(cx, "ctrl-end");
    tab.edit_from_outside(cx, (7, 8), "100");
    tab.act(cx, |_, _| {});
    assert_eq!(tab.text(cx), "SELECT 100;\nSELECT 2;");
    assert_eq!(tab.marked(cx).as_deref(), Some("SELECT 2"));
}

#[gpui_kit::test]
fn an_edit_of_somebody_else_waits_for_the_end_of_a_composition(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT 1", cx);
    tab.press(cx, "ctrl-end");
    tab.compose(cx, " a");
    tab.edit_from_outside(cx, (7, 8), "100");
    assert_eq!(tab.text(cx), "SELECT 1 a", "the composition goes on");
    tab.commit(cx, " a");
    assert_eq!(tab.text(cx), "SELECT 100 a");
}

#[gpui_kit::test]
fn an_edit_that_nobody_has_seen_yet_stops_a_run(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT 1", cx);
    tab.window.look(cx, |_, _| {});
    tab.window.look(cx, |window, cx| {
        let revision = tab.editor.read(cx).agreed.seen();
        let edit = Command::EditTab {
            tab: tab.tab,
            base_revision: revision,
            edits: vec![TextEdit {
                range: TextRange::new(0, 6),
                text: "DELETE".into(),
            }],
        };
        let desk = tab.window.desk.clone();
        desk.update(cx, |desk, cx| desk.send(edit, cx)).unwrap();
        // The key was pressed before the next frame could show the edit.
        tab.editor.update(cx, |editor, cx| editor.run(window, cx));
    });
    assert_eq!(tab.last_run(cx), None);
    let words = "The text just changed. Press again.";
    assert_eq!(tab.refused(cx).as_deref(), Some(words));
    tab.press(cx, "ctrl-enter");
    assert_eq!(tab.refused(cx), None);
    assert!(tab.last_run(cx).is_some());
}

#[gpui_kit::test]
fn the_cursor_stays_in_its_statement_when_somebody_else_edits(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT 1;\nSELECT 2;\nSELECT 3;", cx);
    for _ in 0..2 {
        tab.press(cx, "down");
    }
    tab.press(cx, "up");
    assert_eq!(tab.marked(cx).as_deref(), Some("SELECT 2"));
    tab.edit_from_outside(cx, (0, 0), "-- one\n-- two\n");
    assert_eq!(tab.marked(cx).as_deref(), Some("SELECT 2"));
}

#[gpui_kit::test]
fn a_bracket_that_nobody_confirms_goes_after_a_while(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT 1", cx);
    assert!(tab.marked(cx).is_some());
    tab.window.look(cx, |window, cx| window.press("x", cx));
    let marked = |cx: &mut TestAppContext| {
        // Without the runtime, which works only while `look` waits for it.
        cx.run_until_parked();
        tab.editor
            .read_with(cx, |editor, _| editor.statements.marked())
    };
    assert!(marked(cx).is_some());
    cx.executor().advance_clock(PATIENCE);
    assert_eq!(marked(cx), None);
    assert!(tab.marked(cx).is_some(), "the answer came late");
}

/// Steps through everything a person does to a text, in an order nobody would think of.
#[gpui_kit::test]
fn both_texts_stay_the_same_whatever_happens(cx: &mut TestAppContext) {
    for seed in 1..=5 {
        println!("seed {seed}");
        do_anything(Dice(seed), cx);
    }
}

/// The same throws for the same seed, so that a failure can be repeated.
struct Dice(u64);

impl Dice {
    /// One of `0..sides`.
    fn roll(&mut self, sides: usize) -> usize {
        // SplitMix64. Good enough to jump about, and no crate for it.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % sides as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.roll(from.len())]
    }
}

fn do_anything(mut dice: Dice, cx: &mut TestAppContext) {
    const WRITTEN: &[&str] = &[
        "SELECT ",
        ";",
        "'",
        "(",
        "é",
        "ộ",
        "e\u{302}\u{301}",
        "🦀",
        "👩‍👩‍👧",
        "\u{301}",
        "x",
    ];
    const PASTED: &[&str] = &[
        "a\r\nb",
        "\r\n",
        "\r",
        "\tid,\n\tname",
        "cafe\u{301} 👩‍👩‍👧\r\n-- ghi chú\n",
        "",
        "SELECT 1;\nSELECT 2;\n",
    ];
    const KEYS: &[&str] = &[
        "enter",
        "tab",
        "shift-tab",
        "backspace",
        "delete",
        "left",
        "right",
        "up",
        "down",
        "home",
        "end",
        "shift-left",
        "shift-right",
        "shift-up",
        "shift-end",
        "ctrl-shift-left",
        "ctrl-backspace",
        "ctrl-delete",
        "ctrl-a",
        "ctrl-c",
        "ctrl-x",
        "ctrl-v",
        "ctrl-z",
        "ctrl-z",
        "ctrl-shift-z",
        "ctrl-y",
        "ctrl-/",
        "ctrl-end",
        "ctrl-home",
        "ctrl-enter",
        "ctrl-d",
        "alt-shift-down",
        "escape",
    ];
    let tab = Opening::with("SELECT id, tên\r\nFROM orders;\n\nSELECT 2;\n", cx);
    for _ in 0..120 {
        match dice.roll(10) {
            0..3 => {
                let text = dice.pick(WRITTEN);
                tab.act(cx, |window, cx| window.input(text, cx));
            }
            3 => {
                let text = dice.pick(PASTED).to_owned();
                tab.act(cx, |window, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                    window.press("ctrl-v", cx);
                });
            }
            4 => {
                let steps = 1 + dice.roll(3);
                for preedit in ["v", "vi", "viê", "việ"].iter().take(steps) {
                    tab.compose(cx, preedit);
                }
                match dice.roll(4) {
                    0 => tab.compose(cx, ""),
                    1 => tab.commit(cx, "việt"),
                    2 => tab.press(cx, "ctrl-enter"),
                    // A click, or an arrow.
                    _ => tab.press(cx, "left"),
                }
            }
            5 => {
                let text = tab.text(cx);
                let (from, to) = (dice.roll(text.len() + 1), dice.roll(text.len() + 1));
                let at = |at: usize| Rope::from(text.as_str()).floor_char_boundary(at);
                let from_to = (at(from.min(to)), at(from.max(to).min(from.min(to) + 12)));
                let composing = tab
                    .editor
                    .read_with(cx, |editor, cx| editor.state.read(cx).is_composing());
                if !composing {
                    tab.edit_from_outside(cx, from_to, "ằ\n");
                    tab.act(cx, |_, _| {});
                }
            }
            _ => tab.press(cx, dice.pick(KEYS)),
        }
    }
}
