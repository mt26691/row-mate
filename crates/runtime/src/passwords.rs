//! The passwords of this session, and the question for one that is missing.

mod keychain;
mod login;
mod ticket;

use std::collections::HashMap;
use std::sync::Arc;

use tandem_core::{
    Forget, PasswordAnswer, RunId, Secret, Source, SourceConfig, SourceId, SourceStore, StoreError,
};
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::sync::oneshot;
use tokio::task::JoinSet;

pub(crate) use self::login::NotConnected;
pub(crate) use self::ticket::Ticket;

use self::keychain::{Errand, GivenFor, Keychain};
use self::login::{Login, Using};
use crate::catalog::Catalogs;
use crate::disk::Disk;
use crate::news::News;

/// Everything here is ordered in the order of the effects, and waits for nothing.
pub(crate) struct Passwords {
    /// One for each source that needed a password or got one.
    logins: HashMap<SourceId, (Arc<Login>, UnboundedSender<Errand>)>,
    /// One for each login.
    keychains: JoinSet<()>,
    store: Arc<dyn SourceStore>,
    disk: Disk,
    news: News,
    catalogs: Catalogs,
}

impl Passwords {
    pub fn new(store: Arc<dyn SourceStore>, disk: Disk, news: News, catalogs: Catalogs) -> Self {
        Self {
            logins: HashMap::new(),
            keychains: JoinSet::new(),
            store,
            disk,
            news,
            catalogs,
        }
    }

    /// Without a run, it is for the catalog. Take it in the moment in which the work is ordered.
    pub fn ticket(&mut self, source: Arc<Source>, run: Option<RunId>) -> Ticket {
        let (login, errands) = self.of(source.id);
        let number = login.change(|login| {
            login.source_is(&source.config);
            login.number()
        });
        Ticket {
            login,
            errands,
            source,
            run,
            number,
        }
    }

    /// Before anything else is ordered for a source that has changed. Also if nobody has used it yet: a password that
    /// comes now has to know for which place it is.
    pub fn source_is(&mut self, source: &Source) {
        let (login, _) = self.of(source.id);
        login.change(|login| login.source_is(&source.config));
    }

    /// Works at once, whatever the keychain says about it and however long that takes.
    pub fn save(&mut self, source: SourceId, password: Secret, may_be_stored: bool) {
        let (login, errands) = self.of(source);
        let save = login.change(|login| login.given(password.clone(), may_be_stored));
        let _ = errands.send(self.order(&login, save, password));
    }

    pub fn store_again(&mut self, source: SourceId) {
        let (login, errands) = self.of(source);
        if let Some((save, password)) = login.change(|login| login.held()) {
            let _ = errands.send(self.order(&login, save, password));
        }
    }

    /// See [`Runtime::store_refused_password`](crate::Runtime::store_refused_password).
    pub fn store_refused(&mut self, source: SourceId, answer: oneshot::Sender<bool>) {
        let (_, errands) = self.of(source);
        let _ = errands.send(Errand::SaveRefused(answer));
    }

    /// For where the source leads now, in the order of the effects.
    fn order(&self, login: &Login, save: u64, password: Secret) -> Errand {
        let given_for = match login.look(|login| login.place().cloned()) {
            Some(place) => GivenFor::Known(place),
            None => GivenFor::AsStored(self.disk.leads_to(login.id)),
        };
        Errand::Save {
            save,
            given_for,
            password,
        }
    }

    pub fn answer(&mut self, source: SourceId, answer: PasswordAnswer) {
        let (login, _) = self.of(source);
        login.change(|login| login.answer(answer));
    }

    pub fn forget(&mut self, source: SourceId, may_be_stored: bool, when: Forget) {
        let (login, errands) = self.of(source);
        login.change(|login| login.forget(may_be_stored, when));
        let _ = errands.send(Errand::Forget(when));
    }

    /// Takes the source off the disk too.
    pub fn remove_source(&mut self, source: SourceId, leave_password: bool) {
        let (_, errands) = self.of(source);
        let _ = errands.send(Errand::RemoveSource { leave_password });
    }

    /// The one with which `of` connects, if `to` is the same login. Otherwise there is none.
    pub fn find(
        &mut self,
        of: &Source,
        to: &SourceConfig,
        answer: oneshot::Sender<Result<Option<Secret>, StoreError>>,
    ) {
        let (login, errands) = self.of(of.id);
        let found = match login.look(|login| login.for_another_try(of, to)) {
            Using::Keychain => {
                return drop(errands.send(Errand::Read(to.clone(), answer)));
            }
            Using::Held(password) | Using::Typed(password, _) => Some(password),
            Using::Nothing => None,
        };
        let _ = answer.send(Ok(found));
    }

    /// Returns once the keychain has answered for everything. Nobody may hold a ticket any more.
    pub async fn close(mut self) {
        self.logins.clear();
        while self.keychains.join_next().await.is_some() {}
    }

    fn of(&mut self, id: SourceId) -> (Arc<Login>, UnboundedSender<Errand>) {
        let found = self.logins.entry(id).or_insert_with(|| {
            let login = Arc::new(Login::new(id, self.news.clone()));
            let (errands, waiting) = mpsc::unbounded_channel();
            let keychain = Keychain {
                login: login.clone(),
                store: self.store.clone(),
                disk: self.disk.clone(),
                news: self.news.clone(),
                catalogs: self.catalogs.clone(),
            };
            self.keychains.spawn(keychain.work(waiting));
            (login, errands)
        });
        found.clone()
    }
}
