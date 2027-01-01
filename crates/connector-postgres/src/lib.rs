//! Talks to PostgreSQL and reports facts about statements.

mod connect;
mod connector;
pub mod language;
#[cfg(test)]
mod proof;
mod read;
mod session;
pub mod sources;
mod tree;

pub use connector::PostgresConnector;
