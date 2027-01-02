//! What we know about the objects that a tree names only by their numbers.
//!
//! Everything is read when a statement first needs it, see `loading.rs`, and then kept for as long as the catalog of the
//! server stays the same.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use tandem_connector_api::{CodeRef, ColumnRef, Origin, RelationRef};

use super::allowed::{FIRST_OF_USERS, JSON, SIMPLE};
use super::marks::{Columns, Mark, Marks, Piece, Place, Source};

/// Which columns of a source are masked, as far as somebody said so. Copies of them are found here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Masks {
    words: Vec<String>,
    by_hand: BTreeSet<(u32, i32)>,
}

impl Masks {
    /// A column is masked if one of the words is in its name, as in `work_email`, and a key in JSON likewise. Those that
    /// are masked by hand are given by the numbers of the table and of the column.
    pub fn new(
        words: impl IntoIterator<Item = String>,
        by_hand: impl IntoIterator<Item = (u32, i32)>,
    ) -> Self {
        let words: BTreeSet<_> = words.into_iter().map(|word| word.to_lowercase()).collect();
        Self {
            words: words.into_iter().collect(),
            by_hand: by_hand.into_iter().collect(),
        }
    }

    pub fn word_in(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        let mut parts = name.split('_');
        parts.find_map(|part| self.words.iter().position(|word| word == part))
    }

    /// The first masked word in the name of a key. It can also be a whole text with names in it, and other letters between
    /// them.
    pub fn key_in(&self, name: &[u8]) -> Option<usize> {
        let text = String::from_utf8_lossy(name).to_lowercase();
        let words = text.split(|letter: char| !letter.is_alphanumeric() && letter != '_');
        // A byte that stands directly before a name can look like a letter.
        let plain = text.split(|letter: char| !letter.is_ascii_lowercase() && letter != '_');
        words.chain(plain).find_map(|word| self.word_in(word))
    }

    /// Whether one of the words is anywhere in it.
    pub fn is_anywhere_in(&self, text: &[u8]) -> bool {
        let text = String::from_utf8_lossy(text).to_lowercase();
        self.words.iter().any(|word| text.contains(word))
    }

    pub fn by_hand(&self) -> impl Iterator<Item = (u32, i32)> {
        self.by_hand.iter().copied()
    }
}

#[derive(Debug)]
pub(super) struct Function {
    pub name: String,
    pub signature: String,
    /// It only reads, and we know what.
    pub is_known: bool,
    /// Declared to change nothing. Good enough inside of a policy, which whoever sends the statement neither chose nor
    /// can change.
    pub is_steady: bool,
}

#[derive(Debug)]
pub(super) struct Operator {
    pub signature: String,
    pub function: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Check {
    None,
    /// Until all it calls is known.
    Doubtful,
    Fine,
}

/// What a column shows that has a whole row of a table or view as its type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Row {
    pub has_masked: bool,
    pub has_json: bool,
}

#[derive(Debug)]
pub(super) struct Type {
    pub signature: String,
    /// What it is made of: elements, fields, the type below a domain or a range.
    pub parts: BTreeSet<u32>,
    /// A base type that is neither of PostgreSQL nor of an extension that we know. Even showing a value runs its code.
    pub is_strange: bool,
    /// Comparing or sorting its values runs code of the user's own.
    pub has_own_order: bool,
    pub has_own_cast: bool,
    pub has_masked_field: bool,
    /// Of a domain, the type below it.
    pub base: u32,
    /// An enum, and none of its words can hold an object.
    pub is_plain_enum: bool,
    /// It has fields.
    pub is_row: bool,
    /// What a domain demands of its values.
    pub check: Check,
    /// For the row type of a table or view: what comes out of it beyond the names of the columns.
    pub row: Option<Row>,
    /// As in [`Relation::is_temporary`].
    pub is_temporary: bool,
}

/// What holds for a type and everything in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Traits {
    pub is_strange: bool,
    /// Making a value of it, or comparing two, runs code of the user's own.
    pub is_own: bool,
    pub has_own_cast: bool,
    pub has_json: bool,
    pub has_masked_field: bool,
    /// No value of it can hold an object: a number, or an array of them.
    pub is_simple: bool,
}

#[derive(Debug)]
pub(super) struct Column {
    pub name: String,
    pub of_type: u32,
}

#[derive(Debug)]
pub(super) struct Relation {
    pub named: RelationRef,
    /// It only holds rows of this server.
    pub is_known: bool,
    /// Who reads it can run a volatile function of somebody's own, which an index or a partition key brings along. That
    /// says nothing about where its columns come from.
    pub has_own_code: bool,
    /// Only one session has it, and its number can mean something else in the next.
    pub is_temporary: bool,
    /// It is no permanent table of a user, or one that inherits from it is none. Whoever sends a statement can have
    /// filled a temporary one, and writes into the catalog of the server just by being connected.
    pub can_hold_guesses: bool,
    pub columns: BTreeMap<i32, Column>,
    /// Which column is generated from which.
    pub generated: Vec<(i32, i32)>,
    pub family: u32,
}

/// Tables that share their columns, such as a table with its partitions. A mask in one holds for all.
#[derive(Debug, Default)]
pub(super) struct Family {
    pub masked: BTreeSet<String>,
    /// Texts that were taken out of a JSON value, and can hold such a value themselves.
    pub parts: BTreeSet<String>,
    /// Columns of a materialized view, and generated ones, that are no copy of what a permanent table holds.
    pub computed: BTreeSet<String>,
}

/// An expression in the catalog that is judged like a statement.
#[derive(Debug)]
pub(super) struct Definition {
    pub of: Defined,
    /// `None` if the server did not explain it.
    pub tree: Option<String>,
}

#[derive(Debug)]
pub(super) enum Defined {
    /// The checks of this domain.
    Domain(u32),
    /// All of a table or view, whose row type this is.
    Row(u32),
    /// What a materialized view stores, or how columns are generated: one column of the result for each name.
    Columns { family: u32, names: Vec<String> },
}

/// Numbers of objects that we do not know yet.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Missing {
    pub functions: BTreeSet<u32>,
    pub operators: BTreeSet<u32>,
    pub types: BTreeSet<u32>,
    pub relations: BTreeSet<u32>,
}

impl Missing {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn extend(&mut self, other: Self) {
        self.functions.extend(other.functions);
        self.operators.extend(other.operators);
        self.types.extend(other.types);
        self.relations.extend(other.relations);
    }
}

/// The state of the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Print {
    /// One number over everything in it that matters here.
    pub number: String,
    /// In any other encoding, a masked word can have bytes that we do not know.
    pub is_utf8: bool,
}

/// Starts empty, and can be used for all sessions of one source.
#[derive(Debug)]
pub(crate) struct Objects {
    pub(super) masks: Arc<Masks>,
    /// As the server had it before we read the rest.
    pub(super) print: Option<Print>,
    pub(super) functions: HashMap<u32, Function>,
    pub(super) operators: HashMap<u32, Operator>,
    pub(super) types: HashMap<u32, Type>,
    pub(super) traits: HashMap<u32, Traits>,
    pub(super) relations: HashMap<u32, Relation>,
    pub(super) families: HashMap<u32, Family>,
    /// Not judged to the end yet. Nothing may be said about a statement before this is empty.
    pub(super) open: Vec<Definition>,
}

impl Objects {
    pub fn new(masks: Masks) -> Self {
        Self::empty(Arc::new(masks))
    }

    pub(super) fn empty(masks: Arc<Masks>) -> Self {
        Self {
            masks,
            print: None,
            functions: HashMap::new(),
            operators: HashMap::new(),
            types: HashMap::new(),
            traits: HashMap::new(),
            relations: HashMap::new(),
            families: HashMap::new(),
            open: Vec::new(),
        }
    }

    /// Takes everything out. Whoever fails on the way leaves nothing behind that is only half known.
    pub(super) fn take(&mut self) -> Self {
        let empty = Self::empty(self.masks.clone());
        std::mem::replace(self, empty)
    }

    /// Other sessions do not see these, and the next table of this session can have their numbers.
    pub(super) fn forget_temporary(&mut self) {
        self.relations.retain(|_, relation| !relation.is_temporary);
        let families = self.relations.values().map(|relation| relation.family);
        let families: BTreeSet<_> = families.collect();
        self.families.retain(|number, _| families.contains(number));
        self.types.retain(|_, of| !of.is_temporary);
        self.traits
            .retain(|number, _| self.types.contains_key(number));
    }

    /// Call it after a change to the types.
    pub(super) fn work_out_traits(&mut self) {
        let of_itself = |number: &u32, of: &Type| {
            let row = of.row.clone().unwrap_or_default();
            Traits {
                is_strange: of.is_strange,
                is_own: of.is_strange || of.has_own_order || of.check == Check::Doubtful,
                has_own_cast: of.has_own_cast,
                has_json: JSON.contains(number) || row.has_json,
                has_masked_field: of.has_masked_field || row.has_masked,
                is_simple: of.is_plain_enum || is_simple(*number),
            }
        };
        let types = self.types.iter();
        self.traits = types
            .map(|(number, of)| (*number, of_itself(number, of)))
            .collect();
        loop {
            let mut is_done = true;
            for (number, of) in &self.types {
                let before = self.traits.get(number).copied().unwrap_or_default();
                let parts = of.parts.iter().filter_map(|part| self.traits.get(part));
                let mut now = parts.clone().fold(before, |all, part| Traits {
                    is_strange: all.is_strange || part.is_strange,
                    is_own: all.is_own || part.is_own,
                    has_own_cast: all.has_own_cast || part.has_own_cast,
                    has_json: all.has_json || part.has_json,
                    has_masked_field: all.has_masked_field || part.has_masked_field,
                    ..all
                });
                // An array, a range or a domain has one part. A row can have more, and is not one of these.
                now.is_simple |=
                    of.parts.len() == 1 && !of.is_row && parts.clone().any(|part| part.is_simple);
                if now != before {
                    self.traits.insert(*number, now);
                    is_done = false;
                }
            }
            if is_done {
                return;
            }
        }
    }

    pub(super) fn traits_of(&self, of_type: u32) -> Traits {
        let known = self.traits.get(&of_type).copied();
        known.unwrap_or_else(|| Traits {
            is_simple: is_simple(of_type),
            ..Traits::default()
        })
    }

    /// The type below a domain, and below the domain under it.
    pub(super) fn base_of(&self, mut of_type: u32) -> u32 {
        while let Some(known) = self.types.get(&of_type)
            && known.base != 0
        {
            of_type = known.base;
        }
        of_type
    }

    pub(super) fn is_utf8(&self) -> bool {
        self.print.as_ref().is_some_and(|print| print.is_utf8)
    }

    /// The marks of every column of a relation that we know.
    pub(super) fn columns(&self, number: u32, relation: &Relation) -> Columns {
        let computed = self.families.get(&relation.family);
        let computed = computed.map(|family| &family.computed);
        let marks = relation.columns.iter().map(|(at, column)| {
            let mark = self.mark(number, relation, *at, column);
            let is_guess = relation.can_hold_guesses
                || computed.is_some_and(|computed| computed.contains(&column.name));
            let guess = is_guess.then_some(Mark::Guess);
            (*at, mark.into_iter().chain(guess).collect())
        });
        let mut known: BTreeMap<_, _> = marks.collect();
        if number < FIRST_OF_USERS {
            let rest = Marks::from([Mark::Guess]);
            return Columns { known, rest };
        }
        known.extend((SYSTEM_COLUMNS..0).map(|at| (at, Marks::new())));
        // Newer than what we have read.
        let rest = Marks::from([Mark::Odd]);
        Columns { known, rest }
    }

    fn mark(&self, number: u32, relation: &Relation, at: i32, column: &Column) -> Option<Mark> {
        let place = Place::Column {
            relation: number,
            column: at,
        };
        let family = self.families.get(&relation.family);
        let traits = self.traits_of(column.of_type);
        let plain = Some(Mark::Plain((place, Piece::Whole)));
        if family.is_some_and(|family| family.masked.contains(&column.name)) {
            return plain;
        }
        if number < FIRST_OF_USERS {
            return None;
        }
        if traits.has_masked_field || self.masks.word_in(&column.name).is_some() {
            return plain;
        }
        if traits.has_json {
            return Some(Mark::Json(place));
        }
        let is_part = family.is_some_and(|family| family.parts.contains(&column.name));
        is_part.then_some(Mark::Part(place))
    }

    /// Also if nobody knows the relation or the column.
    pub(super) fn is_masked(&self, relation: u32, column: i32) -> bool {
        let Some(known) = self.relations.get(&relation).filter(|known| known.is_known) else {
            return true;
        };
        let columns = self.columns(relation, known);
        let has = |mark: &Mark| matches!(mark, Mark::Plain(_) | Mark::Odd);
        columns.at(column).iter().any(has)
    }

    pub(super) fn relation_ref(&self, number: u32) -> RelationRef {
        match self.relations.get(&number) {
            Some(relation) => relation.named.clone(),
            None => RelationRef {
                number: Some(number),
                schema: None,
                name: number.to_string(),
            },
        }
    }

    pub(super) fn column_ref(&self, relation: u32, column: i32) -> ColumnRef {
        let known = self.relations.get(&relation);
        let known = known.and_then(|relation| relation.columns.get(&column));
        ColumnRef {
            relation: self.relation_ref(relation),
            number: column.try_into().ok(),
            name: known.map_or_else(|| column.to_string(), |column| column.name.clone()),
        }
    }

    pub(super) fn origin(&self, (place, piece): Source) -> Origin {
        let column = match place {
            Place::Column { relation, column } => Some(self.column_ref(relation, column)),
            Place::Text => None,
        };
        let key = match piece {
            Piece::Whole => match column {
                Some(column) => return Origin::Column(column),
                None => None,
            },
            Piece::AnyKey => None,
            Piece::Key(word) => self.masks.words.get(word).cloned(),
        };
        Origin::JsonKey { column, key }
    }

    pub(super) fn type_ref(&self, number: u32) -> CodeRef {
        let signature = self.types.get(&number).map(|of| of.signature.clone());
        code_ref(number, signature)
    }
}

pub(super) fn code_ref(number: u32, signature: Option<String>) -> CodeRef {
    let signature = signature.unwrap_or_else(|| number.to_string());
    CodeRef { number, signature }
}

fn is_simple(of_type: u32) -> bool {
    SIMPLE.contains(&of_type)
}

/// The columns that the server adds to each table, such as `ctid`, have numbers from here to -1.
const SYSTEM_COLUMNS: i32 = -7;
