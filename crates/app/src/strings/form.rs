//! The form of a source.

use super::{HERE, numbers::count, sources};
use std::{path::Path, time::Duration};
use tandem_core::{Environment, TlsMode};

pub const NEW: &str = "New source";
pub const TITLE: &str = "PostgreSQL connection";

pub const ADDRESS: &str = "Paste a URL";
pub const ADDRESS_LIKE: &str = "postgres://user@host:5432/database";
pub const LABEL: &str = "Label";
pub const ENVIRONMENT: &str = "Environment";
pub const HOST_AND_PORT: &str = "Host and port";
pub const HOST: &str = "Host";
pub const PORT: &str = "Port";
pub const DATABASE: &str = "Database";
pub const SCHEMA: &str = "Schema";
pub const SCHEMA_IF_EMPTY: &str = "search_path of the role";
pub const ROLE: &str = "Your role";
pub const PASSWORD: &str = "Password";
pub const PASSWORD_IF_EMPTY: &str = "~/.pgpass is used if empty";
pub const TLS: &str = "TLS";

pub const SAVE: &str = "Save source";
pub const TEST: &str = "Test connection";
pub const TEST_AGAIN: &str = "Test again";
pub const STOP_TEST: &str = "Stop testing";
pub const DISCARD: &str = "Close without saving";
pub const CLOSE: &str = "Close";
pub const OPEN_TAB: &str = "Open a tab";

pub const NOT_SAVED: &str = "Not saved yet";
pub const MAY_SAVE_UNTESTED: &str =
    "You can save without testing. Nothing connects until you use the source.";

/// What is said at a field or about the whole form: first what is so, then what to do.
pub type Words = (String, String);

fn words(what: impl Into<String>, then: impl Into<String>) -> Words {
    (what.into(), then.into())
}

// Sources that were found.

pub fn found() -> String {
    format!("Found on {HERE}")
}
pub const LOOKING: &str = "Looking in ~/.pgpass and ~/.pg_service.conf";
pub const NONE_FOUND: &str = "~/.pgpass and ~/.pg_service.conf name no source";
pub const FILLS_THE_FORM: &str = "Fills the form. Passwords in ~/.pgpass stay there.";

/// Such as `PostgreSQL, from ~/.pgpass`.
pub fn from(place: &str) -> String {
    format!("PostgreSQL, from {place}")
}

pub fn first_of(listed: usize, all: usize) -> Words {
    let (listed, all) = (count(listed as u64), count(all as u64));
    words(
        format!("Only the first {listed} of {all} sources are listed."),
        "Enter the details of another one.",
    )
}

pub fn others_can_read(file: &str) -> Words {
    words(
        format!("{file} was not used."),
        format!(
            "Other users of {HERE} can read it, so psql ignores it too. Run chmod 600 {file} in a terminal, then open \
             this again."
        ),
    )
}

pub fn not_readable(file: &str) -> Words {
    words(
        format!("{file} was not used."),
        "You may not read it, or it is no file.",
    )
}

// The address.

pub const READING: &str = "Reading the address";

pub fn filled(had_a_password: bool) -> Words {
    words(
        "The form below is filled.",
        match had_a_password {
            true => "The password goes to the keychain when you save, and is not kept in the URL.",
            false => "Check it, then test or save.",
        },
    )
}

/// `part` is what the connector calls the part that it cannot do.
pub fn address_not_usable(part: Option<&str>, kept: AddressKept) -> Words {
    let why = match part {
        Some(part) => format!("It contains {}.", part.trim_end_matches('.')),
        None => "It has to look like postgres://user@host:5432/database.".to_owned(),
    };
    let kept = match kept {
        AddressKept::Whole => "",
        AddressKept::WithoutPassword => " Its password was not kept.",
        AddressKept::Nothing => " It was not kept, because a password may be in it.",
    };
    words("Tandem cannot use this address.", why + kept)
}

/// How much of an address that could not be read is still in its field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressKept {
    Whole,
    WithoutPassword,
    Nothing,
}

pub fn address_took_too_long() -> Words {
    words(
        "The address could not be read in time.",
        "It may name a file on a disk that does not answer. Fill in the fields below.",
    )
}

// Fields that are missing or wrong.

pub fn no_label() -> Words {
    words(
        "Give it a label.",
        "The sidebar and the tabs call the source by it.",
    )
}
pub fn label_taken(label: &str) -> Words {
    words(
        format!("There is a source “{label}” already."),
        "Two with one label could not be told apart.",
    )
}
pub fn no_environment() -> Words {
    words(
        "Choose what this source is.",
        "Production carries a colour and the word everywhere.",
    )
}
pub fn no_host() -> Words {
    words(
        "Enter the host.",
        "A name, an address or the folder of a socket.",
    )
}
pub fn bad_port() -> Words {
    words(
        "A port is a number from 1 to 65535.",
        "PostgreSQL usually listens on 5432.",
    )
}
pub fn no_database() -> Words {
    words("Enter the database.", "One source is one database.")
}
pub fn no_role() -> Words {
    words(
        "Enter your role.",
        "The user name that you have on this server.",
    )
}

// The environment.

/// Why Production is chosen although nobody chose it.
pub fn production_because(field: &str) -> Words {
    words(
        format!("Production, because the {field} contains “prod”."),
        "Its tabs carry the edge and the word. Choose another if this is wrong.",
    )
}
pub const BY_LABEL: &str = "label";
pub const BY_HOST: &str = "host";

pub const ENVIRONMENTS: &[(Environment, &str)] = &[
    named(Environment::Local),
    named(Environment::Development),
    named(Environment::Staging),
    named(Environment::Production),
];

const fn named(environment: Environment) -> (Environment, &'static str) {
    (environment, sources::environment(environment))
}

// TLS.

pub const TLS_MODES: [TlsMode; 4] = [
    TlsMode::VerifyFull,
    TlsMode::VerifyAuthority,
    TlsMode::Encrypt,
    TlsMode::Off,
];

pub const fn tls(mode: TlsMode) -> &'static str {
    match mode {
        TlsMode::Off => "Off",
        TlsMode::Encrypt => "Encrypt only",
        TlsMode::VerifyAuthority => "Verify certificate",
        TlsMode::VerifyFull => "Verify certificate and host",
    }
}

/// What it protects against, and what not.
pub const fn tls_means(mode: TlsMode) -> &'static str {
    match mode {
        TlsMode::Off => "Not encrypted. Everyone on the way can read along. Fine on one computer.",
        TlsMode::Encrypt => {
            "Nobody can just read along, but another server could pose as this one."
        }
        TlsMode::VerifyAuthority => {
            "Nobody can read along. Another server with a certificate of the same authority could pose as this one."
        }
        TlsMode::VerifyFull => "Nobody can read along, and no other server can pose as this one.",
    }
}

pub const CHOOSE_CERTIFICATE: &str = "Choose the certificate file";
pub const CHOOSE_OTHER_CERTIFICATE: &str = "Choose another file";
pub const FORGET_CERTIFICATE: &str = "Use those of the system";

pub fn trusts(file: &Path) -> String {
    format!("Trusts only the authority in {}", short(file))
}

pub fn no_file_dialog() -> Words {
    words(
        "The system did not open a file dialog.",
        "Add sslrootcert= with the full path of the file to the URL instead.",
    )
}

// The test.

pub fn testing(seconds: u64) -> String {
    match seconds {
        0 => "Testing the connection".to_owned(),
        seconds => format!("Testing the connection, {seconds} s"),
    }
}

pub fn no_answer(after: Duration) -> Words {
    words(
        format!("No answer after {} s.", after.as_secs()),
        "Check host and port. A firewall that drops everything looks like this too, and so does a missing VPN. You can \
         save the source anyway.",
    )
}

/// `tls` is the version, and whether the certificate was checked.
pub fn connected(took: Duration, server: &str, tls: Option<(&str, bool)>) -> String {
    let tls = match tls {
        Some((version, true)) => format!("{version}, certificate verified"),
        Some((version, false)) => format!("{version}, certificate not checked"),
        None => "not encrypted".to_owned(),
    };
    format!("Connected in {}. {server}, {tls}.", time(took))
}

fn time(took: Duration) -> String {
    match took.as_millis() {
        ms @ 0..1000 => format!("{ms} ms"),
        ms => format!("{}.{} s", ms / 1000, ms % 1000 / 100),
    }
}

/// Cut in three, because the role stands in another font.
pub fn rights(role: &str, readable: u64, writable: u64) -> [String; 3] {
    let tables = |count| match count {
        0 => "none".to_owned(),
        1 => "1 table".to_owned(),
        count => format!("{count} tables"),
    };
    let rest = match (readable, writable) {
        (0, 0) => " can read no table here and write to none.".to_owned(),
        (0, _) => format!(" can read no table here and write to {}.", tables(writable)),
        _ => format!(
            " can read {} and write to {}.",
            tables(readable),
            tables(writable).trim_end_matches(" tables")
        ),
    };
    ["Your role ".to_owned(), role.to_owned(), rest]
}

pub const TEST_FAILED: &str = "The test failed. You can save the source anyway.";

pub fn unknown_host() -> Words {
    words(
        "No server has this name.",
        "Check the spelling. If it is known only inside your network, connect to the VPN first.",
    )
}
pub fn closed_port(port: u16) -> Words {
    words(
        format!("The server refused the connection on port {port}."),
        match port {
            5432 => {
                "The host is right. Check that PostgreSQL runs there and accepts connections from outside."
            }
            _ => "The host is right. Check the port, PostgreSQL usually listens on 5432.",
        },
    )
}
/// `why` is a whole explanation, made for a human.
pub fn untrusted(why: &str) -> Words {
    let here = capital(HERE);
    words(
        format!("{here} does not trust the server’s certificate."),
        why,
    )
}
pub fn bad_certificate(why: &str) -> Words {
    words("The server’s certificate is not valid.", why)
}
pub fn wrong_password(role: &str) -> Words {
    words(
        format!("PostgreSQL refused this password for {role}."),
        "Type it again, or check the role above. The server does not say which of the two is wrong.",
    )
}
pub fn password_wanted(role: &str) -> Words {
    words(
        format!("PostgreSQL did not let {role} in."),
        "Type the password. One in ~/.pgpass counts only if host, port, database and role are the same there.",
    )
}
pub fn unknown_database(database: &str) -> Words {
    words(
        format!("There is no database “{database}” on this server."),
        "Check the spelling. Upper and lower case count.",
    )
}
pub fn no_free_slot() -> Words {
    words(
        "The server has no free connection.",
        "Host and port are right. Test again in a moment, or close connections you no longer need.",
    )
}
pub fn other_failure() -> Words {
    words(
        "Tandem could not connect.",
        "This is what the server or the system said:",
    )
}

/// Such as `53300: sorry, too many clients already`.
pub fn said(code: Option<&str>, message: &str) -> String {
    match code {
        Some(code) => format!("{code}: {message}"),
        None => message.to_owned(),
    }
}

// Saved.

pub fn added(name: &str) -> Words {
    words(
        format!("{name} is in the sidebar."),
        "Nothing connects until you use it. This version cannot change a source after it was added.",
    )
}
pub fn not_added() -> Words {
    words(
        "The source was not added.",
        "Tandem itself has a fault here. Press Save source again.",
    )
}
pub fn not_on_disk() -> Words {
    words(
        "The source could not be written to the disk.",
        "It works until you quit, and is gone after that. Check that the disk has room, then add it again.",
    )
}

pub const PASSWORD_GOES_TO_KEYCHAIN: &str = "Goes to the keychain";
pub const PASSWORD_SAVING: &str = "Storing in the keychain";
pub const PASSWORD_IN_KEYCHAIN: &str = "Kept in the keychain";
pub const PASSWORD_THIS_SESSION: &str = "Until you quit";
pub const STORE_PASSWORD: &str = "Store in the keychain";
pub const STORE_AGAIN: &str = "Store in the keychain again";

pub fn keychain_refused() -> Words {
    let who = match cfg!(target_os = "macos") {
        true => "macOS did not let Tandem use the keychain.",
        false => "The system did not let Tandem use the keychain.",
    };
    words(
        who,
        "The source is saved without its password. This one works until you quit. After that, psql’s ~/.pgpass can hold \
         it, or you add the source again.",
    )
}

/// As a screen reader has it: the name of the field, and what is wrong with it.
pub fn wrong(field: &str, (what, then): &Words) -> String {
    format!("{field}. {what} {then}")
}

pub fn environment(environment: Environment) -> &'static str {
    sources::environment(environment)
}

pub(super) fn capital(text: &str) -> String {
    let mut characters = text.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + characters.as_str()
    })
}

/// With `~` for the home folder, as people write it.
pub fn short(file: &Path) -> String {
    let home = std::env::home_dir().filter(|home| home.parent().is_some());
    match home.and_then(|home| file.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => file.display().to_string(),
    }
}
