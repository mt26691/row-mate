//! What is known about the password of one source, who waits for it, and what the human is asked. Nothing here waits
//! itself.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tandem_core::{
    CancelReason, Forget, KeepPassword, PasswordAnswer, PasswordNeed, PasswordQuestion,
    PasswordState, RunEnd, RunError, RunId, Secret, Source, SourceChange, SourceConfig, SourceId,
};
use tokio::sync::watch;

use crate::news::News;

/// The [`State`] of a source, for all that wait for its password.
pub(super) struct Login {
    pub id: SourceId,
    state: Mutex<State>,
    changed: watch::Sender<()>,
    news: News,
}

impl Login {
    pub fn new(id: SourceId, news: News) -> Self {
        Self {
            id,
            state: Mutex::default(),
            changed: watch::Sender::new(()),
            news,
        }
    }

    /// For a moment only. Tells the interface what follows from it, and wakes everybody who waits.
    pub fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.lock();
        let result = change(&mut state);
        state.settle();
        // Before anybody else can change something, or the last thing that is told is not the last that happened.
        for news in state.news.drain(..) {
            self.news.about(self.id, news);
        }
        drop(state);
        self.changed.send_replace(());
        result
    }

    /// For something that changes nobody else's turn.
    pub fn look<T>(&self, look: impl FnOnce(&State) -> T) -> T {
        look(&self.lock())
    }

    /// Returns as soon as there is something. Looks again after each change.
    pub async fn when<T>(&self, mut met: impl FnMut(&mut State) -> Option<T>) -> T {
        let mut changed = self.changed.subscribe();
        loop {
            if let Some(met) = met(&mut self.lock()) {
                return met;
            }
            // The only error is that the sender is gone, and that is `self`.
            let _ = changed.changed().await;
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Why something that waited for a connection gets none.
#[derive(Clone, Debug)]
pub(crate) enum NotConnected {
    Failed(RunError),
    /// Nothing was sent.
    Ended(CancelReason),
}

impl From<RunError> for NotConnected {
    fn from(error: RunError) -> Self {
        Self::Failed(error)
    }
}

impl From<NotConnected> for RunEnd {
    fn from(why: NotConnected) -> Self {
        match why {
            NotConnected::Failed(error) => Self::Failed(error),
            NotConnected::Ended(reason) => Self::Cancelled(reason),
        }
    }
}

/// Who tries to connect now, and with what.
pub(super) struct Turn {
    /// What is learned with an older one says nothing about the newest password.
    pub version: u64,
    pub using: Using,
}

#[derive(Clone)]
pub(super) enum Using {
    /// The connector looks for one itself, such as in `.pgpass`.
    Nothing,
    Held(Secret),
    /// An answer of the human. The server has not seen it yet.
    Typed(Secret, KeepPassword),
    Keychain,
}

#[derive(Default)]
pub(super) struct State {
    /// Where the source leads now. Every password here is for that place.
    place: Option<SourceConfig>,
    held: Option<Secret>,
    /// The one that the keychain never got, because the disk had refused the source. The keychain gets a password only if
    /// the last thing that the human said about it was to keep it, so this goes with the next thing that they say.
    refused: Option<(SourceConfig, Secret)>,
    /// An answer that no server has seen yet. It waits for the next one who tries if the first one was cancelled, or if
    /// the server had no room for it.
    typed: Option<(Secret, KeepPassword)>,
    /// What the keychain has is not wanted any more, or it has none. From then on, everything that goes there comes
    /// through here and is held.
    keychain_is_out: bool,
    /// It may have one for this source, as far as is known.
    pub may_be_stored: bool,
    /// How many orders to take it out of the keychain are still to come. Only the last one says whether it is still there.
    pub forgets: usize,
    /// What the keychain has is for another login than the source has now. It goes when the disk has the source with the
    /// new one: until then, the next start has the old login and looks for it. With the newest order to save that there
    /// was at the time, because one can still be on its way.
    moved: Option<u64>,
    /// Counts what makes an older order to save a password worthless.
    saves: u64,
    /// The newest order that was there when the human typed another password. It is worthless too, but nothing follows it
    /// before a server has taken that one.
    given_up: u64,
    /// Grows whenever the next try can end in another way than the last one.
    version: u64,
    /// The server has let somebody in with this version. Until then only one tries at a time: ten runs with a wrong
    /// password would be ten wrong passwords, and a server or a keychain may count them.
    is_proven: bool,
    trying: Option<u64>,
    question: Option<Question>,
    /// In the order in which they were started.
    waiting: BTreeMap<u64, Waiting>,
    next: u64,
    /// The human does not want to connect for anything that was started before this one.
    declined: u64,
    /// What the interface was told last.
    told: Option<PasswordQuestion>,
    /// It may believe something else by now, because it answered or forgot something itself.
    tell_again: bool,
    news: Vec<SourceChange>,
}

struct Question {
    why: PasswordNeed,
    /// The one in whose tab it stands. It moves only when that one is gone.
    at: u64,
    answered: bool,
}

struct Waiting {
    run: Option<RunId>,
    source: Arc<Source>,
    /// It has its turn.
    is_at_work: bool,
    end: Option<NotConnected>,
}

impl State {
    // ------------------------------------------------------------ from the workspace

    /// The source as it is now. At another place, nothing of what was given for the old one is used any more, whatever
    /// else the workspace says about it.
    pub fn source_is(&mut self, config: &SourceConfig) {
        let before = self.place.replace(config.clone());
        if before.is_some_and(|before| !before.is_same_login(config)) {
            self.moved = Some(self.saves);
            self.drop_password();
        }
    }

    /// `None` if nobody has used the source since the start.
    pub fn place(&self) -> Option<&SourceConfig> {
        self.place.as_ref()
    }

    pub fn number(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// One that was typed into a form. It counts at once, without asking the server. If a question is open, its answer
    /// comes too. Returns the number of the order to save it.
    pub fn given(&mut self, password: Secret, may_be_stored: bool) -> u64 {
        self.may_be_stored |= may_be_stored;
        self.is_new();
        self.held = Some(password);
        self.typed = None;
        self.keychain_is_out = true;
        self.order_to_save()
    }

    /// For another try with the keychain.
    pub fn held(&mut self) -> Option<(u64, Secret)> {
        let held = self.held.clone();
        if held.is_none() {
            self.password_is(PasswordState::NotGiven);
        }
        held.map(|held| (self.order_to_save(), held))
    }

    /// Without a question, it is the answer to one that has settled itself meanwhile.
    pub fn answer(&mut self, answer: PasswordAnswer) {
        self.tell_again = true;
        let Some(question) = &mut self.question else {
            return;
        };
        match answer {
            PasswordAnswer::DoNotConnect => {
                self.declined = self.next;
                self.question = None;
                self.typed = None;
            }
            // Another password came first, and it is being tried.
            _ if question.answered => {}
            PasswordAnswer::Use { password, keep } => {
                question.answered = true;
                self.refused = None;
                self.given_up = self.saves;
                self.typed = Some((password, keep));
                self.is_new();
            }
            PasswordAnswer::AskKeychainAgain => {
                question.answered = true;
                // What it gave before was refused.
                if !self.keychain_is_out {
                    self.held = None;
                }
                self.is_new();
            }
        }
    }

    pub fn forget(&mut self, may_be_stored: bool, when: Forget) {
        self.moved = match when {
            Forget::Now => None,
            Forget::OnceSaved => Some(self.saves),
        };
        self.drop_password();
        self.may_be_stored |= may_be_stored;
        self.forgets += 1;
        self.news.push(SourceChange::Forgotten);
    }

    pub fn has_moved(&self) -> bool {
        self.moved.is_some()
    }

    /// The keychain has none of this source any more.
    pub fn is_out(&mut self) {
        self.may_be_stored = false;
        self.moved = None;
    }

    /// It does not exist any more.
    pub fn is_gone(&mut self) {
        self.moved = None;
        self.drop_password();
        self.declined = self.next;
    }

    fn drop_password(&mut self) {
        self.is_new();
        self.held = None;
        self.typed = None;
        self.keychain_is_out = true;
        self.order_to_save();
        // Those who wait try without one, and then it is asked for again.
        self.question = None;
        self.tell_again = true;
    }

    /// The next one tries it, and need not wait for somebody who still tries the old one.
    fn is_new(&mut self) {
        self.version += 1;
        self.is_proven = false;
        self.trying = None;
    }

    /// The number that only the newest one has. Whatever was ordered before is worthless from now on.
    fn order_to_save(&mut self) -> u64 {
        self.refused = None;
        self.saves += 1;
        self.saves
    }

    // ------------------------------------------------------------ those who wait

    pub fn wait(&mut self, number: u64, source: Arc<Source>, run: Option<RunId>) {
        let waiting = Waiting {
            run,
            source,
            is_at_work: false,
            end: None,
        };
        self.waiting.insert(number, waiting);
    }

    pub fn leave(&mut self, number: u64) {
        self.rest(number);
        self.waiting.remove(&number);
    }

    /// `None` as long as somebody else tries, or the human is asked.
    pub fn turn(&mut self, number: u64) -> Option<Result<Turn, NotConnected>> {
        if let Some(end) = self.ended(number) {
            return Some(Err(end));
        }
        let source = self.waiting.get(&number)?.source.clone();
        if self.question.as_ref().is_some_and(|one| !one.answered) {
            return None;
        }
        if !self.is_proven {
            // The one at whose tab the question stood, or the next one if that is gone.
            let mut free = self.waiting.iter().filter(|(_, one)| !one.is_at_work);
            let is_first = free.next().is_some_and(|(first, _)| *first == number);
            if self.trying.is_some() || !is_first {
                return None;
            }
            self.trying = Some(number);
        }
        self.waiting.get_mut(&number)?.is_at_work = true;
        let using = match (&self.typed, &self.held) {
            (Some((password, keep)), _) => Using::Typed(password.clone(), *keep),
            (None, Some(password)) => Using::Held(password.clone()),
            (None, None) if self.is_in_keychain(&source) => {
                // Also if it is not handed over.
                self.may_be_stored = true;
                Using::Keychain
            }
            (None, None) => Using::Nothing,
        };
        Some(Ok(Turn {
            version: self.version,
            using,
        }))
    }

    /// Whoever is connecting hears this too.
    pub fn ended(&mut self, number: u64) -> Option<NotConnected> {
        if number <= self.declined {
            return Some(NotConnected::Ended(CancelReason::NoPassword));
        }
        let waiting = self.waiting.get_mut(&number)?;
        // Also if the password is still right there, because Google has named another address for the same instance.
        let to = waiting.source.config.password_login();
        if self
            .place
            .as_ref()
            .is_some_and(|place| place.password_login() != to)
        {
            // Its password is forgotten, or the human would be asked about a server that the source does not name.
            return Some(NotConnected::Ended(CancelReason::SourceChanged));
        }
        waiting.end.take()
    }

    pub fn is_outdated(&self, version: u64) -> bool {
        self.version != version
    }

    /// Nobody tries any more. Whether anything came of it is for others to say.
    pub fn rest(&mut self, number: u64) {
        if let Some(waiting) = self.waiting.get_mut(&number) {
            waiting.is_at_work = false;
        }
        if self.trying == Some(number) {
            self.trying = None;
        }
    }

    /// With this password, if one was sent.
    pub fn connected(
        &mut self,
        number: u64,
        turn: &Turn,
        sent: Option<Secret>,
    ) -> Option<AfterTyping> {
        self.rest(number);
        if self.is_outdated(turn.version) {
            return None;
        }
        self.is_proven = true;
        self.question = None;
        self.typed = None;
        // Nobody asks the keychain twice.
        self.held = sent.clone();
        let Using::Typed(_, keep) = turn.using else {
            return None;
        };
        self.keychain_is_out = true;
        let save = self.order_to_save();
        match keep {
            KeepPassword::InKeychain => {
                self.password_is(PasswordState::Saving);
                sent.map(|password| AfterTyping::Save(save, password))
            }
            KeepPassword::ThisSession => {
                self.password_is(PasswordState::OnlyThisSessionByChoice);
                self.forgets += 1;
                // The answer is about this login. What is there for the old one waits for the disk.
                Some(AfterTyping::Forget(match self.moved {
                    Some(_) => Forget::OnceSaved,
                    None => Forget::Now,
                }))
            }
        }
    }

    /// The server or the keychain said no, or both have none.
    pub fn refused(&mut self, number: u64, turn: &Turn, why: PasswordNeed) {
        self.rest(number);
        if self.is_outdated(turn.version) {
            return;
        }
        self.is_proven = false;
        self.typed = None;
        // Somebody who tried at the same time was faster.
        if self.question.as_ref().is_some_and(|one| !one.answered) {
            return;
        }
        let first = self.waiting.keys().next().copied().unwrap_or(number);
        let at = self.question.take().map_or(first, |question| question.at);
        self.question = Some(Question {
            why,
            at,
            answered: false,
        });
    }

    /// No password helps against this. Those who waited for the same connection would only hear it later, one after the
    /// other.
    pub fn failed(&mut self, number: u64, turn: &Turn, error: &RunError) {
        let was_alone = self.trying == Some(number);
        self.rest(number);
        if !was_alone || self.is_outdated(turn.version) || *error == RunError::Broken {
            return;
        }
        let Some(config) = self
            .waiting
            .get(&number)
            .map(|one| one.source.config.clone())
        else {
            return;
        };
        for (_, other) in self.waiting.iter_mut().filter(|(one, _)| **one != number) {
            if other.source.config == config {
                other.end = Some(NotConnected::Failed(error.clone()));
            }
        }
        self.question = None;
    }

    // ------------------------------------------------------------ the keychain

    pub fn is_in_keychain(&self, source: &Source) -> bool {
        source.password == PasswordState::InKeychain && !self.keychain_is_out
    }

    /// Somebody removed it there, and whoever looks at the source should know.
    pub fn keychain_has_none(&mut self, version: u64) {
        self.may_be_stored = false;
        if !self.is_outdated(version) {
            self.keychain_is_out = true;
            self.password_is(PasswordState::NotGiven);
        }
    }

    fn is_newest(&self, save: u64) -> bool {
        self.saves == save
    }

    /// Before the keychain is asked. Otherwise an older one that it has stays there.
    pub fn is_to_be_stored(&mut self, save: u64) -> bool {
        let is_wanted = self.is_wanted(save);
        if !is_wanted && self.is_newest(save) {
            self.stays_behind();
        }
        is_wanted
    }

    /// Whether this is still the password that the human wants to keep. Says what the source has now if it is not, and if
    /// no newer order will say it.
    fn is_wanted(&mut self, save: u64) -> bool {
        let is_given_up = self.given_up == save;
        if is_given_up && self.is_newest(save) {
            // The server had refused it, or nobody would have been asked for another one.
            self.held = None;
            self.password_is(PasswordState::NotGiven);
        }
        self.is_newest(save) && !is_given_up
    }

    /// Returns whether the keychain has to let go of it again, because the human has said something else while it went in.
    /// Not only if nothing newer was ordered: the disk or the keychain can refuse that.
    ///
    /// Nobody asks about an older one any more, and its answer would be taken for that of the newer one.
    pub fn saved(&mut self, save: u64, state: PasswordState) -> bool {
        let is_stored = state == PasswordState::InKeychain;
        self.may_be_stored |= is_stored;
        let is_for_the_old_login = self.moved.is_some_and(|newest| save <= newest);
        if is_stored && !is_for_the_old_login {
            self.moved = None;
        }
        let is_wanted = self.is_wanted(save);
        if is_wanted {
            self.password_is(state);
        }
        if !is_stored && self.is_newest(save) {
            self.stays_behind();
        }
        is_stored && !is_wanted && !is_for_the_old_login
    }

    /// The disk does not have the source, so the keychain was not asked.
    pub fn waits_for_the_disk(&mut self, save: u64, given_for: SourceConfig, password: Secret) {
        if self.is_wanted(save) {
            self.refused = Some((given_for, password));
            self.password_is(PasswordState::OnlyThisSession);
        }
    }

    /// The disk may have the source now.
    pub fn try_refused(&mut self) -> Option<(u64, SourceConfig, Secret)> {
        let (given_for, password) = self.refused.take()?;
        self.password_is(PasswordState::Saving);
        Some((self.order_to_save(), given_for, password))
    }

    /// Somebody wants the source to go. Whatever comes of that, they do not want its password to be kept.
    pub fn is_not_wanted(&mut self) {
        self.refused = None;
    }

    pub fn was_taken_out(&mut self, is_out: bool) {
        if is_out {
            self.is_out();
        } else if self.forgets == 0 {
            // Nobody asks the human for the same thing twice.
            self.moved = None;
            self.stays_behind();
        }
    }

    /// The keychain has an older one that nobody reads any more, and nothing that was ordered takes it out.
    fn stays_behind(&mut self) {
        if self.may_be_stored && self.moved.is_none() {
            self.news.push(SourceChange::PasswordLeftBehind);
        }
    }

    /// The source stays, but the keychain has let go of its password already.
    pub fn only_the_password_is_gone(&mut self) {
        self.keychain_is_out = true;
        let state = match self.held {
            Some(_) => PasswordState::OnlyThisSession,
            None => PasswordState::NotGiven,
        };
        self.password_is(state);
    }

    /// For a test of the source as it will be: a password only goes where it has been before.
    pub fn for_another_try(&self, of: &Source, to: &SourceConfig) -> Using {
        // What is held can be for the address that Google names now, while `of` and `to` still have the one before.
        let is_left = |place: &SourceConfig| place.password_login() != to.password_login();
        if !of.config.is_same_login(to) || self.place.as_ref().is_some_and(is_left) {
            return Using::Nothing;
        }
        match &self.held {
            Some(password) => Using::Held(password.clone()),
            None if self.is_in_keychain(of) => Using::Keychain,
            None => Using::Nothing,
        }
    }

    // ------------------------------------------------------------ what the interface hears

    fn password_is(&mut self, state: PasswordState) {
        self.news.push(SourceChange::Password(state));
    }

    fn settle(&mut self) {
        let Some(first) = self.waiting.keys().next().copied() else {
            self.question = None;
            return self.tell(None);
        };
        let Some(question) = &mut self.question else {
            return self.tell(None);
        };
        if !self.waiting.contains_key(&question.at) {
            question.at = first;
        }
        let now = PasswordQuestion {
            why: question.why.clone(),
            run: self.waiting.get(&question.at).and_then(|one| one.run),
            answered: question.answered,
        };
        self.tell(Some(now));
    }

    fn tell(&mut self, now: Option<PasswordQuestion>) {
        if self.tell_again || self.told != now {
            self.tell_again = false;
            self.told = now.clone();
            self.news.push(SourceChange::Question(now));
        }
    }
}

/// What is to be done in the keychain after the server has taken what was typed.
pub(super) enum AfterTyping {
    Save(u64, Secret),
    Forget(Forget),
}
