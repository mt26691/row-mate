//! Every text a person reads, one file per screen. Code elsewhere has no text of its own.
//!
//! How to write them: "Words" in `design/DESIGN.md`.

pub mod agents;
pub mod editor;
pub mod errors;
pub mod form;
pub mod gets;
pub mod grid;
pub mod groups;
pub mod masks;
pub mod numbers;
pub mod password;
pub mod progress;
pub mod removing;
pub mod schema;
pub mod sources;
pub mod start;
pub mod status;
pub mod storage;
pub mod tabs;
pub mod trouble;
pub mod window;

/// How these two keys are written in a sentence. Those of a command come from its list.
pub const ENTER: &str = if cfg!(target_os = "macos") {
    "↩"
} else {
    "Enter"
};
pub const ESC: &str = "Esc";

/// The cross at the end of a line across a tab.
pub const HIDE: &str = "Hide this message";

/// The computer the app runs on, as its people call it.
pub const HERE: &str = if cfg!(target_os = "macos") {
    "this Mac"
} else {
    "this computer"
};
