use std::cmp::Reverse;
use std::iter;

use proptest::collection::vec;
use proptest::prelude::*;

use super::{Ask, Pages};
use crate::entries::{EntryReader, Item, SentTime};

/// What Google has, with a time for everything, also for what does not say it.
#[derive(Default)]
struct World(Vec<(SentTime, Item)>);

impl World {
    fn of(items: impl IntoIterator<Item = (SentTime, Item)>) -> Self {
        let mut world = Self::default();
        world.receives(items);
        world
    }

    /// Newest first. What has the same time keeps its order, as at Google, where it is the one of the ids.
    fn receives(&mut self, items: impl IntoIterator<Item = (SentTime, Item)>) {
        self.0.extend(items);
        self.0.sort_by_key(|(time, _)| Reverse(time.moment));
    }

    fn answer(&self, ask: &Ask) -> Vec<Item> {
        let bound = ask.up_to.as_ref();
        let old_enough = |time: &SentTime| bound.is_none_or(|up_to| time.moment <= up_to.moment);
        let items = self.0.iter().filter(|(time, _)| old_enough(time));
        let items = items.take(ask.limit as usize);
        items.map(|(_, item)| item.clone()).collect()
    }

    fn all(&self) -> Vec<Item> {
        self.0.iter().map(|(_, item)| item.clone()).collect()
    }
}

/// The next page, and what it asked for.
fn read(world: &World, pages: &mut Pages, wanted: u64) -> (Ask, Vec<Item>) {
    let ask = pages.ask(wanted);
    let mut new = Vec::new();
    for piece in world.answer(&ask).chunks(7) {
        new.extend(pages.only_new(piece.to_vec()));
    }
    (ask, new)
}

fn read_all(world: &World, pages: &mut Pages, wanted: u64) -> Vec<Item> {
    let mut all = Vec::new();
    for _ in 0..=world.0.len() + 1 {
        all.extend(read(world, pages, wanted).1);
        if pages.all_came() {
            return all;
        }
    }
    panic!("it goes on forever");
}

fn item(json: &str) -> Item {
    let items = EntryReader::new().read(format!("[{json}]").as_bytes());
    let [item] = items.try_into().unwrap();
    item
}

fn time(text: &str) -> SentTime {
    let Item::Entry(entry) = item(&format!(r#"{{"timestamp":"{text}"}}"#)) else {
        panic!("{text} is no time");
    };
    entry.time
}

/// An entry of 02:59 with these seconds.
fn entry(seconds: &str, id: &str) -> (SentTime, Item) {
    logged(seconds, id, "stdout", "retry 3 of 5")
}

fn logged(seconds: &str, id: &str, log: &str, text: &str) -> (SentTime, Item) {
    let text = format!(
        r#"{{"insertId":"{id}","logName":"projects/shop-dev/logs/{log}","textPayload":"{text}",
        "timestamp":"2027-01-01T02:59:{seconds}Z"}}"#
    );
    at(seconds, item(&text))
}

fn at(seconds: &str, item: Item) -> (SentTime, Item) {
    (time(&format!("2027-01-01T02:59:{seconds}Z")), item)
}

fn without_id(seconds: &str, text: &str) -> (SentTime, Item) {
    let text = format!(r#"{{"textPayload":"{text}","timestamp":"2027-01-01T02:59:{seconds}Z"}}"#);
    at(seconds, item(&text))
}

#[test]
fn the_next_page_begins_with_the_oldest_timestamp_and_drops_what_it_had() {
    let world = World::of([
        entry("50.5", "a"),
        entry("50.123456789", "b"),
        entry("50.123456789", "c"),
        entry("50.123456789", "d"),
        entry("49", "e"),
        entry("48", "f"),
    ]);
    let all = world.all();
    let mut pages = Pages::default();

    let (ask, new) = read(&world, &mut pages, 3);
    assert!(ask.limit == 3 && ask.up_to.is_none());
    assert_eq!(new, all[..3]);
    assert!(!pages.all_came());

    let (ask, new) = read(&world, &mut pages, 2);
    assert_eq!(ask.limit, 4, "two come again");
    assert_eq!(
        ask.up_to.unwrap().text,
        "2027-01-01T02:59:50.123456789Z",
        "with all its digits"
    );
    assert_eq!(new, all[3..5]);
    assert!(!pages.all_came());

    let (ask, new) = read(&world, &mut pages, 2);
    assert_eq!(ask.limit, 3);
    assert_eq!(new, all[5..]);
    assert!(pages.all_came());
}

#[test]
fn of_2_500_entries_with_1_200_at_one_timestamp_all_2_500_come() {
    let entries = (0..2_500).map(|number| {
        let seconds = match number {
            0..700 => format!("59.{:03}", 999 - number),
            700..1_900 => "31.5".to_owned(),
            _ => format!("20.{:03}", 999 - (number - 1_900)),
        };
        entry(&seconds, &format!("id-{number:04}"))
    });
    let world = World::of(entries);
    let all = world.all();
    let mut pages = Pages::default();
    let asked = [1_000, 1_000, 1_000].map(|wanted| {
        let (ask, new) = read(&world, &mut pages, wanted);
        (ask.limit, new, pages.all_came())
    });
    assert!(asked[0] == (1_000, all[..1_000].to_vec(), false));
    assert!(asked[1] == (1_300, all[1_000..2_000].to_vec(), false));
    assert!(asked[2] == (1_000, all[2_000..].to_vec(), true));

    for wanted in [100, 999, 2_500, 2_501] {
        assert!(read_all(&world, &mut Pages::default(), wanted) == all);
    }
}

/// If exactly so many came as were asked for, there may be more.
#[test]
fn only_a_page_that_is_not_full_is_the_last_one() {
    let world = World::of([entry("53", "a"), entry("52", "b")]);
    let mut pages = Pages::default();
    assert_eq!(read(&world, &mut pages, 2).1, world.all());
    assert!(!pages.all_came());
    assert_eq!(read(&world, &mut pages, 2).1, []);
    assert!(pages.all_came());

    let mut pages = Pages::default();
    assert_eq!(read(&World::default(), &mut pages, 2).1, []);
    assert!(pages.all_came());
}

#[test]
fn one_moment_can_be_written_in_two_ways() {
    let world = World::of([
        entry("59.12", "a"),
        entry("59.120", "b"),
        entry("59.120000000", "c"),
        entry("59.119999999", "d"),
        entry("59.1", "e"),
    ]);
    for wanted in 1..=5 {
        assert_eq!(
            read_all(&world, &mut Pages::default(), wanted),
            world.all(),
            "{wanted}"
        );
    }
}

#[test]
fn two_equal_lines_are_two_entries() {
    let world = World::of([
        entry("59", "a"),
        entry("59", "b"),
        // Ids are only different within one log.
        logged("59", "b", "stderr", "retry 3 of 5"),
        // Google always sends an id. Without one it must be counted.
        without_id("59", "retry 3 of 5"),
        without_id("59", "retry 3 of 5"),
        without_id("59", "retry 4 of 5"),
        without_id("58", "retry 3 of 5"),
        without_id("57", "retry 3 of 5"),
    ]);
    for wanted in 1..=8 {
        assert_eq!(
            read_all(&world, &mut Pages::default(), wanted),
            world.all(),
            "{wanted}"
        );
    }
}

/// The text decides nothing: an entry that changed on the way is still the same one.
#[test]
fn an_entry_is_known_by_its_log_its_time_and_its_id() {
    let mut pages = Pages::default();
    pages.ask(10);
    let (_, first) = logged("59.5", "a", "stdout", "one");
    assert_eq!(pages.only_new(vec![first.clone()]), [first]);
    let (_, again) = logged("59.50", "a", "stdout", "two");
    assert_eq!(pages.only_new(vec![again.clone()]), [], "in the same call");
    pages.ask(10);
    assert_eq!(pages.only_new(vec![again]), [], "in the next one");
}

#[test]
fn what_cannot_be_read_does_not_come_twice() {
    let raw = |seconds: &str, text: &str| at(seconds, item(text));
    let too_large = |seconds: &str, bytes| at(seconds, Item::TooLarge { bytes });
    let world = World::of([
        raw("59", r#"{"odd":1}"#),
        raw("58", r#"{"odd":2}"#),
        entry("57", "a"),
        raw("56", r#"{"odd":3}"#),
        too_large("55", 20_000_000),
        entry("54", "b"),
        raw("54", r#"{"odd":4}"#),
        entry("54", "c"),
        too_large("54", 20_000_001),
        raw("53", r#"{"odd":5}"#),
        entry("52", "d"),
        raw("51", r#"{"odd":6}"#),
    ]);
    for wanted in 1..=12 {
        assert_eq!(
            read_all(&world, &mut Pages::default(), wanted),
            world.all(),
            "{wanted}"
        );
    }
}

/// Two that are equal and do not stand at one border are two. At one border nobody can tell them apart, and it is worse
/// to see one of them twice.
#[test]
fn the_same_bytes_are_dropped_only_at_the_same_border() {
    let null = |seconds: &str| at(seconds, item("null"));
    let world = World::of([
        entry("59", "a"),
        null("58"),
        null("57"),
        entry("56", "b"),
        entry("55", "c"),
        null("54"),
        entry("53", "d"),
        null("52"),
    ]);
    assert_eq!(read_all(&world, &mut Pages::default(), 4), world.all());

    let world = World::of([null("58.5"), entry("58", "a"), null("58")]);
    let mut pages = Pages::default();
    assert_eq!(read(&world, &mut pages, 2).1, world.all()[..2]);
    assert_eq!(read(&world, &mut pages, 2).1, [], "the second is not told");
    assert!(pages.all_came());
}

#[test]
fn what_google_receives_late_comes_if_it_is_not_newer_than_the_oldest_we_have() {
    let mut world = World::of([entry("59", "a"), entry("57", "b"), entry("50", "c")]);
    let mut pages = Pages::default();
    assert_eq!(read(&world, &mut pages, 2).1, world.all()[..2]);
    let [same_moment, older] = [entry("57", "a-late"), entry("53", "late")];
    world.receives([entry("58", "too-late"), same_moment.clone(), older.clone()]);
    assert_eq!(
        read(&world, &mut pages, 10).1,
        [same_moment.1, older.1, entry("50", "c").1]
    );
    assert!(pages.all_came());
}

#[test]
fn one_that_comes_late_is_not_taken_for_one_that_we_have() {
    let raw = |text: &str| at("59", item(text));
    for [first, second, late] in [
        [
            without_id("59", "one"),
            without_id("59", "two"),
            without_id("59", "late"),
        ],
        [raw("1"), raw("2"), raw("3")],
    ] {
        let mut pages = Pages::default();
        pages.ask(2);
        let time = entry("59", "a").1;
        let came = pages.only_new(vec![time.clone(), first.1.clone()]);
        assert_eq!(came, [time.clone(), first.1.clone()]);
        pages.ask(10);
        let came = pages.only_new(vec![time, late.1.clone(), first.1, second.1.clone()]);
        assert_eq!(came, [late.1, second.1]);
    }
}

/// Google counts requests of 1,000 entries, and everybody in the project shares them.
#[test]
fn a_few_that_come_again_do_not_cost_a_request() {
    // So many at the border, so many wanted, and then what is asked for and what of it is new.
    for (border, wanted, limit, new) in [
        (1, 1_000, 1_000, 999),
        (100, 1_000, 1_000, 900),
        (101, 1_000, 1_101, 1_000),
        (1_200, 1_000, 2_200, 1_000),
        // These fit beside the new ones.
        (1, 999, 1_000, 999),
        (1, 10, 11, 10),
        (100, 10, 110, 10),
        (70, 950, 1_000, 930),
        (100, 2_000, 2_000, 1_900),
    ] {
        let at_border = (0..border).map(|number| entry("59", &format!("{number}")));
        let older = (0..3_000).map(|number| entry("58", &format!("{number}")));
        let world = World::of(at_border.chain(older));
        let mut pages = Pages::default();
        read(&world, &mut pages, border);
        let (ask, came) = read(&world, &mut pages, wanted);
        assert_eq!((ask.limit, came.len()), (limit, new), "{border}, {wanted}");
    }
}

/// More would only cost requests, and hide one that is equal to another.
#[test]
fn a_page_asks_for_no_more_than_may_come_again() {
    let raw = |seconds: &str, text: &str| at(seconds, item(text));
    let world = World::of([
        raw("59", r#"{"odd":1}"#),
        entry("58", "a"),
        raw("58", r#"{"odd":2}"#),
        entry("58", "b"),
        entry("57", "c"),
        raw("56", r#"{"odd":3}"#),
        entry("55", "d"),
    ]);
    let limits = |wanted: &[u64]| -> Vec<u64> {
        let mut pages = Pages::default();
        let limits = wanted.iter();
        limits
            .map(|wanted| read(&world, &mut pages, *wanted).0.limit)
            .collect()
    };
    // The first one may have the time of the entry behind it, so it counts with it.
    assert_eq!(limits(&[1, 1, 1]), [1, 2, 3]);
    assert_eq!(limits(&[4, 1, 1, 1]), [4, 5, 3, 3]);
    assert_eq!(limits(&[6, 1, 1]), [6, 3, 3]);
}

/// Then a run is over. But if somebody does ask again, nothing may be missing or double.
#[test]
fn a_call_that_broke_off_takes_nothing_away() {
    let world = World::of(["a", "b", "c", "d"].map(|id| entry("59", id)));
    let all = world.all();
    let mut pages = Pages::default();
    assert_eq!(read(&world, &mut pages, 3).1, all[..3]);
    pages.ask(1);
    assert_eq!(pages.only_new(vec![all[0].clone()]), []);
    assert_eq!(read(&world, &mut pages, 1).1, all[3..]);
}

/// What the program sends decides nothing here, so an entry that stands at the wrong place must not hide others.
#[test]
fn an_entry_out_of_order_changes_nothing() {
    let mut pages = Pages::default();
    pages.ask(3);
    let sent = [entry("57", "a"), entry("59", "b"), entry("57", "c")].map(|(_, item)| item);
    assert_eq!(pages.only_new(sent.to_vec()), sent);
    let ask = pages.ask(10);
    assert_eq!(ask.up_to.unwrap().text, "2027-01-01T02:59:57Z");
    assert_eq!(ask.limit, 12);
    let (_, last) = entry("57", "d");
    let again = vec![sent[0].clone(), sent[2].clone(), last.clone()];
    assert_eq!(pages.only_new(again), [last]);
}

/// Many at a few moments, each written in one of several ways. Some have no id, and some cannot be read.
fn any_world(items: Vec<(u32, usize, u32)>) -> World {
    let items = items.into_iter().enumerate();
    World::of(items.map(|(number, (tenth, zeros, kind))| {
        let seconds = format!("30.{tenth}{}", "0".repeat(zeros));
        match kind {
            0 | 1 => without_id(&seconds, "no id"),
            2 => at(&seconds, item(&format!(r#"{{"odd":{number}}}"#))),
            3 => {
                let bytes = 20_000_000 + number as u64;
                at(&seconds, Item::TooLarge { bytes })
            }
            _ => entry(&seconds, &format!("id-{number}")),
        }
    }))
}

proptest! {
    #[test]
    fn every_entry_comes_once_and_in_its_order(
        items in vec((0..6_u32, 0..4_usize, 0..20_u32), 0..60),
        sizes in vec(1..12_u64, 1..8),
    ) {
        let world = any_world(items);
        let all = world.all();
        let has_others = all.iter().any(|item| !matches!(item, Item::Entry(_)));
        let mut pages = Pages::default();
        let mut came = Vec::new();
        for wanted in iter::repeat(sizes).flatten().take(all.len() + 1) {
            let (_, new) = read(&world, &mut pages, wanted);
            if !pages.all_came() {
                prop_assert!(new.len() as u64 >= wanted);
                prop_assert!(new.len() as u64 == wanted || has_others);
            }
            came.extend(new);
            if pages.all_came() {
                break;
            }
        }
        prop_assert!(pages.all_came());
        prop_assert!(came == all, "{} of {}", came.len(), all.len());
    }

    /// Here nobody can say which is which.
    #[test]
    fn equal_bytes_never_come_more_often_than_they_are(
        items in vec((0..4_u32, any::<bool>()), 0..40),
        wanted in 1..8_u64,
    ) {
        let items = items.into_iter().enumerate().map(|(number, (tenth, is_entry))| {
            let seconds = format!("30.{tenth}");
            if is_entry {
                entry(&seconds, &format!("id-{number}"))
            } else {
                at(&seconds, item("null"))
            }
        });
        let world = World::of(items);
        let came = read_all(&world, &mut Pages::default(), wanted);
        let split = |items: Vec<Item>| -> (Vec<Item>, usize) {
            let count = items.len();
            let entries = items.into_iter().filter(|item| matches!(item, Item::Entry(_)));
            let entries: Vec<_> = entries.collect();
            let others = count - entries.len();
            (entries, others)
        };
        let ((came, nulls), (all, most)) = (split(came), split(world.all()));
        prop_assert!(came == all);
        prop_assert!(nulls <= most && (nulls > 0) == (most > 0));
    }
}
