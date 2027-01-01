//! The line about our own storage, and what stands at the start if it was damaged.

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
