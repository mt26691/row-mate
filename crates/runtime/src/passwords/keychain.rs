//! What one source wants of the keychain, one thing after the other. The keychain can ask the human about each of them,
//! so one of these may take a minute. Other sources do not wait for it.

use std::sync::Arc;

use tandem_core::{
    Forget, PasswordState, Secret, SourceChange, SourceConfig, SourceStore, StoreError,
};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;

use super::login::Login;
use crate::catalog::Catalogs;
use crate::disk::Disk;
use crate::guard::blocking;
use crate::news::News;

pub(super) type Found = Result<Option<Secret>, StoreError>;

pub(super) enum Errand {
    /// The one that was given for this login.
    Read(SourceConfig, oneshot::Sender<Found>),
    Save {
        /// The number of the order, because only the newest one counts.
        save: u64,
        given_for: GivenFor,
        password: Secret,
    },
    /// The one that the disk refused together with its source, and no other. Whether there still is one shows only when
    /// everything that was wanted before is done. Says whether it is on its way.
    SaveRefused(oneshot::Sender<bool>),
    Forget(Forget),
    RemoveSource {
        leave_password: bool,
    },
}

/// The login of a password. It is settled when the password is given: the source can lead somewhere else by the time the
/// keychain gets to it.
pub(super) enum GivenFor {
    Known(SourceConfig),
    /// Nobody has used this source yet, so only the disk knows where it leads.
    AsStored(oneshot::Receiver<Option<SourceConfig>>),
}

pub(super) struct Keychain {
    pub login: Arc<Login>,
    pub store: Arc<dyn SourceStore>,
    pub disk: Disk,
    pub news: News,
    pub catalogs: Catalogs,
}

impl Keychain {
    /// Ends when nobody can want anything any more and all was done.
    pub async fn work(self, mut errands: UnboundedReceiver<Errand>) {
        // The disk has refused the source with its new login, and the keychain has the password for the old one.
        let mut waits = false;
        loop {
            waits &= self.login.look(|login| login.has_moved());
            let errand = tokio::select! {
                biased;
                errand = errands.recv() => errand,
                () = self.disk.until_saved(self.login.id), if waits => {
                    waits = !self.forget(Forget::OnceSaved).await;
                    continue;
                }
            };
            let Some(errand) = errand else {
                break;
            };
            match errand {
                // Whoever wanted it may be gone, and the human should not be asked for nothing.
                Errand::Read(_, answer) if answer.is_closed() => {}
                Errand::Read(login, answer) => {
                    let id = self.login.id;
                    let found = self.ask(move |store| store.password(id, &login)).await;
                    if let Ok(Some(_)) = &found {
                        self.login.change(|login| login.may_be_stored = true);
                    }
                    let _ = answer.send(found);
                }
                Errand::Save {
                    save,
                    given_for,
                    password,
                } => self.save(save, given_for, password).await,
                Errand::SaveRefused(answer) => {
                    let refused = self.login.change(|login| login.try_refused());
                    let _ = answer.send(refused.is_some());
                    if let Some((save, given_for, password)) = refused {
                        self.save(save, GivenFor::Known(given_for), password).await;
                    }
                }
                Errand::Forget(when) => {
                    self.login.change(|login| login.forgets -= 1);
                    waits = !self.forget(when).await;
                }
                Errand::RemoveSource { leave_password } => {
                    let removed = self.remove_source(leave_password).await;
                    self.news
                        .about(self.login.id, SourceChange::Removed(removed));
                }
            }
        }
        if waits {
            // The disk can have taken the source right before the app ended.
            self.forget(Forget::OnceSaved).await;
        }
    }

    async fn save(&self, save: u64, given_for: GivenFor, password: Secret) {
        let id = self.login.id;
        let given_for = match given_for {
            GivenFor::Known(login) => Some(login),
            GivenFor::AsStored(answer) => answer.await.ok().flatten(),
        };
        // A password whose source is not on the disk would be one that nobody knows of after the next start.
        let has_source = self.disk.is_as_saved(id).await;
        let stored = match given_for {
            Some(login) if !has_source => {
                return self
                    .login
                    .change(|state| state.waits_for_the_disk(save, login, password));
            }
            _ if !self.login.change(|login| login.is_to_be_stored(save)) => return,
            Some(login) => {
                let save =
                    move |store: &dyn SourceStore| store.save_password(id, &login, &password);
                self.ask(save).await.is_ok()
            }
            None => false,
        };
        let state = if stored {
            PasswordState::InKeychain
        } else {
            PasswordState::OnlyThisSession
        };
        if self.login.change(|login| login.saved(save, state)) {
            self.forget(Forget::Now).await;
        }
    }

    /// Returns `false` if that has to wait for the disk.
    async fn forget(&self, when: Forget) -> bool {
        // First the source that no longer says that there is one.
        let has_source = self.disk.is_as_saved(self.login.id).await;
        // No start needs one for the new login that came in after this order.
        let is_needed = !has_source && self.login.look(|login| login.has_moved());
        if when == Forget::OnceSaved && is_needed {
            return false;
        }
        let is_out = self.take_out().await;
        self.login.change(|login| login.was_taken_out(is_out));
        true
    }

    /// The password first. Otherwise one can be left whose source nobody knows any more.
    async fn remove_source(&self, leave_password: bool) -> Result<(), StoreError> {
        self.login.change(|login| login.is_not_wanted());
        // Who leaves it has just refused the keychain's question, and would get it once more.
        let is_out = !leave_password && self.take_out().await;
        if is_out {
            self.login.change(|login| login.is_out());
        } else if !leave_password {
            return Err(StoreError::KeychainRefused);
        }
        let removed = self.disk.remove(self.login.id).await;
        self.login.change(|login| match removed {
            Ok(()) => {
                login.is_gone();
                self.catalogs.forget(self.login.id);
            }
            Err(_) if is_out => login.only_the_password_is_gone(),
            Err(_) => {}
        });
        if removed.is_ok() && leave_password {
            self.news
                .about(self.login.id, SourceChange::PasswordLeftBehind);
        }
        removed
    }

    async fn take_out(&self) -> bool {
        let id = self.login.id;
        let removed = self.ask(move |store| store.remove_password(id)).await;
        removed.is_ok()
    }

    async fn ask<T: Send + 'static>(
        &self,
        ask: impl FnOnce(&dyn SourceStore) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        let store = self.store.clone();
        let answer = blocking(move || ask(&*store)).await;
        let answer = answer.unwrap_or(Err(StoreError::KeychainRefused));
        if let Err(error) = &answer {
            tracing::warn!(source = %self.login.id, %error, "the keychain did not do what it was asked for");
        }
        answer
    }
}
