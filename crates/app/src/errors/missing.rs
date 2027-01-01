//! What stands below the error for a name that does not exist: where else there is one, or that we have looked again.
//!
//! The name is the one that stands at the place of the error in the statement. It is never taken from the message of the
//! server, which is in any language.

use super::foreign;
use crate::{
    schema::says::written,
    strings::{errors as text, form::Words},
};
use std::slice::from_ref;
use tandem_core::{DatabaseError, RelationRef, Run, RunEnd, RunError, RunState, Source, Timestamp};
use tandem_runtime::{CatalogView, Known, Missing, Reading, Runtime};

/// What the schema says about it by now.
pub(super) enum Looked {
    /// It is still being read.
    NotYet,
    /// Nothing, because it is another error, or because we do not know enough.
    Nothing,
    Said(Words),
}

/// A name that the server did not find, and what kind of thing it looked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Relation,
    Function,
    Type,
}

pub(super) fn look(run: &Run, source: &Source, runtime: &Runtime) -> Looked {
    let Some((kind, error)) = not_found(run) else {
        return Looked::Nothing;
    };
    let view = runtime.catalogs().view(source);
    if is_being_read(&view) {
        return Looked::NotYet;
    }
    let (Some(at), Some(statement)) = (error.position, run.statement) else {
        // The code of a type is also that of a setting or a role, and those stand in no function or view.
        return match kind {
            Kind::Relation | Kind::Function => Looked::Said(text::no_place(is_new(&view, run))),
            Kind::Type => Looked::Nothing,
        };
    };
    let statement = run.text.slice(statement).to_string();
    let missing = runtime.catalogs().missing(source, &statement, at);
    let words = missing.and_then(|missing| {
        let write = |schema: &str, name: &str| {
            let name = RelationRef {
                number: None,
                schema: Some(schema.into()),
                name: name.into(),
            };
            written(&name, &*runtime.language(&source.config))
        };
        said(kind, run, &view, missing, write)
    });
    words.map_or(Looked::Nothing, Looked::Said)
}

/// Whether the schema can have something to say about this run.
pub(super) fn is_about_a_name(run: &Run) -> bool {
    not_found(run).is_some()
}

fn not_found(run: &Run) -> Option<(Kind, &DatabaseError)> {
    let RunState::Finished(RunEnd::Failed(RunError::Database(error))) = &run.state else {
        return None;
    };
    // Not for a column, because nobody looks for one in other tables.
    let kind = match &*error.code {
        "42P01" => Kind::Relation,
        "42883" => Kind::Function,
        "42704" => Kind::Type,
        _ => return None,
    };
    Some((kind, error))
}

/// What was read before the run says nothing about now, and it may be that reading it again failed.
fn is_since(at: Timestamp, run: &Run) -> bool {
    at >= run.started_at.unwrap_or(run.created_at)
}

/// Whether the list of schemas was read after the run began.
fn is_new(view: &CatalogView, run: &Run) -> bool {
    let list = view.schemas.known.as_ref();
    list.is_some_and(|list| is_since(list.at, run))
}

fn is_being_read(view: &CatalogView) -> bool {
    matches!(view.schemas.reading, Reading::UnderWay { .. })
        || view
            .contents
            .values()
            .any(|one| matches!(one.reading, Reading::UnderWay { .. }))
}

fn said(
    kind: Kind,
    run: &Run,
    view: &CatalogView,
    missing: Missing,
    write: impl Fn(&str, &str) -> String,
) -> Option<Words> {
    let list = view.schemas.known.as_ref()?;
    let Missing {
        schema,
        name,
        mut not_in,
        is_in,
    } = missing;
    let looked_in = schema.as_ref().map_or(&*list.content.path, from_ref);
    // It is where the server looked. A function may take other types, and then the server says so, or somebody has just
    // made it.
    if is_in.iter().any(|one| looked_in.contains(one)) {
        return None;
    }
    let shown = foreign::name(&name);
    if let [first, ..] = &*is_in {
        let write = write(first, &name);
        let as_it_is = foreign::whole(&write) == write && !write.contains(['\n', '\t']);
        return Some(text::in_another_schema(
            &shown,
            &names(&is_in),
            as_it_is.then_some(&*write),
            is_new(view, run),
        ));
    }
    if let Some(schema) = &schema
        && is_new(view, run)
        && !list.content.schemas.iter().any(|one| one.name == *schema)
    {
        return Some(text::no_such_schema(&foreign::name(schema)));
    }
    // The functions of the server itself are not read, and one of them may have this name.
    if kind == Kind::Function && schema.is_none() {
        return None;
    }
    not_in.retain(|one| {
        let known: Option<&Known<_>> = view.contents.get(one).and_then(|one| one.known.as_ref());
        known.is_some_and(|known| is_since(known.at, run))
    });
    (!not_in.is_empty()).then(|| text::still_missing(&shown, &names(&not_in)))
}

fn names(names: &[String]) -> Vec<String> {
    names.iter().map(|name| foreign::name(name)).collect()
}
