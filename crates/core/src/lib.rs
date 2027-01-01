//! The workspace and everything that can happen to it: commands, events and state, without I/O.
//!
//! Three rules hold for every type here:
//!
//! - **Positions are bytes** of UTF-8, as in the editor. Whoever talks to something that counts characters or UTF-16
//!   converts at that border.
//! - **Time and ids arrive in the [`Envelope`].** Nothing here reads a clock or rolls dice.
//! - **`Debug` is safe to log.** Statements, values, hosts and what a server said print as `[hidden]`.

mod command;
mod edits;
mod error;
mod facts;
mod hidden;
mod ids;
mod run;
mod senders;
mod source;
mod tab;
mod time;
mod workspace;

pub use command::{
    Actor, Applied, Command, Effect, Envelope, Event, Progress, Rejection, Reply, SourceChange,
};
pub use error::{ConnectCause, ConnectError, DatabaseCause, DatabaseError, Refusal, RunError};
pub use facts::{
    Answer, CodeRef, ColumnRef, MaskedUse, Origin, Origins, Output, Outputs, ParameterUse,
    RelationRef, SideEffect, StatementClass, StatementFacts, TransactionStep, UnknownPart, UsedFor,
};
pub use hidden::{Hidden, Secret};
pub use ids::{ClientId, CommandId, RunId, SourceId, TabId};
pub use ropey::Rope;
pub use run::{CancelReason, Extent, Run, RunEnd, RunLimits, RunState, RunTarget, Tally};
pub use source::{
    Environment, PasswordState, PostgresConfig, Source, SourceConfig, SourceStore, StoreError,
    TlsMode,
};
pub use tab::{Revision, Tab, TabText, TextEdit, TextRange};
pub use time::Timestamp;
pub use workspace::Workspace;
