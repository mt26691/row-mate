//! What the grammar alone says about a statement. Names are not resolved: whether `price_with_tax` writes, or whether
//! `u.wipe` is a column at all, only the server knows.

use std::fmt;

use pg_query::NodeEnum;
use pg_query::protobuf::{ExplainStmt, TransactionStmt, TransactionStmtKind};
use serde::ser::{self, Serialize, Serializer};
use tandem_connector_api::{Answer, QuickLook, StatementClass, TransactionStep};

use super::parser;

pub(super) fn look(statement: &str) -> QuickLook {
    let Some(tree) = parser::parse(statement) else {
        return QuickLook {
            class: StatementClass::Unknown,
            missing_where: Answer::CannotTell,
        };
    };
    let statements = tree
        .stmts
        .iter()
        .filter_map(|raw| raw.stmt.as_ref()?.node.as_ref());
    let looks: Vec<_> = statements.map(look_at).collect();
    let any = |answer| looks.iter().any(|look| look.missing_where == answer);
    QuickLook {
        // Several are more than one class can say, and none is nothing to rely on.
        class: match &looks[..] {
            [only] => only.class,
            _ => StatementClass::Unknown,
        },
        missing_where: if any(Answer::Yes) {
            Answer::Yes
        } else if any(Answer::CannotTell) {
            Answer::CannotTell
        } else {
            Answer::No
        },
    }
}

fn look_at(statement: &NodeEnum) -> QuickLook {
    let mut seen = Seen::default();
    let walked = statement.serialize(&mut seen).is_ok();
    QuickLook {
        class: if walked {
            class_of(statement, &seen)
        } else {
            StatementClass::Unknown
        },
        missing_where: if seen.missing_where {
            Answer::Yes
        } else if walked && !seen.hidden_code {
            Answer::No
        } else {
            Answer::CannotTell
        },
    }
}

/// Of a statement that was parsed already.
pub(super) fn class_alone(statement: &NodeEnum) -> StatementClass {
    look_at(statement).class
}

/// Follows what `log_statement` in PostgreSQL counts as `ddl` and as `mod`.
fn class_of(statement: &NodeEnum, seen: &Seen) -> StatementClass {
    use NodeEnum as N;
    match statement {
        N::InsertStmt(_)
        | N::UpdateStmt(_)
        | N::DeleteStmt(_)
        | N::MergeStmt(_)
        | N::TruncateStmt(_) => StatementClass::Write,
        N::SelectStmt(_) if seen.writes => StatementClass::Write,
        N::SelectStmt(_) if seen.into => StatementClass::Ddl,
        N::SelectStmt(_) if !seen.doubtful => StatementClass::Read,
        N::VariableShowStmt(_) => StatementClass::Read,
        N::ExplainStmt(explain) => class_of_explain(explain),
        N::CopyStmt(copy) if copy.is_from || seen.writes => StatementClass::Write,
        N::TransactionStmt(step) => StatementClass::Transaction(step_of(step)),
        N::VariableSetStmt(_)
        | N::ConstraintsSetStmt(_)
        | N::DeallocateStmt(_)
        | N::DiscardStmt(_)
        | N::ListenStmt(_)
        | N::LoadStmt(_)
        | N::PrepareStmt(_)
        | N::UnlistenStmt(_) => StatementClass::Session,
        N::AlterCollationStmt(_)
        | N::AlterDatabaseRefreshCollStmt(_)
        | N::AlterDatabaseSetStmt(_)
        | N::AlterDatabaseStmt(_)
        | N::AlterDefaultPrivilegesStmt(_)
        | N::AlterDomainStmt(_)
        | N::AlterEnumStmt(_)
        | N::AlterEventTrigStmt(_)
        | N::AlterExtensionContentsStmt(_)
        | N::AlterExtensionStmt(_)
        | N::AlterFdwStmt(_)
        | N::AlterForeignServerStmt(_)
        | N::AlterFunctionStmt(_)
        | N::AlterObjectDependsStmt(_)
        | N::AlterObjectSchemaStmt(_)
        | N::AlterOpFamilyStmt(_)
        | N::AlterOperatorStmt(_)
        | N::AlterOwnerStmt(_)
        | N::AlterPolicyStmt(_)
        | N::AlterPublicationStmt(_)
        | N::AlterRoleSetStmt(_)
        | N::AlterRoleStmt(_)
        | N::AlterSeqStmt(_)
        | N::AlterStatsStmt(_)
        | N::AlterSubscriptionStmt(_)
        | N::AlterSystemStmt(_)
        | N::AlterTableMoveAllStmt(_)
        | N::AlterTableSpaceOptionsStmt(_)
        | N::AlterTableStmt(_)
        | N::AlterTsconfigurationStmt(_)
        | N::AlterTsdictionaryStmt(_)
        | N::AlterTypeStmt(_)
        | N::AlterUserMappingStmt(_)
        | N::ClusterStmt(_)
        | N::CommentStmt(_)
        | N::CompositeTypeStmt(_)
        | N::CreateAmStmt(_)
        | N::CreateCastStmt(_)
        | N::CreateConversionStmt(_)
        | N::CreateDomainStmt(_)
        | N::CreateEnumStmt(_)
        | N::CreateEventTrigStmt(_)
        | N::CreateExtensionStmt(_)
        | N::CreateFdwStmt(_)
        | N::CreateForeignServerStmt(_)
        | N::CreateForeignTableStmt(_)
        | N::CreateFunctionStmt(_)
        | N::CreateOpClassStmt(_)
        | N::CreateOpFamilyStmt(_)
        | N::CreatePlangStmt(_)
        | N::CreatePolicyStmt(_)
        | N::CreatePublicationStmt(_)
        | N::CreateRangeStmt(_)
        | N::CreateRoleStmt(_)
        | N::CreateSchemaStmt(_)
        | N::CreateSeqStmt(_)
        | N::CreateStatsStmt(_)
        | N::CreateStmt(_)
        | N::CreateSubscriptionStmt(_)
        | N::CreateTableAsStmt(_)
        | N::CreateTableSpaceStmt(_)
        | N::CreateTransformStmt(_)
        | N::CreateTrigStmt(_)
        | N::CreateUserMappingStmt(_)
        | N::CreatedbStmt(_)
        | N::DefineStmt(_)
        | N::DropOwnedStmt(_)
        | N::DropRoleStmt(_)
        | N::DropStmt(_)
        | N::DropSubscriptionStmt(_)
        | N::DropTableSpaceStmt(_)
        | N::DropUserMappingStmt(_)
        | N::DropdbStmt(_)
        | N::GrantRoleStmt(_)
        | N::GrantStmt(_)
        | N::ImportForeignSchemaStmt(_)
        | N::IndexStmt(_)
        | N::ReassignOwnedStmt(_)
        | N::RefreshMatViewStmt(_)
        | N::RenameStmt(_)
        | N::RuleStmt(_)
        | N::SecLabelStmt(_)
        | N::ViewStmt(_) => StatementClass::Ddl,
        _ => StatementClass::Unknown,
    }
}

/// Plain `EXPLAIN` runs nothing, but planning calls functions. So only that of a clear read is one.
fn class_of_explain(explain: &ExplainStmt) -> StatementClass {
    const ONLY_PLANS: [&str; 8] = [
        "buffers",
        "costs",
        "format",
        "generic_plan",
        "memory",
        "settings",
        "summary",
        "verbose",
    ];
    let options = || {
        explain
            .options
            .iter()
            .filter_map(|option| match &option.node {
                Some(NodeEnum::DefElem(option)) => Some(option),
                _ => None,
            })
    };
    let only_plans = options().all(|option| ONLY_PLANS.contains(&option.defname.as_str()));
    let runs = options().any(|option| option.defname == "analyze" && option.arg.is_none());
    let inner = explain.query.as_ref().and_then(|query| query.node.as_ref());
    match inner.map(|inner| look_at(inner).class) {
        Some(StatementClass::Read) if only_plans => StatementClass::Read,
        Some(StatementClass::Write) if runs => StatementClass::Write,
        _ => StatementClass::Unknown,
    }
}

fn step_of(statement: &TransactionStmt) -> TransactionStep {
    use TransactionStmtKind as K;
    match statement.kind() {
        K::TransStmtBegin | K::TransStmtStart => TransactionStep::Begin,
        // `AND CHAIN` opens the next one at once.
        K::TransStmtCommit if !statement.chain => TransactionStep::Commit,
        K::TransStmtRollback if !statement.chain => TransactionStep::RollBack,
        _ => TransactionStep::Other,
    }
}

/// What a query may consist of and still be a clear read. Everything else leaves doubt: functions and the syntax that
/// calls them, `FOR UPDATE`, `TABLESAMPLE`, and whatever a later version of `pg_query` brings.
const CLEAR: [&str; 42] = [
    "AArrayExpr",
    "AConst",
    "AExpr",
    "AIndices",
    "AIndirection",
    "AStar",
    "Alias",
    "BitString",
    "BoolExpr",
    "Boolean",
    "BooleanTest",
    "CaseExpr",
    "CaseWhen",
    "CoalesceExpr",
    "CollateClause",
    "ColumnRef",
    "CommonTableExpr",
    "CteCycleClause",
    "CteSearchClause",
    "Float",
    "GroupingFunc",
    "GroupingSet",
    "Integer",
    "JoinExpr",
    "List",
    "MinMaxExpr",
    "Node",
    "NullTest",
    "ParamRef",
    "RangeSubselect",
    "RangeVar",
    "ResTarget",
    "RowExpr",
    "SelectStmt",
    "SortBy",
    "SqlValueFunction",
    "String",
    "SubLink",
    "TypeCast",
    "TypeName",
    "WindowDef",
    "WithClause",
];

/// What a walk through a whole tree comes across.
///
/// The walk is a `serde` serializer, because that reaches every field of every message, also of those nobody here has
/// thought of. The walk that `pg_query` offers leaves some out.
#[derive(Default)]
struct Seen {
    /// Something that is not [`CLEAR`].
    doubtful: bool,
    /// An `INSERT`, `UPDATE`, `DELETE` or `MERGE`, such as in a CTE.
    writes: bool,
    /// `SELECT … INTO`.
    into: bool,
    /// An `UPDATE` or `DELETE` without a condition.
    missing_where: bool,
    /// Code in a string, or a statement that was prepared earlier. An `UPDATE` in there is out of sight.
    hidden_code: bool,
    /// The message and the field the walk is in. A `Node` is only the wrapper around another message and not counted.
    place: (&'static str, &'static str),
}

impl Seen {
    fn enter(&mut self, message: &'static str) {
        self.doubtful |= !CLEAR.contains(&message);
        self.writes |= matches!(
            message,
            "InsertStmt" | "UpdateStmt" | "DeleteStmt" | "MergeStmt"
        );
        self.into |= message == "IntoClause";
        self.hidden_code |= matches!(message, "DoStmt" | "ExecuteStmt");
        // `(u).wipe` calls the function `wipe` if `u` has no such field.
        self.doubtful |= message == "String" && self.place == ("AIndirection", "indirection");
    }

    /// `size` is how many items a list has, and 0 for a field that is not there.
    fn leave_field(&mut self, message: &'static str, field: &'static str, size: usize) {
        match (message, field) {
            ("UpdateStmt" | "DeleteStmt", "where_clause") => self.missing_where |= size == 0,
            ("CreateFunctionStmt", "sql_body") => self.hidden_code |= size == 0,
            // `OPERATOR(app.+)` says by name whose code runs.
            ("AExpr", "name") | ("SubLink", "oper_name") | ("SortBy", "use_op") => {
                self.doubtful |= size > 1;
            }
            _ => {}
        }
    }
}

/// The fields of one message, or the items of one list.
struct Inside<'a> {
    seen: &'a mut Seen,
    message: &'static str,
    size: usize,
}

impl ser::SerializeStruct for Inside<'_> {
    type Ok = usize;
    type Error = Lost;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        field: &'static str,
        value: &T,
    ) -> Result<(), Lost> {
        let outer = self.seen.place;
        if self.message != "Node" {
            self.seen.place = (self.message, field);
        }
        let size = value.serialize(&mut *self.seen)?;
        self.seen.place = outer;
        self.seen.leave_field(self.message, field, size);
        Ok(())
    }

    fn end(self) -> Result<usize, Lost> {
        Ok(1)
    }
}

impl ser::SerializeSeq for Inside<'_> {
    type Ok = usize;
    type Error = Lost;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Lost> {
        self.size += 1;
        value.serialize(&mut *self.seen).map(|_| ())
    }

    fn end(self) -> Result<usize, Lost> {
        Ok(self.size)
    }
}

macro_rules! plain {
    ($($name:ident: $type:ty),*) => {
        $(fn $name(self, _: $type) -> Result<usize, Lost> { Ok(1) })*
    };
}

/// What the messages of `pg_query` never contain, such as a map, ends the walk. Then nothing is clear.
impl<'a> Serializer for &'a mut Seen {
    type Ok = usize;
    type Error = Lost;
    type SerializeStruct = Inside<'a>;
    type SerializeSeq = Inside<'a>;
    type SerializeTuple = ser::Impossible<usize, Lost>;
    type SerializeTupleStruct = ser::Impossible<usize, Lost>;
    type SerializeTupleVariant = ser::Impossible<usize, Lost>;
    type SerializeMap = ser::Impossible<usize, Lost>;
    type SerializeStructVariant = ser::Impossible<usize, Lost>;

    plain!(
        serialize_bool: bool, serialize_i8: i8, serialize_i16: i16, serialize_i32: i32, serialize_i64: i64,
        serialize_u8: u8, serialize_u16: u16, serialize_u32: u32, serialize_u64: u64, serialize_f32: f32,
        serialize_f64: f64, serialize_char: char, serialize_str: &str, serialize_bytes: &[u8],
        serialize_unit_struct: &'static str
    );

    fn serialize_unit(self) -> Result<usize, Lost> {
        Ok(1)
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<usize, Lost> {
        Ok(1)
    }

    fn serialize_none(self) -> Result<usize, Lost> {
        Ok(0)
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<usize, Lost> {
        value.serialize(self)
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<usize, Lost> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        value: &T,
    ) -> Result<usize, Lost> {
        value.serialize(self)
    }

    fn serialize_struct(self, message: &'static str, _: usize) -> Result<Inside<'a>, Lost> {
        self.enter(message);
        Ok(Inside {
            seen: self,
            message,
            size: 0,
        })
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Inside<'a>, Lost> {
        Ok(Inside {
            seen: self,
            message: "",
            size: 0,
        })
    }

    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Lost> {
        Err(Lost)
    }

    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Lost> {
        Err(Lost)
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Lost> {
        Err(Lost)
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Lost> {
        Err(Lost)
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Lost> {
        Err(Lost)
    }
}

/// The walk met something it does not know.
#[derive(Debug)]
struct Lost;

impl fmt::Display for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unexpected shape of the tree")
    }
}

impl std::error::Error for Lost {}

impl ser::Error for Lost {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self
    }
}
