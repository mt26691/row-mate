//! What a statement touches, as far as the server told us. Connectors report it, `policy` decides on it.
//!
//! Nothing here has a `Default`. "Not known" has to be said, and is never the same as "harmless".
//!
//! Sets and maps instead of lists: an approval compares the facts of two checks, and the order in which a walk finds
//! something must not make a difference.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

/// Everything we know about one statement. Names of things stand here, but never a value or the text around them. `Debug`
/// leaves the names out and has the numbers of the server, which are enough to find them.
///
/// ```compile_fail,E0277
/// let harmless: tandem_core::StatementFacts = Default::default();
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StatementFacts {
    /// What it is at first sight. Ask [`Self::is_read`] before treating it as a read.
    pub class: StatementClass,
    /// What we could not vouch for. One entry is enough, and the statement is not a read.
    pub unknown: BTreeSet<UnknownPart>,
    pub relations: BTreeSet<RelationRef>,
    pub outputs: Outputs,
    /// Every use of a masked value other than showing it, also where nobody sees the result.
    pub other_uses: BTreeSet<MaskedUse>,
    /// What a write puts where: each column that gets something masked, and the columns generated from it.
    pub fills: BTreeMap<ColumnRef, Output>,
    /// By number, from 1. A value that is missing here counts as [`ParameterUse::Other`].
    pub parameters: BTreeMap<u32, ParameterUse>,
    /// Whether a rollback takes everything back.
    pub undo: Answer,
    pub side_effects: BTreeSet<SideEffect>,
    /// An `UPDATE` or `DELETE` without a condition, anywhere in it.
    pub missing_where: Answer,
}

impl StatementFacts {
    /// For a statement that could not be followed at all.
    pub fn not_known(why: UnknownPart) -> Self {
        Self {
            class: StatementClass::Unknown,
            unknown: BTreeSet::from([why]),
            relations: BTreeSet::new(),
            outputs: Outputs::NotKnown,
            other_uses: BTreeSet::new(),
            fills: BTreeMap::new(),
            parameters: BTreeMap::new(),
            undo: Answer::CannotTell,
            side_effects: BTreeSet::new(),
            missing_where: Answer::CannotTell,
        }
    }

    /// Only what is positively known to be a read is one.
    pub fn is_read(&self) -> bool {
        self.class == StatementClass::Read && self.unknown.is_empty()
    }

    pub fn parameter(&self, number: u32) -> &ParameterUse {
        self.parameters.get(&number).unwrap_or(&ParameterUse::Other)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StatementClass {
    Read,
    Write,
    Ddl,
    /// `SET` and others that change how the session behaves.
    Session,
    Transaction(TransactionStep),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TransactionStep {
    Begin,
    Commit,
    RollBack,
    /// Savepoints, prepared transactions, chains. Ask the server what they left open.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Answer {
    Yes,
    No,
    CannotTell,
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum UnknownPart {
    /// The server sent no tree, or we could not read it to its end.
    Tree,
    /// In our own words, such as "row lock". Never a piece of the statement, which could pose as anything.
    Syntax(String),
    Function(CodeRef),
    Operator(CodeRef),
    Type(CodeRef),
    Relation(RelationRef),
    /// A parameter of the server. `None` if its name is only known while the statement runs.
    Setting(Option<String>),
    /// A column that we could not follow to where it comes from, or that is newer than our catalog.
    Column,
}

impl fmt::Debug for UnknownPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tree => f.write_str("Tree"),
            Self::Syntax(ours) => f.debug_tuple("Syntax").field(ours).finish(),
            Self::Function(code) => f.debug_tuple("Function").field(code).finish(),
            Self::Operator(code) => f.debug_tuple("Operator").field(code).finish(),
            Self::Type(code) => f.debug_tuple("Type").field(code).finish(),
            Self::Relation(relation) => f.debug_tuple("Relation").field(relation).finish(),
            Self::Setting(name) => {
                let name = name.as_ref().map(|_| format_args!("[hidden]"));
                f.debug_tuple("Setting").field(&name).finish()
            }
            Self::Column => f.write_str("Column"),
        }
    }
}

/// A function, operator or type of the server.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CodeRef {
    /// The server's own number for it.
    pub number: u32,
    /// Exact enough to allow this one and no other, such as `public.price_with_tax(numeric)`.
    pub signature: String,
}

impl fmt::Debug for CodeRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "code {}", self.number)
    }
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RelationRef {
    /// The server's own number, which tells a table from a new one under the same name. `None` if the statement is
    /// about to create it, or if the server has no such numbers.
    pub number: Option<u32>,
    pub schema: Option<String>,
    pub name: String,
}

impl fmt::Debug for RelationRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.number {
            Some(number) => write!(f, "relation {number}"),
            None => f.write_str("relation [hidden]"),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ColumnRef {
    pub relation: RelationRef,
    /// The server's own number, which stays when the column is renamed.
    pub number: Option<u32>,
    pub name: String,
}

impl fmt::Debug for ColumnRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.number {
            Some(number) => write!(f, "column {number} of {:?}", self.relation),
            None => write!(f, "column [hidden] of {:?}", self.relation),
        }
    }
}

/// Something masked that a value comes from.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Origin {
    Column(ColumnRef),
    /// A masked key in a JSON value.
    JsonKey {
        /// `None` for JSON that the statement put together or read from a text, so that no column stands for it.
        column: Option<ColumnRef>,
        /// `None` if any key may have been read.
        key: Option<String>,
    },
}

impl fmt::Debug for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Column(column) => f.debug_tuple("Column").field(column).finish(),
            Self::JsonKey { column, key } => f
                .debug_struct("JsonKey")
                .field("column", column)
                .field("is_known", &key.is_some())
                .finish(),
        }
    }
}

pub type Origins = BTreeSet<Origin>;

/// The columns of the result.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Outputs {
    /// Then every column counts as masked. So it does if the result has another number of columns than listed here.
    NotKnown,
    Columns(Vec<Output>),
}

/// What is in one column of a result, or in a column that a write fills.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Output {
    /// Followed to its origins, and nothing masked is among them.
    Clean,
    /// A masked value as it is. It is replaced when it leaves.
    Plain(Origins),
    /// Computed from masked values.
    Made(Origins),
    /// A JSON value, or a text that may be one. Masked keys in it are replaced when it leaves.
    Json(Origins),
    /// Counts as masked as soon as the source masks anything.
    Unknown,
}

/// A masked value that is used for more than being shown.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaskedUse {
    pub of: Origin,
    pub how: UsedFor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UsedFor {
    /// Compared for equality with one constant or parameter, which a setting may allow without asking.
    EqualsValue,
    /// Anything else, and everything we are not sure about.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ParameterUse {
    /// Compared directly with these columns and used nowhere else, and none of them is masked.
    Compared(BTreeSet<ColumnRef>),
    /// Anything else, a comparison with a masked column included.
    Other,
}

/// What happens beyond the rows that the statement names.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SideEffect {
    /// A foreign key deletes rows here too.
    Deletes(RelationRef),
    /// A foreign key changes rows here too.
    Changes(RelationRef),
    /// What a trigger does is not known.
    Trigger { name: String, on: RelationRef },
}

impl fmt::Debug for SideEffect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Deletes(from) => f.debug_tuple("Deletes").field(from).finish(),
            Self::Changes(what) => f.debug_tuple("Changes").field(what).finish(),
            Self::Trigger { on, .. } => f
                .debug_struct("Trigger")
                .field("on", on)
                .finish_non_exhaustive(),
        }
    }
}
