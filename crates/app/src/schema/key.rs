//! Which row is meant, however often the list of rows is made anew. All of it goes by names, because a source need not
//! have numbers for what it contains.

use gpui_kit::{ElementId, SharedString};
use std::collections::{HashMap, HashSet};
use tandem_core::{GroupName, SourceId};

/// One row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    /// A group of sources, by [`GroupName::key`].
    Group(String),
    Source(SourceId),
    /// The row of what PostgreSQL itself has in this source.
    System(SourceId),
    /// Something in the schema with this name.
    In(SourceId, String, Thing),
    /// Words in the place of rows, below the row that they are about.
    Words(Box<Key>, Words),
    /// The filter found nothing.
    Nothing,
    /// The stored sources that this version does not understand, all of them in one row.
    Unusable,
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
    pub fn group(name: &GroupName) -> Self {
        Self::Group(name.key())
    }

    /// For the screen and for tests. The same row has the same one for as long as it is there, or a click that begins
    /// before the rows change would not end.
    pub fn id(&self) -> ElementId {
        match self {
            Self::Source(source) => ("source", source.number()).into(),
            Self::Unusable => "sources-unusable".into(),
            _ => SharedString::from(self.path()).into(),
        }
    }

    /// Like `1/public/table/orders`. No two rows have the same.
    pub fn path(&self) -> String {
        let part = |part: &str| part.replace('%', "%25").replace('/', "%2F");
        let (source, schema, thing) = match self {
            Self::Group(name) => return format!("group/{}", part(name)),
            Self::Source(source) => return source.number().to_string(),
            // No schema has an empty name.
            Self::System(source) => return format!("{}//system", source.number()),
            Self::In(source, schema, thing) => (source, schema, thing),
            Self::Words(about, Words::Quiet) => return format!("{}/…", about.path()),
            Self::Words(about, Words::Message) => return format!("{}/message", about.path()),
            Self::Nothing => return "nothing-found".to_owned(),
            Self::Unusable => return "unusable".to_owned(),
        };
        let below = match thing {
            Thing::Schema => String::new(),
            Thing::Folder(Folder::Views) => "/views".to_owned(),
            Thing::Folder(Folder::Functions) => "/functions".to_owned(),
            Thing::Folder(Folder::Types) => "/types".to_owned(),
            Thing::Extension(name) => format!("/extension/{}", part(name)),
            Thing::Relation(name) => format!("/table/{}", part(name)),
            Thing::Part(name, Part::Partitions) => format!("/table/{}/partitions", part(name)),
            Thing::Part(name, Part::KeysAndIndexes) => format!("/table/{}/keys", part(name)),
            Thing::Column(name, column) => format!("/table/{}/column/{}", part(name), part(column)),
            Thing::Key(name, key) => format!("/table/{}/key/{}", part(name), part(key)),
            Thing::Index(name, index) => format!("/table/{}/index/{}", part(name), part(index)),
            Thing::Partition(name, schema, partition) => format!(
                "/table/{}/partition/{}/{}",
                part(name),
                part(schema),
                part(partition)
            ),
            Thing::Function(name, takes) => format!("/function/{}/{}", part(name), part(takes)),
            Thing::Type(name) => format!("/type/{}", part(name)),
        };
        format!("{}/{}{below}", source.number(), part(schema))
    }
}

/// The rows that the person has turned: unfolded those that are folded at first, and the other way round.
#[derive(Debug, Default)]
pub(crate) struct Turned {
    /// Without a filter they are those of the [`tandem_core::Layout`], which keeps them.
    groups: HashSet<String>,
    sources: HashSet<SourceId>,
    /// Those whose row of system schemas it is.
    systems: HashSet<SourceId>,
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
    /// Whether anything that a source contains was unfolded, or a source itself.
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.systems.is_empty() && self.schemas.is_empty()
    }

    /// A group is unfolded at first.
    pub fn is_folded(&self, group: &GroupName) -> bool {
        self.groups.contains(&group.key())
    }

    /// Answers whether that is another state than before.
    pub fn fold(&mut self, groups: &[GroupName]) -> bool {
        let folded: HashSet<_> = groups.iter().map(GroupName::key).collect();
        let is_new = folded != self.groups;
        self.groups = folded;
        is_new
    }

    pub fn source(&self, source: SourceId) -> bool {
        self.sources.contains(&source)
    }

    pub fn system(&self, source: SourceId) -> bool {
        self.systems.contains(&source)
    }

    pub fn within(&self, source: SourceId, schema: &str) -> Option<&InSchema> {
        self.schemas.get(&source)?.get(schema)
    }

    pub fn has(&self, key: &Key) -> bool {
        match key {
            Key::Group(name) => self.groups.contains(name),
            Key::Source(source) => self.source(*source),
            Key::System(source) => self.system(*source),
            Key::In(source, schema, thing) => self
                .within(*source, schema)
                .is_some_and(|schema| schema.has(thing)),
            Key::Words(..) | Key::Nothing | Key::Unusable => false,
        }
    }

    pub fn turn(&mut self, key: &Key) {
        self.set(key, !self.has(key));
    }

    pub fn set(&mut self, key: &Key, turned: bool) {
        match key {
            Key::Group(name) => put(&mut self.groups, name, turned),
            Key::Source(source) => put(&mut self.sources, source, turned),
            Key::System(source) => put(&mut self.systems, source, turned),
            Key::In(source, schema, thing) => {
                let schemas = self.schemas.entry(*source).or_default();
                let schema = schemas.entry(schema.clone()).or_default();
                match thing {
                    Thing::Schema => schema.itself = turned,
                    Thing::Relation(name) => put(&mut schema.relations, name, turned),
                    other => put(&mut schema.others, other, turned),
                }
            }
            Key::Words(..) | Key::Nothing | Key::Unusable => {}
        }
    }

    /// Forgets what belongs to sources that are gone.
    pub fn keep(&mut self, is_there: impl Fn(SourceId) -> bool) {
        self.sources.retain(|source| is_there(*source));
        self.systems.retain(|source| is_there(*source));
        self.schemas.retain(|source, _| is_there(*source));
    }
}

fn put<T: Clone + Eq + std::hash::Hash>(set: &mut HashSet<T>, one: &T, is_in: bool) {
    match is_in {
        true => set.insert(one.clone()),
        false => set.remove(one),
    };
}
