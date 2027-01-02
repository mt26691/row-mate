//! Names in what was read of a database. An agent makes Tandem read nothing, so the answer also says where it did not look.

use tandem_connector_api::{Column, Function, Relation, RelationKind, Schema, TypeKind, UserType};
use tandem_core::{NameRule, Reason, SourceId};
use tandem_policy::{AgentValue, text_for_agent};
use tokio::time::Instant;

use super::super::answer::{Content, Done, Draft};
use super::super::ground::Ground;
use super::{hidden, name};
use crate::Catalogs;
use crate::catalog::{Found, FoundColumn, FoundForAgent, FoundIn, Hit, Thing, Unread, WhyNot};

/// Something that has the name, or a part of it.
#[derive(Clone, Copy)]
enum What<'a> {
    Relation(&'a Relation),
    Column(&'a Relation, &'a Column),
    Function(&'a Schema, &'a Function),
    Type(&'a Schema, &'a UserType),
}

struct One<'a> {
    what: What<'a>,
    /// From the server itself or from an extension.
    is_foreign: bool,
    /// The name of its schema is masked, and that of its table.
    is_in_masked: (bool, bool),
}

pub(super) fn search(
    catalogs: &Catalogs,
    ground: &Ground,
    source: SourceId,
    text: &str,
    until: Instant,
) -> Result<Done, Reason> {
    let source = ground.snapshot.source(source);
    let source = source.ok_or(Reason::NoSuchThing)?;
    let names = source.masks().names();
    let FoundForAgent {
        found,
        columns,
        words_left_out,
    } = catalogs.search_for_agent(source, text, until)?;
    let all = in_order(&found, columns, text, names, until);
    let mut closed: Vec<_> = found.not_read.iter().collect();
    closed.sort_by_cached_key(|unread| is_masked(&unread.schema, names));
    if Instant::now() >= until {
        return Err(Reason::TookTooLong);
    }
    let mut draft = Draft::new();
    draft.put("source", source.id());
    draft.put("nothing_read", found.not_listed.as_ref().map(why));
    let not_read = |unread: &&Unread| {
        Content::object([
            ("schema", name(&unread.schema, names)),
            ("why", why(&unread.why)),
        ])
    };
    let show = |one: &One<'_>| one.what.show(names);
    draft.list("found", &all, show, "Search for more of the name.");
    let fewer = "Only the first ten count. Search for fewer words.";
    draft.leaves_out("words of the text", words_left_out, fewer);
    let others = "The human sees all of them in the sidebar.";
    draft.list("schemas_not_searched", &closed, not_read, others);
    draft.finish()
}

/// What somebody here has made, before what the server and its extensions bring. Somebody who knows the whole name wants that
/// one first. In each group it is the order of the tree. That one goes by the names, so whatever has a masked one is behind
/// the others, and its place does not say how it begins.
fn in_order<'a>(
    found: &'a Found,
    columns: Vec<FoundColumn>,
    text: &str,
    names: &NameRule,
    until: Instant,
) -> Vec<One<'a>> {
    let mut all = Vec::new();
    let mut columns = columns.into_iter().peekable();
    for (place, one) in found.schemas.iter().enumerate() {
        let in_schema = is_masked(&one.schema.name, names);
        let found = |is_foreign, what| One {
            what,
            is_foreign,
            is_in_masked: (in_schema, false),
        };
        let own = one.own.iter().map(|hit| (hit, one.is_system));
        let extensions = one.extensions.iter().flat_map(|(_, hits)| hits);
        let hits = own.chain(extensions.map(|hit| (hit, true)));
        all.extend(
            hits.filter_map(|(hit, is_foreign)| Some(found(is_foreign, What::of(one, hit)?))),
        );
        // Those of one table stand together.
        let mut table = (usize::MAX, false);
        while let Some(at) = columns.next_if(|column| column.schema == place) {
            let relation = &one.schema.relations[at.relation];
            if table.0 != at.relation {
                table = (at.relation, is_masked(&relation.relation.name, names));
            }
            all.push(One {
                is_in_masked: (in_schema, table.1),
                ..found(
                    one.is_system,
                    What::Column(relation, &relation.known_columns()[at.column]),
                )
            });
        }
    }
    let last = last_word(text);
    all.sort_by_cached_key(|one| {
        let name = one.what.name();
        let shown = (Instant::now() < until).then(|| text_for_agent(name, names));
        let shown = shown.as_ref().map(AgentValue::as_str);
        let is_all = shown.is_some_and(|shown| shown.to_lowercase() == last);
        let is_masked = (one.is_in_masked, shown != Some(name));
        (one.is_foreign, !is_all, one.what.rank(), is_masked)
    });
    all
}

fn is_masked(name: &str, names: &NameRule) -> bool {
    text_for_agent(name, names).as_str() != name
}

/// The name that somebody has written in full, without its schema, its quotes and its capitals.
fn last_word(text: &str) -> String {
    let text = text.trim().replace('"', "");
    text.rsplit('.').next().unwrap_or(&text).to_lowercase()
}

fn why(why: &WhyNot) -> Content {
    Content::from(match why {
        WhyNot::NeverAsked => {
            "Tandem has not read it yet. It does that when the human opens it in the sidebar."
        }
        WhyNot::UnderWay => "Tandem is reading it. Ask again in a moment.",
        // What the server said can hold more than an agent may see.
        WhyNot::Failed(_) => "Tandem could not read it. The sidebar tells the human why.",
        WhyNot::NoAccess => "The role of this source may not look into it.",
    })
}

impl<'a> What<'a> {
    fn of(found: &'a FoundIn, hit: &Hit) -> Option<Self> {
        let schema = &*found.schema;
        Some(match hit.thing {
            Thing::Relation(at) => Self::Relation(schema.relations.get(at)?),
            Thing::Function(at) => Self::Function(schema, schema.functions.as_ref().ok()?.get(at)?),
            Thing::Type(at) => Self::Type(schema, schema.types.as_ref().ok()?.get(at)?),
        })
    }

    fn name(&self) -> &'a str {
        match self {
            Self::Relation(relation) => &relation.relation.name,
            Self::Column(_, column) => &column.name,
            Self::Function(_, function) => &function.name,
            Self::Type(_, one) => &one.name,
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Self::Relation(_) => 0,
            Self::Column(..) => 1,
            Self::Function(..) => 2,
            Self::Type(..) => 3,
        }
    }

    fn show(&self, names: &NameRule) -> Content {
        let text = |text: &str| name(text, names);
        let schema_of = |one: &Relation| one.relation.schema.as_deref().map(text).into();
        match self {
            Self::Relation(one) => Content::object([
                ("kind", relation_kind(one.kind).into()),
                ("schema", schema_of(one)),
                ("name", text(&one.relation.name)),
                ("comment", hidden(one.comment.as_ref(), names)),
            ]),
            Self::Column(relation, column) => Content::object([
                ("kind", "column".into()),
                ("schema", schema_of(relation)),
                ("of", text(&relation.relation.name)),
                ("name", text(&column.name)),
                ("type", text(&column.type_name)),
                ("comment", hidden(column.comment.as_ref(), names)),
            ]),
            Self::Function(schema, one) => Content::object([
                ("kind", "function".into()),
                ("schema", text(&schema.name)),
                ("name", text(&one.name)),
                ("arguments", text(&one.arguments)),
                ("returns", one.returns.as_deref().map(text).into()),
                ("comment", hidden(one.comment.as_ref(), names)),
            ]),
            Self::Type(schema, one) => Content::object([
                ("kind", type_kind(one.kind).into()),
                ("schema", text(&schema.name)),
                ("name", text(&one.name)),
                ("comment", hidden(one.comment.as_ref(), names)),
            ]),
        }
    }
}

fn relation_kind(kind: RelationKind) -> &'static str {
    match kind {
        RelationKind::Table => "table",
        RelationKind::View => "view",
        RelationKind::MaterializedView => "materialized_view",
        RelationKind::ForeignTable => "foreign_table",
    }
}

fn type_kind(kind: TypeKind) -> &'static str {
    match kind {
        TypeKind::Enum => "enum",
        TypeKind::Composite => "composite_type",
        TypeKind::Domain => "domain",
        TypeKind::Range => "range",
        TypeKind::Multirange => "multirange",
        TypeKind::Base => "base_type",
    }
}
