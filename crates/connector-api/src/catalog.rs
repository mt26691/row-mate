//! What a source contains. A connector reads it scope by scope with [`Session::catalog`](crate::Session::catalog),
//! the runtime keeps it as a [`CatalogView`], and the tree, the search, the completion and the agent read that.
//!
//! Names of things may be logged. What can hold a value may not, and is `Hidden`: comments, defaults, expressions,
//! conditions and the bounds of partitions.
//!
//! Where a list is in the order of its names, that is the order in which Rust compares text, so that it can be searched.
//! Functions of one name are in the order of their arguments.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use crate::{DatabaseError, Hidden, RelationRef, RunError, Timestamp};

/// What is read in one go.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CatalogScope {
    /// Which schemas there are. Small enough to be read before anyone opens one.
    Schemas,
    /// Everything in the schema with this name. What the server tells only table by table is not in it, see
    /// [`Relation::columns`].
    Schema(String),
    /// One of [`Schema::relations`] with all that can be known about it, so not a partition. For those whose columns did
    /// not come with their schema.
    Relation { schema: String, name: String },
}

/// A piece of a scope, in the order in which they come. So the human can use the first tables while the others are still
/// on their way.
#[derive(Clone, Debug, PartialEq)]
pub enum CatalogPart {
    /// All there is for [`CatalogScope::Schemas`]. From here on everything is for [`CatalogScope::Schema`].
    Schemas(SchemaList),
    /// Some more of them, each one as complete as this scope has it. All together in the order of their names, and none
    /// twice. For [`CatalogScope::Relation`] it is that one, with its columns, and nothing else comes.
    Relations(Vec<Relation>),
    /// All of them. Comes once, also if there are none.
    Functions(Listed<Function>),
    /// All of them. Comes once, also if there are none.
    Types(Listed<UserType>),
}

/// A list, or why it could not be read while the rest could. An empty list would say that there is nothing.
pub type Listed<T> = Result<Vec<T>, Box<DatabaseError>>;

/// Takes what [`Session::catalog`](crate::Session::catalog) finds. Takes it at once, because all of it is kept anyway.
pub trait CatalogSink: Send {
    fn take(&mut self, part: CatalogPart);
}

#[derive(Clone, Debug, PartialEq)]
pub struct SchemaList {
    /// All of them, also those the role may not look into. In the order of their names.
    pub schemas: Vec<SchemaInfo>,
    /// Where the server looks for a name without a schema, in this order. Only names of `schemas`, and none that the
    /// role may not look into. Without an open schema the first one is where the human works.
    pub path: Vec<String>,
}

/// A schema from the outside.
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaInfo {
    pub name: String,
    /// It belongs to the server itself, so the tree hides it at first.
    pub is_system: bool,
    /// How many tables it has, with foreign ones, and without partitions and what an extension brought. `None` if the
    /// server does not say so before the schema is read.
    pub tables: Option<u64>,
    pub comment: Option<Hidden<String>>,
    /// `None` if the role may look into it.
    pub no_access: Option<NoAccess>,
}

/// Why a schema stays closed, and what would open it. The app makes the sentence, and only the connector knows the
/// statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoAccess {
    /// Who may not look into it.
    pub role: Hidden<String>,
    /// Who can change that.
    pub owner: Hidden<String>,
    /// What the owner would have to run, such as `GRANT USAGE ON SCHEMA audit TO linh_ro;`.
    pub remedy: Hidden<String>,
}

/// A schema from the inside. Each list is in the order of its names.
#[derive(Clone, PartialEq)]
pub struct Schema {
    pub name: String,
    /// Without partitions. Each of those stands with the table it is a part of, see [`Partitions`]. Shared one by one, so
    /// that a schema that grows while it is read does not copy what it already has.
    pub relations: Vec<Arc<Relation>>,
    /// Empty while they have not arrived yet.
    pub functions: Listed<Function>,
    /// Those that somebody can name. Without the types that the server makes for each table, and for lists of each type.
    /// Empty while they have not arrived yet.
    pub types: Listed<UserType>,
}

impl Schema {
    /// One of which nothing has arrived yet.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            relations: Vec::new(),
            functions: Ok(Vec::new()),
            types: Ok(Vec::new()),
        }
    }
}

/// Counts only: there can be thousands of each.
impl fmt::Debug for Schema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Schema")
            .field("name", &self.name)
            .field("relations", &self.relations.len())
            .field("functions", &self.functions.as_ref().map(Vec::len))
            .field("types", &self.types.as_ref().map(Vec::len))
            .finish()
    }
}

/// Something with columns that a statement can read.
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    /// Always with its schema. The same number as in the facts about a statement.
    pub relation: RelationRef,
    pub kind: RelationKind,
    /// What the server believes, which can be old. `None` if it has never counted, and for a view. Of a table with
    /// partitions it is the sum of theirs, and `None` if one of them is not known.
    pub rows: Option<u64>,
    /// What its rows take where the server keeps them, in bytes. `None` if nobody knows, or if the server does not say.
    pub size: Option<u64>,
    pub comment: Option<Hidden<String>>,
    /// In the order of the table. `None` while nobody has read them, which is no table without columns. Then `rows`,
    /// `size`, `comment`, `keys` and `indexes` are not known either, and [`CatalogScope::Relation`] brings all of them.
    pub columns: Option<Vec<Column>>,
    /// The primary key first.
    pub keys: Vec<Key>,
    /// Without those that only serve a key, which would be listed twice otherwise.
    pub indexes: Vec<Index>,
    /// `None` if it is no partitioned table. One that has no partitions yet has an empty list.
    pub partitions: Option<Partitions>,
    /// The column that decides which parts of the table a statement reads, where the server keeps the parts to itself.
    /// Where it shows them, see [`Self::partitions`].
    pub partition_column: Option<PartitionColumn>,
    /// The columns by which the rows lie together, the first one first. Empty if there are none.
    pub clustering: Vec<String>,
    /// If it stands for many tables whose names differ only in the date at their end. Its own name ends in `*` then.
    pub days: Option<Days>,
    /// The name of the extension that brought it along, such as `postgis` for `spatial_ref_sys`. `None` if somebody here
    /// made it, and also if the role may not know. An extension can bring hundreds of things, so the tree puts them into
    /// one row, and a search finds them all the same.
    pub extension: Option<String>,
}

impl Relation {
    /// One of which only its name and its kind are known.
    pub fn new(relation: RelationRef, kind: RelationKind) -> Self {
        Self {
            relation,
            kind,
            rows: None,
            size: None,
            comment: None,
            columns: None,
            keys: Vec::new(),
            indexes: Vec::new(),
            partitions: None,
            partition_column: None,
            clustering: Vec::new(),
            days: None,
            extension: None,
        }
    }

    /// Those that are known. Ask [`Self::columns`] before saying that there are none.
    pub fn known_columns(&self) -> &[Column] {
        self.columns.as_deref().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartitionColumn {
    /// Can be one that is not in [`Relation::columns`], if the server adds it itself.
    pub name: String,
    /// The server refuses every statement that has no condition on it.
    pub needs_filter: bool,
}

/// Tables with the same name but for the date at its end, such as `events_20270101`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Days {
    /// What all their names begin with, such as `events_`.
    pub prefix: String,
    /// The newest first, and none twice. Never empty.
    pub all: Vec<Day>,
}

impl Days {
    /// The name of the table for this day.
    pub fn name_of(&self, day: Day) -> String {
        format!("{}{day}", self.prefix)
    }
}

/// A day of the calendar. [`fmt::Display`] writes it as such names do: `20270101`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Day {
    year: u16,
    month: u8,
    day: u8,
}

impl Day {
    /// `None` if the calendar does not have it.
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        let is_leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days = match month {
            2 if is_leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        let is_there = (1..=9999).contains(&year) && (1..=days).contains(&day);
        is_there.then_some(Self { year, month, day })
    }

    /// Splits a name that ends in the eight digits of a day, such as `events_20270101`, into what stands before it and
    /// the day. More digits are another number, and no day.
    pub fn at_end_of(name: &str) -> Option<(&str, Self)> {
        let (prefix, digits) = name.split_at_checked(name.len().checked_sub(8)?)?;
        if prefix.ends_with(|last: char| last.is_ascii_digit())
            || !digits.bytes().all(|digit| digit.is_ascii_digit())
        {
            return None;
        }
        let day = Self::new(
            digits[..4].parse().ok()?,
            digits[4..6].parse().ok()?,
            digits[6..].parse().ok()?,
        )?;
        Some((prefix, day))
    }

    pub fn year(self) -> u16 {
        self.year
    }

    /// From 1.
    pub fn month(self) -> u8 {
        self.month
    }

    /// From 1.
    pub fn day(self) -> u8 {
        self.day
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}{:02}{:02}", self.year, self.month, self.day)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelationKind {
    Table,
    View,
    /// A view that stores its rows.
    MaterializedView,
    /// Its rows come from another server.
    ForeignTable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// The server's own number, which stays when the column is renamed. `None` if it has none.
    pub number: Option<u32>,
    pub name: String,
    /// Written as in [`ColumnMeta::type_name`](crate::ColumnMeta::type_name).
    pub type_name: String,
    pub nullable: bool,
    /// Where its value comes from if nobody gives one. `None` means NULL.
    pub default: Option<ColumnDefault>,
    pub comment: Option<Hidden<String>>,
    /// What one value, or each element of a list, consists of. Empty for a column without fields, and for one whose
    /// server has them as a type of its own, see [`TypeKind::Composite`].
    pub fields: Vec<Column>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnDefault {
    /// As the server writes it.
    Expression(Hidden<String>),
    /// Worked out from other columns of the row, and nobody can give another value.
    Generated(Hidden<String>),
    /// The server counts.
    Counter,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub name: String,
    /// In the order of the key. All of them are columns of the relation.
    pub columns: Vec<String>,
    pub kind: KeyKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Primary,
    Unique,
    Foreign {
        /// Can be in another schema.
        to: RelationRef,
        /// As many as the key has, and in the same order.
        columns: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    pub name: String,
    pub parts: Vec<KeyPart>,
    pub unique: bool,
    /// Such as `btree` or `gin`.
    pub method: String,
    /// If it covers only some rows, which ones.
    pub condition: Option<Hidden<String>>,
    /// `false` if the server does not use it, such as one whose creation was cancelled.
    pub valid: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyPart {
    Column(String),
    Expression(Hidden<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Partitions {
    /// What decides where a row goes, such as the column `created_at`.
    pub by: Vec<KeyPart>,
    /// Only those right below it, from every schema.
    pub all: Vec<Partition>,
}

/// Light on purpose: one table can have hundreds, with the columns of their parent.
#[derive(Clone, Debug, PartialEq)]
pub struct Partition {
    pub relation: RelationRef,
    /// Which rows it has, such as `FROM ('2027-01-01') TO ('2027-02-01')`.
    pub bound: Hidden<String>,
    /// As in [`Relation::rows`].
    pub rows: Option<u64>,
    /// A partition can have partitions.
    pub partitions: Option<Partitions>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    /// The types it takes, such as `int8, text`. Together with the name it means this one and no other.
    pub arguments: String,
    /// `None` for one that is called and returns nothing, such as a procedure.
    pub returns: Option<String>,
    pub comment: Option<Hidden<String>>,
    /// As in [`Relation::extension`].
    pub extension: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserType {
    pub name: String,
    pub kind: TypeKind,
    pub comment: Option<Hidden<String>>,
    /// As in [`Relation::extension`].
    pub extension: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeKind {
    Enum,
    /// Has fields, like a row.
    Composite,
    /// Another type with conditions.
    Domain,
    Range,
    /// Several ranges in one value. The server makes it with the range, and statements use it under its own name.
    Multirange,
    /// One with code of its own, such as `citext` or `geometry`.
    Base,
}

/// All that is known about one source at one moment.
///
/// It never changes, so any thread may read it for as long as it likes: what is new comes as a new view that shares
/// the rest. It can be old or incomplete, and says so.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogView {
    pub schemas: Cached<SchemaList>,
    /// By name. One that is missing was never asked for, which is not the same as empty.
    pub contents: BTreeMap<String, Cached<Schema>>,
    /// Relations that were read one by one, by their schema and name. What stands here counts for what the one in
    /// [`Schema::relations`] does not know. One that is missing was never asked for.
    pub relations: BTreeMap<String, BTreeMap<String, Cached<Relation>>>,
}

impl CatalogView {
    pub fn relation(&self, schema: &str, name: &str) -> Option<&Cached<Relation>> {
        self.relations.get(schema)?.get(name)
    }
}

/// One scope: what was read last, and what is going on with it.
#[derive(Debug, PartialEq)]
pub struct Cached<T> {
    /// Stays while it is read again, and when that fails.
    pub known: Option<Known<T>>,
    pub reading: Reading<T>,
}

#[derive(Debug, PartialEq)]
pub struct Known<T> {
    pub content: Arc<T>,
    /// When it was read. The interface shows its age.
    pub at: Timestamp,
}

#[derive(Debug, PartialEq)]
pub enum Reading<T> {
    /// Nobody asked, the last answer is in `known`, or the human did not give the password.
    Idle,
    UnderWay {
        /// What has arrived so far. Worth showing only as long as nothing is known, because something that is still
        /// missing here may exist.
        so_far: Option<Arc<T>>,
    },
    /// The last try. Also when there was no connection. What had arrived is gone, because nobody knows what is missing.
    Failed(RunError),
}

/// By hand, because `derive` would ask the same of the content, and that is large.
impl<T> Clone for Cached<T> {
    fn clone(&self) -> Self {
        Self {
            known: self.known.clone(),
            reading: self.reading.clone(),
        }
    }
}

impl<T> Clone for Reading<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Idle => Self::Idle,
            Self::UnderWay { so_far } => Self::UnderWay {
                so_far: so_far.clone(),
            },
            Self::Failed(error) => Self::Failed(error.clone()),
        }
    }
}

impl<T> Clone for Known<T> {
    fn clone(&self) -> Self {
        Self {
            content: self.content.clone(),
            at: self.at,
        }
    }
}

impl<T> Default for Cached<T> {
    fn default() -> Self {
        Self {
            known: None,
            reading: Reading::Idle,
        }
    }
}
