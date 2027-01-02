//! Stand-ins for the tests of every other crate, and real servers that a test can have for itself.
//!
//! | For a test of | Use |
//! | --- | --- |
//! | a screen or a run | [`FakeConnector`] and [`script`], [`Gate`] to hold things back |
//! | the tree or a search | [`FakeConnector::set_catalog`] with [`table`] and [`schema_list`] |
//! | what Google says | [`FakeCloud`] with [`alloy_db`] and [`cloud_sql`] |
//! | what calls `gcloud` | [`FakeGoogle`], a program that plays it and writes down each call |
//! | the workspace, and what agents see of it | [`Headless`], [`FixedVerdict`] for another gate than the real one |
//! | a connector | [`contract`], [`Collector`] for the rows |
//! | SQL on real servers | [`on_each_version`], [`Database`] |
//! | a connection that fails | [`DifficultServer`] |
//! | a time that we promise | [`Watch`], because the machine has other work too |
//!
//! Everything here panics with a sentence when it cannot do what a test asked for. It never lets a test pass instead.

mod collector;
pub mod contract;
mod database;
mod difficult_server;
mod fake_catalog;
mod fake_cloud;
mod fake_connector;
mod fake_language;
mod gate;
mod google;
mod headless;
mod script;
mod servers;
mod verdict;
mod watch;

pub use collector::{AtLimit, Collector};
pub use database::{Database, on_each_version, versions};
pub use difficult_server::{DifficultServer, NoFreeSlot};
pub use fake_catalog::{listed, schema_list, table};
pub use fake_cloud::{CloudCall, CloudQuestion, FakeCloud, alloy_db, cloud_sql, found, project};
pub use fake_connector::FakeConnector;
pub use fake_language::FakeLanguage;
pub use gate::Gate;
pub use google::{FakeGoogle, GoogleCall, GoogleCase, GoogleInput};
pub use headless::Headless;
pub use script::{Script, column, connect_error, database_error, records, script};
pub use servers::Login;
pub use verdict::FixedVerdict;
pub use watch::Watch;

// For crates that must not depend on them themselves, such as `app`.
pub use arrow;
pub use tandem_connector_api as connector_api;
pub use tandem_core as core;
pub use tandem_policy as policy;
