//! Every text a person reads, one file per screen. Code elsewhere has no text of its own.
//!
//! How to write them: "Words" in `design/DESIGN.md`.

pub mod editor;
pub mod errors;
pub mod form;
pub mod grid;
pub mod numbers;
pub mod progress;
pub mod sources;
pub mod start;
pub mod status;
pub mod tabs;
pub mod trouble;
pub mod window;

/// The computer the app runs on, as its people call it.
pub const HERE: &str = if cfg!(target_os = "macos") {
    "this Mac"
} else {
    "this computer"
};
