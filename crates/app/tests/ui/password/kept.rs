//! What the keychain gets when the disk fails. Only what the human wanted to keep there, and only if they have said
//! nothing else about it since.

use crate::support::{Given, Opened, config};
use gpui_kit::TestAppContext;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use tandem_core::{
    Command, Environment, KeepPassword, PasswordAnswer, PasswordChange, PasswordState, Removal,
    Reply, RunLimits, RunTarget, Secret, SourceConfig, SourceId, TabId,
};

const TAB: TabId = TabId::new(1001);
const WANTED: &str = "pa55-of-nobody";
const ANOTHER: &str = "pa55-of-somebody";

fn opened(cx: &mut TestAppContext) -> Opened {
    let given = Given::new()
        .source("orders-dev")
        .tab(1, "orders", "SELECT 1");
    let opened = given.open(cx);
    opened.pass(cx, Duration::from_secs(1));
    opened
}

fn login(host: &str) -> SourceConfig {
    SourceConfig::Postgres(config(host))
}

/// Adds a source with this password, as its form does.
fn add(opened: &Opened, name: &str, password: &str, cx: &mut TestAppContext) -> SourceId {
    let add = Command::AddSource {
        name: name.into(),
        environment: Environment::Local,
        config: login("localhost"),
        password: Some(Secret::new(password)),
        group: None,
    };
    match opened.send(cx, add) {
        Ok(Reply::SourceAdded(source)) => source,
        other => panic!("{other:?}"),
    }
}

fn change(source: SourceId, name: &str, host: &str, password: PasswordChange) -> Command {
    Command::ChangeSource {
        source,
        name: name.into(),
        environment: Environment::Local,
        config: login(host),
        password,
    }
}

fn remove(source: SourceId, leave_password: bool) -> Command {
    Command::RemoveSource {
        source,
        leave_password,
    }
}

/// What "Try saving again" does for the sources.
fn save_again(opened: &Opened, cx: &mut TestAppContext) {
    opened
        .desk
        .update(cx, |desk, cx| desk.save_sources_again(cx));
}

fn state(opened: &Opened, source: SourceId, cx: &mut TestAppContext) -> Option<PasswordState> {
    opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().source(source)?;
        Some(source.password)
    })
}

/// Runs a tab on it against a server that wants this password, until Tandem asks for it.
fn until_asked(opened: &Opened, source: SourceId, password: &str, cx: &mut TestAppContext) -> bool {
    opened.connector.demand_password(password);
    // One can still wait there for the password of another source.
    let (waits_for, run) = opened.desk.read_with(cx, |desk, _| {
        let tab = desk.workspace().tab(TAB).unwrap();
        (tab.source, tab.run)
    });
    if let Some(run) = run.filter(|_| waits_for != source) {
        let _ = opened.send(cx, Command::CancelRun { run });
        opened.begin(4);
    }
    let _ = opened.send(cx, Command::SetTabSource { tab: TAB, source });
    let tab = opened.desk.read_with(cx, |desk, _| {
        let tab = desk.workspace().tab(TAB);
        tab.unwrap().clone()
    });
    let run = Command::RunTab {
        tab: TAB,
        revision: tab.revision,
        target: RunTarget::All,
        limits: RunLimits::default(),
        reason: None,
    };
    let _ = opened.send(cx, run);
    let asks = |cx: &mut TestAppContext| {
        opened.desk.read_with(cx, |desk, _| {
            let question = desk.workspace().password_question(source);
            question.is_some_and(|question| !question.answered)
        })
    };
    (0..200).any(|_| {
        opened.begin(4);
        cx.run_until_parked();
        // Something of it happens in other threads.
        asks(cx) || {
            std::thread::sleep(Duration::from_micros(100));
            false
        }
    })
}

fn answer(source: SourceId, password: &str, keep: KeepPassword) -> Command {
    let password = Secret::new(password);
    Command::AnswerPassword {
        source,
        answer: PasswordAnswer::Use { password, keep },
    }
}

#[gpui_kit::test]
fn a_removed_password_does_not_come_back(cx: &mut TestAppContext) {
    for changed in [true, false] {
        let opened = opened(cx);
        let source = add(&opened, "billing", WANTED, cx);
        opened.settle(cx);
        assert_eq!(state(&opened, source, cx), Some(PasswordState::InKeychain));

        opened.store.fill_disk(true);
        if changed {
            let rename = change(source, "payments", "localhost", PasswordChange::Keep);
            opened.send(cx, rename).unwrap();
            opened.settle(cx);
        }
        opened.send(cx, remove(source, false)).unwrap();
        opened.settle(cx);
        let removal = opened
            .desk
            .read_with(cx, |desk, _| desk.workspace().removal(source));
        assert!(matches!(removal, Some(Removal::Failed(_))), "{removal:?}");
        assert!(!opened.store.has_any_password(source));

        opened.store.fill_disk(false);
        save_again(&opened, cx);
        opened.settle(cx);
        assert!(!opened.store.has_any_password(source), "{changed}");
        let here = state(&opened, source, cx);
        assert_eq!(here, Some(PasswordState::OnlyThisSession));
    }
}

/// The disk takes the source at any moment before or after the answer.
#[gpui_kit::test]
fn only_for_this_session_stays_so_when_there_is_room(cx: &mut TestAppContext) {
    for before in (0..14).step_by(2) {
        for after in (0..14).step_by(4) {
            let opened = opened(cx);
            opened.store.fill_disk(true);
            let source = add(&opened, "billing", WANTED, cx);
            opened.settle(cx);
            assert!(until_asked(&opened, source, ANOTHER, cx));
            opened.store.fill_disk(false);
            opened.without_runtime(cx, |cx, opened| {
                save_again(opened, cx);
                opened.begin(before);
                let only_now = answer(source, ANOTHER, KeepPassword::ThisSession);
                opened.send(cx, only_now).unwrap();
                // The interface is busy for so long.
                opened.begin(after);
                std::thread::sleep(Duration::from_micros(300));
                opened.begin(after);
            });
            opened.settle(cx);
            let stored = opened.store.stored_after(0);
            let went = |password| stored.contains(&(source, Secret::new(password)));
            assert!(!went(ANOTHER), "{before} {after}");
            assert!(!opened.store.has_any_password(source), "{before} {after}");
            let here = state(&opened, source, cx);
            assert_eq!(here, Some(PasswordState::OnlyThisSessionByChoice));
        }
    }
}

/// Otherwise the next start asks for a password that the keychain has.
#[gpui_kit::test]
fn the_disk_hears_later_where_the_password_is(cx: &mut TestAppContext) {
    let opened = opened(cx);
    opened.store.fill_disk(true);
    let source = add(&opened, "billing", WANTED, cx);
    opened.settle(cx);
    // For the source, and not for what is noted after it.
    opened.store.leave_room_for(1);
    save_again(&opened, cx);
    opened.settle(cx);
    assert_eq!(state(&opened, source, cx), Some(PasswordState::InKeychain));
    let on_disk = || opened.store.saved_source(source).unwrap().password;
    assert_ne!(on_disk(), PasswordState::InKeychain);

    opened.store.fill_disk(false);
    save_again(&opened, cx);
    opened.settle(cx);
    assert_eq!(on_disk(), PasswordState::InKeychain);
}

// ------------------------------------------------------------ in any order

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// The last thing that the human has said about the password of a source.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Word {
    /// To keep the one with this number.
    Keep(u64),
    /// To forget it, to use it only now, to remove the source, or to go to another server.
    Not,
}

fn named(number: u64) -> String {
    format!("pa55-{number}")
}

struct Round {
    dice: Dice,
    told: Vec<String>,
    /// Whether the keychain refuses something now and then, and whether somebody leaves a password behind. Then one can
    /// stay there that nobody wants.
    keychain_is_odd: bool,
    all: Vec<SourceId>,
    words: HashMap<SourceId, Word>,
    /// The keychain has one from before the last word, which nobody has asked it to give back.
    older: HashSet<SourceId>,
    /// Its last word was an answer.
    answered: HashSet<SourceId>,
    /// The same, and the run that should have taken it to the server was cancelled. Maybe no server has seen it, and then
    /// nothing has come of it.
    unheard: HashSet<SourceId>,
    /// The human has said something else about the password that the disk says is there.
    let_go: HashSet<SourceId>,
    /// The keychain answers nothing for now.
    is_held_up: bool,
    /// What was last typed for it, whatever for.
    typed: HashMap<SourceId, u64>,
    numbers: u64,
    /// How many passwords of the keychain were looked at.
    seen: usize,
}

impl Round {
    fn new(seed: u64) -> Self {
        Self {
            dice: Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            told: Vec::new(),
            keychain_is_odd: seed.is_multiple_of(2),
            all: Vec::new(),
            words: HashMap::new(),
            older: HashSet::new(),
            answered: HashSet::new(),
            unheard: HashSet::new(),
            let_go: HashSet::new(),
            is_held_up: false,
            typed: HashMap::new(),
            numbers: 0,
            seen: 0,
        }
    }

    /// No password is in it.
    fn says(&self, what: &str) -> String {
        format!("{what}: {}", self.told.join(", "))
    }

    /// The ids of a test are long. They are in the order in which the sources came.
    fn short(&self, source: SourceId) -> String {
        let at = self.all.iter().position(|one| *one == source);
        format!("s{}", at.map_or(0, |at| at + 1))
    }

    fn types(&mut self) -> (u64, String) {
        self.numbers += 1;
        (self.numbers, named(self.numbers))
    }

    fn says_of(&mut self, source: SourceId, word: Word) {
        self.words.insert(source, word);
        self.let_go.insert(source);
        for other in [&mut self.older, &mut self.answered, &mut self.unheard] {
            other.remove(&source);
        }
    }

    /// Answers the question for it, which has to come first.
    fn answers(
        &mut self,
        source: SourceId,
        password: &str,
        answer: Command,
        opened: &Opened,
        cx: &mut TestAppContext,
    ) -> bool {
        // There is one tab, and it goes to this source now.
        let cancelled = opened.desk.read_with(cx, |desk, _| {
            let other = desk.workspace().tab(TAB).unwrap().source;
            let question = desk.workspace().password_question(other);
            let is_heard = question.is_none_or(|question| !question.answered);
            (other != source && !is_heard).then_some(other)
        });
        let cancelled = cancelled.filter(|other| self.answered.contains(other));
        self.unheard.extend(cancelled);
        until_asked(opened, source, password, cx) && opened.send(cx, answer).is_ok()
    }

    /// One thing. `is_quiet` if everything has come to its end before it.
    fn act(&mut self, is_quiet: bool, opened: &Opened, cx: &mut TestAppContext) {
        let mut sources: Vec<_> = self.words.keys().copied().collect();
        sources.sort();
        let (is_first, last) = (sources.is_empty(), sources.len().saturating_sub(1) as u64);
        let source = sources.get(self.dice.roll(last + 1) as usize).copied();
        // Only together they say something about a keychain that waits.
        let is_about_waiting = self.is_held_up && self.dice.roll(2) == 0;
        let what = match self.dice.roll(18) {
            _ if is_first => "add",
            roll if is_about_waiting => ["type", "answer wrongly"][usize::from(roll > 8)],
            0 => "add",
            1 => "rename",
            2 => "move",
            3 => "type",
            4 | 5 => "forget",
            6 | 7 => "answer only now",
            8 => "answer to keep",
            9 | 10 => "remove",
            11 if is_quiet => "store again",
            12 => "the disk is full",
            13 => ["the disk works", "the disk works once or twice"][self.dice.roll(2) as usize],
            14 if self.keychain_is_odd => {
                ["the keychain refuses", "the keychain works"][self.dice.roll(2) as usize]
            }
            // Otherwise nobody knows whether the keychain or the human was faster.
            15 | 16 if is_quiet || self.is_held_up => "answer wrongly",
            _ => "save again",
        };
        let Some(source) = source.or((what == "add").then_some(SourceId::new(1))) else {
            return;
        };
        self.told.push(match what {
            _ if what.starts_with("the ") => what.into(),
            "add" | "save again" => what.into(),
            _ => format!("{what} {}", self.short(source)),
        });
        let (number, password) = self.types();
        let new = || Secret::new(&*password);
        let name = format!("source {number}");
        let now = opened.desk.read_with(cx, |desk, _| {
            let source = desk.workspace().source(source);
            source.map(|source| source.config.clone())
        });
        let host = match now {
            Some(SourceConfig::Postgres(now)) => now.host,
            Some(SourceConfig::BigQuery(_)) => panic!("not PostgreSQL"),
            None => "localhost".into(),
        };
        // What is refused was not heard, so it is no word.
        match what {
            "add" => {
                let source = add(opened, &name, &password, cx);
                self.all.push(source);
                self.typed.insert(source, number);
                self.says_of(source, Word::Keep(number));
            }
            "rename" => {
                let _ = opened.send(cx, change(source, &name, &host, PasswordChange::Keep));
            }
            "move" => {
                let host = ["localhost", "127.0.0.1"][usize::from(host == "localhost")];
                let is_new = self.dice.roll(2) == 0;
                let (password, word) = match is_new {
                    true => (PasswordChange::New(new()), Word::Keep(number)),
                    false => (PasswordChange::Keep, Word::Not),
                };
                if opened
                    .send(cx, change(source, &name, host, password))
                    .is_ok()
                {
                    if is_new {
                        self.typed.insert(source, number);
                    }
                    // It was for the other host. If the disk refuses this one, the next start needs it.
                    let has_let_go = self.let_go.contains(&source);
                    self.says_of(source, word);
                    if !has_let_go {
                        self.let_go.remove(&source);
                    }
                }
            }
            "type" => {
                let password = new();
                if opened
                    .send(cx, Command::SetPassword { source, password })
                    .is_ok()
                {
                    self.typed.insert(source, number);
                    self.says_of(source, Word::Keep(number));
                }
            }
            "forget" => {
                let forget = change(source, &name, &host, PasswordChange::Forget);
                if opened.send(cx, forget).is_ok() {
                    self.says_of(source, Word::Not);
                }
            }
            "answer only now" | "answer to keep" => {
                let (keep, word) = match what {
                    "answer to keep" => (KeepPassword::InKeychain, Word::Keep(number)),
                    _ => (KeepPassword::ThisSession, Word::Not),
                };
                let answer = answer(source, &password, keep);
                if self.answers(source, &password, answer, opened, cx) {
                    self.typed.insert(source, number);
                    self.says_of(source, word);
                    self.answered.insert(source);
                }
            }
            "answer wrongly" => {
                let wrong = answer(source, "wrong", KeepPassword::ThisSession);
                let is_there = opened.store.has_any_password(source);
                let is_kept = match self.words[&source] {
                    Word::Keep(number) => opened.store.has_password(source, &named(number)),
                    Word::Not => false,
                };
                if self.answers(source, &password, wrong, opened, cx) && !is_kept {
                    self.says_of(source, Word::Not);
                    self.answered.insert(source);
                    if is_there {
                        self.older.insert(source);
                    }
                }
            }
            "remove" => {
                let leaves = self.keychain_is_odd && self.dice.roll(2) == 0;
                if opened.send(cx, remove(source, leaves)).is_ok() {
                    self.says_of(source, Word::Not);
                }
            }
            // Nobody knows which one is held.
            "store again" if self.unheard.contains(&source) => {}
            "store again" => {
                let again = Command::StorePassword { source };
                if opened.send(cx, again).is_ok() {
                    self.says_of(source, Word::Keep(self.typed[&source]));
                }
            }
            "the disk is full" => opened.store.fill_disk(true),
            "the disk works" => opened.store.fill_disk(false),
            "the disk works once or twice" => {
                let saves = 1 + self.dice.roll(2);
                opened.store.leave_room_for(saves as usize);
            }
            "the keychain refuses" => opened.store.lock_keychain(true),
            "the keychain works" => opened.store.lock_keychain(false),
            _ => save_again(opened, cx),
        }
    }

    /// Everything has come to its end. `said` is what was true at any moment since the last look.
    fn look(
        &mut self,
        said: &[(SourceId, Word)],
        opened: &Opened,
        cx: &mut TestAppContext,
    ) -> Result<(), String> {
        let stored = opened.store.stored_after(self.seen);
        self.seen += stored.len();
        for (source, password) in stored {
            let is_it = |(other, word): &&(SourceId, Word)| {
                let Word::Keep(number) = word else {
                    return false;
                };
                *other == source && password == Secret::new(named(*number))
            };
            if said.iter().find(is_it).is_none() {
                let source = self.short(source);
                return Err(self.says(&format!("the keychain got one of {source}")));
            }
        }
        let words: Vec<_> = self.words.iter().map(|(one, word)| (*one, *word)).collect();
        for (source, word) in words {
            let state = state(opened, source, cx);
            let on_disk = opened.store.saved_source(source);
            let now = opened.desk.read_with(cx, |desk, _| {
                let now = desk.workspace().source(source);
                now.map(|now| now.config.clone())
            });
            // The password for the old host stays for as long as the disk has that one.
            let is_moved = on_disk.as_ref().is_some_and(|one| {
                now.as_ref()
                    .is_some_and(|now| !now.is_same_login(&one.config))
            });
            let may_stay = self.keychain_is_odd || self.older.contains(&source) || is_moved;
            let has = |number| opened.store.has_password(source, &named(number));
            let for_the_next_start = on_disk.as_ref().is_none_or(|one| {
                one.password != PasswordState::InKeychain
                    || opened.store.has_password_for(source, &one.config)
            });
            if for_the_next_start {
                self.let_go.remove(&source);
            }
            let wrong = match (state, word) {
                (Some(PasswordState::Saving), _) => Some("is stored for ever"),
                _ if !for_the_next_start && !self.let_go.contains(&source) => {
                    Some("is missing for the next start")
                }
                _ if self.unheard.contains(&source) => None,
                (Some(PasswordState::InKeychain), Word::Not) if !may_stay => {
                    Some("is kept against the last word")
                }
                (Some(PasswordState::InKeychain), Word::Keep(number)) if !has(number) => {
                    Some("is said to be there, and another one is")
                }
                (_, Word::Not) if !may_stay && opened.store.has_any_password(source) => {
                    Some("is left there")
                }
                _ => None,
            };
            if let Some(wrong) = wrong {
                let source = self.short(source);
                return Err(self.says(&format!("that of {source} {wrong}")));
            }
            if state.is_none() {
                self.words.remove(&source);
            }
        }
        Ok(())
    }

    fn play(&mut self, opened: &Opened, cx: &mut TestAppContext) -> Result<(), String> {
        for _ in 0..10 {
            let is_stuck = self.dice.roll(3) > 0;
            let steps = match is_stuck {
                true => 1 + self.dice.roll(5),
                false => 1,
            };
            let all = |round: &Self| {
                let words = round.words.iter();
                words.map(|(one, word)| (*one, *word)).collect::<Vec<_>>()
            };
            let mut said = all(self);
            self.is_held_up = is_stuck && self.dice.roll(2) == 0;
            if self.is_held_up {
                self.told.push("the keychain waits".into());
                opened.store.keychain_gate.close_after(0);
            }
            let mut several = |cx: &mut TestAppContext, opened: &Opened| {
                for _ in 0..steps {
                    self.act(!is_stuck, opened, cx);
                    said.extend(all(self));
                    if is_stuck {
                        opened.begin(self.dice.roll(8) as usize);
                        if self.dice.roll(2) == 0 {
                            cx.run_until_parked();
                        }
                    }
                }
                if self.is_held_up {
                    self.told.push("the keychain goes on".into());
                    // Everything that was said before has to be heard before it.
                    opened.begin(40);
                    opened.store.keychain_gate.open();
                }
            };
            match is_stuck {
                true => opened.without_runtime(cx, &mut several),
                false => several(cx, opened),
            }
            opened.settle(cx);
            // Nothing else has happened in between, so only the newest word counts.
            if !is_stuck {
                said = all(self);
            }
            self.look(&said, opened, cx)?;
        }
        self.told.push("there is room again".into());
        opened.store.fill_disk(false);
        for _ in 0..3 {
            save_again(opened, cx);
            opened.settle(cx);
        }
        let said: Vec<_> = self.words.iter().map(|(one, word)| (*one, *word)).collect();
        self.look(&said, opened, cx)?;
        if self.keychain_is_odd {
            return Ok(());
        }
        for (source, word) in said {
            let Word::Keep(number) = word else {
                continue;
            };
            if self.unheard.contains(&source) {
                continue;
            }
            let on_disk = opened.store.saved_source(source);
            let is_known = on_disk.is_some_and(|one| one.password == PasswordState::InKeychain);
            if !is_known || !opened.store.has_password(source, &named(number)) {
                let source = self.short(source);
                return Err(self.says(&format!("the one of {source} was to be kept")));
            }
        }
        Ok(())
    }
}

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

/// `SEEDS=2000 FROM=1` plays others.
#[gpui_kit::test]
fn in_any_order_the_keychain_gets_only_what_was_to_be_kept(cx: &mut TestAppContext) {
    let (from, seeds) = (number("FROM").unwrap_or(1), number("SEEDS").unwrap_or(20));
    let mut wrong = Vec::new();
    let mut stored = 0;
    for seed in from..from + seeds {
        let (opened, mut round) = (opened(cx), Round::new(seed));
        if let Err(why) = round.play(&opened, cx) {
            wrong.push(format!("{seed}: {why}"));
        }
        stored += round.seen as u64;
    }
    assert!(
        wrong.is_empty(),
        "{} of {seeds}\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert!(stored > seeds, "else this tests nothing");
}
