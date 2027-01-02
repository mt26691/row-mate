//! The window goes only if the disk has the newest of everything at that moment. That some save worked says nothing about
//! what was done after it began.

use super::{SAVED_AFTER, asks, typed_into};
use crate::{
    support::{Opened, config},
    tabs::{click, press, tab, there, three},
};
use gpui_kit::TestAppContext;
use std::{collections::BTreeSet, time::Duration};
use tandem_app::desk::Desk;
use tandem_core::{
    AgentMode, Command, Environment, GroupName, PasswordChange, Removal, Reply, SourceConfig,
    SourceId, TabId,
};

/// Longer than anybody waits for the question.
const ASKED_AFTER: Duration = Duration::from_millis(301);

fn is_on_disk(opened: &Opened, text: &str) -> bool {
    let saved = opened.store.saved().unwrap_or_default();
    saved.tabs.iter().any(|tab| tab.text.to_string() == text)
}

/// The window is gone with everything, or the question is there.
fn has_lost_nothing(opened: &Opened, text: &str, cx: &mut TestAppContext) {
    opened.settle(cx);
    if opened.is_open(cx) {
        let title = asks(opened, cx);
        assert_eq!(title.as_deref(), Some("“refunds today” is not saved"));
    } else {
        assert!(is_on_disk(opened, text), "{text} went with the window");
    }
}

/// How far the older save has come before the last letter: not at all, on its way, or done.
const STEPS: std::ops::Range<usize> = 0..12;

/// The next save works, and then the disk is full again.
#[gpui_kit::test]
fn a_try_from_before_the_last_letter_lets_nothing_go(cx: &mut TestAppContext) {
    for steps in STEPS {
        let opened = typed_into(&[0], cx);
        opened.store.leave_room_for(1);
        opened.without_runtime(cx, |cx, opened| {
            click(opened, "storage-again", cx);
            opened.begin(steps);
            click(opened, tab(0), cx);
            press(opened, &["ctrl-end", "y", "ctrl-q"], cx);
            cx.executor().advance_clock(ASKED_AFTER);
        });
        has_lost_nothing(&opened, "SELECT 1xy", cx);
    }
}

#[gpui_kit::test]
fn a_save_that_ends_during_the_next_question_lets_nothing_go(cx: &mut TestAppContext) {
    for steps in STEPS {
        let opened = three().open(cx);
        opened.pass(cx, SAVED_AFTER);
        opened.store.leave_room_for(1);
        press(&opened, &["ctrl-end", "x"], cx);
        let text = opened.without_runtime(cx, |cx, opened| {
            press(opened, &["ctrl-q"], cx);
            cx.executor().advance_clock(ASKED_AFTER);
            assert!(asks(opened, cx).is_some());
            opened.begin(steps);
            if !opened.is_open(cx) {
                // That was soon enough for the first wish.
                return "SELECT 1x";
            }
            press(opened, &["escape"], cx);
            press(opened, &["y", "ctrl-q"], cx);
            cx.executor().advance_clock(ASKED_AFTER);
            "SELECT 1xy"
        });
        has_lost_nothing(&opened, text, cx);
    }
}

/// The same, and the disk works from then on: nobody has to answer anything.
#[gpui_kit::test]
fn after_an_older_try_everything_is_saved_once_more(cx: &mut TestAppContext) {
    let opened = typed_into(&[0], cx);
    opened.store.fill_disk(false);
    opened.without_runtime(cx, |cx, opened| {
        click(opened, "storage-again", cx);
        click(opened, tab(0), cx);
        press(opened, &["ctrl-end", "y", "ctrl-q"], cx);
    });
    opened.settle(cx);
    assert!(!opened.is_open(cx));
    assert!(is_on_disk(&opened, "SELECT 1xy"));
}

/// Somebody has tried again on the full disk, and then made room. That try says nothing about the disk of now.
#[gpui_kit::test]
fn an_older_try_that_failed_asks_nobody(cx: &mut TestAppContext) {
    for steps in STEPS {
        let opened = typed_into(&[0], cx);
        opened.without_runtime(cx, |cx, opened| {
            click(opened, "storage-again", cx);
            opened.begin(steps);
            opened.store.fill_disk(false);
            press(opened, &["ctrl-q"], cx);
        });
        opened.settle(cx);
        assert!(!opened.is_open(cx), "{steps} steps");
        assert!(is_on_disk(&opened, "SELECT 1x"));
    }
}

/// An agent does not stop because somebody wants to quit.
#[gpui_kit::test]
fn what_comes_while_everything_is_saved_is_saved_too(cx: &mut TestAppContext) {
    for steps in STEPS {
        let opened = three().open(cx);
        opened.pass(cx, SAVED_AFTER);
        press(&opened, &["ctrl-end", "x"], cx);
        opened.without_runtime(cx, |cx, opened| {
            press(opened, &["ctrl-q"], cx);
            opened.begin(steps);
            if opened.is_open(cx) {
                opened.send(cx, rename("yearly totals")).unwrap();
            }
        });
        opened.settle(cx);
        assert!(!opened.is_open(cx), "{steps} steps");
        let unsaved = |desk: &Desk| desk.unsaved_tabs().len();
        assert_eq!(opened.desk.read_with(cx, |desk, _| unsaved(desk)), 0);
    }
}

/// Each try has a clock of its own. But the human has waited since `⌘Q`, however many of them there are.
#[gpui_kit::test]
fn the_question_is_there_in_time_also_during_a_second_try(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    press(&opened, &["ctrl-end", "x"], cx);
    opened.store.tabs_gate.close_after(0);
    opened.without_runtime(cx, |cx, opened| {
        press(opened, &["ctrl-q"], cx);
        opened.begin(12);
        cx.executor().advance_clock(Duration::from_millis(200));
        opened.send(cx, rename("yearly totals")).unwrap();
        opened.store.tabs_gate.close_after(1);
        opened.until(cx, "the first save", |_| is_on_disk(opened, "SELECT 1x"));
        opened.begin(12);
        assert!(opened.is_open(cx));
        assert_eq!(asks(opened, cx), None);
        cx.executor().advance_clock(Duration::from_millis(101));
        let title = asks(opened, cx);
        assert_eq!(title.as_deref(), Some("Saving “yearly totals”…"));
        opened.store.tabs_gate.open();
        opened.until(cx, "the end", |cx| !opened.is_open(cx));
    });
}

fn rename(title: &str) -> Command {
    Command::RenameTab {
        tab: TabId::new(1003),
        title: Some(title.into()),
    }
}

// ------------------------------------------------------------ in any order

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// The source that only a newer version can read.
const UNREADABLE: SourceId = SourceId::new(3);

/// One round with everything that somebody, the disk and the time can do.
struct Round {
    dice: Dice,
    told: Vec<&'static str>,
    sources: u64,
    /// The last answer was to stay.
    stays: bool,
    /// Those that somebody wants to have removed.
    removed: BTreeSet<SourceId>,
    /// Those of them that are still there, as somebody could see before they wanted to quit.
    known: BTreeSet<SourceId>,
}

impl Round {
    fn says(&self, what: &str) -> String {
        format!("{what}: {}", self.told.join(", "))
    }

    /// One thing. `Err` if it did what it may not.
    fn act(&mut self, opened: &Opened, cx: &mut TestAppContext) -> Result<(), String> {
        let asked = asks(opened, cx).is_some();
        let what = match self.dice.roll(10) {
            // Most of it is somebody who cannot decide.
            0..=3 if asked => "stay",
            4 if asked => "try again",
            0..=3 => "type",
            4 => match self.dice.roll(8) {
                0 => "add a source",
                1 => "change a source",
                2 => "move sources",
                3 | 4 => "remove a source",
                5 => ["the keychain refuses", "the keychain works"][self.dice.roll(2) as usize],
                _ if there(opened, "storage-again", cx) => "try again in the line",
                _ => "type",
            },
            5 | 6 => "quit",
            7 => "the disk works once or twice",
            8 => ["the disk is full", "the disk works"][self.dice.roll(2) as usize],
            _ => "wait",
        };
        self.told.push(what);
        match what {
            "quit" => {
                self.stays = false;
                self.known = opened.desk.read_with(cx, |desk, _| {
                    let removal = |source: &SourceId| desk.workspace().removal(*source);
                    let failed =
                        |source: &SourceId| matches!(removal(source), Some(Removal::Failed(_)));
                    self.removed.iter().copied().filter(failed).collect()
                });
                press(opened, &["ctrl-q"], cx);
                cx.executor().advance_clock(ASKED_AFTER);
                if opened.is_open(cx) && asks(opened, cx).is_none() {
                    return Err(self.says("neither a question nor the end"));
                }
            }
            "stay" => {
                self.stays = true;
                press(opened, &["escape"], cx);
                if opened.is_open(cx) && asks(opened, cx).is_some() {
                    return Err(self.says("it still asks"));
                }
            }
            "try again" => click(opened, "quit-try-again", cx),
            "try again in the line" => click(opened, "storage-again", cx),
            "the disk is full" => opened.store.fill_disk(true),
            "the disk works" => opened.store.fill_disk(false),
            "the disk works once or twice" => {
                let saves = 1 + self.dice.roll(2);
                opened.store.leave_room_for(saves as usize);
            }
            "type" => {
                click(opened, tab(self.dice.roll(3)), cx);
                press(opened, &["ctrl-end", "x"], cx);
            }
            "add a source" => {
                self.sources += 1;
                let new = add(&format!("new {}", self.sources));
                let Ok(Reply::SourceAdded(source)) = opened.send(cx, new) else {
                    return Err(self.says("it was not added"));
                };
                let open = Command::SetAgentMode {
                    source,
                    mode: AgentMode::Draft,
                    for_production: false,
                };
                opened.send(cx, open).unwrap();
            }
            "remove a source" => {
                let newest = opened.desk.read_with(cx, |desk, _| {
                    let all = desk.workspace().sources().map(|one| one.id);
                    all.max().unwrap()
                });
                // The first one is changed by other steps, and that is refused while it goes.
                if newest != SourceId::new(1) {
                    self.removed.insert(newest);
                    let remove = Command::RemoveSource {
                        source: newest,
                        leave_password: false,
                    };
                    opened.send(cx, remove).unwrap();
                }
            }
            "the keychain refuses" => opened.store.lock_keychain(true),
            "the keychain works" => opened.store.lock_keychain(false),
            "change a source" => {
                self.sources += 1;
                let name = format!("other {}", self.sources);
                opened.send(cx, change(SourceId::new(1), &name)).unwrap();
            }
            "move sources" => {
                self.sources += 1;
                let sources = [vec![UNREADABLE], vec![SourceId::new(1), UNREADABLE]];
                let sources = sources[self.dice.roll(2) as usize].clone();
                let group = GroupName::new(&format!("group {}", self.sources)).ok();
                opened
                    .send(cx, Command::SetGroup { sources, group })
                    .unwrap();
            }
            _ => {
                let time = [100, 400, 6_000][self.dice.roll(3) as usize];
                cx.executor().advance_clock(Duration::from_millis(time));
            }
        }
        match self.stays && !opened.is_open(cx) {
            true => Err(self.says("it closed after the answer to stay")),
            false => Ok(()),
        }
    }

    fn play(&mut self, opened: &Opened, cx: &mut TestAppContext) -> Result<(), String> {
        for _ in 0..12 {
            let steps = 1 + self.dice.roll(8);
            let mut several = |cx: &mut TestAppContext, opened: &Opened| -> Result<(), String> {
                for _ in 0..steps {
                    self.act(opened, cx)?;
                    // The disk can be anywhere in between.
                    opened.begin(self.dice.roll(6) as usize);
                    if !opened.is_open(cx) {
                        break;
                    }
                }
                Ok(())
            };
            // The disk does not answer before the last of them.
            match steps > 1 {
                true => opened.without_runtime(cx, &mut several)?,
                false => several(cx, opened)?,
            }
            // No time after the end: the runtime would go on saving, and nobody would see what was lost.
            if !opened.is_open(cx) {
                break;
            }
            let time = [1, 600, 6_000][self.dice.roll(3) as usize];
            opened.pass(cx, Duration::from_millis(time));
            if !opened.is_open(cx) {
                break;
            }
        }
        if opened.is_open(cx) {
            return Ok(());
        }
        // Nobody ever said that anything may be lost.
        if self.stays {
            return Err(self.says("it closed after the answer to stay"));
        }
        let (texts, sources) = opened.desk.read_with(cx, |desk, _| {
            let (tabs, sources) = (desk.unsaved_tabs(), desk.unsaved_sources());
            (tabs.len(), sources.len())
        });
        let differs = opened.desk.read_with(cx, |desk, _| {
            let workspace = desk.workspace();
            let typed = |text: &str| text.ends_with('x') && !is_on_disk(opened, text);
            let lost = workspace
                .tabs()
                .iter()
                .any(|tab| typed(&tab.text.to_string()));
            let mut sources = workspace.sources();
            // The first ones were never saved by a test, unless it changed them.
            let is_new = |name: &str| name.starts_with("new") || name.starts_with("other");
            let source = sources.any(|source| {
                let kept = opened.store.saved_source(source.id);
                is_new(&source.name) && kept.is_none_or(|kept| kept.name != source.name)
            });
            let readable = workspace.sources().map(|one| (one.id, &one.group));
            let unreadable = workspace.unreadable_sources().iter();
            let mut groups = readable.chain(unreadable.map(|one| (one.id, &one.group)));
            let moved = |(id, group): (SourceId, &Option<GroupName>)| {
                group.is_some() && opened.store.saved_group(id) != *group
            };
            lost || source || groups.any(moved)
        });
        let (going, decided) = opened.desk.read_with(cx, |desk, _| {
            let workspace = desk.workspace();
            let decided = workspace.comes_back().len() + workspace.is_forgotten().len();
            (desk.sources_that_go().len(), decided)
        });
        let still_there = |source: &&SourceId| opened.store.saved_source(**source).is_some();
        let mut comes_back = self.removed.iter().filter(still_there);
        let comes_back = comes_back.any(|source| !self.known.contains(source));
        match (texts, sources, differs, going, decided, comes_back) {
            (0, 0, false, 0, 0, false) => Ok(()),
            lost => Err(self.says(&format!("something was lost {lost:?}"))),
        }
    }
}

fn add(name: &str) -> Command {
    Command::AddSource {
        name: name.to_owned().into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config("localhost")),
        password: None,
        group: None,
    }
}

fn change(source: SourceId, name: &str) -> Command {
    Command::ChangeSource {
        source,
        name: name.to_owned().into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config("localhost")),
        password: PasswordChange::Keep,
    }
}

#[gpui_kit::test]
fn in_any_order_nothing_goes_that_nobody_gave_up(cx: &mut TestAppContext) {
    // For whoever wants more of them than every run of the tests has time for.
    let number = |name| {
        let given = std::env::var(name).ok();
        given.and_then(|number| number.parse().ok())
    };
    let (from, seeds) = (
        number("FROM").unwrap_or(1_u64),
        number("SEEDS").unwrap_or(20),
    );
    let mut ended = 0;
    let mut wrong = Vec::new();
    for seed in from..from + seeds {
        let opened = three().unreadable("from tomorrow", None).open(cx);
        opened.pass(cx, SAVED_AFTER);
        let mut round = Round {
            dice: Dice::new(seed),
            told: Vec::new(),
            sources: 0,
            stays: false,
            removed: BTreeSet::new(),
            known: BTreeSet::new(),
        };
        if let Err(why) = round.play(&opened, cx) {
            wrong.push(format!("{seed}: {why}"));
        }
        ended += u64::from(!opened.is_open(cx));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(
        ended > seeds / 4,
        "only {ended} of them ended, which proves little"
    );
}
