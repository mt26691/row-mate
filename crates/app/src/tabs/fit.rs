//! How wide each tab is, and which part of the row can be seen. Only numbers, in pixels from the left end of the row.

use std::ops::Range;

/// A tab is not narrower than this, unless its whole name needs less.
pub const LEAST: f32 = 120.;
/// The same for a name with its source behind it.
pub const LEAST_WITH_SOURCE: f32 = 200.;
/// A cut end fades over this width.
pub const FADE: f32 = 28.;

/// What a tab asks for.
#[derive(Clone, Copy, Debug)]
pub struct Wish {
    /// With everything.
    pub full: f32,
    /// Without the word for its state.
    pub bare: f32,
    pub least: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Where the tabs begin and end.
    pub tabs: Vec<Range<f32>>,
    /// The words for the states are there.
    pub words: bool,
    /// Not everything is there at its full width, so the list button is.
    pub crowded: bool,
    /// What can be seen of it at once.
    pub room: f32,
}

/// Shares out `room`. If not everything fits, `button` of it goes to the list button, first the words go, then all
/// tabs narrow together, and in the end the row is longer than what can be seen of it.
pub fn row(wishes: &[Wish], room: f32, button: f32) -> Row {
    let sum = |width: fn(&Wish) -> f32| wishes.iter().map(width).sum::<f32>();
    if sum(|wish| wish.full) <= room {
        return Row::of(wishes.iter().map(|wish| wish.full), true, false, room);
    }
    let room = (room - button).max(0.);
    if sum(|wish| wish.bare) <= room {
        return Row::of(wishes.iter().map(|wish| wish.bare), false, true, room);
    }
    let share = share(wishes, room);
    let widths = wishes
        .iter()
        .map(|wish| (wish.bare * share).max(wish.least));
    Row::of(widths, false, true, room)
}

/// The part of its width that every tab keeps which is not at its least yet.
fn share(wishes: &[Wish], room: f32) -> f32 {
    let mut share = 0.;
    // Each round some more tabs are at their least, so there are at most as many rounds as tabs.
    for _ in wishes {
        let (mut narrow, mut others) = (0., 0.);
        for wish in wishes {
            match share > 0. && wish.bare * share <= wish.least {
                true => narrow += wish.least,
                false => others += wish.bare,
            }
        }
        let next = if others > 0. {
            ((room - narrow) / others).max(0.)
        } else {
            0.
        };
        if (next - share).abs() < f32::EPSILON || next == 0. {
            return next;
        }
        share = next;
    }
    share
}

impl Row {
    fn of(widths: impl Iterator<Item = f32>, words: bool, crowded: bool, room: f32) -> Self {
        let mut at = 0.;
        let tabs = widths.map(|width| {
            let from = at;
            at += width;
            from..at
        });
        Self {
            tabs: tabs.collect(),
            words,
            crowded,
            room,
        }
    }

    pub fn length(&self) -> f32 {
        self.tabs.last().map_or(0., |tab| tab.end)
    }

    /// How far the row can go to the left.
    fn most(&self) -> f32 {
        (self.length() - self.room).max(0.)
    }

    /// A place to which the row can go, as near as possible to `gone`.
    pub fn held(&self, gone: f32) -> f32 {
        gone.clamp(0., self.most())
    }

    /// How far the row has to go to the left, so that this tab can be seen whole and nothing of it fades.
    pub fn shows(&self, tab: usize, gone: f32) -> f32 {
        let Some(tab) = self.tabs.get(tab) else {
            return self.held(gone);
        };
        let gone = gone.max(tab.end + FADE - self.room);
        self.held(gone.min(tab.start - FADE))
    }

    /// The tabs whose mark is out of sight.
    pub fn hidden(&self, gone: f32) -> impl Iterator<Item = usize> {
        const MARK: Range<f32> = 12.0..26.0;
        let seen = gone..gone + self.room;
        let hidden = move |tab: &Range<f32>| {
            tab.start + MARK.start < seen.start || tab.start + MARK.end > seen.end
        };
        let tabs = self.tabs.iter().enumerate();
        tabs.filter(move |(_, tab)| hidden(tab)).map(|(at, _)| at)
    }

    /// Whether tabs are cut off at the left end and at the right end.
    pub fn cut(&self, gone: f32) -> (bool, bool) {
        (gone > 0.5, gone < self.most() - 0.5)
    }

    /// Between which tabs something would be put that is dropped here: behind that many of them.
    pub fn gap(&self, x: f32) -> usize {
        let middle = |tab: &Range<f32>| f32::midpoint(tab.start, tab.end);
        let before = self.tabs.iter().take_while(|tab| middle(tab) < x);
        before.count()
    }

    /// Where the line for such a place is.
    pub fn line(&self, gap: usize) -> f32 {
        match self.tabs.get(gap) {
            Some(tab) => tab.start,
            None => self.length(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(bare: f32, word: f32) -> Wish {
        Wish {
            full: bare + word,
            bare,
            least: LEAST.min(bare),
        }
    }

    fn widths(row: &Row) -> Vec<f32> {
        row.tabs.iter().map(|tab| tab.end - tab.start).collect()
    }

    #[test]
    fn with_room_every_tab_has_its_word_and_there_is_no_button() {
        let row = row(&[wish(150., 50.), wish(100., 0.)], 300., 60.);
        assert_eq!(widths(&row), [200., 100.]);
        assert!(row.words && !row.crowded);
        assert_eq!(row.hidden(0.).count(), 0);
    }

    #[test]
    fn the_words_go_first() {
        let row = row(&[wish(150., 50.), wish(100., 0.)], 299., 40.);
        assert_eq!(widths(&row), [150., 100.]);
        assert!(!row.words && row.crowded);
    }

    #[test]
    fn then_all_narrow_together_and_the_one_on_top_does_not() {
        let top = Wish {
            full: 220.,
            bare: 220.,
            least: 220.,
        };
        let row = row(
            &[top, wish(200., 0.), wish(160., 0.), wish(90., 0.)],
            660.,
            60.,
        );
        let widths = widths(&row);
        assert_eq!(widths[0], 220.);
        assert_eq!(widths[3], 90., "its name needs no more");
        assert!((120.0..200.).contains(&widths[1]) && (120.0..160.).contains(&widths[2]));
        assert!(
            (row.length() - 600.).abs() < 0.01,
            "and all the room is used"
        );
    }

    #[test]
    fn at_last_the_row_is_longer_than_its_room() {
        let wishes = vec![wish(180., 0.); 60];
        let row = row(&wishes, 1_000., 60.);
        assert!(widths(&row).iter().all(|width| *width == LEAST));
        assert_eq!(row.length(), 60. * LEAST);
        assert_eq!(row.cut(0.), (false, true));
        assert_eq!(row.cut(row.most()), (true, false));
    }

    #[test]
    fn the_tab_that_is_wanted_is_seen_whole() {
        let row = row(&vec![wish(180., 0.); 60], 1_000., 60.);
        for tab in [0, 1, 20, 58, 59] {
            for before in [0., 500., row.most()] {
                let gone = row.shows(tab, before);
                let place = &row.tabs[tab];
                assert!(place.start >= gone && place.end <= gone + row.room);
                assert!(row.hidden(gone).all(|hidden| hidden != tab));
            }
        }
        assert_eq!(row.shows(3, 10.), 10., "nothing moves without need");
    }

    #[test]
    fn a_window_without_any_room_is_no_fault() {
        for room in [0., 30.] {
            let row = row(&[wish(180., 40.), wish(300., 0.)], room, 60.);
            assert_eq!(row.shows(1, 0.), row.held(row.shows(1, 0.)));
        }
        let none = super::row(&[], 500., 60.);
        assert_eq!((none.length(), none.gap(10.), none.line(0)), (0., 0, 0.));
    }

    #[test]
    fn what_is_dropped_goes_to_the_nearer_side_of_a_tab() {
        let row = row(&[wish(130., 0.), wish(130., 0.)], 500., 60.);
        assert_eq!(
            [0., 64., 66., 190., 200., 900.].map(|x| row.gap(x)),
            [0, 0, 1, 1, 2, 2]
        );
        assert_eq!([0, 1, 2].map(|gap| row.line(gap)), [0., 130., 260.]);
    }
}
