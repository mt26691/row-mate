//! The status bar.

pub const STATUS: &str = "Status";
pub const NO_SOURCE: &str = "No source connected";
pub const NO_TAB: &str = "No tab open";
pub const NOT_CONNECTED: &str = "Not connected";

pub fn connects_when(source: &str) -> String {
    format!("{source} connects when you run something")
}

pub const ONLY_READS: &str = "This version only reads";
/// How the grid writes a moment. There is no setting for it yet, and it never takes the zone of the machine.
pub const TIMES: &str = "Times in UTC";
