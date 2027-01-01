//! The question for a password, and what a tab says while it waits for one.
//!
//! Two rules: the words never say what was typed, and they never say that somebody typed what they did not.

use super::form::Words;

/// The title of the question.
pub fn title(source: &str) -> String {
    format!("Password for {source}")
}

pub const KEEP: &str = "Keep it";
pub const IN_KEYCHAIN: &str = "In the keychain";
pub const THIS_SESSION: &str = "Until you quit";

pub const CONNECT_AND_RUN: &str = "Connect and run";
pub const CONNECT_AND_READ: &str = "Connect and read the schema";
pub const CONNECTING: &str = "Connecting…";
pub const DO_NOT_CONNECT: &str = "Do not connect";
pub const ASK_KEYCHAIN: &str = "Ask the keychain again";

/// Before the role, which stands out, and behind it.
pub const ASKED: (&str, &str) = ("PostgreSQL asks for the password of ", ". Tandem has none.");

/// Stands out, and then what to do.
pub fn not_handed_over() -> Words {
    (
        format!("{} did not let Tandem use the keychain,", system()),
        "where this password is. Type it here, or ask the keychain again.".into(),
    )
}

/// What was asked of the keychain.
pub fn asking_keychain() -> String {
    format!(
        "{} may ask you now whether Tandem may use the password.",
        system()
    )
}

/// Whose password it was that the server did not take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Typed,
    /// Nobody has typed it now: Tandem had kept it.
    Kept,
    /// The source has none, so it was in the file.
    InFile,
}

pub fn refused(which: Refused, role: &str) -> Words {
    match which {
        Refused::Typed => (
            format!("PostgreSQL refused this password for {role}."),
            "Type it again. If the role is wrong, add the source again: this version cannot change one."
                .into(),
        ),
        Refused::Kept => (
            format!("PostgreSQL refused the password that Tandem has for {role}."),
            "It may have been changed. Type the new one.".into(),
        ),
        Refused::InFile => (
            format!("PostgreSQL refused the password in ~/.pgpass for {role}."),
            "It may have been changed. Type the new one.".into(),
        ),
    }
}

pub const NOTHING_TYPED: &str = "Type the password first.";

// What the tab says behind the question, and the other tabs that wait for the same one.

pub fn waiting(source: &str) -> String {
    format!("Waiting for the password of {source}")
}

pub const NOTHING_SENT: &str = "Nothing was sent yet.";

/// `tab` is the one with the question, and `None` if it stands over this one.
pub fn asked_in(tab: &str) -> String {
    format!("The question is in “{tab}”. This runs as soon as you have answered it.")
}

pub const ASKED_ELSEWHERE: &str =
    "Tandem asks for it to read the schema. This runs as soon as you have answered it.";

/// Once somebody has answered, and until the server has.
pub fn answered(source: &str) -> String {
    format!("You have answered for {source}. This runs as soon as Tandem is connected.")
}

pub const GO_TO_QUESTION: &str = "Go to the question";

// After "Do not connect".

pub const NOT_CONNECTED: &str = "Not connected";

pub fn needs_password(source: &str) -> String {
    format!("{source} needs a password. The statement was not sent.")
}

pub const ENTER: &str = "Enter the password";

/// In the status bar, behind [`NOT_CONNECTED`].
pub const WAITING: &str = "Waiting for the password";

// Connected, and the keychain did not take it.

pub fn not_stored() -> Words {
    (
        "Connected, but the password was not stored.".into(),
        format!(
            "{} did not let Tandem use the keychain. Tandem keeps it until you quit.",
            system()
        ),
    )
}

pub const STORING: &str = "Storing in the keychain…";

/// Who keeps the keychain.
fn system() -> &'static str {
    match cfg!(target_os = "macos") {
        true => "macOS",
        false => "The system",
    }
}
