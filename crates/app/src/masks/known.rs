//! What the workspace knows about the columns of one source, and the rows that come of it.
//!
//! A wish of the human holds at once, and the next list of the server is there a moment later. In between, the last list
//! and the wishes together say what will be in it.

use super::words;
use crate::{
    parts::{find, hidden::written_out},
    strings::{form::Words, masks as text},
    tabs::ago,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use tandem_core::{
    ColumnRef, MaskList, MaskReason, MaskRule, MaskedColumn, Masks, RelationRef, SourceId,
    Timestamp, Workspace,
};
use tandem_runtime::{Relation, Schema};

/// So many names of new tables, and the others are counted.
const NAMED: usize = 3;

/// As far as it is known at one moment.
#[derive(Clone)]
pub(crate) struct Known {
    masks: Arc<Masks>,
    /// The last list, also if it does not hold any more.
    pub list: Option<Arc<MaskList>>,
    /// Whether it was made with the masks of now.
    holds: bool,
    /// Why it can miss a column. Also one that holds can be from another day, and then it is read again.
    pub doubt: Option<Doubt>,
    /// The tables whose columns nobody has looked at, by number.
    new: BTreeSet<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doubt {
    BeingRead,
    Failed,
}

/// A column as the server knows it: by its numbers if it has some, because names can change.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Id<'a> {
    Numbers(u32, u32),
    Names(Option<&'a str>, &'a str, &'a str),
}

impl<'a> Id<'a> {
    fn of(column: &'a ColumnRef) -> Self {
        let RelationRef {
            number,
            schema,
            name,
        } = &column.relation;
        match (number, column.number) {
            (Some(relation), Some(column)) => Self::Numbers(*relation, column),
            _ => Self::Names(schema.as_deref(), name, &column.name),
        }
    }
}

impl Known {
    pub fn of(source: SourceId, workspace: &Workspace) -> Self {
        let policy = workspace.policy(source);
        let masked = workspace.masked_columns(source);
        let new = policy.tables.as_ref();
        Self {
            masks: policy.masks.clone(),
            list: masked.and_then(|masked| masked.last()).cloned(),
            holds: masked.is_some_and(|masked| masked.known().is_some()),
            doubt: masked.and_then(|masked| match masked.error() {
                Some(_) => Some(Doubt::Failed),
                None => masked.is_being_read().then_some(Doubt::BeingRead),
            }),
            new: new.map_or_else(BTreeSet::new, |tables| tables.new.keys().copied().collect()),
        }
    }

    pub fn has_new_tables(&self) -> bool {
        !self.new.is_empty()
    }

    pub fn new_tables(&self) -> usize {
        self.new.len()
    }

    fn is_new(&self, relation: &RelationRef) -> bool {
        relation
            .number
            .is_some_and(|number| self.new.contains(&number))
    }

    /// Those of the new tables that the list has a name for.
    pub fn names_of_new(&self) -> Vec<&RelationRef> {
        let tables = self.list.iter().flat_map(|list| &list.tables);
        tables.filter(|table| self.is_new(table)).collect()
    }

    /// What agents do not get, or will not get as soon as the next list is there. `None` if nobody has made a list yet.
    pub fn masked(&self) -> Option<Vec<MaskedColumn>> {
        let list = self.list.as_ref()?;
        // A copy opens with its original, before the next list says so.
        let open = list.open_with(&self.masks, None);
        let listed = list.masked.iter();
        let listed = listed.filter(|one| !open.has(&one.column));
        let mut all: Vec<MaskedColumn> = listed.cloned().collect();
        if !self.holds {
            let there: BTreeSet<_> = list.masked.iter().map(|one| Id::of(&one.column)).collect();
            let tables: BTreeSet<_> = list.tables.iter().map(|table| table.number).collect();
            // A rule can be older than the list and about a column that is gone.
            let is_wish = |column: &ColumnRef, rule: &MaskRule| match rule {
                MaskRule::Masked { since } => *since >= list.at,
                MaskRule::HadName { until: None, .. } => tables.contains(&column.relation.number),
                MaskRule::HadName { .. } | MaskRule::Shown { .. } => false,
            };
            let wishes = self.masks.columns();
            let wishes = wishes.filter(|one| {
                is_wish(&one.column, &one.rule) && !there.contains(&Id::of(&one.column))
            });
            all.extend(wishes.filter_map(|one| {
                Some(MaskedColumn {
                    column: one.column.clone(),
                    why: vec![self.masks.reason(&one.column)?],
                })
            }));
        }
        Some(all)
    }

    /// What the human's yes to this column does to the others. `None` if there is nothing to ask: agents get it already, or
    /// nobody knows its copies.
    pub(super) fn unmasking(&self, column: &ColumnRef) -> Option<Unmasking> {
        let list = self.list.as_ref()?;
        if self.masks.is_shown(column) || list.open_with(&self.masks, None).has(column) {
            return None;
        }
        let then = list.open_with(&self.masks, Some(column));
        let is_it = |one: &&MaskedColumn| Id::of(&one.column) == Id::of(column);
        let why = list.masked.iter().find(is_it);
        let why = why.map(|one| &one.why[..]).unwrap_or_default();
        let stays = why.iter().filter_map(|why| match why {
            MaskReason::Copy { of, .. } if self.is_listed(of) && !then.has(of) => Some(of.clone()),
            _ => None,
        });
        let copies = list.going_with(column, &self.masks);
        Some(Unmasking {
            copies: copies.into_iter().cloned().collect(),
            stays: stays.collect(),
            why: self.why(column),
            is_not_known: why.contains(&MaskReason::NotKnown),
        })
    }

    /// Whether the last list has it, whatever the human has wished since. A column that is not in it can still have masked
    /// values: in keys of its JSON.
    pub fn is_listed(&self, column: &ColumnRef) -> bool {
        let mut listed = self.list.iter().flat_map(|list| &list.masked);
        listed.any(|one| Id::of(&one.column) == Id::of(column))
    }

    /// With each reason, whether the column that it names is in the list.
    pub fn with_originals<'a>(
        &self,
        why: &'a [MaskReason],
    ) -> impl Iterator<Item = (&'a MaskReason, bool)> {
        why.iter().map(|why| match why {
            MaskReason::Copy { of, .. } => (why, self.is_listed(of)),
            _ => (why, true),
        })
    }

    /// Why this one is masked, in words. `None` if the last list does not have it.
    pub fn why(&self, column: &ColumnRef) -> Option<String> {
        let mut listed = self.list.iter().flat_map(|list| &list.masked);
        let one = listed.find(|one| Id::of(&one.column) == Id::of(column))?;
        Some(words::why(&one.column, self.with_originals(&one.why)))
    }

    /// Those that the human has unmasked, and since when.
    fn shown(&self) -> impl Iterator<Item = (&ColumnRef, Timestamp)> {
        self.masks.columns().filter_map(|one| match one.rule {
            MaskRule::Shown { since } => Some((&one.column, since)),
            MaskRule::Masked { .. } | MaskRule::HadName { .. } => None,
        })
    }
}

pub(super) struct Unmasking {
    /// Agents get these too.
    pub copies: Vec<ColumnRef>,
    /// Columns that it has its values from, and that stay masked.
    pub stays: Vec<ColumnRef>,
    /// Why it is masked, in words. `None` if the last list does not have it.
    pub why: Option<String>,
    /// Nobody can tell where its values come from.
    pub is_not_known: bool,
}

/// Which columns somebody looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    Masked,
    /// The human has unmasked them.
    Shown,
    All,
    /// Those of the tables that are new.
    New,
}

impl Which {
    /// Whether the last list of masked columns is not enough for it.
    pub fn needs_every_column(self) -> bool {
        matches!(self, Self::All | Self::New)
    }
}

pub(super) struct Row {
    pub column: ColumnRef,
    pub state: State,
    /// Its whole name as it is looked for.
    plain: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum State {
    /// With each reason, whether the column that it names is masked as a whole.
    Masked(Vec<(MaskReason, bool)>),
    Shown(Timestamp),
    /// Nothing is known against it.
    Visible,
}

impl Row {
    fn new(column: ColumnRef, state: State) -> Self {
        Self {
            plain: find::plain(&words::column(&column)),
            column,
            state,
        }
    }

    /// `is_checked` is whether there is a list. Without one, nobody knows that it holds no copy of a masked one.
    pub fn why(&self, is_checked: bool) -> String {
        match &self.state {
            State::Masked(why) => {
                words::why(&self.column, why.iter().map(|(why, masked)| (why, *masked)))
            }
            State::Shown(since) => text::shown(ago(*since)),
            State::Visible if is_checked => text::NOT_MASKED.to_owned(),
            State::Visible => text::NOT_CHECKED.to_owned(),
        }
    }

    pub fn is_masked(&self) -> bool {
        matches!(self.state, State::Masked(_))
    }

    /// What its button says.
    pub fn act(&self) -> &'static str {
        match self.state {
            State::Masked(_) => text::UNMASK,
            State::Shown(_) => text::MASK_AGAIN,
            State::Visible => text::MASK,
        }
    }

    pub fn read_out(&self, is_checked: bool) -> String {
        let name = words::column(&self.column);
        text::read_out(&name, &self.why(is_checked), self.act())
    }

    pub fn has(&self, words: &[String]) -> bool {
        words.iter().all(|word| self.plain.contains(word))
    }
}

/// Everything that the rows are made of. With thousands of tables that takes longer than a frame, so this goes to another
/// thread.
pub(super) struct Input {
    pub known: Known,
    pub which: Which,
    /// What was read of the schemas. Empty if nobody needs it.
    pub schemas: Vec<Arc<Schema>>,
}

/// What comes of it.
#[derive(Default)]
pub(super) struct Rows {
    pub all: Vec<Row>,
    /// The new tables whose columns are in there, by number.
    pub new: Vec<u32>,
    /// What there is to say about all new tables: their names, and how much of them is masked.
    pub news: Option<Words>,
}

impl Input {
    pub fn rows(self) -> Rows {
        let new = match self.which {
            Which::New => self
                .tables()
                .filter_map(|table| table.relation.number)
                .collect(),
            Which::Masked | Which::Shown | Which::All => Vec::new(),
        };
        let masked = self.known.masked().unwrap_or_default();
        Rows {
            all: self.columns(&masked),
            new,
            news: self.news(&masked),
        }
    }

    fn news(&self, masked: &[MaskedColumn]) -> Option<Words> {
        if !self.known.has_new_tables() {
            return None;
        }
        let all = self.known.names_of_new();
        let named: Vec<_> = all.iter().take(NAMED).copied().map(words::table).collect();
        let number = self.known.new.len();
        let what = text::new_tables(&named.join(", "), number.saturating_sub(named.len()));
        let is_there = |one: &&MaskedColumn| self.known.is_new(&one.column.relation);
        let masked: Vec<_> = masked.iter().filter(is_there).collect();
        let only = match &masked[..] {
            [one] => Some(written_out(&one.column.name)),
            _ => None,
        };
        let then = text::in_new_tables(masked.len(), only.as_deref(), number > 1);
        Some((what, then))
    }

    /// In the order of the names of their tables, and in a table as the table has them.
    fn columns(&self, masked: &[MaskedColumn]) -> Vec<Row> {
        let listed = self.known.list.iter().flat_map(|list| &list.masked);
        let listed: BTreeSet<_> = listed.map(|one| Id::of(&one.column)).collect();
        let with_originals = |why: &[MaskReason]| {
            let why = why.iter().map(|why| match why {
                MaskReason::Copy { of, .. } => (why.clone(), listed.contains(&Id::of(of))),
                _ => (why.clone(), true),
            });
            State::Masked(why.collect())
        };
        let mut rows = match self.which {
            Which::Masked => {
                let rows = masked.iter();
                rows.map(|one| Row::new(one.column.clone(), with_originals(&one.why)))
                    .collect()
            }
            Which::Shown => {
                let shown = self.known.shown();
                shown
                    .map(|(column, since)| Row::new(column.clone(), State::Shown(since)))
                    .collect()
            }
            Which::All | Which::New => self.of_tables(masked, with_originals),
        };
        rows.sort_by(|one: &Row, other: &Row| place_of(&one.column).cmp(&place_of(&other.column)));
        rows
    }

    /// Those that are wanted, out of what was read.
    fn tables(&self) -> impl Iterator<Item = &Relation> {
        let all = self.schemas.iter().flat_map(|schema| &schema.relations);
        let wanted =
            |one: &&Arc<Relation>| self.which == Which::All || self.known.is_new(&one.relation);
        all.filter(wanted).map(AsRef::as_ref)
    }

    fn of_tables(
        &self,
        masked: &[MaskedColumn],
        masked_by: impl Fn(&[MaskReason]) -> State,
    ) -> Vec<Row> {
        let masked = masked.iter().map(|one| (Id::of(&one.column), &one.why));
        let masked: BTreeMap<_, _> = masked.collect();
        let shown = self
            .known
            .shown()
            .map(|(column, since)| (Id::of(column), since));
        let shown: BTreeMap<_, _> = shown.collect();
        let columns = self.tables().flat_map(|relation| {
            // Of a table whose columns are not read yet there is nothing to show. Agents get none of them either.
            let columns = relation.known_columns().iter();
            columns.map(|column| ColumnRef {
                relation: relation.relation.clone(),
                number: column.number,
                name: column.name.clone(),
            })
        });
        let rows = columns.map(|column| {
            let id = Id::of(&column);
            let state = match (masked.get(&id), shown.get(&id)) {
                (Some(why), _) => masked_by(why),
                (None, Some(since)) => State::Shown(*since),
                // The list can be older than the column.
                (None, None) => match self.known.masks.reason(&column) {
                    Some(why) => masked_by(&[why]),
                    None => State::Visible,
                },
            };
            Row::new(column, state)
        });
        rows.collect()
    }
}

fn place_of(column: &ColumnRef) -> (Option<&str>, &str, Option<u32>, &str) {
    let RelationRef { schema, name, .. } = &column.relation;
    (schema.as_deref(), name, column.number, &column.name)
}
