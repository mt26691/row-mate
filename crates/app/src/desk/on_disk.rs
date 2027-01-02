//! What the disk has of the sources. The workspace knows whether the disk refused one, but only after it has answered,
//! and somebody can quit sooner.

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};
use tandem_core::{Effect, Source, SourceId};

pub(super) struct SourcesOnDisk {
    has: HashMap<SourceId, Arc<Source>>,
    /// What the disk has not answered yet, in the order in which it will. `None` for a source that this version cannot
    /// read.
    asked: VecDeque<(SourceId, Option<Arc<Source>>)>,
}

impl SourcesOnDisk {
    /// These were read from it.
    pub fn new<'a>(sources: impl Iterator<Item = &'a Arc<Source>>) -> Self {
        Self {
            has: sources.map(|source| (source.id, source.clone())).collect(),
            asked: VecDeque::new(),
        }
    }

    pub fn is_asked(&mut self, effects: &[Effect]) {
        for effect in effects {
            match effect {
                Effect::SaveSource(source) => {
                    self.asked.push_back((source.id, Some(source.clone())));
                }
                Effect::SaveSources(sources) => {
                    let readable = sources.readable.iter();
                    let readable = readable.map(|one| (one.id, Some(Arc::new(one.clone()))));
                    let unreadable = sources.unreadable.iter().map(|one| (one.id, None));
                    self.asked.extend(readable.chain(unreadable));
                }
                _ => {}
            }
        }
    }

    pub fn has_answered(&mut self, source: SourceId, saved: bool) {
        let at = self.asked.iter().position(|(asked, _)| *asked == source);
        let Some((_, Some(asked))) = at.and_then(|at| self.asked.remove(at)) else {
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

    /// Whether it has all that somebody typed or chose. What Tandem has written down about the password is not that.
    pub fn has(&self, source: &Source) -> bool {
        self.has.get(&source.id).is_some_and(|has| {
            has.name == source.name
                && has.environment == source.environment
                && has.config == source.config
                && has.group == source.group
        })
    }
}
