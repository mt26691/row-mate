//! What the rest of the app may expect from a connector, whichever server is behind it.
//!
//! **For connectors:** take everything from here, also the types that live in `core`. Connectors do not depend on
//! `core` themselves; what they need of it is re-exported below.
//!
//! [`Connector`] knows one kind of server and opens [`Session`]s on it. [`Language`] reads query text and needs no
//! server. What a source contains is in a [`CatalogView`]. Connectors report; whether something may run is decided in `policy`.
//!
//! [`Cloud`] is no connector: it finds servers, and what it finds becomes sources for one.

mod catalog;
mod cloud;
mod connector;
mod language;
mod rows;

pub use catalog::{
    Cached, CatalogPart, CatalogScope, CatalogSink, CatalogView, Column, ColumnDefault, Day, Days,
    Function, Index, Key, KeyKind, KeyPart, Known, Listed, NoAccess, Partition, PartitionColumn,
    Partitions, Reading, Relation, RelationKind, Schema, SchemaInfo, SchemaList, TypeKind,
    UserType,
};
pub use cloud::{Cloud, CloudAccount, CloudPlace, CloudProgram, CloudProject, ProgramFound};
pub use connector::{
    AddressError, BigQueryReport, Capabilities, Connector, DatabaseReport, Findings, FoundSource,
    FoundSources, IgnoredFile, IgnoredWhy, RunSummary, Session, SourceDraft, SourceReport,
    Statement, TlsReport,
};
pub use language::{
    Language, LineState, QuickLook, StatementSpan, StatementWish, Syntax, statement_at,
};
pub use rows::{ColumnKind, ColumnMeta, Flow, RowBatch, RowSink};

pub use tandem_core::{
    Admission, Answer, Authority, CloudRefusal, CloudService, CodeRef, ColumnRef, ColumnRule,
    ConnectCause, ConnectError, CopiedBy, DatabaseCause, DatabaseError, Extent, FoundCertificate,
    FoundInstance, FoundInstances, GoogleCertificate, Hidden, InstanceKind, InstanceLink,
    InstanceName, InstanceState, MaskList, MaskReason, MaskRule, MaskedColumn, MaskedUse, Masks,
    NameRule, NotPostgres, Origin, Origins, Output, Outputs, ParameterUse, PostgresConfig,
    Presence, Refusal, RelationRef, RunError, RunLimits, Searched, Secret, SideEffect,
    SilentRegions, SourceConfig, StatementClass, StatementFacts, TextRange, Timestamp, TlsMode,
    TransactionStep, UnknownPart, UsedFor, Way, WhyProxy,
};
