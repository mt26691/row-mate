//! The line about our own storage, the questions before quitting, and what stands at the start if it was damaged.

use super::form::Words;
use super::tabs::quoted;
use tandem_core::{ComesBack, Forgotten, StoreError};

// "Tabs and history" once there is a history.
pub const NOT_SAVED: &str = "Your tabs are not being saved.";
/// After somebody has tried it again.
pub const STILL_NOT_SAVED: &str = "Your tabs are still not being saved.";
pub const SAVED_AGAIN: &str = "Your tabs are being saved again";
/// Behind what is said about agents.
pub const TABS_NEITHER: &str =
    "Your tabs are not being saved either. What you type now is lost when Tandem closes.";

pub const TRY_AGAIN: &str = "Try saving again";
/// On the button while the disk takes its time.
pub const TRYING: &str = "Trying…";

/// Why, and what that means for the person.
pub fn why(error: StoreError) -> &'static str {
    match error {
        StoreError::DiskFull => {
            "The disk is full. You can go on working. What you type now is lost when Tandem closes."
        }
        StoreError::NotReadable
        | StoreError::NotWritable
        | StoreError::KeychainRefused
        | StoreError::NotBuilt => {
            "Tandem cannot write to its folder. You can go on working. What you type now is lost when Tandem \
             closes."
        }
    }
}

/// What the person has closed to agents, and what becomes of it if Tandem ends before it is saved. `name` is the one of the
/// agent or of the source.
pub fn comes_back(closed: &ComesBack, name: &str) -> Words {
    match closed {
        ComesBack::WhatWasThere => (
            "All agents are disconnected".into(),
            "After the next start those from before could be there again, and see what they saw."
                .into(),
        ),
        ComesBack::Client(_) => (
            format!("{name} is revoked"),
            "After the next start this agent could connect again.".into(),
        ),
        ComesBack::OldToken(_) => (
            format!("{name} has a new token"),
            "After the next start the old one would work again.".into(),
        ),
        ComesBack::AllOfThem => (
            "Agents are paused".into(),
            "After the next start they could go on.".into(),
        ),
        ComesBack::Source(_) => (
            format!("Agents see less of {name}"),
            "After the next start they could see as much as before.".into(),
        ),
    }
}

/// Of an agent that has another token than the first one, when not even that may be saved.
pub fn may_not_know(name: &str) -> Words {
    (
        format!("{name} has a new token"),
        "After the next start Tandem would not know this agent, or only with the old one.".into(),
    )
}

/// The same for what else the person has decided about agents.
pub fn is_forgotten(decided: &Forgotten, name: &str) -> Words {
    match decided {
        Forgotten::Client(_) => (
            format!("{name} is connected"),
            "After the next start Tandem would not know this agent.".into(),
        ),
        Forgotten::Name(_) => (
            format!("{name} has a new name"),
            "After the next start it would have the old one.".into(),
        ),
        Forgotten::Resume => (
            "Agents may go on".into(),
            "After the next start they would be paused again.".into(),
        ),
        Forgotten::Source(_) => (
            format!("Agents have other rules for {name}"),
            "After the next start the old ones would hold again.".into(),
        ),
    }
}

/// `name` is the one of an agent or of a source.
pub fn decided_about(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("what you decided about {}", quoted(name)),
        None => "what you decided about agents".into(),
    }
}

/// Behind the first of them. `more` is how many others there are, and `tried` if somebody has tried again.
pub fn could_not_be_saved(more: usize, tried: bool) -> String {
    let still = if tried { "still " } else { "" };
    match more {
        0 => format!(", but this {still}could not be saved."),
        1 => format!(", but this and 1 more decision {still}could not be saved."),
        more => format!(", but this and {more} more decisions {still}could not be saved."),
    }
}

pub const DECIDED_IS_SAVED: &str = "What you decided about agents is saved";
/// If the tabs were not being saved either.
pub const ALL_SAVED_AGAIN: &str =
    "What you decided about agents is saved, and your tabs are being saved again";

/// Why, without what it means.
pub fn why_only(error: StoreError) -> &'static str {
    match error {
        StoreError::DiskFull => "The disk is full.",
        StoreError::NotReadable
        | StoreError::NotWritable
        | StoreError::KeychainRefused
        | StoreError::NotBuilt => "Tandem cannot write to its folder.",
    }
}

/// Of a source. The disk has said more only to the log.
pub const SOURCE_REFUSED: &str = "The disk did not take it.";

// The questions before quitting.

/// What of the form of one source is lost: title and text.
pub fn form_not_saved(name: &str, is_new: bool) -> (String, String) {
    let (title, text) = match is_new {
        true => (
            format!("“{name}” is not saved"),
            "If you quit now, what you typed there is lost.",
        ),
        false => (
            format!("Your changes to “{name}” are not saved"),
            "If you quit now, they are lost. The source stays as it was.",
        ),
    };
    (title, text.to_owned())
}

/// The same for two forms or more.
pub fn forms_not_saved(names: &[&str]) -> (String, String) {
    let quoted: Vec<_> = names.iter().map(|name| format!("“{name}”")).collect();
    let all = match quoted.split_last() {
        Some((last, others)) if !others.is_empty() => format!("{} and {last}", others.join(", ")),
        _ => quoted.concat(),
    };
    (
        format!("{} forms are not saved", names.len()),
        format!("If you quit now, what you typed in {all} is lost."),
    )
}

/// `what` is a tab or a source in quotes, or [a decision](decided_about). `more` is how many others there are, and `tried`
/// if somebody has tried again.
pub fn not_saved(what: &str, more: usize, tried: bool) -> String {
    let still = if tried { "still " } else { "" };
    let mut rest = what.chars();
    let first = rest.next().into_iter().flat_map(char::to_uppercase);
    let what: String = first.chain(rest).collect();
    match more {
        0 => format!("{what} is {still}not saved"),
        more => format!("{what} and {more} more are {still}not saved"),
    }
}

/// While nobody knows yet if the disk takes them.
pub fn saving(what: &str, more: usize) -> String {
    match more {
        0 => format!("Saving {what}…"),
        more => format!("Saving {what} and {more} more…"),
    }
}

pub const DISK_IS_SLOW: &str = "The disk takes its time.";
pub const WHAT_IS_LOST: &str = "If you quit now, what you typed there last is lost.";

/// The same below a title about agents. `typed` is the first tab or source, in quotes, and `more` how many others there are.
pub fn is_lost_too(typed: &str, more: usize) -> String {
    let more = match more {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    format!("If you quit now, what you typed last in {typed}{more} is lost.")
}

/// Below the first few decisions about agents.
pub fn more_decisions(more: usize) -> String {
    match more {
        1 => "And 1 more decision about agents.".into(),
        more => format!("And {more} more decisions about agents."),
    }
}

pub const GOES_BY_ITSELF: &str = "As soon as everything is saved, Tandem quits by itself.";

/// `name` is in quotes. The keychain or the disk has not answered yet.
pub fn goes(name: &str) -> Words {
    (
        format!("{name} is not removed yet"),
        "After the next start it would still be there.".into(),
    )
}

/// It was being removed when somebody wanted to quit, and that did not work.
pub fn stays(name: &str) -> Words {
    (
        format!("{name} was not removed"),
        "It is still there.".into(),
    )
}

/// The same for the title, if nothing else is missing. `more` is how many others there are.
pub fn not_removed_yet(name: &str, more: usize) -> String {
    match more {
        0 => format!("{name} is not removed yet"),
        more => format!("{name} and {more} more are not removed yet"),
    }
}

pub fn stays_after_all(name: &str, more: usize) -> String {
    match more {
        0 => format!("{name} was not removed"),
        more => format!("{name} and {more} more were not removed"),
    }
}

pub const NOT_REMOVED_YET: &str = "The keychain may be waiting for an answer from you. If you quit now, the source is \
                                   still there after the next start.";
pub const GOES_WHEN_REMOVED: &str = "As soon as it is removed, Tandem quits by itself.";
pub const STAYS_AFTER_ALL: &str =
    "It is still there. Stay in Tandem to see why and to try it again.";
pub const QUIT_ALL_THE_SAME: &str = "Quit all the same";

pub const QUIT_WITHOUT_SAVING: &str = "Quit without saving";
pub const STAY: &str = "Stay in Tandem";

pub const DAMAGED: &str = "Your sources and tabs could not be read";
pub const DAMAGED_THEN: &str = "The file that holds them is damaged. Tandem set it aside and started with an empty \
                                one. Your databases are not affected.";
pub const KEPT_AT: &str = "Kept at";
pub const LAST_WRITTEN: &str = "Last written";
pub const TO_GO_ON: &str = "To go on";
pub const ADD_AGAIN: &str = "Add your sources again below, with their passwords";

pub const SHOW_FILE: &str = if cfg!(target_os = "macos") {
    "Show the file in Finder"
} else {
    "Show the file in its folder"
};
