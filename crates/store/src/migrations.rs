//! How the database gets from one version to the next. Its version is the number of migrations it has seen.
//!
//! - **Never change a migration that is on `main`.** Add one at the end, in a file of its own.
//! - All that are missing run in one transaction. Either the database is of the newest version afterwards, or nothing
//!   happened. Before that, `database.rs` keeps a copy.
//! - Foreign keys are off meanwhile, so a table can be rebuilt under the same name. They are checked before the commit.
//! - `BEGIN`, `COMMIT` and `VACUUM` have no place in here. `execute_batch` ignores the rows of a `SELECT`.
//! - A new field inside stored JSON needs `#[serde(default)]` or an `Option`, no migration. But an older version drops it
//!   when the human changes that JSON there. If that would hurt, add a migration, and older versions refuse the file. The
//!   same goes for a new word, such as another environment. See `rows.rs`.
//! - **About agents, every new field and word needs a migration.** An older version that drops one would open something.

use rusqlite::{Connection, TransactionBehavior};

use crate::OpenError;
use crate::database::refusal;

pub const ALL: &[&str] = &[
    include_str!("migrations/1_sources.sql"),
    include_str!("migrations/2_workspaces.sql"),
    include_str!("migrations/3_opened_by.sql"),
    include_str!("migrations/4_agents.sql"),
    include_str!("migrations/5_answers.sql"),
];

/// The version after all of them.
pub fn newest(migrations: &[&str]) -> i32 {
    i32::try_from(migrations.len()).unwrap_or(i32::MAX)
}

/// Expects a database that is not newer than `migrations`.
pub fn migrate(
    connection: &mut Connection,
    version: i32,
    migrations: &[&str],
) -> Result<(), OpenError> {
    let missing = usize::try_from(version)
        .ok()
        .and_then(|seen| migrations.get(seen..))
        .unwrap_or_default();
    if missing.is_empty() {
        return Ok(());
    }
    let failed = |error: rusqlite::Error| refusal(&error, OpenError::NotUpgraded);
    // Has no effect inside a transaction, so it is not part of the migrations.
    connection
        .pragma_update(None, "foreign_keys", false)
        .map_err(failed)?;
    let change = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(failed)?;
    for migration in missing {
        change.execute_batch(migration).map_err(failed)?;
    }
    let broken = change
        .prepare("PRAGMA foreign_key_check")
        .and_then(|mut check| check.exists([]))
        .map_err(failed)?;
    if broken {
        tracing::error!("a migration left rows that point to nothing");
        return Err(OpenError::NotUpgraded);
    }
    change
        .pragma_update(None, "user_version", newest(migrations))
        .map_err(failed)?;
    change.commit().map_err(failed)?;
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(failed)
}
