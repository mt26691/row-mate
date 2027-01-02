//! What stands below the error for a name that does not exist: where else there is one, or that we have looked again.
//!
//! The name is the one that stands at the place of the error in the statement. It is never taken from the message of the
//! server, which is in any language.

use super::foreign;
use crate::{
    schema::system,
    strings::{errors as text, form::Words},
};
use std::slice::from_ref;
use tandem_core::{DatabaseError, RelationRef, Run, RunEnd, RunError, RunState, Source, Timestamp};
use tandem_runtime::{CatalogView, Known, Missing, Reading, Runtime, Sought};

/// What the schema says about it by now.
pub(super) enum Looked {
    /// It is still being read.
    NotYet,
    /// Nothing, because it is another error, or because we do not know enough.
    Nothing,
    Said(Words),
}

pub(super) fn look(run: &Run, source: &Source, runtime: &Runtime) -> Looked {
    let Some((sought, error)) = not_found(run) else {
        return Looked::Nothing;
    };
    let view = runtime.catalogs().view(source);
    if is_being_read(&view) {
        return Looked::NotYet;
    }
    let (Some(at), Some(statement)) = (error.position, run.statement) else {
        // The code of a type is also that of a setting or a role, and those stand in no function or view.
        return match sought {
            Sought::Relation | Sought::Function => Looked::Said(text::no_place(is_new(&view, run))),
            Sought::Type => Looked::Nothing,
        };
    };
    let statement = run.text.slice(statement).to_string();
    let missing = runtime.catalogs().missing(source, sought, &statement, at);
    let words = missing.and_then(|missing| {
        let write = |schema: &str, name: &str| {
            let name = RelationRef {
                number: None,
                schema: Some(schema.into()),
                name: name.into(),
            };
            runtime.language(&source.config).name(&name)
        };
        said(sought, run, &view, missing, write)
    });
    words.map_or(Looked::Nothing, Looked::Said)
}

/// Whether the schema can have something to say about this run.
pub(super) fn is_about_a_name(run: &Run) -> bool {
    not_found(run).is_some()
}

fn not_found(run: &Run) -> Option<(Sought, &DatabaseError)> {
    let RunState::Finished(RunEnd::Failed(RunError::Database(error))) = &run.state else {
        return None;
    };
    // Not for a column, because nobody looks for one in other tables.
    let sought = match &*error.code {
        "42P01" => Sought::Relation,
        "42883" => Sought::Function,
        "42704" => Sought::Type,
        _ => return None,
    };
    Some((sought, error))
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
    sought: Sought,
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
        mut is_in,
    } = missing;
    let looked_in = schema.as_ref().map_or(&*list.content.path, from_ref);
    // It is where the server looked. A function may take other types, and then the server says so, or somebody has just
    // made it.
    let is_searched = |one: &String| looked_in.contains(one) || is_always_searched(one, &schema);
    if is_in.iter().any(is_searched) {
        return None;
    }
    // A table that somebody here has made is meant before one of the same name that every database has.
    is_in.sort_by_key(|one| system::is_shown(one));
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
    // Mostly nobody has read the functions of the server itself, and one of them may have this name.
    if sought == Sought::Function && schema.is_none() {
        return None;
    }
    not_in.retain(|one| {
        let known: Option<&Known<_>> = view.contents.get(one).and_then(|one| one.known.as_ref());
        known.is_some_and(|known| is_since(known.at, run))
    });
    (!not_in.is_empty()).then(|| text::still_missing(&shown, &names(&not_in)))
}

/// Without a schema in front, the server finds its own names before those of its path.
fn is_always_searched(schema: &str, written: &Option<String>) -> bool {
    written.is_none() && schema == system::CATALOG
}

fn names(names: &[String]) -> Vec<String> {
    names.iter().map(|name| foreign::name(name)).collect()
}
