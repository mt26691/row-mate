//! Talks to PostgreSQL and reports facts about statements.

mod connect;
mod connector;
mod session;
pub mod sources;

pub use connector::PostgresConnector;
