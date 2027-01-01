//! Which row is meant, however often the list of rows is made anew. All of it goes by names, because a source need not
//! have numbers for what it contains.

use std::collections::{HashMap, HashSet};
use tandem_core::SourceId;

/// One row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Source(SourceId),
    /// Something in the schema with this name.
    In(SourceId, String, Thing),
    /// Words in the place of rows, below the row that they are about.
    Words(Box<Key>, Words),
    /// The filter found nothing.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Words {
    Quiet,
    Message,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Thing {
    Schema,
    Folder(Folder),
    Extension(String),
    /// A table or a view.
    Relation(String),
    Part(String, Part),
    Column(String, String),
    Key(String, String),
    Index(String, String),
    /// The table that it is a partition of in the end, its own schema and its name.
    Partition(String, String, String),
    /// Its name and what it takes.
    Function(String, String),
    Type(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Folder {
    Views,
    Functions,
    Types,
}

/// What a table has beside its columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Partitions,
    KeysAndIndexes,
}

impl Key {
    /// `None` only for the words below the whole tree.
    pub fn source(&self) -> Option<SourceId> {
        match self {
            Self::Source(source) | Self::In(source, _, _) => Some(*source),
            Self::Words(about, _) => about.source(),
            Self::Nothing => None,
        }
    }
}

/// The rows that the person has turned: unfolded those that are folded at first, and the other way round.
#[derive(Debug, Default)]
pub(crate) struct Turned {
    sources: HashSet<SourceId>,
    schemas: HashMap<SourceId, HashMap<String, InSchema>>,
}

#[derive(Debug, Default)]
pub(crate) struct InSchema {
    pub itself: bool,
    /// Apart from the others, so that each of 5,000 tables is looked up by its name as it is.
    pub relations: HashSet<String>,
    others: HashSet<Thing>,
}

impl InSchema {
    pub fn has(&self, thing: &Thing) -> bool {
        match thing {
            Thing::Schema => self.itself,
            Thing::Relation(name) => self.relations.contains(name),
            other => self.others.contains(other),
        }
    }
}

impl Turned {
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.schemas.is_empty()
    }

    pub fn source(&self, source: SourceId) -> bool {
        self.sources.contains(&source)
    }

    pub fn within(&self, source: SourceId, schema: &str) -> Option<&InSchema> {
        self.schemas.get(&source)?.get(schema)
    }

    pub fn has(&self, key: &Key) -> bool {
        match key {
            Key::Source(source) => self.source(*source),
            Key::In(source, schema, thing) => self
                .within(*source, schema)
                .is_some_and(|schema| schema.has(thing)),
            Key::Words(..) | Key::Nothing => false,
        }
    }

    pub fn turn(&mut self, key: &Key) {
        self.set(key, !self.has(key));
    }

    pub fn set(&mut self, key: &Key, turned: bool) {
        match key {
            Key::Source(source) => put(&mut self.sources, source, turned),
            Key::In(source, schema, thing) => {
                let schemas = self.schemas.entry(*source).or_default();
                let schema = schemas.entry(schema.clone()).or_default();
                match thing {
                    Thing::Schema => schema.itself = turned,
                    Thing::Relation(name) => put(&mut schema.relations, name, turned),
                    other => put(&mut schema.others, other, turned),
                }
            }
            Key::Words(..) | Key::Nothing => {}
        }
    }

    /// Forgets what belongs to sources that are gone.
    pub fn keep(&mut self, is_there: impl Fn(SourceId) -> bool) {
        self.sources.retain(|source| is_there(*source));
        self.schemas.retain(|source, _| is_there(*source));
    }
}

fn put<T: Clone + Eq + std::hash::Hash>(set: &mut HashSet<T>, one: &T, is_in: bool) {
    match is_in {
        true => set.insert(one.clone()),
        false => set.remove(one),
    };
}
