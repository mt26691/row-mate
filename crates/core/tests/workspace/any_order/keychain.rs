//! What the runtime and the keychain do with the passwords of one source. No password is here, only the login that each
//! one was given for. The real entry says it too, and the keychain hands it out for that login only.

use std::collections::{BTreeSet, VecDeque};

use tandem_core::*;

use super::always::login;

/// Host, port and role.
pub type Login = (String, u16, String);

/// `None` if nobody has to log in there.
pub fn login_of(source: &Source) -> Option<Login> {
    let (host, port, role) = login(source)?;
    Some((host.to_owned(), port, role.to_owned()))
}

#[derive(Default)]
pub struct Keychain {
    /// What the one entry of the source was given for.
    entry: Option<Login>,
    /// Where the source leads, as far as the runtime knows.
    place: Option<Login>,
    /// Where Google has moved it away from since somebody typed an address. Until it is taken along (T2012), the entry
    /// can still be for one of these, and the keychain hands out nothing.
    moved_from: BTreeSet<Login>,
    errands: VecDeque<Errand>,
    /// The keychain asks the human about it, and much can happen until it gets an answer.
    asks: Option<Errand>,
    /// What the workspace has not heard yet.
    news: VecDeque<SourceChange>,
    /// Counts what makes an older order to save worthless.
    saves: u64,
}

enum Errand {
    Save(u64, Login),
    Forget,
    Remove { leave_password: bool },
}

impl Keychain {
    pub fn holding(source: &Source) -> Self {
        let has_one = source.password == PasswordState::InKeychain;
        Self {
            entry: login_of(source).filter(|_| has_one),
            ..Self::default()
        }
    }

    /// The app ends. What the keychain was asked for did not happen, and nobody hears any news.
    pub fn restart(&mut self) {
        *self = Self {
            entry: self.entry.take(),
            moved_from: std::mem::take(&mut self.moved_from),
            ..Self::default()
        };
    }

    /// Whether the password there was given for somebody else.
    pub fn has_one_for_another(&self, login: &Login) -> bool {
        let given_for = self.entry.as_ref();
        given_for.is_some_and(|one| one != login && !self.moved_from.contains(one))
    }

    /// In the order of the commands, and before the effects of this one.
    pub fn leads_elsewhere(&mut self, from: Login, moved_by_google: bool) {
        if moved_by_google {
            self.moved_from.insert(from);
        } else {
            self.moved_from.clear();
        }
    }

    pub fn has_work(&self) -> bool {
        self.asks.is_some() || !self.errands.is_empty()
    }

    pub fn next_news(&self) -> Option<&SourceChange> {
        self.news.front()
    }

    /// The workspace has heard the next news, and took it or not.
    pub fn told(&mut self) {
        self.news.pop_front();
    }

    /// In the order of the effects.
    pub fn take(&mut self, effect: &Effect) {
        match effect {
            Effect::SaveSource(source) => self.source_is(source),
            Effect::ForgetPassword { .. } => {
                self.saves += 1;
                self.news.push_back(SourceChange::Forgotten);
                self.errands.push_back(Errand::Forget);
            }
            Effect::RemoveSource { leave_password, .. } => {
                let leave_password = *leave_password;
                self.errands.push_back(Errand::Remove { leave_password });
            }
            _ => {}
        }
    }

    pub fn source_is(&mut self, source: &Source) {
        let now = login_of(source);
        let other =
            |before: &Login| Some(before) != now.as_ref() && !self.moved_from.contains(before);
        if self.place.as_ref().is_some_and(other) {
            self.saves += 1;
        }
        self.place = now;
    }

    pub fn save(&mut self, given_for: Login) {
        self.saves += 1;
        self.errands.push_back(Errand::Save(self.saves, given_for));
    }

    /// The human wants it for this session only.
    pub fn take_out(&mut self) {
        self.saves += 1;
        self.errands.push_back(Errand::Forget);
    }

    /// Begins with the next thing, or ends the one that it has begun.
    pub fn work(&mut self, agrees: bool, disk_works: bool) {
        let Some(errand) = self.asks.take() else {
            self.asks = self.errands.pop_front().filter(|errand| match errand {
                Errand::Save(save, _) => *save == self.saves,
                Errand::Forget | Errand::Remove { .. } => true,
            });
            return;
        };
        match errand {
            Errand::Save(save, given_for) => {
                if agrees {
                    self.entry = Some(given_for);
                }
                if save == self.saves {
                    self.news.push_back(SourceChange::Password(match agrees {
                        true => PasswordState::InKeychain,
                        false => PasswordState::OnlyThisSession,
                    }));
                }
            }
            Errand::Forget if agrees => self.entry = None,
            Errand::Forget => {
                let left = self.entry.is_some();
                let left = left.then_some(SourceChange::PasswordLeftBehind);
                self.news.extend(left);
            }
            Errand::Remove { leave_password } => {
                let removed = match (leave_password || agrees, disk_works) {
                    (false, _) => Err(StoreError::KeychainRefused),
                    (true, false) => Err(StoreError::DiskFull),
                    (true, true) => Ok(()),
                };
                if agrees && !leave_password {
                    self.entry = None;
                    if removed.is_err() {
                        let gone = SourceChange::Password(PasswordState::NotGiven);
                        self.news.push_back(gone);
                    }
                }
                self.news.push_back(SourceChange::Removed(removed));
            }
        }
    }
}
