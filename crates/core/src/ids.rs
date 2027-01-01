use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident, $prefix:literal;)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(u64);

        impl $name {
            pub const fn new(number: u64) -> Self {
                Self(number)
            }

            pub const fn number(self) -> u64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "_{}"), self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    )*};
}

ids! {
    /// Names a command. The sender gives the number, and never the same one twice for one data folder, restarts
    /// included: ids of old runs stay in the history.
    CommandId, "command";
    SourceId, "source";
    TabId, "tab";
    /// Names a run and its result, because every result belongs to exactly one run.
    RunId, "run";
    /// Names a connected agent.
    ClientId, "client";
}

macro_rules! created_by_commands {
    ($($name:ident)*) => {$(
        /// What a command creates takes its number, so `core` needs neither a counter nor chance.
        impl From<CommandId> for $name {
            fn from(command: CommandId) -> Self {
                Self(command.0)
            }
        }
    )*};
}

created_by_commands! { SourceId TabId RunId }
