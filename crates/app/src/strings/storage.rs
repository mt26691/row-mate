//! The line about our own storage, the question before quitting, and what stands at the start if it was damaged.

use super::form::Words;
use tandem_core::{ComesBack, StoreError};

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

/// Behind the first of them. `more` is how many others there are, and `tried` if somebody has tried again.
pub fn could_not_be_saved(more: usize, tried: bool) -> String {
    let still = if tried { "still " } else { "" };
    match more {
        0 => format!(", but this {still}could not be saved."),
        1 => format!(", but this and 1 more decision {still}could not be saved."),
        more => format!(", but this and {more} more decisions {still}could not be saved."),
    }
}

pub const CLOSED_IS_SAVED: &str = "What you decided about agents is saved";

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

// The question before quitting.

pub const QUIT: &str = "What you decided about agents is not saved";
pub const QUIT_ALL_THE_SAME: &str = "Quit without saving it";
pub const STAY: &str = "Stay in Tandem";
/// If that is so as well.
pub const TABS_ARE_LOST: &str =
    "Your tabs are not being saved either. What you typed last is lost.";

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
