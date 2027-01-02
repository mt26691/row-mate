//! The workspace and everything that can happen to it: commands, events and state, without I/O.
//!
//! Three rules hold for every type here:
//!
//! - **Positions are bytes** of UTF-8, as in the editor. Whoever talks to something that counts characters or UTF-16
//!   converts at that border.
//! - **Time and ids arrive in the [`Envelope`].** Nothing here reads a clock or rolls dice.
//! - **`Debug` is safe to log.** Statements, values, hosts and what a server said print as `[hidden]`.

mod characters;
mod cloud;
mod command;
mod edits;
mod error;
mod facts;
mod group;
mod hidden;
mod ids;
mod layout;
mod naming;
mod run;
mod senders;
mod source;
mod stored;
mod tab;
mod time;
mod workspace;

pub use characters::is_hidden;
pub use cloud::{
    Admission, Authority, CloudRefusal, CloudService, FoundCertificate, FoundInstance,
    FoundInstances, GoogleCertificate, InstanceKind, InstanceLink, InstanceName, InstanceState,
    NotPostgres, Presence, Searched, SilentRegions, Way, WhyProxy,
};
pub use command::{
    Actor, Applied, Command, Effect, Envelope, Event, Progress, Rejection, Reply, SourceChange,
};
pub use error::{ConnectCause, ConnectError, DatabaseCause, DatabaseError, Refusal, RunError};
pub use facts::{
    Answer, CodeRef, ColumnRef, MaskedUse, Origin, Origins, Output, Outputs, ParameterUse,
    RelationRef, SideEffect, StatementClass, StatementFacts, TransactionStep, UnknownPart, UsedFor,
};
pub use group::{BadGroupName, GroupName};
pub use hidden::{Hidden, Secret};
pub use ids::{ClientId, CommandId, RunId, SourceId, TabId, WorkspaceId};
pub use layout::{Fills, Layout, Panel, Side, WindowPlace, Within};
pub use ropey::Rope;
pub use run::{CancelReason, Extent, Run, RunEnd, RunLimits, RunState, RunTarget, Tally};
pub use source::{
    Environment, KeepPassword, PasswordAnswer, PasswordChange, PasswordNeed, PasswordQuestion,
    PasswordState, PostgresConfig, Removal, SessionState, Source, SourceConfig, SourceStore,
    StoreError, StoredSources, TlsMode, Unreadable, UnreadableSource,
};
pub use stored::{SetAside, StorageState, Stored, StoredWorkspace, WorkspaceStore};
pub use tab::{ClosedTab, NoRun, Revision, Tab, TabText, TextEdit, TextRange};
pub use time::Timestamp;
pub use workspace::Workspace;
