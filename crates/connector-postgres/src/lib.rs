//! Talks to PostgreSQL and reports facts about statements.

mod catalog;
mod connect;
mod connector;
mod facts;
pub mod language;
#[cfg(test)]
mod proof;
mod read;
mod session;
pub mod sources;
mod tree;

pub use connector::PostgresConnector;
