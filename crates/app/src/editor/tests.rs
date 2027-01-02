//! What needs the kit's own editor: composing a syllable, and comparing both texts after every step. Everything else is
//! tested from outside, in `tests/ui/editor.rs`.

use super::*;
use crate::support::{Given, Opened};
use gpui_kit::{
    Bounds, Keystroke, Pixels, TestAppContext,
    test::{TestInput, TestWindowExt},
};
use std::ops::Range;
use tandem_core::{DatabaseError, Rope, SourceId, TextEdit};
use tandem_runtime::Syntax;
use tandem_testkit::{FakeLanguage, Gate, Script, database_error, script};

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
    /// What the kit draws with.
    colors: Colors,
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
        let colors = Colors::new(Arc::new(FakeLanguage));
        let state = editor.read_with(cx, |editor, _| editor.state.clone());
        state.update(cx, |state, cx| colors.clone().show_in(state, cx));
        Self {
            window,
            editor,
            tab,
            colors,
        }
    }

    /// Presses a key, writes or composes, and compares the texts and the colors.
    fn act(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut Window, &mut App)) {
        self.window.look(cx, act);
        self.window.look(cx, |_, cx| {
            let (shown, kept) = (self.shown(cx), self.kept(cx));
            assert_eq!(shown, kept, "the texts differ");
            let colors = Colors::of(Arc::new(FakeLanguage), &shown);
            assert_eq!(self.colors.all(), colors, "not the colors of {shown:?}");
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

    /// The word that is underlined, after all is quiet.
    fn wrong(&self, cx: &mut TestAppContext) -> Option<String> {
        self.window.look(cx, |_, cx| {
            let Place::Here { word, .. } = self.editor.read(cx).place() else {
                return None;
            };
            Some(self.shown(cx)[Range::from(word)].to_owned())
        })
    }

    /// Whether there is a mark. If there is, its line says what it said in the text of the run.
    fn mark_is_right(&self, cx: &mut TestAppContext) -> bool {
        let Place::Here { word, at } = self.editor.read_with(cx, |editor, _| editor.place()) else {
            return false;
        };
        let (sent, _) = self.last_run(cx).unwrap();
        let text = self.text(cx);
        assert!(!word.is_empty() && word.touches(at));
        let line = |at: usize| {
            let (before, after) = (&text[..at], &text[at..]);
            let start = before.rfind('\n').map_or(0, |at| at + 1);
            let end = at + after.find('\n').unwrap_or(after.len());
            text[start..end].trim_end_matches('\r')
        };
        assert_eq!(line(word.start()), line(word.end()));
        let was = sent.split('\n').map(|line| line.trim_end_matches('\r'));
        assert!(was.into_iter().any(|was| was == line(word.start())));
        true
    }

    /// Where the wave is drawn, and where the text and the gutter are.
    fn wave(&self, cx: &mut TestAppContext) -> Option<(Bounds<Pixels>, Bounds<Pixels>)> {
        self.window.look(cx, |_, cx| {
            let editor = self.editor.read(cx);
            let Place::Here { word, .. } = editor.place() else {
                return None;
            };
            mark::wave(&editor.state, word, cx)
        })
    }

    fn select(&self, cx: &mut TestAppContext, range: Range<usize>) {
        let state = self.editor.read_with(cx, |editor, _| editor.state.clone());
        self.act(cx, |_, cx| {
            state.update(cx, |state, cx| state.set_selected_range(range, cx));
        });
    }

    fn refused(&self, cx: &mut TestAppContext) -> Option<String> {
        self.editor.read_with(cx, |editor, _| {
            editor.refused.as_ref().map(ToString::to_string)
        })
    }
}

fn input<'a>(state: Entity<EditorState>, window: &'a mut Window, cx: &mut App) -> TestInput<'a> {
    TestInput::new(typing::Typing::into(state, cx).unwrap(), window)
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

/// GPUI lets nobody at the handler that is in place, except through a key that brings a text with it.
#[gpui_kit::test]
fn a_sign_that_comes_with_its_word_is_typed_over_as_if_it_came_alone(cx: &mut TestAppContext) {
    for (opening, word, typed) in [
        ("'", "Hằng'", "'Hằng'"),
        ("\"", "tên khách\"", "\"tên khách\""),
        ("(", "số)", "(số)"),
        ("", "tổng(", "tổng()"),
        // What nothing stands behind stays, and an apostrophe inside a word closes nothing.
        ("", "Hằng'", "Hằng'"),
        ("'", "Hằng", "'Hằng'"),
    ] {
        let tab = Opening::with("", cx);
        let write = |text: &str, cx: &mut TestAppContext| {
            tab.act(cx, |window, cx| {
                let key = Keystroke {
                    key_char: Some(text.to_owned()),
                    ..Keystroke::default()
                };
                window.dispatch_keystroke(key, cx);
            });
        };
        write(opening, cx);
        let syllable = word.trim_end_matches(|sign: char| !sign.is_alphabetic());
        tab.compose(cx, syllable);
        write(word, cx);
        assert_eq!(tab.text(cx), typed);
        // The cursor stands behind what was typed, and not inside.
        write("x", cx);
        let (before, after) = match typed.strip_suffix(word) {
            Some(before) => (before, ""),
            None => typed.split_once(word).unwrap(),
        };
        assert_eq!(tab.text(cx), format!("{before}{word}x{after}"));
    }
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
    tab.window.without_runtime(cx, |cx, window| {
        window.look(cx, |window, cx| window.press("x", cx));
        assert!(tab.marked(cx).is_some());
        cx.executor().advance_clock(PATIENCE);
        assert_eq!(tab.marked(cx), None);
    });
    assert!(tab.marked(cx).is_some(), "the answer came late");
}

/// Whatever is sent fails at its first `amont`, after `before`.
fn fails_at_amont(tab: &Opening, before: Script) {
    tab.window.connector.on_any(move |statement| {
        let error = DatabaseError {
            position: Some(statement.find("amont")?),
            ..database_error("42703", "column \"amont\" does not exist")
        };
        Some(before.clone().fail(error))
    });
}

#[gpui_kit::test]
fn a_selection_inside_a_statement_has_the_mark_at_its_word(cx: &mut TestAppContext) {
    let text = "-- đối soát\r\nSELECT amont FROM (SELECT 'số', amont FROM orders) o";
    let tab = Opening::with(text, cx);
    fails_at_amont(&tab, script());
    let piece = text.rfind("SELECT").unwrap()..text.rfind(')').unwrap();
    tab.select(cx, piece);
    tab.press(cx, "ctrl-enter");
    assert_eq!(tab.wrong(cx).as_deref(), Some("amont"));
    tab.press(cx, "f2");
    let cursor = tab
        .editor
        .read_with(cx, |editor, cx| editor.state.read(cx).cursor());
    assert_eq!(cursor, text.rfind("amont").unwrap());
}

#[gpui_kit::test]
fn a_syllable_that_is_composed_while_the_statement_runs_moves_the_mark(cx: &mut TestAppContext) {
    let tab = Opening::with("-- \nSELECT amont", cx);
    let gate = Gate::new();
    fails_at_amont(&tab, script().hold(&gate));
    tab.press(cx, "ctrl-end");
    tab.press(cx, "ctrl-enter");
    tab.press(cx, "ctrl-home");
    tab.press(cx, "end");
    tab.compose(cx, "tiê");
    gate.open();
    assert_eq!(tab.wrong(cx).as_deref(), Some("amont"));
    tab.compose(cx, "tiến");
    tab.commit(cx, "tiếng");
    assert_eq!(tab.text(cx), "-- tiếng\nSELECT amont");
    assert_eq!(tab.wrong(cx).as_deref(), Some("amont"));
}

#[gpui_kit::test]
fn going_to_the_error_while_composing_loses_no_letter(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT amont;\n-- ", cx);
    fails_at_amont(&tab, script());
    tab.press(cx, "ctrl-home");
    tab.press(cx, "ctrl-enter");
    tab.press(cx, "ctrl-end");
    tab.compose(cx, "tiê");
    tab.press(cx, "f2");
    // The input method knows nothing of it and goes on where it was.
    tab.commit(cx, "tiếng");
    assert_eq!(tab.text(cx), "SELECT amont;\n-- tiếng");
    assert_eq!(tab.wrong(cx).as_deref(), Some("amont"));
}

#[gpui_kit::test]
fn cursors_above_and_below_move_the_mark_between_them(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT a,\n  amont,\nb FROM orders", cx);
    fails_at_amont(&tab, script());
    tab.press(cx, "ctrl-enter");
    assert_eq!(tab.wrong(cx).as_deref(), Some("amont"));
    let state = tab.editor.read_with(cx, |editor, _| editor.state.clone());
    tab.act(cx, |window, cx| {
        // As one step, like typing with several cursors.
        let edits = [(0..0, "-- ghi chú\n"), (19..19, "c, ")];
        state.update(cx, |state, cx| state.replace_ranges(edits, window, cx));
    });
    assert_eq!(
        tab.text(cx),
        "-- ghi chú\nSELECT a,\n  amont,\nc, b FROM orders"
    );
    assert_eq!(tab.wrong(cx).as_deref(), Some("amont"));
}

#[gpui_kit::test]
fn the_wave_is_under_the_word_and_stays_inside_the_text(cx: &mut TestAppContext) {
    let above = "-- dòng\n".repeat(300);
    let wide = " ".repeat(2_000);
    let text = format!("{above}SELECT {wide}amont,\n  1;\nSELECT 2");
    let tab = Opening::with(&text, cx);
    fails_at_amont(&tab, script());
    tab.select(cx, above.len()..text.find(';').unwrap());
    tab.press(cx, "ctrl-enter");
    tab.press(cx, "ctrl-home");
    assert_eq!(tab.wrong(cx).as_deref(), Some("amont"));
    assert_eq!(tab.wave(cx), None, "its line is not on the screen");

    // Far below and far to the right, and all of it comes into view.
    tab.press(cx, "f2");
    let seen = |cx: &mut TestAppContext| {
        let (wave, text) = tab.wave(cx).unwrap();
        assert!(text.top() < wave.top() && wave.bottom() <= text.bottom());
        (wave, text)
    };
    let (wave, room) = seen(cx);
    let whole = room.left() <= wave.left() && wave.right() <= room.right();
    assert!(whole, "{wave:?} in {room:?}");
    assert!(wave.size.width > px(20.));

    // Scrolled to the side, it would be in the gutter without the mask.
    tab.press(cx, "down");
    tab.press(cx, "home");
    let (wave, room) = seen(cx);
    assert!(wave.left() > room.right(), "{wave:?} in {room:?}");
}

#[gpui_kit::test]
fn the_wave_can_be_seen_where_there_is_nothing_to_underline(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT \u{200b}", cx);
    tab.window.connector.on_any(|_| {
        let error = DatabaseError {
            position: Some(7),
            ..database_error("42703", "column does not exist")
        };
        Some(script().fail(error))
    });
    tab.press(cx, "ctrl-enter");
    assert_eq!(tab.wrong(cx).as_deref(), Some("\u{200b}"));
    let (wave, _) = tab.wave(cx).unwrap();
    assert!(wave.size.width >= px(8.));
}

/// A screen reader can do this, and the kit forgets everything it knew about the old text.
#[gpui_kit::test]
fn a_text_that_is_replaced_as_a_whole_has_its_colors(cx: &mut TestAppContext) {
    let tab = Opening::with("SELECT 1", cx);
    tab.act(cx, |_, _| {});
    let state = tab.editor.read_with(cx, |editor, _| editor.state.clone());
    tab.act(cx, |window, cx| {
        state.update(cx, |state, cx| {
            state.set_value("/* a\nb */ 'c'", window, cx)
        });
    });
    assert_eq!(
        tab.colors.all(),
        [
            (0..5, Syntax::Comment),
            (5..9, Syntax::Comment),
            (10..13, Syntax::String)
        ]
    );
}

#[gpui_kit::test]
fn a_long_text_has_its_colors_after_a_comment_opens_above_it(cx: &mut TestAppContext) {
    let tab = Opening::with(&"SELECT 'a';\n".repeat(20_000), cx);
    tab.press(cx, "ctrl-home");
    tab.act(cx, |window, cx| window.input("/*", cx));
    assert!(
        tab.colors
            .all()
            .iter()
            .all(|(_, syntax)| *syntax == Syntax::Comment)
    );
    tab.press(cx, "ctrl-z");
    assert_eq!(tab.colors.all().len(), 40_000);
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
        "/*",
        "*/",
        "-",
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
    // Every run fails somewhere, so that there is always a mark to lead through what comes.
    tab.window.connector.on_any(|statement| {
        let error = DatabaseError {
            position: Some(statement.len() / 2),
            ..database_error("42601", "syntax error")
        };
        Some(script().fail(error))
    });
    let mut marked = 0;
    for _ in 0..120 {
        marked += usize::from(tab.mark_is_right(cx));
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
    println!("{marked} steps had a mark");
}
