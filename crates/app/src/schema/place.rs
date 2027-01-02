//! Where the rows are. The list of GPUI knows how far it is scrolled, and what is here says where a row should be.

use super::{
    key::Key,
    rows::{Row, What},
};
use gpui_kit::{ListAlignment, ListOffset, ListState, Pixels, px};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub(super) const ROW: Pixels = px(24.);
/// Of a group, with the line above it.
pub(super) const HEADING: Pixels = px(26.);
/// What is drawn beyond both ends, so that nothing flickers.
const BEYOND: Pixels = px(120.);

pub(super) type Heights = Rc<RefCell<HashMap<Key, Pixels>>>;

pub(super) struct Place {
    pub list: ListState,
    /// Of the rows that are no line: messages, and a group while it gets a name.
    pub heights: Heights,
}

impl Place {
    pub fn new() -> Self {
        Self {
            list: ListState::new(0, ListAlignment::Top, BEYOND),
            heights: Heights::default(),
        }
    }

    /// After the rows have changed. Where they are, somebody has to say again.
    pub fn replace(&self, rows: &[Row]) {
        self.list.splice(0..self.list.item_count(), rows.len());
        let _ = self.list.clone().with_uniform_item_height(ROW);
        let mut heights = self.heights.borrow_mut();
        heights.retain(|key, _| rows.iter().any(|row| row.is(key)));
    }

    pub fn room(&self) -> Pixels {
        self.list.viewport_bounds().size.height
    }

    pub fn height(&self, row: &Row) -> Pixels {
        match &row.what {
            What::Message(..) | What::Group(_) | What::Unusable(_, true) => {
                let heights = self.heights.borrow();
                let least = match row.what {
                    What::Message(..) => ROW,
                    _ => HEADING,
                };
                heights.get(&row.key()).copied().unwrap_or(least)
            }
            _ => ROW,
        }
    }

    /// Where a row begins, counted from the upper end of what is visible.
    pub fn top_of(&self, rows: &[Row], at: usize) -> Pixels {
        let first = self.list.logical_scroll_top();
        let between = |range: std::ops::Range<usize>| {
            let rows = rows.get(range).unwrap_or_default().iter();
            rows.fold(px(0.), |sum, row| sum + self.height(row))
        };
        match at.checked_sub(first.item_ix) {
            Some(_) => between(first.item_ix..at) - first.offset_in_item,
            None => -between(at..first.item_ix) - first.offset_in_item,
        }
    }

    /// The row at this height, if there is one.
    pub fn row_at(&self, rows: &[Row], y: Pixels) -> Option<usize> {
        let first = self.list.logical_scroll_top();
        let mut top = -first.offset_in_item;
        for (at, row) in rows.iter().enumerate().skip(first.item_ix) {
            top += self.height(row);
            if y < top {
                return Some(at);
            }
        }
        None
    }

    /// Scrolls so that the row begins there. The list itself does not go beyond its ends.
    pub fn put(&self, rows: &[Row], at: usize, y: Pixels) {
        let (mut first, mut above) = (at, y);
        while above > px(0.) && first > 0 {
            first -= 1;
            above -= self.height(&rows[first]);
        }
        self.list.scroll_to(ListOffset {
            item_ix: first,
            offset_in_item: (-above).max(px(0.)),
        });
    }

    /// Scrolls no further than it takes to see the whole row, below those that stay at the top.
    pub fn reveal(&self, rows: &[Row], at: usize) {
        let Some(row) = rows.get(at) else {
            return;
        };
        let (top, height) = (self.top_of(rows, at), self.height(row));
        let first = ROW * above(rows, at).len() as f32;
        let last = self.room() - height;
        if top < first {
            self.put(rows, at, first);
        } else if top > last {
            self.put(rows, at, last.max(first));
        }
    }

    /// The rows that stay at the top although they are scrolled away, and where.
    pub fn stuck(&self, rows: &[Row]) -> Vec<(usize, Pixels)> {
        let first = self.list.logical_scroll_top();
        let start = (first.item_ix, -first.offset_in_item);
        stuck(rows, start, |row| self.height(row))
    }

    /// Where the person sees a row, which for one that is stuck is not where it lies.
    pub fn seen_at(&self, rows: &[Row], at: usize) -> Pixels {
        let stuck = self.stuck(rows);
        let stuck = stuck.iter().find(|(row, _)| *row == at);
        stuck.map_or_else(|| self.top_of(rows, at), |(_, y)| *y)
    }
}

/// Whether it stays at the top while what it contains passes. Not a group, or three rows would be gone for good.
fn sticks(row: &Row) -> bool {
    row.open == Some(true)
        && matches!(
            row.what,
            What::Source(..) | What::Schema(_) | What::Extension(..) | What::Relation(..)
        )
}

/// Those that stick, out of the ones that a row stands below. The outermost first.
fn above(rows: &[Row], at: usize) -> Vec<usize> {
    let mut all = Vec::new();
    let mut next = rows.get(at).and_then(|row| row.parent);
    while let Some(at) = next {
        if sticks(&rows[at]) {
            all.push(at);
        }
        next = rows[at].parent;
    }
    all.reverse();
    all
}

/// `start` is the first row that is visible, and where it begins, which is at or above 0.
fn stuck(
    rows: &[Row],
    start: (usize, Pixels),
    height: impl Fn(&Row) -> Pixels,
) -> Vec<(usize, Pixels)> {
    let mut stuck: Vec<usize> = Vec::new();
    let (mut at, mut top) = start;
    loop {
        let edge = ROW * stuck.len() as f32;
        while let Some(row) = rows.get(at)
            && top + height(row) <= edge
        {
            top += height(row);
            at += 1;
        }
        let mut chain = above(rows, at);
        if top < edge {
            chain.extend(rows.get(at).filter(|row| sticks(row)).map(|_| at));
        }
        match chain.get(stuck.len()) {
            Some(next) if chain.starts_with(&stuck) => stuck.push(*next),
            _ => break,
        }
    }
    // The end of what a row contains pushes it out.
    let last = ROW * stuck.len() as f32;
    let mut places: Vec<_> = (0..stuck.len())
        .map(|place| (stuck[place], ROW * place as f32))
        .collect();
    let (at, mut top) = start;
    for (at, row) in rows.iter().enumerate().skip(at) {
        if top >= last {
            break;
        }
        for (held, place) in &mut places {
            if at > *held && row.level <= rows[*held].level {
                *place = (*place).min(top - ROW);
            }
        }
        top += height(row);
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{key::Turned, rows::all, tests};

    fn rows() -> Vec<Row> {
        let mut turned = Turned::default();
        for thing in ["public", "billing"] {
            turned.turn(&Key::In(
                tandem_core::SourceId::new(1),
                thing.into(),
                crate::schema::key::Thing::Schema,
            ));
        }
        turned.turn(&Key::Source(tandem_core::SourceId::new(1)));
        all(&[tests::two_schemas()], 0, &turned)
    }

    /// Scrolled so many pixels, all rows being lines.
    fn at(rows: &[Row], scrolled: f32) -> Vec<(String, f32)> {
        let first = (scrolled / 24.) as usize;
        let start = (first, px(first as f32 * 24. - scrolled));
        let stuck = stuck(rows, start, |_| ROW);
        let named = stuck
            .into_iter()
            .map(|(at, y)| (rows[at].name().to_string(), y.as_f32()));
        named.collect()
    }

    #[test]
    fn the_source_and_the_schema_stay_until_the_next_one_pushes_them_out() {
        let rows = rows();
        let names: Vec<_> = rows.iter().map(|row| row.name().to_string()).collect();
        assert_eq!(
            names,
            ["orders-dev", "public", "a", "b", "c", "billing", "d", "e"]
        );
        let held = |schema: &str, y: f32| vec![("orders-dev".to_owned(), 0.), (schema.into(), y)];
        assert_eq!(at(&rows, 0.), []);
        assert_eq!(at(&rows, 1.), held("public", 24.));
        assert_eq!(at(&rows, 50.), held("public", 24.));
        // `billing` begins at 120, so at 72 it touches `public`, and at 84 it has pushed it half out.
        assert_eq!(at(&rows, 72.), held("public", 24.));
        assert_eq!(at(&rows, 84.), held("public", 12.));
        assert_eq!(at(&rows, 97.), held("billing", 24.));
    }

    /// It says nothing that the name of the schema below it does not say.
    #[test]
    fn the_row_of_the_system_schemas_does_not_stay() {
        let turned = tests::system_unfolded(&[]);
        let rows = all(&[tests::with_system()], 0, &turned);
        let class = rows.iter().position(|row| row.name() == "pg_class");
        let held = at(&rows, class.unwrap() as f32 * 24.);
        let held: Vec<_> = held.iter().map(|(name, _)| &**name).collect();
        assert_eq!(held, ["orders-dev", "pg_catalog"]);
    }
}
