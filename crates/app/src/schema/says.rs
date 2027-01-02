//! What a row says: at its right end, to a screen reader, in its tooltip, and to the clipboard.

use super::{
    group::what,
    key::Part,
    rows::{
        Branch, Count, End, Mark, Row, What, count_tables, function, is_in_key, leads_to, user_type,
    },
};
use crate::{
    errors::foreign,
    parts::hidden::written_out,
    strings::{
        groups::says as group_says,
        numbers::count,
        removing,
        schema::{self as text, says},
        sources::REMOVING,
    },
    tabs::ago,
};
use gpui_kit::{SharedString, TextLayout};
use tandem_core::{Hidden, RelationRef};
use tandem_runtime::{Index, Key, KeyKind, KeyPart, Language, Relation, RelationKind, Schema};

/// So much of a comment, which a person can have written as a whole page.
const COMMENT: usize = 400;

/// What stands at the right end of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AtEnd {
    Nothing,
    /// Stays whole, because half a number is another number.
    Whole(SharedString),
    /// Is cut before the name is.
    Soft(SharedString),
    /// Goes if there is little room. The icon says the same, or the tooltip does.
    Word(&'static str),
    /// Both of the last two.
    SoftWord(SharedString),
}

impl AtEnd {
    fn whole(words: impl Into<SharedString>) -> Self {
        Self::Whole(words.into())
    }

    fn rows(rows: Option<u64>) -> Self {
        rows.map_or(Self::Nothing, |rows| Self::whole(text::short_count(rows)))
    }
}

pub(super) fn at_end(row: &Row, filtering: bool) -> AtEnd {
    match &row.what {
        What::Source(_, Mark::Removing) => AtEnd::Whole(REMOVING.into()),
        // While something is filtered, it would be the number of those that were found.
        What::Group(_) if filtering => AtEnd::Nothing,
        What::Group(group) => AtEnd::whole(count(group.sources as u64)),
        What::Source(..) | What::Quiet(..) | What::Message(..) | What::Unusable(..) => {
            AtEnd::Nothing
        }
        What::Schema(schema) => schema_end(schema.end).map_or(AtEnd::Nothing, AtEnd::whole),
        What::System(system) => {
            let found = system.found.map(text::found);
            found.map_or(AtEnd::Nothing, AtEnd::whole)
        }
        What::Folder(_, _, Count::Of(all)) => AtEnd::whole(count(*all as u64)),
        What::Folder(_, _, Count::NotRead) => AtEnd::whole(text::NOT_READ),
        What::Extension(_, extension) => AtEnd::whole(match extension.found {
            Some(hits) => text::found(hits),
            None => count(extension.holds.iter().sum::<usize>() as u64),
        }),
        What::Relation(_, Some(partitions)) => AtEnd::whole(text::partitions(*partitions)),
        What::Relation(relation, None) => match relation.kind {
            RelationKind::MaterializedView => AtEnd::Word(text::MATERIALIZED),
            _ => AtEnd::rows(relation.rows),
        },
        What::Part(relation, part) => AtEnd::whole(count(in_part(relation, *part) as u64)),
        What::Column(relation, at) => {
            let (type_name, is_key, to) = column(relation, *at);
            AtEnd::Soft(text::column(&type_name, is_key, to.as_deref()).into())
        }
        What::Key(relation, at) => AtEnd::Soft(key(&relation.keys[*at]).into()),
        What::Index(relation, at) => AtEnd::Soft(index(&relation.indexes[*at]).into()),
        What::Partition(partition) => AtEnd::rows(partition.rows),
        What::Function(..) if filtering => AtEnd::Word(text::FUNCTION),
        What::Function(schema, at) => match &*function(schema, *at).arguments {
            "" => AtEnd::Nothing,
            takes => AtEnd::SoftWord(written_out(takes).into()),
        },
        What::Type(..) if filtering => AtEnd::Word(text::TYPE),
        What::Type(..) => AtEnd::Nothing,
    }
}

fn schema_end(end: End) -> Option<String> {
    Some(match end {
        End::Nothing => return None,
        End::Tables(tables) => count(tables),
        End::SoFar(tables) => text::so_far(tables),
        End::Found(hits) => text::found(hits),
        End::NoAccess => text::NO_ACCESS.to_owned(),
    })
}

fn in_part(relation: &Relation, part: Part) -> usize {
    match part {
        Part::Partitions => relation.partitions.as_ref().map_or(0, |all| all.all.len()),
        Part::KeysAndIndexes => relation.keys.len() + relation.indexes.len(),
    }
}

/// Its type, whether it is in the primary key, and the table that it leads to.
fn column(relation: &Relation, at: usize) -> (String, bool, Option<String>) {
    let column = &relation.known_columns()[at];
    let to = leads_to(relation, &column.name);
    (
        written_out(&column.type_name),
        is_in_key(relation, &column.name),
        to.map(|to| target(relation, to)),
    )
}

/// The name of another table, with its schema only if that is another one.
fn target(from: &Relation, to: &RelationRef) -> String {
    let name = written_out(&to.name);
    match &to.schema {
        Some(schema) if from.relation.schema != to.schema => {
            format!("{}.{name}", written_out(schema))
        }
        _ => name,
    }
}

fn columns(names: &[String]) -> String {
    let names: Vec<_> = names.iter().map(|name| written_out(name)).collect();
    names.join(", ")
}

fn key(key: &Key) -> String {
    let columns = columns(&key.columns);
    match &key.kind {
        KeyKind::Primary => text::primary(&columns),
        KeyKind::Unique => text::unique(&columns),
        KeyKind::Foreign { to, .. } => text::leads_to(&columns, &written_out(&to.name)),
    }
}

fn index(index: &Index) -> String {
    let parts = index.parts.iter().map(|part| match part {
        KeyPart::Column(name) => written_out(name),
        KeyPart::Expression(expression) => written_out(expression),
    });
    let mut words = parts.collect::<Vec<_>>().join(", ");
    if index.unique {
        words = text::unique(&words);
    }
    match index.valid {
        true => words,
        false => text::not_in_use(&words),
    }
}

// ------------------------------------------------------------ for a screen reader

/// Without its level and its place, which the row has as such. Names are never cut here.
pub(super) fn read_out(row: &Row, is_lost: bool, filtering: bool) -> String {
    let name = row.name();
    match &row.what {
        What::Source(source, mark) => {
            let state = match mark {
                Mark::None => says::State::Quiet,
                Mark::Reading => says::State::Reading,
                Mark::Waiting => says::State::Waiting,
                Mark::Removing => says::State::Removing,
                Mark::Bad if is_lost => says::State::Lost,
                Mark::Bad => says::State::Failed,
            };
            says::source(&name, source.environment, state)
        }
        What::Schema(schema) => {
            let end = match schema.end {
                End::Tables(tables) => Some(says::tables(tables)),
                other => schema_end(other),
            };
            says::schema(&name, end.as_deref())
        }
        What::System(system) => match system.found {
            Some(hits) => says::folder(&name, &text::found(hits)),
            None => name.to_string(),
        },
        What::Folder(_, _, Count::Of(all)) => says::folder(&name, &count(*all as u64)),
        What::Folder(_, _, Count::NotRead) => says::folder(&name, text::NOT_READ),
        What::Extension(_, extension) => says::extension(
            &written_out(&extension.name),
            extension.holds.iter().sum(),
            extension.found.map(text::found).as_deref(),
        ),
        What::Relation(relation, parts) => {
            let words = says::relation(&name, kind(relation), relation.rows);
            match parts {
                Some(parts) => says::folder(&words, &text::partitions(*parts)),
                None => words,
            }
        }
        What::Part(relation, part) => says::folder(&name, &count(in_part(relation, *part) as u64)),
        What::Column(relation, at) => {
            let (type_name, is_key, to) = column(relation, *at);
            says::column(&name, &type_name, is_key, to.as_deref())
        }
        What::Key(relation, at) => says::key(&name, &key(&relation.keys[*at])),
        What::Index(relation, at) => says::index(&name, &index(&relation.indexes[*at])),
        What::Partition(partition) => {
            says::partition(&name, &written_out(&partition.of), partition.rows)
        }
        What::Function(schema, at) => {
            says::function(&name, &written_out(&function(schema, *at).arguments))
        }
        What::Type(..) => says::user_type(&name),
        What::Quiet(_, words) => words.to_string(),
        What::Message(_, message) => message.says(),
        What::Unusable(..) => removing::warning(&name),
        What::Group(group) => {
            let says = group_says::group(&name, (!filtering).then_some(group.sources));
            let needs = group.needs.iter();
            let needs = needs.map(|(source, need)| format!(", {source}, {}", what(*need)));
            std::iter::once(says).chain(needs).collect()
        }
    }
}

fn kind(relation: &Relation) -> &'static str {
    match relation.kind {
        RelationKind::Table => says::TABLE,
        RelationKind::ForeignTable => says::FOREIGN_TABLE,
        RelationKind::View => says::VIEW,
        RelationKind::MaterializedView => says::MATERIALIZED_VIEW,
    }
}

// ------------------------------------------------------------ the tooltip

/// What there was room for in a row, as it was drawn.
pub(super) struct Seen {
    pub name: Shown,
    pub end: Shown,
}

impl Seen {
    pub const ALL: Self = Self {
        name: Shown::All,
        end: Shown::All,
    };
}

pub(super) enum Shown {
    All,
    Nothing,
    /// As much of these words as the layout has. Nobody may ask before they are on the screen.
    As(SharedString, TextLayout),
}

impl Shown {
    fn is_whole(&self) -> bool {
        match self {
            Self::All => true,
            Self::Nothing => false,
            Self::As(words, drawn) => drawn.text() == words.as_ref(),
        }
    }
}

/// What the row does not say: a name that is cut, what its number counts, and what somebody has written about it. Empty
/// if that is nothing.
pub(super) fn tip(row: &Row, branch: Option<&Branch>, seen: &Seen, filtering: bool) -> Vec<String> {
    let name = row.name().to_string();
    let cut_name = (!seen.name.is_whole()).then(|| name.clone());
    let is_whole = cut_name.is_none() && seen.end.is_whole();
    let all_if = |says_more: bool| match says_more || !is_whole {
        true => vec![read_out(row, false, false)],
        false => Vec::new(),
    };
    let mut comment: Option<&Hidden<String>> = None;
    let mut lines = match &row.what {
        What::Folder(..)
        | What::Part(..)
        | What::Quiet(..)
        | What::Message(..)
        | What::Unusable(..) => Vec::new(),
        What::Group(group) => {
            let needs = group.needs.iter();
            let needs = needs.map(|(source, need)| format!("{source}: {}", what(*need)));
            cut_name.into_iter().chain(needs).collect()
        }
        What::Source(..) => {
            let known = branch.and_then(|branch| branch.view.schemas.known.as_ref());
            let age = known.map(|known| text::age(ago(known.at)));
            cut_name.into_iter().chain(age).collect()
        }
        What::Schema(schema) => {
            let mut all = branch.into_iter().flat_map(Branch::listed);
            let info = all.find(|one| one.name == schema.name);
            comment = info.and_then(|info| info.comment.as_ref());
            all_if(matches!(schema.end, End::Tables(_)))
        }
        What::System(system) => vec![text::system(&system.schemas)],
        What::Extension(schema, extension) => {
            let holds = match extension.found {
                Some(_) => holds(schema, &extension.name),
                None => extension.holds,
            };
            vec![text::extension(&written_out(&extension.name), &holds)]
        }
        What::Relation(relation, _) => {
            comment = relation.comment.as_ref();
            // Both kinds of table have the same icon.
            all_if(relation.rows.is_some() || relation.kind == RelationKind::ForeignTable)
        }
        What::Column(relation, at) => {
            comment = relation.known_columns()[*at].comment.as_ref();
            name_and_end(row, name, is_whole)
        }
        What::Key(..) | What::Index(..) => name_and_end(row, name, is_whole),
        What::Partition(partition) => {
            vec![
                read_out(row, false, false),
                foreign::short(&partition.bound, COMMENT),
            ]
        }
        What::Function(schema, at) => {
            let function = function(schema, *at);
            comment = function.comment.as_ref();
            let returns = function.returns.as_deref().map(written_out);
            // While something is filtered, the word "function" stands where it says what it takes.
            let says_more = returns.is_some() || filtering || !is_whole;
            let all = says_more.then(|| {
                let takes = written_out(&function.arguments);
                text::signature(&name, &takes, returns.as_deref())
            });
            all.into_iter().collect()
        }
        What::Type(schema, at) => {
            comment = user_type(schema, *at).comment.as_ref();
            all_if(false)
        }
    };
    lines.extend(comment.map(|comment| foreign::short(comment, COMMENT)));
    lines
}

fn name_and_end(row: &Row, name: String, is_whole: bool) -> Vec<String> {
    match at_end(row, false) {
        _ if is_whole => Vec::new(),
        AtEnd::Soft(end) => vec![name, end.to_string()],
        _ => vec![name],
    }
}

/// What an extension brought into this schema: tables, views, functions and types.
fn holds(schema: &Schema, name: &str) -> [usize; 4] {
    let is_of = |extension: &Option<String>| extension.as_deref() == Some(name);
    let relations = || {
        let all = schema.relations.iter();
        all.filter(|one| is_of(&one.extension))
    };
    let views = relations().filter(|one| super::rows::is_view(one)).count();
    let functions = schema.functions.iter().flatten();
    let types = schema.types.iter().flatten();
    [
        relations().count() - views,
        views,
        functions.filter(|one| is_of(&one.extension)).count(),
        types.filter(|one| is_of(&one.extension)).count(),
    ]
}

// ------------------------------------------------------------ the name to copy

/// As it can stand in a statement, with its schema and quotes where the language needs them. `None` for our own words.
pub(super) fn to_copy(row: &Row, language: &dyn Language) -> Option<String> {
    let of = |schema: Option<&str>, name: &str| {
        let relation = RelationRef {
            number: None,
            schema: schema.map(Into::into),
            name: name.into(),
        };
        language.name(&relation)
    };
    Some(match &row.what {
        What::Source(source, _) => (*source.name).clone(),
        What::Schema(schema) => of(None, &schema.name),
        What::Extension(_, extension) => extension.name.clone(),
        What::Relation(relation, _) => language.name(&relation.relation),
        What::Partition(partition) => language.name(&partition.relation),
        What::Column(relation, at) => of(None, &relation.known_columns()[*at].name),
        What::Key(relation, at) => of(None, &relation.keys[*at].name),
        What::Index(relation, at) => {
            let schema = relation.relation.schema.as_deref();
            of(schema, &relation.indexes[*at].name)
        }
        What::Function(schema, at) => of(Some(&schema.name), &function(schema, *at).name),
        What::Type(schema, at) => of(Some(&schema.name), &user_type(schema, *at).name),
        What::Group(_)
        | What::System(_)
        | What::Folder(..)
        | What::Part(..)
        | What::Quiet(..)
        | What::Message(..)
        | What::Unusable(..) => return None,
    })
}

/// `public, 41 tables`
pub(super) fn was_read(schema: &Schema) -> String {
    says::read(&written_out(&schema.name), count_tables(schema))
}
