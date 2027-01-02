//! Names in what was read of a database. An agent makes Tandem read nothing, so the answer also says where it did not look.

use tandem_connector_api::{Column, Function, Relation, RelationKind, Schema, TypeKind, UserType};
use tandem_core::{NameRule, Reason, SourceId};

use super::super::answer::{Content, Done, Draft};
use super::super::ground::Ground;
use super::{hidden, name};
use crate::Catalogs;
use crate::catalog::{FoundIn, Hit, Thing, Unread, WhyNot};

/// Something that has the name, or a part of it.
#[derive(Clone, Copy)]
enum What<'a> {
    Relation(&'a Relation),
    Column(&'a Relation, &'a Column),
    Function(&'a Schema, &'a Function),
    Type(&'a Schema, &'a UserType),
}

pub(super) fn search(
    catalogs: &Catalogs,
    ground: &Ground,
    source: SourceId,
    text: &str,
) -> Result<Done, Reason> {
    let source = ground.snapshot.source(source);
    let source = source.ok_or(Reason::NoSuchThing)?;
    let names = source.masks().names();
    let (found, columns) = catalogs.search_for_agent(source, text);
    let mut all = Vec::new();
    for (place, one) in found.schemas.iter().enumerate() {
        let own = one.own.iter().map(|hit| (hit, one.is_system));
        let extensions = one.extensions.iter().flat_map(|(_, hits)| hits);
        let hits = own.chain(extensions.map(|hit| (hit, true)));
        all.extend(hits.filter_map(|(hit, is_foreign)| Some((is_foreign, What::of(one, hit)?))));
        let columns = columns.iter().filter(|column| column.schema == place);
        all.extend(columns.filter_map(|column| {
            let relation = one.schema.relations.get(column.relation)?;
            let column = relation.columns.get(column.column)?;
            Some((one.is_system, What::Column(relation, column)))
        }));
    }
    // What somebody here has made, before what the server and its extensions bring. Somebody who knows the whole name wants
    // that one first. In each group it is the order of the tree.
    all.sort_by_key(|(is_foreign, what)| (*is_foreign, !is_all_of(what.name(), text), what.rank()));
    let mut draft = Draft::new();
    draft.put("source", source.id());
    draft.put("nothing_read", found.not_listed.as_ref().map(why));
    let not_read = |unread: &Unread| {
        Content::object([
            ("schema", name(&unread.schema, names)),
            ("why", why(&unread.why)),
        ])
    };
    let show = |(_, what): &(bool, What<'_>)| what.show(names);
    draft.list("found", &all, show, "Search for more of the name.");
    let others = "The human sees all of them in the sidebar.";
    draft.list("schemas_not_searched", &found.not_read, not_read, others);
    draft.finish()
}

/// Without its schema, its quotes and its capitals.
fn is_all_of(name: &str, text: &str) -> bool {
    let text = text.trim().replace('"', "");
    let last = text.rsplit('.').next().unwrap_or(&text);
    name.to_lowercase() == last.to_lowercase()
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
