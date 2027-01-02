//! What one source wants of the keychain, one thing after the other. The keychain can ask the human about each of them,
//! so one of these may take a minute. Other sources do not wait for it.

use std::sync::Arc;

use tandem_core::{PasswordState, Secret, SourceChange, SourceStore, StoreError};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;

use super::login::Login;
use crate::catalog::Catalogs;
use crate::disk::Disk;
use crate::guard::blocking;
use crate::news::News;

pub(super) type Found = Result<Option<Secret>, StoreError>;

pub(super) enum Errand {
    Read(oneshot::Sender<Found>),
    /// With the number of the order, because only the newest one counts.
    Save(u64, Secret),
    Forget,
    RemoveSource {
        leave_password: bool,
    },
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
        while let Some(errand) = errands.recv().await {
            match errand {
                // Whoever wanted it may be gone, and the human should not be asked for nothing.
                Errand::Read(answer) if answer.is_closed() => {}
                Errand::Read(answer) => {
                    let id = self.login.id;
                    let found = self.ask(move |store| store.password(id)).await;
                    if let Ok(Some(_)) = &found {
                        self.login.change(|login| login.may_be_stored = true);
                    }
                    let _ = answer.send(found);
                }
                Errand::Save(save, password) => self.save(save, password).await,
                Errand::Forget => {
                    // First the source that no longer says that there is one.
                    self.disk.is_as_saved(self.login.id).await;
                    let is_out = self.take_out().await;
                    self.login.change(|login| login.was_taken_out(is_out));
                }
                Errand::RemoveSource { leave_password } => {
                    let removed = self.remove_source(leave_password).await;
                    self.news
                        .about(self.login.id, SourceChange::Removed(removed));
                }
            }
        }
    }

    async fn save(&self, save: u64, password: Secret) {
        let id = self.login.id;
        // A password whose source is not on the disk would be one that nobody knows of after the next start.
        let has_source = self.disk.is_as_saved(id).await;
        if !self.login.look(|login| login.is_newest(save)) {
            return;
        }
        let stored = has_source
            && self
                .ask(move |store| store.save_password(id, &password))
                .await
                .is_ok();
        let state = if stored {
            PasswordState::InKeychain
        } else {
            PasswordState::OnlyThisSession
        };
        self.login.change(|login| login.saved(save, state));
    }

    /// The password first. Otherwise one can be left whose source nobody knows any more.
    async fn remove_source(&self, leave_password: bool) -> Result<(), StoreError> {
        // Who leaves it has just refused the keychain's question, and would get it once more.
        let is_out = !leave_password && self.take_out().await;
        if is_out {
            self.login.change(|login| login.may_be_stored = false);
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
