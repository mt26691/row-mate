//! What the disk has of the sources. The workspace knows whether the disk refused one, but only after it has answered,
//! and somebody can quit sooner.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};
use tandem_core::{Effect, GroupName, Source, SourceId, UnreadableSource, Workspace};

pub(super) struct SourcesOnDisk {
    has: HashMap<SourceId, Kept>,
    /// What the disk has not answered yet, in the order in which it will.
    asked: VecDeque<(SourceId, Kept)>,
    /// The keychain never got their password, because the disk had refused the source.
    without_password: HashSet<SourceId>,
}

struct Kept {
    /// `None` if this version cannot read it. Then only its group can change.
    source: Option<Arc<Source>>,
    group: Option<GroupName>,
}

impl Kept {
    /// Whether this is all that somebody typed or chose. What Tandem has written down about the password is not that.
    fn is(&self, source: &Source) -> bool {
        self.group == source.group
            && self.source.as_ref().is_some_and(|kept| {
                kept.name == source.name
                    && kept.environment == source.environment
                    && kept.config == source.config
            })
    }
}

impl From<&Arc<Source>> for Kept {
    fn from(source: &Arc<Source>) -> Self {
        Self {
            source: Some(source.clone()),
            group: source.group.clone(),
        }
    }
}

impl From<&UnreadableSource> for Kept {
    fn from(source: &UnreadableSource) -> Self {
        Self {
            source: None,
            group: source.group.clone(),
        }
    }
}

impl SourcesOnDisk {
    /// These were read from it.
    pub fn new(workspace: &Workspace) -> Self {
        let readable = workspace.sources().map(|one| (one.id, one.into()));
        let unreadable = workspace.unreadable_sources().iter();
        let unreadable = unreadable.map(|one| (one.id, one.into()));
        Self {
            has: readable.chain(unreadable).collect(),
            asked: VecDeque::new(),
            without_password: HashSet::new(),
        }
    }

    pub fn is_asked(&mut self, effects: &[Effect]) {
        for effect in effects {
            match effect {
                Effect::SaveSource(source) => self.asked.push_back((source.id, source.into())),
                Effect::SaveSources(sources) => {
                    let readable = sources.readable.iter();
                    let readable = readable.map(|one| (one.id, (&Arc::new(one.clone())).into()));
                    let unreadable = sources.unreadable.iter();
                    let unreadable = unreadable.map(|one| (one.id, one.into()));
                    self.asked.extend(readable.chain(unreadable));
                }
                _ => {}
            }
        }
    }

    pub fn has_answered(&mut self, source: SourceId, saved: bool) {
        let at = self.asked.iter().position(|(asked, _)| *asked == source);
        let Some((_, asked)) = at.and_then(|at| self.asked.remove(at)) else {
            return;
        };
        if saved {
            self.has.insert(source, asked);
        }
    }

    /// Whether it still has to answer about any of them.
    pub fn is_at_work(&self) -> bool {
        !self.asked.is_empty()
    }

    pub fn is_at_work_on(&self, source: SourceId) -> bool {
        self.asked.iter().any(|(asked, _)| *asked == source)
    }

    /// Those of which it does not have all that somebody typed or chose.
    pub fn lacks(&self, workspace: &Workspace) -> Vec<SourceId> {
        let has = |id: SourceId, is: &dyn Fn(&Kept) -> bool| self.has.get(&id).is_some_and(is);
        let readable = workspace.sources();
        let readable = readable.filter(|one| !has(one.id, &|kept| kept.is(one)));
        let unreadable = workspace.unreadable_sources().iter();
        let unreadable = unreadable.filter(|one| !has(one.id, &|kept| kept.group == one.group));
        let readable = readable.map(|one| one.id);
        readable.chain(unreadable.map(|one| one.id)).collect()
    }

    pub fn is_without_password(&mut self, source: SourceId, is_so: bool) {
        match is_so {
            true => self.without_password.insert(source),
            false => self.without_password.remove(&source),
        };
    }

    /// Whether the keychain can get it now. Says so once.
    pub fn takes_password(&mut self, source: SourceId) -> bool {
        self.without_password.remove(&source)
    }
}
