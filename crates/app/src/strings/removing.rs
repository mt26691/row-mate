//! Removing a source, and the sources that this version cannot use.

use super::{
    form::Words,
    password::system,
    progress::Said,
    sources::{KEYCHAIN_APP, delete_by_hand},
};

/// Beside a source of the list while it goes.
pub const GOES: &str = "Removing…";

// The question before.

pub fn question(source: &str) -> String {
    format!("Remove {source}?")
}

/// About a source that this version cannot use.
pub const ALSO_ELSEWHERE: &str = "A newer Tandem will not have it any more either.";

pub const DO_IT: &str = "Remove the source";
pub const DO_NOT: &str = "Keep the source";

/// What uses the source, and what becomes of it. Two columns.
pub type Fact = (String, String);

pub fn open_tabs(count: usize) -> Fact {
    match count {
        1 => (
            "1 open tab".into(),
            "Keeps its text and asks for another source".into(),
        ),
        count => (
            format!("{count} open tabs"),
            "Keep their text and ask for another source".into(),
        ),
    }
}

/// `tabs` are those with a statement that runs, by name.
pub fn running(tabs: &[String]) -> Fact {
    match tabs {
        [tab] => (
            "1 running statement".into(),
            format!("“{tab}” is cancelled"),
        ),
        tabs => (
            format!("{} running statements", tabs.len()),
            "Are cancelled".into(),
        ),
    }
}

/// Where the password of the source is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Password {
    InKeychain,
    /// This version does not understand the source, and there may be one in the keychain.
    Unknown,
    OnlyThisSession,
    None,
}

pub fn password(password: Password) -> Fact {
    let then = match password {
        Password::InKeychain | Password::Unknown => "Is deleted from the keychain",
        Password::OnlyThisSession => "Is forgotten. It is not in the keychain",
        Password::None => "Tandem has none",
    };
    ("Its password".into(), then.into())
}

// While it goes.

/// At the foot of the sidebar.
pub fn keychain_may_ask() -> String {
    format!(
        "{} may ask you now whether Tandem may use its password. Nothing runs on this source meanwhile. The rest \
         of Tandem goes on.",
        system()
    )
}

// It did not work.

pub fn not_removed(source: &str) -> String {
    format!("{source} was not removed")
}

/// `may_be_there` is false if Tandem knows of no password there.
pub fn keychain_refused(may_be_there: bool) -> Words {
    let system = system();
    let what = match may_be_there {
        true => format!("{system} did not let Tandem delete the password."),
        false => format!(
            "{system} did not let Tandem look whether it still has a password of this source. Tandem knows of none."
        ),
    };
    let then = "Nothing was removed, and the source works as before.";
    ("Keychain refused".into(), format!("{what} {then}"))
}

/// `role` is `None` if this version does not understand the source.
pub fn if_removed_all_the_same(role: Option<&str>) -> Fact {
    let what = match role {
        Some(role) => format!("The password of {role} stays in the keychain"),
        None => "Its password stays in the keychain, if it has one".into(),
    };
    ("If you still remove it".into(), what)
}

/// Since the first try, and it is not opened again by itself.
pub fn closed() -> Fact {
    (
        "Agents".into(),
        "They do not see this source any more".into(),
    )
}

pub fn by_hand() -> Fact {
    (
        "Delete it by hand".into(),
        format!("In {KEYCHAIN_APP}, entry “Tandem”"),
    )
}

pub const ACCOUNT: &str = "Its account";

/// Whether the keychain has deleted the password already when the disk refuses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gone {
    #[default]
    No,
    /// Nobody knows whether there was one.
    Maybe,
    /// Somebody has typed it since the start, so it still works.
    ExceptHere,
    Yes,
}

pub fn disk_refused(is_full: bool, password: Gone) -> Words {
    let why = match is_full {
        true => "The disk is full.",
        false => "Tandem cannot write to its folder.",
    };
    let then = match password {
        Gone::No => "The source is still there and works as before.",
        Gone::Maybe => "The source is still there. If it had a password, that is deleted already.",
        Gone::ExceptHere => {
            "The source is still there, but its password is deleted from the keychain already. Tandem keeps it until you quit. After that it asks when you use the source."
        }
        Gone::Yes => {
            "The source is still there, but its password is deleted already. Tandem asks for it when it needs it."
        }
    };
    ("Not saved".into(), format!("{why} {then}"))
}

pub const TRY_AGAIN: &str = "Try again";
pub const LEAVE_PASSWORD: &str = "Remove all but the password";
pub const KEEP: &str = "Keep it";

// Afterwards.

/// `is_sure` is false if nobody knows whether the source had one.
pub fn password_left(source: &str, account: &str, is_sure: bool) -> Words {
    let what = match is_sure {
        true => "Its password is still in the keychain.",
        false => "If it had a password, that is still in the keychain.",
    };
    (
        format!("{source} is removed."),
        format!("{what} {}", delete_by_hand(account)),
    )
}

/// In the lower half of a tab.
pub fn gone(was_cancelled: bool) -> Said {
    let text = "The text is unchanged. Nothing runs until you choose.";
    Said {
        title: "Source removed. Choose another.".into(),
        more: match was_cancelled {
            true => format!("The statement was cancelled. {text}"),
            false => text.into(),
        },
    }
}

// Sources that this version cannot use.

pub fn unusable(count: usize) -> String {
    match count {
        1 => "1 source cannot be used".into(),
        count => format!("{count} sources cannot be used"),
    }
}

/// What a screen reader says for the row of the sidebar.
pub fn warning(words: &str) -> String {
    format!("Warning, {words}")
}

pub fn why_unusable(count: usize) -> &'static str {
    match count {
        1 => {
            "This version does not understand how it connects. Most likely a newer Tandem saved it. Nothing in it was \
             changed, and it works again once you install the newest version."
        }
        _ => {
            "This version does not understand how they connect. Most likely a newer Tandem saved them. Nothing in them \
             was changed, and they work again once you install the newest version."
        }
    }
}

pub const CLOSE: &str = "Close";

/// What a screen reader says for the button beside it. `label` is [`REMOVE`](super::sources::REMOVE) or [`GOES`].
pub fn button_of(source: &str, label: &str) -> String {
    format!("{label} {source}")
}

/// In the lower half of a tab.
pub fn cannot_use(source: &str) -> Said {
    Said {
        title: format!("This version cannot use {source}"),
        more: "The text is unchanged. Choose another source, or install the newest Tandem.".into(),
    }
}
