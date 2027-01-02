//! `apply` runs between a key press and the picture, so it has to be over at once, also in a long text.

use std::time::{Duration, Instant};

use tandem_core::*;

use crate::desk::{edit, edit_tab, nobody_asks, open_tab, source};

const LINES: usize = 50_000;
const EDITS: usize = 10_000;
const LIMIT: Duration = Duration::from_millis(1);

fn long_text() -> String {
    (0..LINES)
        .map(|line| match line % 3 {
            0 => format!("SELECT order_id, amount FROM payments WHERE order_id = {line};\n"),
            1 => "-- Đối soát giao dịch của ngày hôm qua, chưa xong\n".to_owned(),
            _ => "-- Đo\u{302}\u{301}i soa\u{301}t giao di\u{323}ch\n".to_owned(),
        })
        .collect()
}

/// Numbers that look random and are the same in every round.
struct Dice(u64);

impl Dice {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % end
    }
}

/// What a person does to a text: types letters, deletes, and now and then pastes a line.
fn an_edit(dice: &mut Dice, text: &Rope, at: usize) -> TextEdit {
    let at = text.floor_char_boundary(at);
    match dice.below(10) {
        0..=5 => edit(
            at,
            at,
            ["a", "ế", "e\u{302}\u{301}", ";", "\n"][dice.below(5)],
        ),
        6..=8 => edit(text.floor_char_boundary(at.saturating_sub(1)), at, ""),
        _ => edit(at, at, "SELECT * FROM payments WHERE note = 'đối soát';\n"),
    }
}

/// Sends the same edits five times and keeps the best time of each. Work of our own takes its time in every round. An
/// interruption by another program, or a slow page of fresh memory, does not hit the same edit five times.
fn times(text: &str, at_random: bool) -> Vec<Duration> {
    let mut best = vec![Duration::MAX; EDITS];
    for _ in 0..5 {
        let mut workspace = Workspace::new(vec![source(1)]);
        let now = Timestamp::from_micros(0);
        let mut id = 1;
        let mut send = |workspace: &mut Workspace, command| {
            id += 1;
            let envelope = Envelope::new(CommandId::new(id), Actor::Human, now, command);
            let start = Instant::now();
            let applied = workspace.apply(envelope, &nobody_asks());
            (start.elapsed(), applied.unwrap())
        };
        send(&mut workspace, open_tab(text));
        let tab = workspace.tabs()[0].id;
        let mut dice = Dice(1);
        let mut at = text.len() / 2;
        // As after each `apply` in the app: whoever draws holds the tab, so nothing can be changed in place.
        let mut drawn;
        for best in &mut best {
            drawn = workspace.tabs().to_vec();
            let now = &drawn[0];
            if at_random {
                at = dice.below(now.text.len() + 1);
            }
            let edit = an_edit(&mut dice, &now.text, at);
            at = edit.range.start() + edit.text.len();
            let (took, _) = send(&mut workspace, edit_tab(tab, now.revision, vec![edit]));
            *best = took.min(*best);
        }
    }
    best.sort_unstable();
    best
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "only a release build says anything about speed: cargo test --release -p tandem-core typing"
)]
fn typing_into_50_000_lines_takes_under_a_millisecond() {
    let text = long_text();
    for (place, at_random) in [("in one place", false), ("at random places", true)] {
        let times = times(&text, at_random);
        let (median, worst) = (times[EDITS / 2], times[EDITS - 1]);
        println!("{EDITS} edits {place}: median {median:?}, worst {worst:?}");
        assert!(worst < LIMIT, "{place}: {worst:?}");
    }
}
