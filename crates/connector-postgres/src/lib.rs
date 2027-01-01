//! Talks to PostgreSQL and reports facts about statements.

mod catalog;
mod connect;
mod connector;
pub mod language;
mod read;
mod session;
pub mod sources;

pub use connector::PostgresConnector;
