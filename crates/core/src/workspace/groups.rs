use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{Workspace, done};
use crate::{Applied, Effect, Event, GroupName, Rejection, Source, SourceId, StoredSources};

impl Workspace {
    pub(super) fn set_group(
        &mut self,
        sources: &[SourceId],
        group: Option<GroupName>,
    ) -> Result<Applied, Rejection> {
        for &id in sources {
            if !self.is_known(id) {
                return Err(Rejection::UnknownSource);
            }
            self.not_going(id)?;
        }
        let group = group.map(|group| self.as_spelled(group, sources));
        Ok(self.put_into(sources, group))
    }

    pub(super) fn rename_group(
        &mut self,
        from: &GroupName,
        to: GroupName,
    ) -> Result<Applied, Rejection> {
        let sources = self.in_group(from);
        if sources.is_empty() {
            return Err(Rejection::UnknownGroup);
        }
        for &id in &sources {
            self.not_going(id)?;
        }
        let joins = !to.is_same(from) && !self.in_group(&to).is_empty();
        let to = self.as_spelled(to, &sources);
        let mut applied = self.put_into(&sources, Some(to.clone()));
        if !joins {
            // The name that is free now can still be there from a group that is long gone.
            let before = self.layout.folded.clone();
            let folded = self.layout.is_folded(from);
            let others = |name: &GroupName| !name.is_same(from) && !name.is_same(&to);
            self.layout.folded.retain(others);
            self.layout.folded.extend(folded.then_some(to));
            if self.layout.folded != before {
                applied.events.push(Event::LayoutChanged);
            }
        }
        Ok(applied)
    }

    /// As the sources that are in the group already write it, without these ones.
    pub(super) fn as_spelled(&self, group: GroupName, without: &[SourceId]) -> GroupName {
        let readable = self.sources.values().map(|one| (one.id, &one.group));
        let unreadable = self.unreadable.iter().map(|one| (one.id, &one.group));
        let there = readable
            .chain(unreadable)
            .filter(|(id, _)| !without.contains(id))
            .find_map(|(_, its)| its.as_ref().filter(|its| its.is_same(&group)));
        there.cloned().unwrap_or(group)
    }

    /// What the start has spelled like the rest of its group goes to the disk with the first command. Otherwise the name
    /// of the group changes by itself once the source whose spelling it is has left, because the next start sees only the
    /// others.
    pub(super) fn spellings_to_save(&mut self) -> Option<Effect> {
        if self.respelled.is_empty() {
            return None;
        }
        // One that is being removed would be there again.
        let (later, now) = std::mem::take(&mut self.respelled)
            .into_iter()
            .partition(|id| self.not_going(*id).is_err());
        self.respelled = later;
        let now: BTreeSet<SourceId> = now;
        let readable = self.sources.values().filter(|one| now.contains(&one.id));
        let unreadable = self.unreadable.iter().filter(|one| now.contains(&one.id));
        let changed = StoredSources {
            readable: readable.map(|one| Source::clone(one)).collect(),
            unreadable: unreadable.cloned().collect(),
        };
        (changed != StoredSources::default()).then_some(Effect::SaveSources(changed))
    }

    fn put_into(&mut self, sources: &[SourceId], group: Option<GroupName>) -> Applied {
        let mut changed = StoredSources::default();
        for (id, source) in &mut self.sources {
            if sources.contains(id) && source.group != group {
                Arc::make_mut(source).group = group.clone();
                changed.readable.push(Source::clone(source));
            }
        }
        for source in &mut self.unreadable {
            if sources.contains(&source.id) && source.group != group {
                source.group = group.clone();
                changed.unreadable.push(source.clone());
            }
        }
        let readable = changed.readable.iter().map(|source| source.id);
        let unreadable = changed.unreadable.iter().map(|source| source.id);
        let events: Vec<_> = readable
            .chain(unreadable)
            .map(Event::SourceChanged)
            .collect();
        let any = !events.is_empty();
        done(events, any.then_some(Effect::SaveSources(changed)))
    }
}

/// Gives all sources of a group the spelling of the first one, or nobody could undo a change of it exactly. Returns those
/// that had another one. The disk has two if it refused a new name, and took one of the sources later, and nobody saved
/// the others. So does a damaged file, and one of another version.
pub(super) fn with_one_spelling(sources: &mut StoredSources) -> BTreeSet<SourceId> {
    let mut respelled = BTreeSet::new();
    let mut first: BTreeMap<String, GroupName> = BTreeMap::new();
    let readable = sources.readable.iter_mut();
    let readable = readable.map(|one| (one.id, &mut one.group));
    let unreadable = sources.unreadable.iter_mut();
    let unreadable = unreadable.map(|one| (one.id, &mut one.group));
    for (id, group) in readable.chain(unreadable) {
        let Some(group) = group else { continue };
        let spelled = first.entry(group.key()).or_insert_with(|| group.clone());
        if group != spelled {
            group.clone_from(spelled);
            respelled.insert(id);
        }
    }
    respelled
}
