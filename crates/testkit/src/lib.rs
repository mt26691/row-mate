//! Stand-ins for the tests of every other crate: a fake connector, a fake gcloud, a workspace without a window.

mod fake_connector;
mod headless;

pub use fake_connector::{FakeConnector, FakeLanguage, FakeSession};
pub use headless::Headless;
