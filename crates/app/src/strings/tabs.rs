//! The tab bar.

pub const TABS: &str = "Tabs";
pub const NEW: &str = "New tab";
pub const NEXT: &str = "Next tab";
pub const PREVIOUS: &str = "Previous tab";
pub const START: &str = "Start";

/// A second tab without a name on the same source.
pub fn numbered(name: &str, number: usize) -> String {
    format!("{name} {number}")
}
