//! The list of sources.

use tandem_core::Environment;

pub const SOURCES: &str = "Sources";
pub const ADD: &str = "Add source";
pub const NONE_YET: &str = "Sources you add appear here.";

/// Beside a source of production, where there is little room.
pub const PROD: &str = "PROD";

pub const fn environment(environment: Environment) -> &'static str {
    match environment {
        Environment::Local => "Local",
        Environment::Development => "Development",
        Environment::Staging => "Staging",
        Environment::Production => "Production",
    }
}

/// As the label beside the name of a source.
pub const fn environment_label(environment: Environment) -> &'static str {
    match environment {
        Environment::Local => "LOCAL",
        Environment::Development => "DEVELOPMENT",
        Environment::Staging => "STAGING",
        Environment::Production => "PRODUCTION",
    }
}

/// What a screen reader says for a source of production.
pub fn production(name: &str) -> String {
    format!("{name}, {}", environment(Environment::Production))
}
