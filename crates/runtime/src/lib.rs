//! Carries out the effects of the workspace, keeps results, and holds the door that agents go through.
//!
//! **For `app`:** [`Runtime`] is the handle on the interface thread. No call on it waits. What takes time comes back
//! in one of two ways:
//!
//! ```no_run
//! # use tandem_core::*;
//! # use tandem_runtime::*;
//! # fn show(_: Event) {}
//! # fn press(workspace: &mut Workspace, runtime: &mut Runtime, ids: &Ids, command: Command) -> Result<(), Rejection> {
//! // A command changes the workspace, and the runtime carries out what it asks for.
//! let applied = workspace.apply(ids.envelope(Actor::Human, command))?;
//! runtime.carry_out(applied.effects);
//! applied.events.into_iter().for_each(show);
//! # Ok(())
//! # }
//! # async fn listen(mut answers: Answers, workspace: &mut Workspace, runtime: &mut Runtime) {
//! // What comes of it is a command too.
//! while let Some(envelope) = answers.next().await {
//!     if let Ok(applied) = workspace.apply(envelope) {
//!         runtime.carry_out(applied.effects);
//!         applied.events.into_iter().for_each(show);
//!     }
//! }
//! # }
//! ```
//!
//! What the sources contain is in [`Catalogs`], which agents use as well.
//!
//! Everything that changes no state, such as testing a connection, is a [`Pending`] of its own: await it, or drop it to
//! give it up. Both work in any executor.

mod answers;
mod catalog;
mod connectors;
mod disk;
mod effects;
mod guard;
mod ids;
mod news;
mod passwords;
mod pending;
mod results;
mod run;
mod runtime;
mod saving;
mod sessions;
mod statement;
mod workers;

pub use answers::Answers;
pub use catalog::{Catalogs, Found, FoundIn, Hit, Missing, Sought, Thing, Unread, WhyNot};
pub use ids::Ids;
pub use pending::Pending;
pub use results::{Cell, HumanResults, MEMORY_CAP, ResultRows};
pub use run::CANCEL_PATIENCE;
pub use runtime::{Closer, DataStore, Parts, Runtime};
pub use workers::Workers;

// `app` may not know `connector-api`, so it takes from here what passes through.
pub use tandem_connector_api::{
    AddressError, Cached, Capabilities, CatalogScope, CatalogView, Column, ColumnDefault,
    ColumnKind, ColumnMeta, FoundSource, FoundSources, Function, IgnoredFile, IgnoredWhy, Index,
    Key, KeyKind, KeyPart, Known, Language, LineState, Listed, NoAccess, Partition, Partitions,
    Reading, Relation, RelationKind, Schema, SchemaInfo, SchemaList, SourceDraft, SourceReport,
    StatementSpan, StatementWish, Syntax, TlsReport, TypeKind, UserType, statement_at,
};
