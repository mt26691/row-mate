//! What the rest of the app may expect from a connector, whichever server is behind it.
//!
//! **For connectors:** take everything from here, also the types that live in `core`. Connectors do not depend on
//! `core` themselves; what they need of it is re-exported below.
//!
//! [`Connector`] knows one kind of server and opens [`Session`]s on it. [`Language`] reads query text and needs no
//! server. Connectors report; whether something may run is decided in `policy`.

mod connector;
mod language;
mod rows;

pub use connector::{
    AddressError, Capabilities, Connector, FoundSource, FoundSources, IgnoredFile, IgnoredWhy,
    RunSummary, Session, SourceDraft, SourceReport, Statement, TlsReport,
};
pub use language::{Language, LineState, QuickLook, StatementSpan, Syntax, statement_at};
pub use rows::{ColumnKind, ColumnMeta, Flow, RowBatch, RowSink};

pub use tandem_core::{
    Answer, CodeRef, ColumnRef, ConnectCause, ConnectError, DatabaseCause, DatabaseError, Extent,
    Hidden, MaskedUse, Origin, Origins, Output, Outputs, ParameterUse, PostgresConfig, Refusal,
    RelationRef, RunError, RunLimits, Secret, SideEffect, SourceConfig, StatementClass,
    StatementFacts, TextRange, TlsMode, TransactionStep, UnknownPart, UsedFor,
};
