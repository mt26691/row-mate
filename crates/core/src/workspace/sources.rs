use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use super::{Workspace, done, note};
use crate::{
    AgentMode, Applied, CancelReason, Effect, Environment, Event, Forget, GivenFor, Hidden,
    InstanceAddress, PasswordAnswer, PasswordChange, PasswordQuestion, PasswordState, Rejection,
    Removal, Reply, Secret, SessionState, Source, SourceChange, SourceConfig, SourceId, StoreError,
    StoredSources, Timestamp,
};

impl Workspace {
    /// One that something new may happen to.
    pub(super) fn usable(&self, id: SourceId) -> Result<&Arc<Source>, Rejection> {
        let source = self.source(id).ok_or(Rejection::UnknownSource)?;
        self.not_going(id)?;
        Ok(source)
    }

    /// While a source is being removed, nothing else may save it. It would be there again afterwards.
    pub(super) fn not_going(&self, id: SourceId) -> Result<(), Rejection> {
        match self.removal(id) {
            Some(Removal::UnderWay) => Err(Rejection::TooLate),
            Some(Removal::Failed(_)) | None => Ok(()),
        }
    }

    pub(super) fn is_known(&self, id: SourceId) -> bool {
        self.sources.contains_key(&id) || self.unreadable.iter().any(|source| source.id == id)
    }

    pub(super) fn add_source(&mut self, source: Source, password: Option<Secret>) -> Applied {
        let id = source.id;
        let source = Arc::new(source);
        self.sources.insert(id, source.clone());
        self.not_stored.insert(id);
        let mut effects = vec![Effect::SaveSource(source)];
        effects.extend(password.map(|password| Effect::SavePassword {
            source: id,
            password,
            may_be_stored: false,
        }));
        Applied {
            reply: Reply::SourceAdded(id),
            ..done([Event::SourceAdded(id)], effects)
        }
    }

    pub(super) fn change_source(
        &mut self,
        id: SourceId,
        name: Hidden<String>,
        environment: Environment,
        config: SourceConfig,
        password: PasswordChange,
    ) -> Result<Applied, Rejection> {
        let old = self.usable(id)?.clone();
        let password = match (&old.config, &config) {
            (SourceConfig::Postgres(_), SourceConfig::Postgres(_)) => password,
            (SourceConfig::BigQuery(_), SourceConfig::BigQuery(_)) => match password {
                PasswordChange::Keep | PasswordChange::Forget => PasswordChange::Keep,
                PasswordChange::New(_) => return Err(Rejection::NeedsNoPassword),
            },
            (SourceConfig::Postgres(_), SourceConfig::BigQuery(_))
            | (SourceConfig::BigQuery(_), SourceConfig::Postgres(_)) => {
                return Err(Rejection::OtherKind);
            }
        };
        let config = old.config.typed_over(config);
        let mut applied = done(None, None);
        let now = Source {
            id,
            name,
            environment,
            config,
            password: old.password,
            group: old.group.clone(),
        };
        if let Some(source) = self.becomes(&old, now, password, &mut applied) {
            applied.effects.insert(0, Effect::SaveSource(source));
        }
        Ok(applied)
    }

    /// Checks all of them first, so that all are changed or none.
    pub(super) fn follow_instances(
        &mut self,
        to: &[InstanceAddress],
    ) -> Result<Applied, Rejection> {
        for to in to {
            self.followed(to)?;
        }
        let mut applied = done(None, None);
        let mut saved = BTreeSet::new();
        for to in to {
            let (old, config) = self.followed(to)?;
            let now = Source {
                config,
                ..Source::clone(&old)
            };
            let source = self.becomes(&old, now, PasswordChange::Keep, &mut applied);
            saved.extend(source.map(|source| source.id));
        }
        if !saved.is_empty() {
            let saved = saved.iter().map(|id| Source::clone(&self.sources[id]));
            let saved: Vec<_> = saved.collect();
            applied.effects.insert(0, Effect::SaveSources(saved.into()));
        }
        Ok(applied)
    }

    fn followed(&self, to: &InstanceAddress) -> Result<(Arc<Source>, SourceConfig), Rejection> {
        let source = self.usable(to.source)?;
        let config = match &source.config {
            SourceConfig::Postgres(config) => config.followed(to),
            // Its account and project are its place, and nobody moves them.
            SourceConfig::BigQuery(_) => None,
        };
        let config = config.ok_or(Rejection::OtherInstance)?;
        Ok((source.clone(), SourceConfig::Postgres(config)))
    }

    /// What follows from a change of `old`, except for saving it: returns the source for that, if it is wanted. The
    /// state of its password comes from `password`, and its kind is the same.
    fn becomes(
        &mut self,
        old: &Arc<Source>,
        now: Source,
        password: PasswordChange,
        applied: &mut Applied,
    ) -> Option<Arc<Source>> {
        let id = old.id;
        let goes_elsewhere = !old.config.is_same_place(&now.config);
        let is_same_login = old.config.is_same_login(&now.config);
        let needs_none = old.password == PasswordState::NotNeeded;
        let stays = needs_none || password == PasswordChange::Keep && is_same_login;
        let forgets = !needs_none && (password == PasswordChange::Forget || !is_same_login);
        let source = Arc::new(Source {
            password: match password {
                _ if stays => old.password,
                PasswordChange::New(_) => PasswordState::Saving,
                PasswordChange::Keep | PasswordChange::Forget => PasswordState::NotGiven,
            },
            ..now
        });
        let before = old.password;
        let is_different = source != *old;
        if is_different {
            self.sources.insert(id, source.clone());
            note(applied, Event::SourceChanged(id));
        }
        // What the disk refused can be tried again as it is.
        let to_save = (is_different || !self.is_saved(id)).then_some(source);
        if goes_elsewhere {
            // Whoever answers now has read the new host in the form, and the run would still go to the old one.
            self.do_not_connect(id, applied);
            let on_it = self.tabs.iter().filter(|tab| tab.source == id);
            self.behind.extend(on_it.map(|tab| tab.id));
        }
        if goes_elsewhere || password != PasswordChange::Keep {
            self.sessions_are_outdated(id, applied);
        }
        if forgets {
            let when = match password {
                PasswordChange::Forget => Forget::Now,
                PasswordChange::Keep | PasswordChange::New(_) => Forget::OnceSaved,
            };
            self.forget_password(id, before, when, applied);
        }
        if let PasswordChange::New(password) = password {
            // What is known of the one before, the runtime has just heard.
            let may_be_stored = !forgets && self.may_be_stored(id, before);
            self.save_password(id, password, may_be_stored, applied);
        }
        self.adjust_to(id, (old.environment, &old.config), applied);
        to_save
    }

    /// Also if there seems to be none: one can be on its way, and what is told about it must not count for the next one.
    fn forget_password(
        &mut self,
        source: SourceId,
        state: PasswordState,
        when: Forget,
        applied: &mut Applied,
    ) {
        let was_left = self.left_passwords.remove(&source);
        if was_left {
            note(applied, Event::SourceChanged(source));
        }
        *self.forgetting.entry(source).or_default() += 1;
        applied.effects.push(Effect::ForgetPassword {
            source,
            may_be_stored: was_left
                || matches!(state, PasswordState::InKeychain | PasswordState::Saving),
            when,
        });
    }

    /// Not with [`PasswordState::Saving`]: what became of that one, the runtime knows better.
    fn may_be_stored(&self, source: SourceId, state: PasswordState) -> bool {
        self.left_passwords.contains(&source) || state == PasswordState::InKeychain
    }

    fn sessions_are_outdated(&mut self, source: SourceId, applied: &mut Applied) {
        for tab in self.tabs.iter().filter(|tab| tab.source == source) {
            if let Some(session) = self.sessions.get_mut(&tab.id)
                && *session != SessionState::Outdated
            {
                *session = SessionState::Outdated;
                note(applied, Event::TabChanged(tab.id));
            }
        }
    }

    // ------------------------------------------------------------ passwords

    pub(super) fn set_password(
        &mut self,
        id: SourceId,
        password: Secret,
    ) -> Result<Applied, Rejection> {
        let before = self.usable(id)?.password;
        let may_be_stored = self.may_be_stored(id, before);
        // First, because it refuses a source that needs none.
        let mut applied = done(self.set_password_state(id, PasswordState::Saving)?, None);
        self.save_password(id, password, may_be_stored, &mut applied);
        Ok(applied)
    }

    /// What waits for a password goes on with this one.
    fn save_password(
        &mut self,
        source: SourceId,
        password: Secret,
        may_be_stored: bool,
        applied: &mut Applied,
    ) {
        applied.effects.push(Effect::SavePassword {
            source,
            password,
            may_be_stored,
        });
        if let Some(question) = self.questions.get_mut(&source) {
            if !question.answered {
                question.answered = true;
                note(applied, Event::SourceChanged(source));
            }
            applied.effects.push(Effect::AnswerPassword {
                source,
                answer: PasswordAnswer::AskKeychainAgain,
            });
        }
    }

    pub(super) fn store_password(&mut self, id: SourceId) -> Result<Applied, Rejection> {
        match self.usable(id)?.password {
            PasswordState::OnlyThisSession | PasswordState::OnlyThisSessionByChoice => {
                let event = self.set_password_state(id, PasswordState::Saving)?;
                Ok(done(event, [Effect::StorePassword { source: id }]))
            }
            PasswordState::Saving | PasswordState::InKeychain => Ok(done(None, None)),
            PasswordState::NotGiven => Err(Rejection::TooLate),
            PasswordState::NotNeeded => Err(Rejection::NeedsNoPassword),
        }
    }

    pub(super) fn answer_password(
        &mut self,
        id: SourceId,
        answer: PasswordAnswer,
    ) -> Result<Applied, Rejection> {
        self.usable(id)?;
        let question = self.questions.get_mut(&id).ok_or(Rejection::TooLate)?;
        if question.answered {
            return Err(Rejection::TooLate);
        }
        let mut applied = done([Event::SourceChanged(id)], None);
        if answer == PasswordAnswer::DoNotConnect {
            self.do_not_connect(id, &mut applied);
        } else {
            question.answered = true;
            applied
                .effects
                .push(Effect::AnswerPassword { source: id, answer });
        }
        Ok(applied)
    }

    /// Ends the question, if there is one. The runtime ends the runs that wait for it.
    fn do_not_connect(&mut self, source: SourceId, applied: &mut Applied) {
        if self.questions.remove(&source).is_some() {
            note(applied, Event::SourceChanged(source));
            applied.effects.push(Effect::AnswerPassword {
                source,
                answer: PasswordAnswer::DoNotConnect,
            });
        }
    }

    /// Returns the event if this is news. A source that needs no password never learns of one, and no other source ever
    /// needs none.
    fn set_password_state(
        &mut self,
        id: SourceId,
        state: PasswordState,
    ) -> Result<Option<Event>, Rejection> {
        let source = self.sources.get_mut(&id).ok_or(Rejection::UnknownSource)?;
        if source.password == state {
            return Ok(None);
        }
        let needs_none = |state| state == PasswordState::NotNeeded;
        if needs_none(state) || needs_none(source.password) {
            return Err(Rejection::NeedsNoPassword);
        }
        Arc::make_mut(source).password = state;
        Ok(Some(Event::SourceChanged(id)))
    }

    // ------------------------------------------------------------ removing

    pub(super) fn remove_source(
        &mut self,
        id: SourceId,
        leave_password: bool,
        now: Timestamp,
    ) -> Result<Applied, Rejection> {
        if !self.is_known(id) {
            return Err(Rejection::UnknownSource);
        }
        if self.not_going(id).is_err() {
            return Ok(done(None, None));
        }
        // The keychain can ask the human first, and if the app ends before they answer, the source is there again. An error
        // means that nothing is known, and then it is off already.
        let _ = self.change_policy(id, |policy| {
            policy.mode = AgentMode::Off;
            policy.for_production = false;
        });
        self.removals.insert(id, Removal::UnderWay);
        let mut applied = done([Event::SourceChanged(id)], None);
        self.nobody_checks(id, &mut applied);
        self.do_not_connect(id, &mut applied);
        let on_it = self.runs.values().filter(|run| run.source == id);
        let on_it: Vec<_> = on_it.map(|run| run.id).collect();
        for run in on_it {
            // Its rows stay. They are still true, and the source may stay as well.
            self.stop(run, CancelReason::SourceChanged, now, &mut applied);
        }
        let tabs = self.tabs.iter().filter(|tab| tab.source == id);
        applied
            .effects
            .extend(tabs.map(|tab| Effect::EndSession { tab: tab.id }));
        // Where there never was one, a keychain that refuses must not keep the source.
        let needs_none = |source: &Arc<Source>| source.password == PasswordState::NotNeeded;
        applied.effects.push(Effect::RemoveSource {
            source: id,
            leave_password: leave_password || self.source(id).is_some_and(needs_none),
        });
        Ok(applied)
    }

    fn source_is_removed(
        &mut self,
        id: SourceId,
        removed: Result<(), StoreError>,
    ) -> Result<Applied, Rejection> {
        if self.removal(id) != Some(Removal::UnderWay) {
            return Err(Rejection::TooLate);
        }
        let goes_without = self.going_without.remove(&id);
        if let Err(error) = removed {
            self.removals.insert(id, Removal::Failed(error));
            // It stays, and what changed meanwhile was not saved.
            let save = self.source(id).cloned().map(Effect::SaveSource);
            return Ok(done([Event::SourceChanged(id)], save));
        }
        self.removals.remove(&id);
        self.questions.remove(&id);
        self.unsaved.remove(&id);
        self.not_stored.remove(&id);
        self.forgetting.remove(&id);
        self.stored_as.remove(&id);
        self.being_saved.remove(&id);
        if !goes_without {
            self.left_passwords.remove(&id);
        }
        self.sources.remove(&id);
        self.forget_policy(id);
        self.unreadable.retain(|source| source.id != id);
        Ok(done([Event::SourceRemoved(id)], None))
    }

    // ------------------------------------------------------------ what the runtime learned

    pub(super) fn source_changed(
        &mut self,
        id: SourceId,
        change: SourceChange,
    ) -> Result<Applied, Rejection> {
        if !self.is_known(id) {
            return Err(Rejection::UnknownSource);
        }
        match change {
            SourceChange::Password(_)
            | SourceChange::Question(_)
            | SourceChange::PasswordLeftBehind
                if self.forgetting.contains_key(&id) =>
            {
                Err(Rejection::TooLate)
            }
            SourceChange::Password(state) => self.password_is(id, state),
            SourceChange::Forgotten => self.password_is_forgotten(id),
            SourceChange::PasswordLeftBehind
                if self
                    .source(id)
                    .is_some_and(|source| source.password == PasswordState::NotNeeded) =>
            {
                Err(Rejection::NeedsNoPassword)
            }
            SourceChange::PasswordLeftBehind => {
                if self.removal(id) == Some(Removal::UnderWay) {
                    self.going_without.insert(id);
                }
                let news = self.left_passwords.insert(id);
                Ok(done(news.then_some(Event::SourceChanged(id)), None))
            }
            SourceChange::Saved(saved) => Ok(self.source_is_saved(id, saved)),
            SourceChange::Question(question) => self.password_is_asked(id, question),
            SourceChange::Removed(removed) => self.source_is_removed(id, removed),
            SourceChange::MaskedColumns { order, found } => self.masked_are_found(id, order, found),
        }
    }

    /// The source is stored again, or the next start would believe what was true before. But not while it is removed: it
    /// would come back.
    fn password_is(&mut self, id: SourceId, state: PasswordState) -> Result<Applied, Rejection> {
        let event = self.set_password_state(id, state)?;
        let changed = event.and(self.usable(id).ok()).cloned();
        let mut applied = done(event, changed.map(Effect::SaveSource));
        let is_tried_again = match state {
            // There is one entry for each source, and now it is this one.
            PasswordState::InKeychain => true,
            // The runtime takes it out now, and says so if it stays once more.
            PasswordState::OnlyThisSessionByChoice => true,
            PasswordState::NotGiven
            | PasswordState::Saving
            | PasswordState::OnlyThisSession
            | PasswordState::NotNeeded => false,
        };
        if is_tried_again && self.left_passwords.remove(&id) {
            note(&mut applied, Event::SourceChanged(id));
        }
        Ok(applied)
    }

    fn password_is_forgotten(&mut self, id: SourceId) -> Result<Applied, Rejection> {
        let left = self.forgetting.get_mut(&id).ok_or(Rejection::TooLate)?;
        *left -= 1;
        if *left == 0 {
            self.forgetting.remove(&id);
        }
        Ok(done(None, None))
    }

    /// Notes what somebody is told to save. Says whether there is something.
    pub(super) fn are_sources_saved(&mut self, effects: &[Effect]) -> bool {
        let mut all = Vec::new();
        for effect in effects {
            match effect {
                Effect::SaveSource(source) => all.push((source.id, GivenFor::of(source))),
                Effect::SaveSources(sources) => {
                    let readable = sources.readable.iter();
                    all.extend(readable.map(|source| (source.id, GivenFor::of(source))));
                }
                _ => {}
            }
        }
        let is_something = !all.is_empty();
        for (id, source) in all {
            self.being_saved.entry(id).or_default().push_back(source);
        }
        is_something
    }

    /// Those that the disk has refused. Nobody else tries that again.
    pub(super) fn save_sources_again(&mut self, sources: &[SourceId]) -> Applied {
        let is_wanted = |id: SourceId| sources.contains(&id) && self.not_going(id).is_ok();
        let readable = self.sources.values().filter(|one| is_wanted(one.id));
        let mut applied = done(None, None);
        applied
            .effects
            .extend(readable.cloned().map(Effect::SaveSource));
        let unreadable = self.unreadable.iter().filter(|one| is_wanted(one.id));
        let unreadable: Vec<_> = unreadable.cloned().collect();
        if !unreadable.is_empty() {
            applied.effects.push(Effect::SaveSources(StoredSources {
                readable: Vec::new(),
                unreadable,
            }));
        }
        applied
    }

    fn source_is_saved(&mut self, id: SourceId, saved: bool) -> Applied {
        let asked = self.being_saved.get_mut(&id);
        if let Some(source) = asked.and_then(VecDeque::pop_front) {
            if saved {
                self.stored_as.insert(id, source);
            }
            self.compare_with_disk();
        }
        let news = if saved {
            self.not_stored.remove(&id);
            self.unsaved.remove(&id)
        } else {
            self.unsaved.insert(id)
        };
        done(news.then_some(Event::SourceChanged(id)), None)
    }

    fn password_is_asked(
        &mut self,
        id: SourceId,
        question: Option<PasswordQuestion>,
    ) -> Result<Applied, Rejection> {
        self.source(id).ok_or(Rejection::UnknownSource)?;
        let run = question.as_ref().and_then(|question| question.run);
        if run.is_some_and(|run| !self.runs.contains_key(&run)) {
            return Err(Rejection::UnknownRun);
        }
        if self.password_question(id) == question.as_ref() {
            return Ok(done(None, None));
        }
        match question {
            Some(question) => drop(self.questions.insert(id, question)),
            None => drop(self.questions.remove(&id)),
        }
        Ok(done([Event::SourceChanged(id)], None))
    }
}
