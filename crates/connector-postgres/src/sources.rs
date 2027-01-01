//! Sources that are already written down somewhere: in a pasted address, in `.pgpass`, in the service file.
//!
//! The rules are those of libpq, so that an address that works in `psql` leads to the same server here. Four things
//! differ on purpose:
//!
//! - **What is not said stays empty**, and the form asks for it. libpq takes the name of the system's user, a local
//!   socket, or `PGHOST`, `PGUSER` and the like. An app that was started from a menu has none of these variables, and a
//!   human could not see where the value came from. `PGPASSWORD` would even go to every server alike.
//! - **What is not said about TLS** is decided as in the form: full verification, and off for this machine.
//! - **What we cannot do is refused by name.** The list with the reasons is in `settings.rs`.
//! - **A password that was not escaped is refused.** libpq would take a part of it for a host or a database.
//!
//! Errors, `Debug` output and logs never hold text of an address or a file.

mod address;
mod password_file;
mod places;
#[cfg(test)]
mod psql;
mod service_file;
mod settings;
#[cfg(test)]
mod tests;

use std::panic::resume_unwind;

use tandem_connector_api::{
    AddressError, FoundSources, IgnoredFile, PostgresConfig, Secret, SourceDraft,
};

pub use places::Places;
pub(crate) use places::{Contents, read};

/// Reads a URL or a text such as `host=db.example.com user=an`.
///
/// Reads the disk if the address names a service or asks for a checked certificate. Never call it on the UI thread.
pub fn read_address(address: &str, places: &Places) -> Result<SourceDraft, AddressError> {
    let mut settings = address::read(address)?;
    if let Some(service) = settings.take_service() {
        service_file::fill_in(&mut settings, &service, places)?;
    }
    settings.into_draft(places)
}

/// What `.pgpass` and the service files name. A password in `.pgpass` is left out. One in a service file is handed on,
/// because nobody looks there again at connect time.
///
/// A service that asks for something we cannot do is left out. Its name as an address, `service=…`, says why.
pub async fn find_sources(places: Places) -> FoundSources {
    off_this_thread(move || {
        let mut found = FoundSources {
            sources: Vec::new(),
            ignored: Vec::new(),
        };
        password_file::find(&places, &mut found);
        service_file::find(&places, &mut found);
        found
    })
    .await
}

/// What the password file says about one source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundPassword {
    pub password: Option<Secret>,
    /// The file exists and was not used. If the server then asks for a password, the human has to hear this.
    pub ignored: Option<IgnoredFile>,
}

/// The password that `psql` would take from `.pgpass`. For connecting, whenever the app holds none itself.
pub async fn look_up_password(to: &PostgresConfig, places: Places) -> FoundPassword {
    let to = to.clone();
    off_this_thread(move || password_file::look_up(&to, &places)).await
}

/// A disk can take long, for example a home folder on a network.
pub(crate) async fn off_this_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        // We never cancel it, so it can only have panicked. The runtime reports that as it does for every connector.
        Err(error) => resume_unwind(error.into_panic()),
    }
}
