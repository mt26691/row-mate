//! The line about our own storage, the questions before quitting, and what stands at the start if it was damaged.

use tandem_core::StoreError;

// "Tabs and history" once there is a history.
pub const NOT_SAVED: &str = "Your tabs are not being saved.";
/// After somebody has tried it again.
pub const STILL_NOT_SAVED: &str = "Your tabs are still not being saved.";
pub const SAVED_AGAIN: &str = "Your tabs are being saved again";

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

/// `tab` has its quotes. `more` is how many others there are, and `tried` if somebody has tried again.
pub fn not_saved(tab: &str, more: usize, tried: bool) -> String {
    let still = if tried { "still " } else { "" };
    match more {
        0 => format!("{tab} is {still}not saved"),
        more => format!("{tab} and {more} more are {still}not saved"),
    }
}

/// While nobody knows yet if the disk takes them.
pub fn saving(tab: &str, more: usize) -> String {
    match more {
        0 => format!("Saving {tab}…"),
        more => format!("Saving {tab} and {more} more…"),
    }
}

pub const DISK_IS_SLOW: &str = "The disk takes its time.";
pub const WHAT_IS_LOST: &str = "If you quit now, what you typed there last is lost.";
pub const GOES_BY_ITSELF: &str = "As soon as everything is saved, Tandem quits by itself.";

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
