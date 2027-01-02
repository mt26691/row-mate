//! Makes the rows of the tree out of what is known: the sources, their catalogs, what is unfolded and what was found.
//!
//! All of them are made, also those that nobody sees. That takes about a millisecond for 5,000 tables, and only when
//! something has changed. Drawing takes the few that are visible.

use super::{
    draw::LAST_STEP,
    key::{Folder, InSchema, Key, Part, Thing, Turned, Words},
    message::{self, Message},
    system,
};
use crate::sidebar::mark;
use crate::{
    errors::foreign,
    groups,
    parts::hidden::written_out,
    strings::{removing, schema as text},
};
use gpui_kit::SharedString;
use std::{collections::BTreeMap, sync::Arc};
use tandem_core::{GroupName, Hidden, RelationRef, RunError, Source, SourceId, TextRange};
use tandem_runtime::{
    Cached, CatalogView, Found, FoundIn, Function, Hit, KeyKind, NoAccess, Partitions, Reading,
    Relation, RelationKind, Schema, SchemaInfo, TypeKind, UserType,
};

/// A source, and all that is known about what it contains.
#[derive(Clone)]
pub(crate) struct Branch {
    pub source: Arc<Source>,
    pub view: Arc<CatalogView>,
    /// What is up with it besides its schema.
    pub up: Option<mark::Mark>,
    /// Agents see it.
    pub is_seen: bool,
}

impl Branch {
    /// What was read is still there, and the connection is not.
    pub fn is_lost(&self) -> bool {
        let view = &self.view;
        let list = [is_connection(&view.schemas)];
        let mut all = list
            .into_iter()
            .chain(view.contents.values().map(is_connection));
        view.schemas.known.is_some() && all.any(|lost| lost)
    }

    /// Nothing goes on before somebody has given the password.
    fn waits(&self) -> bool {
        self.up == Some(mark::Mark::Waits)
    }

    pub fn mark(&self) -> Mark {
        match self.up {
            Some(mark::Mark::Removing) => return Mark::Removing,
            Some(mark::Mark::Waits) => return Mark::Waiting,
            None => {}
        }
        match &self.view.schemas.reading {
            Reading::UnderWay { .. } => Mark::Reading,
            Reading::Failed(_) => Mark::Bad,
            Reading::Idle if self.is_lost() => Mark::Bad,
            Reading::Idle => Mark::None,
        }
    }

    fn need(&self) -> Option<Need> {
        Some(match self.mark() {
            Mark::None => return None,
            Mark::Bad if self.is_lost() => Need::Lost,
            Mark::Bad => Need::NotRead,
            Mark::Waiting => Need::Password,
            Mark::Removing => Need::Removing,
            Mark::Reading => Need::Reading,
        })
    }

    pub fn was_never_opened(&self) -> bool {
        let list = &self.view.schemas;
        list.known.is_none() && matches!(list.reading, Reading::Idle)
    }

    /// The schemas that people have made here.
    pub fn schemas(&self) -> impl Iterator<Item = &SchemaInfo> {
        self.listed().filter(|schema| !schema.is_system)
    }

    /// Those of PostgreSQL itself, as far as the tree shows them.
    fn of_system(&self) -> impl Iterator<Item = &SchemaInfo> {
        let all = self.listed().filter(|schema| schema.is_system);
        all.filter(|schema| system::is_shown(&schema.name))
    }

    pub fn listed(&self) -> impl Iterator<Item = &SchemaInfo> {
        let list = self.view.schemas.known.iter();
        list.flat_map(|known| &known.content.schemas)
    }

    /// The schemas where the server looks by itself stand first, and the others by name behind them.
    fn place_of(&self, schema: &str) -> usize {
        let list = self.view.schemas.known.as_ref();
        let place = list.and_then(|list| list.content.path.iter().position(|one| one == schema));
        place.unwrap_or(usize::MAX)
    }
}

fn is_connection<T>(cached: &Cached<T>) -> bool {
    matches!(
        cached.reading,
        Reading::Failed(RunError::Connect(_) | RunError::ConnectionLost)
    )
}

/// Takes the place of the icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    None,
    Reading,
    Waiting,
    Removing,
    Bad,
}

pub(crate) struct Row {
    /// The one that it is about or stands below, if there is one.
    pub source: Option<SourceId>,
    pub what: What,
    /// The row that it stands below.
    pub parent: Option<usize>,
    /// For a screen reader, from 1.
    pub level: usize,
    /// How far in it begins, as in [`super::draw::STEPS`].
    pub step: usize,
    /// Which one of how many of its kind, from 1.
    pub place: (usize, usize),
    /// `None` if there is nothing to unfold.
    pub open: Option<bool>,
    /// The letters that were found, as bytes of the name.
    pub marks: Vec<TextRange>,
}

pub(crate) enum What {
    Source(Arc<Source>, Mark),
    Schema(Box<SchemaRow>),
    System(Box<SystemRow>),
    Folder(Arc<Schema>, Folder, Count),
    Extension(Arc<Schema>, Box<Extension>),
    Relation(Arc<Relation>, FoundParts),
    Part(Arc<Relation>, Part),
    Column(Arc<Relation>, usize),
    Key(Arc<Relation>, usize),
    Index(Arc<Relation>, usize),
    Partition(Box<PartitionRow>),
    Function(Arc<Schema>, usize),
    Type(Arc<Schema>, usize),
    /// One line of ours, and the row that it is about.
    Quiet(Key, SharedString),
    Message(Key, Arc<Message>),
    Group(Arc<Group>),
    /// So many sources cannot be used. And whether there are groups above it.
    Unusable(usize, bool),
}

/// Sources under one name of the human's.
pub(crate) struct Group {
    pub name: GroupName,
    /// How many of them this version can read.
    pub sources: usize,
    /// What they need while the group is folded, which hides them. The strongest first.
    pub needs: Vec<(SharedString, Need)>,
}

/// What a source in a folded group needs, the strongest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Need {
    Lost,
    NotRead,
    Password,
    /// Nobody has to do anything about these two.
    Removing,
    Reading,
}

impl Need {
    pub fn is_for_a_person(self) -> bool {
        match self {
            Self::Lost | Self::NotRead | Self::Password => true,
            Self::Removing | Self::Reading => false,
        }
    }
}

pub(crate) struct SchemaRow {
    pub name: String,
    pub mark: Mark,
    pub end: End,
    pub no_access: Option<NoAccess>,
}

/// What PostgreSQL itself has in every database.
pub(crate) struct SystemRow {
    /// The names of its schemas.
    pub schemas: Vec<String>,
    pub found: Option<usize>,
}

/// What stands at the right end of a schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Nothing,
    Tables(u64),
    SoFar(u64),
    Found(usize),
    NoAccess,
}

/// What stands at the right end of a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Count {
    Of(usize),
    NotRead,
}

pub(crate) struct Extension {
    pub name: String,
    /// Tables, views, functions and types.
    pub holds: [usize; 4],
    pub found: Option<usize>,
}

/// How many partitions of a table were found although the table itself was not.
pub(crate) type FoundParts = Option<usize>;

pub(crate) struct PartitionRow {
    /// The table that it belongs to in the end.
    pub root: Arc<Relation>,
    /// The name of the one right above it.
    pub of: String,
    pub relation: RelationRef,
    pub bound: Hidden<String>,
    pub rows: Option<u64>,
}

impl Row {
    /// Whether it is words of ours about the row above it.
    pub fn speaks(&self) -> bool {
        matches!(self.what, What::Message(..) | What::Quiet(..))
    }

    pub fn key(&self) -> Key {
        let within = |schema: &str, thing| match self.source {
            Some(source) => Key::In(source, schema.to_owned(), thing),
            None => Key::Nothing,
        };
        let of = |relation: &Relation, thing: fn(String) -> Thing| {
            within(schema_of(relation), thing(relation.relation.name.clone()))
        };
        match &self.what {
            What::Group(group) => Key::group(&group.name),
            What::Source(source, _) => Key::Source(source.id),
            What::System(_) => self.source.map_or(Key::Nothing, Key::System),
            What::Schema(schema) => within(&schema.name, Thing::Schema),
            What::Folder(schema, which, _) => within(&schema.name, Thing::Folder(*which)),
            What::Extension(schema, extension) => {
                within(&schema.name, Thing::Extension(extension.name.clone()))
            }
            What::Relation(relation, _) => of(relation, Thing::Relation),
            What::Part(relation, part) => within(
                schema_of(relation),
                Thing::Part(relation.relation.name.clone(), *part),
            ),
            What::Column(relation, at) => within(
                schema_of(relation),
                Thing::Column(
                    relation.relation.name.clone(),
                    relation.known_columns()[*at].name.clone(),
                ),
            ),
            What::Key(relation, at) => within(
                schema_of(relation),
                Thing::Key(
                    relation.relation.name.clone(),
                    relation.keys[*at].name.clone(),
                ),
            ),
            What::Index(relation, at) => within(
                schema_of(relation),
                Thing::Index(
                    relation.relation.name.clone(),
                    relation.indexes[*at].name.clone(),
                ),
            ),
            What::Partition(partition) => within(
                schema_of(&partition.root),
                partition_thing(&partition.root, &partition.relation),
            ),
            What::Function(schema, at) => {
                let function = function(schema, *at);
                within(
                    &schema.name,
                    Thing::Function(function.name.clone(), function.arguments.clone()),
                )
            }
            What::Type(schema, at) => within(
                &schema.name,
                Thing::Type(user_type(schema, *at).name.clone()),
            ),
            What::Quiet(about, _) => Key::Words(Box::new(about.clone()), Words::Quiet),
            What::Message(Key::Nothing, _) => Key::Nothing,
            What::Message(about, _) => Key::Words(Box::new(about.clone()), Words::Message),
            What::Unusable(..) => Key::Unusable,
        }
    }

    /// Whether it is this one. The same as comparing the keys, without making one for each of 5,000 rows.
    pub fn is(&self, key: &Key) -> bool {
        let (source, schema, thing) = match key {
            Key::Source(source) => {
                return matches!(&self.what, What::Source(of, _) if of.id == *source);
            }
            Key::System(source) => {
                return matches!(self.what, What::System(_)) && self.source == Some(*source);
            }
            Key::In(source, schema, thing) => (source, schema, thing),
            Key::Group(_) | Key::Words(..) | Key::Nothing | Key::Unusable => {
                return self.key() == *key;
            }
        };
        if self.source != Some(*source) {
            return false;
        }
        match (&self.what, thing) {
            (What::Relation(relation, _), Thing::Relation(name)) => {
                relation.relation.name == *name && schema_of(relation) == schema
            }
            (What::Relation(..), _) | (_, Thing::Relation(_)) => false,
            (What::Function(of, at), Thing::Function(name, takes)) => {
                let function = function(of, *at);
                of.name == *schema && function.name == *name && function.arguments == *takes
            }
            (What::Function(..), _) | (_, Thing::Function(..)) => false,
            _ => self.key() == *key,
        }
    }

    /// The name as it is drawn, with everything written out that nobody would see.
    pub fn name(&self) -> SharedString {
        match &self.what {
            What::Source(source, _) => written_out(&source.name).into(),
            What::Schema(schema) => written_out(&schema.name).into(),
            What::System(_) => text::SYSTEM.into(),
            What::Folder(_, which, _) => match which {
                Folder::Views => text::VIEWS,
                Folder::Functions => text::FUNCTIONS,
                Folder::Types => text::TYPES,
            }
            .into(),
            What::Extension(_, extension) => {
                text::from_extension(&written_out(&extension.name)).into()
            }
            What::Relation(relation, _) => written_out(&relation.relation.name).into(),
            What::Part(_, Part::Partitions) => text::PARTITIONS.into(),
            What::Part(_, Part::KeysAndIndexes) => text::KEYS_AND_INDEXES.into(),
            What::Column(relation, at) => written_out(&relation.known_columns()[*at].name).into(),
            What::Key(relation, at) => written_out(&relation.keys[*at].name).into(),
            What::Index(relation, at) => written_out(&relation.indexes[*at].name).into(),
            What::Partition(partition) => written_out(&partition.relation.name).into(),
            What::Function(schema, at) => written_out(&function(schema, *at).name).into(),
            What::Type(schema, at) => written_out(&user_type(schema, *at).name).into(),
            What::Quiet(_, words) => words.clone(),
            What::Message(_, message) => message.title.clone(),
            What::Group(group) => group.name.as_str().to_owned().into(),
            What::Unusable(count, _) => removing::unusable(*count).into(),
        }
    }

    /// The name as it is, for those that a filter finds.
    pub fn whole_name(&self) -> &str {
        match &self.what {
            What::Relation(relation, _) => &relation.relation.name,
            What::Function(schema, at) => &function(schema, *at).name,
            What::Type(schema, at) => &user_type(schema, *at).name,
            _ => "",
        }
    }

    /// The table, view or partition that Enter opens.
    pub fn relation(&self) -> Option<&RelationRef> {
        match &self.what {
            What::Relation(relation, _) => Some(&relation.relation),
            What::Partition(partition) => Some(&partition.relation),
            _ => None,
        }
    }

    /// The schema that it stands in. `None` for a source, and for what stands right below one and is no schema.
    pub fn schema(&self) -> Option<&str> {
        match &self.what {
            What::Group(_) | What::Source(..) | What::System(_) | What::Unusable(..) => None,
            What::Schema(schema) => Some(&schema.name),
            What::Folder(schema, ..)
            | What::Extension(schema, _)
            | What::Function(schema, _)
            | What::Type(schema, _) => Some(&schema.name),
            What::Relation(relation, _)
            | What::Part(relation, _)
            | What::Column(relation, _)
            | What::Key(relation, _)
            | What::Index(relation, _) => Some(schema_of(relation)),
            What::Partition(partition) => Some(schema_of(&partition.root)),
            What::Quiet(about, _) | What::Message(about, _) => match about {
                Key::In(_, schema, _) => Some(schema),
                _ => None,
            },
        }
    }

    /// The folder or the extension that it stands in, which the filter leaves out.
    fn stands_in(&self) -> Option<Key> {
        let (schema, folder, extension) = match &self.what {
            What::Relation(relation, _) => (
                schema_of(relation),
                is_view(relation).then_some(Folder::Views),
                &relation.extension,
            ),
            What::Function(schema, at) => (
                &*schema.name,
                Some(Folder::Functions),
                &function(schema, *at).extension,
            ),
            What::Type(schema, at) => (
                &*schema.name,
                Some(Folder::Types),
                &user_type(schema, *at).extension,
            ),
            _ => return None,
        };
        let thing = match extension {
            Some(extension) => Thing::Extension(extension.clone()),
            None => Thing::Folder(folder?),
        };
        Some(Key::In(self.source?, schema.to_owned(), thing))
    }
}

/// What has to be open to see this row without a filter, the outermost first.
pub(crate) fn way_to(rows: &[Row], at: usize) -> Vec<Key> {
    let mut way = Vec::new();
    let mut next = Some(at);
    while let Some(row) = next.and_then(|next| rows.get(next)) {
        if next != Some(at) {
            way.push(row.key());
        }
        way.extend(row.stands_in());
        next = row.parent;
    }
    way.reverse();
    way.dedup();
    way
}

fn schema_of(relation: &Relation) -> &str {
    relation.relation.schema.as_deref().unwrap_or_default()
}

fn partition_thing(root: &Relation, partition: &RelationRef) -> Thing {
    Thing::Partition(
        root.relation.name.clone(),
        partition.schema.clone().unwrap_or_default(),
        partition.name.clone(),
    )
}

pub(crate) fn is_view(relation: &Relation) -> bool {
    matches!(
        relation.kind,
        RelationKind::View | RelationKind::MaterializedView
    )
}

/// The rows are made out of this same list, so there is always one.
pub(crate) fn function(schema: &Schema, at: usize) -> &Function {
    static NONE: Function = Function {
        name: String::new(),
        arguments: String::new(),
        returns: None,
        comment: None,
        extension: None,
    };
    let all = schema.functions.as_ref().ok();
    all.and_then(|all| all.get(at)).unwrap_or(&NONE)
}

/// As [`function`].
pub(crate) fn user_type(schema: &Schema, at: usize) -> &UserType {
    static NONE: UserType = UserType {
        name: String::new(),
        kind: TypeKind::Base,
        comment: None,
        extension: None,
    };
    let all = schema.types.as_ref().ok();
    all.and_then(|all| all.get(at)).unwrap_or(&NONE)
}

/// The columns of the primary key.
pub(crate) fn is_in_key(relation: &Relation, column: &str) -> bool {
    let mut keys = relation.keys.iter();
    keys.any(|key| {
        matches!(key.kind, KeyKind::Primary) && key.columns.iter().any(|one| one == column)
    })
}

/// The table that a column leads to, if it is a foreign key by itself.
pub(crate) fn leads_to<'a>(relation: &'a Relation, column: &str) -> Option<&'a RelationRef> {
    relation.keys.iter().find_map(|key| match &key.kind {
        KeyKind::Foreign { to, .. } if key.columns == [column] => Some(to),
        _ => None,
    })
}

/// Tables that somebody here made, as the number beside a schema counts them.
pub(crate) fn count_tables(schema: &Schema) -> u64 {
    let own = schema.relations.iter();
    own.filter(|one| one.extension.is_none() && !is_view(one))
        .count() as u64
}

// ------------------------------------------------------------ without a filter

/// The whole tree, with what is unfolded. The branches are in the order of [`groups::in_order`], and so many sources are
/// `unusable`.
pub(crate) fn all(branches: &[Branch], unusable: usize, turned: &Turned) -> Vec<Row> {
    let mut list = List::new(turned);
    let branches: Vec<_> = branches.iter().collect();
    let last = usize::from(unusable > 0);
    list.groups(&branches, last, |list, branch, stands| {
        list.source(branch, stands);
    });
    if unusable > 0 {
        let all = list.tops(&branches) + last;
        let has_groups = branches.iter().any(|branch| branch.source.group.is_some());
        let what = What::Unusable(unusable, has_groups);
        list.push_alone(what, (all, all), None);
    }
    list.rows
}

/// Where a source stands.
#[derive(Clone, Copy)]
struct Stands {
    /// The row of its group.
    group: Option<usize>,
    place: (usize, usize),
}

struct List<'a> {
    turned: &'a Turned,
    rows: Vec<Row>,
}

/// Where the next rows go.
#[derive(Clone, Copy)]
struct Below {
    source: SourceId,
    parent: usize,
    level: usize,
    step: usize,
    /// Nothing below it moves in further than that.
    last_step: usize,
}

impl Below {
    fn deeper(self, parent: usize) -> Self {
        Self {
            parent,
            level: self.level + 1,
            step: (self.step + 1).min(self.last_step),
            ..self
        }
    }

    /// As [`Self::deeper`], for schemas that begin one step further in than others. What they contain would lack the
    /// room that it has elsewhere.
    fn in_system(self, parent: usize) -> Self {
        Self {
            last_step: LAST_STEP - 1,
            ..self.deeper(parent)
        }
    }
}

/// What extensions brought into a schema, by their names, as places in its lists.
#[derive(Default)]
struct Brought {
    tables: Vec<usize>,
    views: Vec<usize>,
    functions: Vec<usize>,
    types: Vec<usize>,
}

impl<'a> List<'a> {
    fn new(turned: &'a Turned) -> Self {
        Self {
            turned,
            rows: Vec::new(),
        }
    }

    fn push(
        &mut self,
        below: Below,
        what: What,
        place: (usize, usize),
        open: Option<bool>,
    ) -> usize {
        self.rows.push(Row {
            source: Some(below.source),
            what,
            parent: Some(below.parent),
            level: below.level,
            step: below.step,
            place,
            open,
            marks: Vec::new(),
        });
        self.rows.len() - 1
    }

    /// How many rows there are that stand below no other.
    fn tops(&self, branches: &[&Branch]) -> usize {
        chunks(branches)
            .map(|chunk| match chunk[0].source.group {
                Some(_) => 1,
                None => chunk.len(),
            })
            .sum()
    }

    /// The sources in their groups. `behind` them come so many rows more that stand below no other.
    fn groups(
        &mut self,
        branches: &[&Branch],
        behind: usize,
        mut source: impl FnMut(&mut Self, &Branch, Stands),
    ) {
        let all = self.tops(branches) + behind;
        let mut at = 0;
        for chunk in chunks(branches) {
            let Some(name) = &chunk[0].source.group else {
                for branch in chunk {
                    at += 1;
                    let (group, place) = (None, (at, all));
                    source(self, branch, Stands { group, place });
                }
                continue;
            };
            at += 1;
            let open = !self.turned.is_folded(name);
            let needs = chunk.iter().filter(|_| !open);
            let needs = needs.filter_map(|branch| {
                let name = SharedString::from(foreign::name(&branch.source.name));
                Some((name, branch.need()?))
            });
            let mut needs: Vec<_> = needs.collect();
            needs.sort_by_key(|(_, need)| *need);
            let group = Group {
                name: name.clone(),
                sources: chunk.len(),
                needs,
            };
            self.push_alone(What::Group(Arc::new(group)), (at, all), Some(open));
            let group = Some(self.rows.len() - 1);
            for (at, branch) in chunk.iter().enumerate().filter(|_| open) {
                let place = (at + 1, chunk.len());
                source(self, branch, Stands { group, place });
            }
        }
    }

    /// One that stands below no other, and is about no single source.
    fn push_alone(&mut self, what: What, place: (usize, usize), open: Option<bool>) {
        self.rows.push(Row {
            source: None,
            what,
            parent: None,
            level: 1,
            step: 0,
            place,
            open,
            marks: Vec::new(),
        });
    }

    /// In a group it is one level deeper, though nothing of it moves in.
    fn push_source(&mut self, branch: &Branch, stands: Stands, open: Option<bool>) -> Below {
        let source = branch.source.id;
        let level = 1 + usize::from(stands.group.is_some());
        self.rows.push(Row {
            source: Some(source),
            what: What::Source(branch.source.clone(), branch.mark()),
            parent: stands.group,
            level,
            step: 0,
            place: stands.place,
            open,
            marks: Vec::new(),
        });
        Below {
            source,
            parent: self.rows.len() - 1,
            level: level + 1,
            step: 1,
            last_step: LAST_STEP,
        }
    }

    fn quiet(&mut self, below: Below, about: Key, words: impl Into<SharedString>) {
        self.push(below, What::Quiet(about, words.into()), (1, 1), None);
    }

    fn message(&mut self, below: Below, about: Key, message: Message) {
        self.push(below, What::Message(about, Arc::new(message)), (1, 1), None);
    }

    fn source(&mut self, branch: &Branch, stands: Stands) {
        let id = branch.source.id;
        let open = self.turned.source(id);
        let below = self.push_source(branch, stands, Some(open));
        if !open {
            return;
        }
        let (about, list) = (Key::Source(id), &branch.view.schemas);
        match (&list.known, &list.reading) {
            (None, Reading::UnderWay { .. }) => {
                let words = match branch.waits() {
                    true => text::WAITING,
                    false => text::READING_SCHEMAS,
                };
                return self.quiet(below, about, words);
            }
            (None, Reading::Failed(error)) => {
                return self.message(below, about, message::list_failed(branch, error));
            }
            (None, Reading::Idle) => {
                return self.message(below, about, message::not_connected(branch));
            }
            // The foot says that the connection is gone.
            (Some(_), Reading::Failed(error)) if !is_connection(list) => {
                self.message(below, about.clone(), message::list_failed(branch, error));
            }
            (Some(_), _) => {}
        }
        let mut schemas: Vec<_> = branch.schemas().collect();
        // Nobody can do anything with those that are closed.
        schemas.sort_by_key(|info| (info.no_access.is_some(), branch.place_of(&info.name)));
        let of_system: Vec<_> = branch.of_system().collect();
        let all = schemas.len() + usize::from(!of_system.is_empty());
        let mut has_tables = false;
        for (at, info) in schemas.iter().enumerate() {
            has_tables |= self.schema(branch, info, below, (at + 1, all));
        }
        if !has_tables {
            self.message(below, about, message::empty(branch));
        }
        if of_system.is_empty() {
            return;
        }
        let open = self.turned.system(id);
        let row = self.system_row(branch, None, below, (all, all), open);
        for (at, info) in of_system.iter().enumerate().filter(|_| open) {
            let place = (at + 1, of_system.len());
            self.schema(branch, info, below.in_system(row), place);
        }
    }

    fn system_row(
        &mut self,
        branch: &Branch,
        found: Option<usize>,
        below: Below,
        place: (usize, usize),
        open: bool,
    ) -> usize {
        let schemas = branch.of_system().map(|info| info.name.clone()).collect();
        let what = What::System(Box::new(SystemRow { schemas, found }));
        self.push(below, what, place, Some(open))
    }

    /// Answers whether it has tables, as far as anybody knows.
    fn schema(
        &mut self,
        branch: &Branch,
        info: &SchemaInfo,
        below: Below,
        place: (usize, usize),
    ) -> bool {
        let id = branch.source.id;
        let cached = branch.view.contents.get(&info.name);
        let within = self.turned.within(id, &info.name);
        let (known, reading) = match cached {
            Some(cached) => (cached.known.as_ref(), Some(&cached.reading)),
            None => (None, None),
        };
        let so_far = match reading {
            Some(Reading::UnderWay { so_far }) => so_far.as_ref(),
            _ => None,
        };
        let tables = known.map(|known| count_tables(&known.content));
        let tables = tables.or(info.tables);
        let has_tables = tables != Some(0);
        let is_lost = cached.is_some_and(is_connection);
        let mark = match reading {
            Some(Reading::UnderWay { .. }) => Mark::Reading,
            Some(Reading::Failed(_)) if !(is_lost && known.is_some()) => Mark::Bad,
            _ => Mark::None,
        };
        let end = match (known, reading) {
            _ if info.no_access.is_some() => End::NoAccess,
            (None, Some(Reading::UnderWay { .. })) => {
                so_far.map_or(End::Nothing, |so_far| End::SoFar(count_tables(so_far)))
            }
            (None, Some(Reading::Failed(_))) => End::Nothing,
            _ => tables.map_or(End::Nothing, End::Tables),
        };
        let open = info
            .no_access
            .is_none()
            .then(|| within.is_some_and(|schema| schema.itself));
        let row = SchemaRow {
            name: info.name.clone(),
            mark,
            end,
            no_access: info.no_access.clone(),
        };
        let at = self.push(below, What::Schema(Box::new(row)), place, open);
        if open != Some(true) {
            return has_tables;
        }
        let below = below.deeper(at);
        let about = Key::In(id, info.name.clone(), Thing::Schema);
        match reading {
            Some(Reading::Failed(error)) if !(is_lost && known.is_some()) => {
                let message = message::schema_failed(branch, &info.name, error);
                self.message(below, about.clone(), message);
            }
            None | Some(Reading::Idle) if known.is_none() => {
                self.message(below, about, message::not_read(branch, &info.name));
                return has_tables;
            }
            Some(Reading::UnderWay { .. }) if known.is_none() && so_far.is_none() => {
                let words = match branch.waits() {
                    true => text::WAITING.to_owned(),
                    false => text::reading(&written_out(&info.name)),
                };
                self.quiet(below, about, words);
                return has_tables;
            }
            _ => {}
        }
        if let Some(content) = known.map(|known| &known.content).or(so_far) {
            self.content(branch, content, within, known.is_some(), below);
        }
        has_tables
    }

    /// `is_all` says that nothing is missing in it.
    fn content(
        &mut self,
        branch: &Branch,
        schema: &Arc<Schema>,
        within: Option<&InSchema>,
        is_all: bool,
        below: Below,
    ) {
        let (mut tables, mut views) = (Vec::with_capacity(schema.relations.len()), Vec::new());
        let mut brought: BTreeMap<&str, Brought> = BTreeMap::new();
        for (at, relation) in schema.relations.iter().enumerate() {
            let (tables, views) = match &relation.extension {
                None => (&mut tables, &mut views),
                Some(extension) => {
                    let brought = brought.entry(extension).or_default();
                    (&mut brought.tables, &mut brought.views)
                }
            };
            match is_view(relation) {
                true => views.push(at),
                false => tables.push(at),
            }
        }
        let mut functions = Vec::new();
        for (at, function) in schema.functions.iter().flatten().enumerate() {
            match &function.extension {
                None => functions.push(at),
                Some(extension) => brought.entry(extension).or_default().functions.push(at),
            }
        }
        let mut types = Vec::new();
        for (at, user_type) in schema.types.iter().flatten().enumerate() {
            match &user_type.extension {
                None => types.push(at),
                Some(extension) => brought.entry(extension).or_default().types.push(at),
            }
        }

        let about = |thing| Key::In(branch.source.id, schema.name.clone(), thing);
        self.relations(schema, &tables, within, below);
        if tables.is_empty() && is_all {
            self.quiet(below, about(Thing::Schema), text::NO_TABLES);
        }

        let failed = [
            None,
            schema.functions.as_ref().err(),
            schema.types.as_ref().err(),
        ];
        let folders = [
            (Folder::Views, &views),
            (Folder::Functions, &functions),
            (Folder::Types, &types),
        ];
        let folders = folders.into_iter().zip(failed);
        let folders = folders.filter(|((_, all), failed)| !all.is_empty() || failed.is_some());
        let folders: Vec<_> = folders.collect();
        let count = folders.len() + brought.len();
        for (at, ((folder, all), failed)) in folders.into_iter().enumerate() {
            let thing = Thing::Folder(folder);
            let turned = within.is_some_and(|schema| schema.has(&thing));
            // What is missing is seen at once.
            let open = turned != failed.is_some();
            let end = failed.map_or(Count::Of(all.len()), |_| Count::NotRead);
            let what = What::Folder(schema.clone(), folder, end);
            let row = self.push(below, what, (at + 1, count), Some(open));
            if !open {
                continue;
            }
            let below = below.deeper(row);
            match (folder, failed) {
                (_, Some(error)) => {
                    let message = message::part_failed(branch, &schema.name, folder, error);
                    self.message(below, about(thing), message);
                }
                (Folder::Views, None) => self.relations(schema, all, within, below),
                (Folder::Functions, None) => self.functions(schema, all, (0, all.len()), below),
                (Folder::Types, None) => self.types(schema, all, (0, all.len()), below),
            }
        }
        let first = count - brought.len();
        for (at, (name, brought)) in brought.into_iter().enumerate() {
            let thing = Thing::Extension(name.to_owned());
            let open = within.is_some_and(|schema| schema.has(&thing));
            let holds = [
                brought.tables.len(),
                brought.views.len(),
                brought.functions.len(),
                brought.types.len(),
            ];
            let extension = Extension {
                name: name.to_owned(),
                holds,
                found: None,
            };
            let what = What::Extension(schema.clone(), Box::new(extension));
            let row = self.push(below, what, (first + at + 1, count), Some(open));
            if !open {
                continue;
            }
            let below = below.deeper(row);
            let all: usize = holds.iter().sum();
            let relations = [brought.tables, brought.views].concat();
            self.relations_of(schema, &relations, all, within, below);
            self.functions(schema, &brought.functions, (relations.len(), all), below);
            let before = relations.len() + brought.functions.len();
            self.types(schema, &brought.types, (before, all), below);
        }
    }

    fn relations(
        &mut self,
        schema: &Arc<Schema>,
        places: &[usize],
        within: Option<&InSchema>,
        below: Below,
    ) {
        self.relations_of(schema, places, places.len(), within, below);
    }

    /// They are the first ones of so many.
    fn relations_of(
        &mut self,
        schema: &Arc<Schema>,
        places: &[usize],
        of: usize,
        within: Option<&InSchema>,
        below: Below,
    ) {
        self.rows.reserve(places.len());
        let turned = within.filter(|schema| !schema.relations.is_empty());
        for (at, place) in places.iter().enumerate() {
            let relation = &schema.relations[*place];
            let open =
                turned.is_some_and(|schema| schema.relations.contains(&relation.relation.name));
            let what = What::Relation(relation.clone(), None);
            let row = self.push(below, what, (at + 1, of), Some(open));
            if open {
                self.parts(relation, within, below.deeper(row));
            }
        }
    }

    /// What a table consists of.
    fn parts(&mut self, relation: &Arc<Relation>, within: Option<&InSchema>, below: Below) {
        let name = &relation.relation.name;
        let is_open = |thing: &Thing| within.is_some_and(|schema| schema.has(thing));
        if relation.columns.is_none() {
            let schema = schema_of(relation).to_owned();
            let about = Key::In(below.source, schema, Thing::Relation(name.clone()));
            return self.quiet(below, about, text::COLUMNS_NOT_READ);
        }
        let columns = relation.known_columns().len();
        for at in 0..columns {
            let what = What::Column(relation.clone(), at);
            self.push(below, what, (at + 1, columns), None);
        }
        let in_keys = relation.keys.len() + relation.indexes.len();
        let folders = usize::from(relation.partitions.is_some()) + usize::from(in_keys > 0);
        if let Some(partitions) = &relation.partitions {
            let part = Part::Partitions;
            let open = is_open(&Thing::Part(name.clone(), part));
            let open = (!partitions.all.is_empty()).then_some(open);
            let what = What::Part(relation.clone(), part);
            let row = self.push(below, what, (1, folders), open);
            if open == Some(true) {
                self.partitions(relation, partitions, name, within, below.deeper(row));
            }
        }
        if in_keys > 0 {
            let part = Part::KeysAndIndexes;
            let open = is_open(&Thing::Part(name.clone(), part));
            let what = What::Part(relation.clone(), part);
            let row = self.push(below, what, (folders, folders), Some(open));
            if !open {
                return;
            }
            let below = below.deeper(row);
            for at in 0..relation.keys.len() {
                let what = What::Key(relation.clone(), at);
                self.push(below, what, (at + 1, in_keys), None);
            }
            for at in 0..relation.indexes.len() {
                let what = What::Index(relation.clone(), at);
                self.push(below, what, (relation.keys.len() + at + 1, in_keys), None);
            }
        }
    }

    fn partitions(
        &mut self,
        root: &Arc<Relation>,
        partitions: &Partitions,
        of: &str,
        within: Option<&InSchema>,
        below: Below,
    ) {
        for (at, partition) in partitions.all.iter().enumerate() {
            let inner = partition.partitions.as_ref();
            let inner = inner.filter(|inner| !inner.all.is_empty());
            let open = inner.map(|_| {
                let thing = partition_thing(root, &partition.relation);
                within.is_some_and(|schema| schema.has(&thing))
            });
            let what = What::Partition(Box::new(PartitionRow {
                root: root.clone(),
                of: of.to_owned(),
                relation: partition.relation.clone(),
                bound: partition.bound.clone(),
                rows: partition.rows,
            }));
            let row = self.push(below, what, (at + 1, partitions.all.len()), open);
            if let (Some(true), Some(inner)) = (open, inner) {
                let name = &partition.relation.name;
                self.partitions(root, inner, name, within, below.deeper(row));
            }
        }
    }

    /// `before` others stand in front of them, and together they are `of`.
    fn functions(
        &mut self,
        schema: &Arc<Schema>,
        places: &[usize],
        (before, of): (usize, usize),
        below: Below,
    ) {
        for (at, place) in places.iter().enumerate() {
            let what = What::Function(schema.clone(), *place);
            self.push(below, what, (before + at + 1, of), None);
        }
    }

    fn types(
        &mut self,
        schema: &Arc<Schema>,
        places: &[usize],
        (before, of): (usize, usize),
        below: Below,
    ) {
        for (at, place) in places.iter().enumerate() {
            let what = What::Type(schema.clone(), *place);
            self.push(below, what, (before + at + 1, of), None);
        }
    }
}

// ------------------------------------------------------------ with a filter

/// So many hits of an extension are shown at once, as long as something else was found too.
const SHOWN_AT_ONCE: usize = 10;

/// What a filter found, without what [`system::leave_out`] takes away. `turned` is what the person has folded or
/// unfolded since.
pub(crate) fn found(
    branches: &[Branch],
    found: &[Found],
    turned: &Turned,
    nothing: impl FnOnce() -> Message,
) -> Vec<Row> {
    let mut list = List::new(turned);
    let with_hits = found
        .iter()
        .filter(|found| with_hits(found).next().is_some());
    let with_hits: Vec<_> = with_hits
        .filter_map(|found| Some((branch_of(branches, found.source)?, found)))
        .collect();
    let mut schemas = found.iter().flat_map(|found| &found.schemas);
    let own = schemas.any(|one| !one.own.is_empty());
    let hits_of = |source: SourceId| {
        let mut all = with_hits.iter();
        all.find(|(branch, _)| branch.source.id == source)
    };
    let sources: Vec<_> = with_hits.iter().map(|(branch, _)| *branch).collect();
    list.groups(&sources, 0, |list, branch, stands| {
        let Some((_, found)) = hits_of(branch.source.id) else {
            return;
        };
        let open = !turned.source(found.source);
        let below = list.push_source(branch, stands, Some(open));
        if !open {
            return;
        }
        let (of_system, mut others): (Vec<_>, Vec<_>) =
            self::with_hits(found).partition(|one| one.is_system);
        others.sort_by_key(|one| branch.place_of(&one.schema.name));
        let all = others.len() + usize::from(!of_system.is_empty());
        for (at, one) in others.into_iter().enumerate() {
            list.found_in(one, own, (at + 1, all), below);
        }
        if of_system.is_empty() {
            return;
        }
        let hits = of_system.iter().map(|one| one.count()).sum();
        let open = !turned.system(found.source);
        let row = list.system_row(branch, Some(hits), below, (all, all), open);
        for (at, one) in of_system.iter().enumerate().filter(|_| open) {
            let place = (at + 1, of_system.len());
            list.found_in(one, own, place, below.in_system(row));
        }
    });
    if with_hits.is_empty() {
        let looked = found.iter().filter(|found| !found.schemas.is_empty());
        let looked: Vec<_> = looked
            .filter_map(|found| branch_of(branches, found.source))
            .collect();
        list.groups(&looked, 0, |list, branch, stands| {
            list.push_source(branch, stands, None);
        });
        if !branches.is_empty() {
            let what = What::Message(Key::Nothing, Arc::new(nothing()));
            list.push_alone(what, (1, 1), None);
        }
    }
    list.rows
}

/// Those without a group, and then each group.
fn chunks<'a>(branches: &'a [&'a Branch]) -> impl Iterator<Item = &'a [&'a Branch]> {
    branches.chunk_by(|one, other| groups::are_together(&one.source, &other.source))
}

fn branch_of(branches: &[Branch], source: SourceId) -> Option<&Branch> {
    branches.iter().find(|branch| branch.source.id == source)
}

fn with_hits(found: &Found) -> impl Iterator<Item = &FoundIn> {
    found.schemas.iter().filter(|one| one.count() > 0)
}

impl List<'_> {
    fn found_in(&mut self, found: &FoundIn, own: bool, place: (usize, usize), below: Below) {
        let schema = &found.schema;
        let within = self.turned.within(below.source, &schema.name);
        let open = !within.is_some_and(|schema| schema.itself);
        let row = SchemaRow {
            name: schema.name.clone(),
            mark: Mark::None,
            end: End::Found(found.count()),
            no_access: None,
        };
        let at = self.push(below, What::Schema(Box::new(row)), place, Some(open));
        if !open {
            return;
        }
        let below = below.deeper(at);
        self.hits(schema, &found.own, within, below);
        for (at, (name, hits)) in found.extensions.iter().enumerate() {
            let thing = Thing::Extension(name.clone());
            let turned = within.is_some_and(|schema| schema.has(&thing));
            let open = (hits.len() <= SHOWN_AT_ONCE || !own) != turned;
            let extension = Extension {
                name: name.clone(),
                holds: [0; 4],
                found: Some(hits.len()),
            };
            let what = What::Extension(schema.clone(), Box::new(extension));
            let place = (at + 1, found.extensions.len());
            let row = self.push(below, what, place, Some(open));
            if open {
                self.hits(schema, hits, within, below.deeper(row));
            }
        }
    }

    fn hits(
        &mut self,
        schema: &Arc<Schema>,
        hits: &[Hit],
        within: Option<&InSchema>,
        below: Below,
    ) {
        for (at, hit) in hits.iter().enumerate() {
            let place = (at + 1, hits.len());
            let row = match hit.thing {
                tandem_runtime::Thing::Relation(at) => {
                    let relation = &schema.relations[at];
                    let name = &relation.relation.name;
                    let open = within.is_some_and(|schema| schema.relations.contains(name));
                    let only_parts = hit.marks.is_empty().then_some(hit.partitions);
                    let what = What::Relation(relation.clone(), only_parts);
                    let row = self.push(below, what, place, Some(open));
                    if open {
                        self.parts(relation, within, below.deeper(row));
                    }
                    row
                }
                tandem_runtime::Thing::Function(at) => {
                    self.push(below, What::Function(schema.clone(), at), place, None)
                }
                tandem_runtime::Thing::Type(at) => {
                    self.push(below, What::Type(schema.clone(), at), place, None)
                }
            };
            self.rows[row].marks.clone_from(&hit.marks);
        }
    }
}
