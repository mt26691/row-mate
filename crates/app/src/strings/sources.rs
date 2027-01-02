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

// What is up with a source, in its row.

/// Behind its name, for a screen reader.
pub const WAITS: &str = "waits for its password";
/// At the end of its row too.
pub const REMOVING: &str = "removing";

pub fn waits_for_password(name: &str) -> String {
    format!("Tandem waits for the password of {name}")
}

// Its menu.

pub fn menu_of(name: &str) -> String {
    format!("Menu of {name}")
}
pub const NEW_TAB: &str = "New tab here";
pub const EDIT: &str = "Edit…";
pub const COPY: &str = "Copy…";
pub const REMOVE: &str = "Remove…";
/// Where it is not clear which source is meant, such as below an error.
pub const OPEN_SETTINGS: &str = "Open the source settings";

/// How many connections nothing runs on.
pub fn close_sessions(idle: usize) -> String {
    match idle {
        0 => "Close idle sessions".to_owned(),
        1 => "Close 1 idle session".to_owned(),
        idle => format!("Close {idle} idle sessions"),
    }
}

// A password that the keychain did not let go of.

pub const COPY_ACCOUNT: &str = "Copy the account";

/// The name of the program in which a person sees it.
pub(super) const KEYCHAIN_APP: &str = if cfg!(target_os = "macos") {
    "Keychain Access"
} else {
    "Passwords and Keys"
};

/// `account` is the part of the entry that tells it from the others, so it is there as a whole.
pub fn delete_by_hand(account: &str) -> String {
    format!("Delete it in {KEYCHAIN_APP}: entry “Tandem”, account {account}.")
}
