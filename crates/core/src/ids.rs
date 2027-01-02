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
    /// Names one call of an agent in the [log](crate::AuditLog), which gives the number.
    CallId, "call";
    /// Names a set of tabs with its layout. There is only [`Self::FIRST`] until TAB-5 lets the human have several. Tabs
    /// are stored under it from the start, so that they need not be assigned later.
    WorkspaceId, "workspace";
}

impl WorkspaceId {
    /// No command has the number 0, so no later workspace can take it.
    pub const FIRST: Self = Self(0);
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

created_by_commands! { SourceId TabId RunId ClientId }
