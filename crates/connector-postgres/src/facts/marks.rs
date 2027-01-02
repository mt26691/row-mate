//! What sticks to a value on its way through a statement.

use std::collections::{BTreeMap, BTreeSet};

use tandem_connector_api::{Origin, Output};

/// Where something masked comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Place {
    Column {
        relation: u32,
        column: i32,
    },
    /// JSON that the statement put together, or read from a text. No column stands for it.
    Text,
}

/// How much of a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Piece {
    /// The column is masked.
    Whole,
    /// A key in JSON, and nobody knows which.
    AnyKey,
    /// The masked word at this place of [`Masks::words`](super::Masks) is in the name of a key.
    Key(usize),
}

pub(super) type Source = (Place, Piece);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Mark {
    /// The masked value itself.
    Plain(Source),
    /// Something computed from it.
    Made(Source),
    /// A JSON value that can hold masked keys.
    Json(Place),
    /// A text that can be such a JSON value, for example behind a harmless key.
    Part(Place),
    /// The statement itself made it, and it can hold a masked key. Whoever compares it with one of the two above learns
    /// what stands there.
    Guess,
    /// What came out of something that we do not know.
    Odd,
    /// It has a type with code of the user's own. Showing it is fine, and nothing else.
    Own(u32),
    /// It has a type with a cast to JSON of the user's own.
    Cast(u32),
}

impl Mark {
    /// Whether masked keys have to be looked for.
    pub fn is_json(self) -> bool {
        matches!(self, Self::Json(_) | Self::Part(_))
    }

    pub fn source(self) -> Option<Source> {
        match self {
            Self::Plain(source) | Self::Made(source) => Some(source),
            Self::Json(place) | Self::Part(place) => Some((place, Piece::AnyKey)),
            Self::Guess | Self::Odd | Self::Own(_) | Self::Cast(_) => None,
        }
    }
}

pub(super) type Marks = BTreeSet<Mark>;

/// What is left after computing something. Unlike a text, JSON keeps its keys, and a type keeps its code.
pub(super) fn made(marks: Marks) -> Marks {
    let made = marks.into_iter().map(|mark| match mark {
        Mark::Plain(source) => Mark::Made(source),
        other => other,
    });
    made.collect()
}

/// The worst that sticks to it decides, and every source is named.
pub(super) fn output(marks: &Marks, name: impl Fn(Source) -> Origin) -> Output {
    if marks.contains(&Mark::Odd) {
        return Output::Unknown;
    }
    let has = |test: fn(&Mark) -> bool| marks.iter().any(test);
    let origins = || {
        marks
            .iter()
            .filter_map(|mark| mark.source())
            .map(name)
            .collect()
    };
    if has(|mark| matches!(mark, Mark::Made(_))) {
        Output::Made(origins())
    } else if has(|mark| matches!(mark, Mark::Plain(_))) {
        Output::Plain(origins())
    } else if has(|mark| mark.is_json()) {
        Output::Json(origins())
    } else {
        Output::Clean
    }
}

/// The columns of something in `FROM`, by number.
#[derive(Clone, Debug, Default)]
pub(super) struct Columns {
    pub known: BTreeMap<i32, Marks>,
    /// Holds for every other column.
    pub rest: Marks,
}

impl Columns {
    pub fn all_are(rest: Marks) -> Self {
        Self {
            known: BTreeMap::new(),
            rest,
        }
    }

    pub fn known(known: BTreeMap<i32, Marks>) -> Self {
        Self {
            known,
            rest: Marks::new(),
        }
    }

    pub fn at(&self, column: i32) -> &Marks {
        self.known.get(&column).unwrap_or(&self.rest)
    }

    /// How much there is to copy.
    pub fn size(&self) -> usize {
        let columns = self.known.values().map(|marks| marks.len() + 1);
        columns.sum::<usize>() + self.rest.len()
    }

    /// What a whole row has. The columns of the server itself, such as `ctid`, are not in it.
    pub fn row(&self) -> Marks {
        let mut columns = self.known.range(1..).map(|(_, marks)| marks).peekable();
        if columns.peek().is_none() {
            return self.rest.clone();
        }
        columns.flatten().copied().collect()
    }
}
