use std::sync::Arc;

use super::{Workspace, done, note, tab_mut};
use crate::edits::edited;
use crate::naming::named_by;
use crate::{
    Applied, CancelReason, ClosedTab, CommandId, Effect, Event, Hidden, Layout, NoRun, Rejection,
    Reply, Revision, SessionState, Side, SourceId, Tab, TabId, TextEdit, Timestamp,
};

impl Workspace {
    /// `on_top` is for what a human opens. An agent never takes away what the human looks at.
    pub(super) fn open_tab(&mut self, tab: Tab, on_top: bool) -> Applied {
        let (id, side) = (tab.id, tab.side);
        let mut applied = opened(&tab);
        self.tabs.push(tab.into());
        let before = self.layout.clone();
        if on_top {
            self.bring_to_top(id, side);
        }
        self.settle(&before, &mut applied);
        applied
    }

    pub(super) fn edit_tab(
        &mut self,
        id: TabId,
        base: Revision,
        edits: Vec<TextEdit>,
    ) -> Result<Applied, Rejection> {
        let tab = tab_mut(&mut self.tabs, id)?;
        same_revision(tab, base)?;
        let mut events = Vec::new();
        if let Some(text) = edited(&tab.text, edits)? {
            let tab = Arc::make_mut(tab);
            tab.from_text = named_by(&text);
            tab.text = text.into();
            tab.revision = if self.as_stored.remove(&id) {
                tab.revision.first_after_a_restart()
            } else {
                tab.revision.next()
            };
            events.push(Event::TabEdited {
                tab: id,
                revision: tab.revision,
            });
        }
        Ok(Applied {
            reply: Reply::Edited {
                revision: tab.revision,
            },
            ..done(events, None)
        })
    }

    pub(super) fn rename_tab(
        &mut self,
        id: TabId,
        title: Option<Hidden<String>>,
    ) -> Result<Applied, Rejection> {
        let tab = tab_mut(&mut self.tabs, id)?;
        let title = given_name(title);
        if tab.title == title {
            return Ok(done(None, None));
        }
        Arc::make_mut(tab).title = title;
        Ok(done([Event::TabChanged(id)], None))
    }

    pub(super) fn move_tab(
        &mut self,
        id: TabId,
        side: Side,
        index: usize,
    ) -> Result<Applied, Rejection> {
        let at = self.place(id)?;
        let from = self.tabs[at].side;
        let others = self.on_side(side).filter(|tab| tab.id != id).count();
        let stays = if from == side {
            index.min(others) == self.index_on_its_side(at)
        } else {
            // The split would end in the moment in which it begins.
            others == 0 && self.on_side(from).count() == 1
        };
        if stays {
            return Ok(done(None, None));
        }
        let before = self.layout.clone();
        let neighbour = self.neighbour(at);
        let mut tab = self.tabs.remove(at);
        let mut applied = done([Event::TabChanged(id)], None);
        if from == side {
            self.put(tab, index);
        } else {
            Arc::make_mut(&mut tab).side = side;
            self.put(tab, index);
            self.leave_top(id, from, neighbour);
            self.bring_to_top(id, side);
            self.settle(&before, &mut applied);
        }
        Ok(applied)
    }

    pub(super) fn duplicate_tab(
        &mut self,
        id: TabId,
        new: CommandId,
    ) -> Result<Applied, Rejection> {
        let new = self.unused(new)?.into();
        let at = self.place(id)?;
        let tab = Tab {
            id: new,
            revision: Revision::FIRST,
            run: None,
            no_run: NoRun::Never,
            opened_by: None,
            ..Tab::clone(&self.tabs[at])
        };
        let side = tab.side;
        let mut applied = opened(&tab);
        self.tabs.insert(at + 1, tab.into());
        let before = self.layout.clone();
        self.bring_to_top(new, side);
        self.settle(&before, &mut applied);
        Ok(applied)
    }

    pub(super) fn close_tab(&mut self, id: TabId, now: Timestamp) -> Result<Applied, Rejection> {
        let at = self.place(id)?;
        let before = self.layout.clone();
        let neighbour = self.neighbour(at);
        let index = self.index_on_its_side(at);
        let mut tab = self.tabs.remove(at);
        let side = tab.side;

        let mut applied = done([Event::TabClosed(id)], None);
        self.end_work(&mut tab, CancelReason::TabClosed, now, &mut applied);
        self.closed.insert(
            0,
            ClosedTab {
                tab,
                closed_at: now,
                index,
            },
        );
        self.closed.truncate(ClosedTab::MOST);
        self.leave_top(id, side, neighbour);
        self.settle(&before, &mut applied);
        Ok(applied)
    }

    pub(super) fn reopen_tab(&mut self, id: TabId) -> Result<Applied, Rejection> {
        let at = self.closed.iter().position(|closed| closed.tab.id == id);
        let at = at.ok_or(Rejection::UnknownTab)?;
        let ClosedTab { tab, index, .. } = self.closed.remove(at);
        let side = tab.side;
        let mut applied = opened(&tab);
        self.put(tab, index);
        let before = self.layout.clone();
        self.bring_to_top(id, side);
        self.settle(&before, &mut applied);
        Ok(applied)
    }

    pub(super) fn set_tab_source(
        &mut self,
        id: TabId,
        source: SourceId,
        now: Timestamp,
    ) -> Result<Applied, Rejection> {
        let at = self.place(id)?;
        if self.tabs[at].source == source {
            return Ok(done(None, None));
        }
        self.usable(source)?;
        let mut applied = done([Event::TabChanged(id)], None);
        let mut tab = self.tabs[at].clone();
        self.end_work(&mut tab, CancelReason::SourceChanged, now, &mut applied);
        let changed = Arc::make_mut(&mut tab);
        changed.source = source;
        if changed.no_run != NoRun::Never {
            changed.no_run = NoRun::OtherSource;
        }
        self.tabs[at] = tab;
        Ok(applied)
    }

    /// The run, its rows and the session of a tab that is closed or goes to another source.
    fn end_work(
        &mut self,
        tab: &mut Arc<Tab>,
        reason: CancelReason,
        now: Timestamp,
        applied: &mut Applied,
    ) {
        self.let_go_of_rows_before(tab.id, applied);
        // Also without a run: its text can have been emptied since.
        let no_run = tab.no_run_after(NoRun::Reopened);
        if let Some(run) = tab.run {
            self.let_go(run, reason, now, applied);
        }
        if tab.run.is_some() || tab.no_run != no_run {
            let tab = Arc::make_mut(tab);
            tab.no_run = no_run;
            tab.run = None;
        }
        self.sessions.remove(&tab.id);
        self.behind.insert(tab.id);
        applied.effects.push(Effect::EndSession { tab: tab.id });
    }

    pub(super) fn end_session(&mut self, tab: TabId) -> Result<Applied, Rejection> {
        self.place(tab)?;
        Ok(done(None, [Effect::EndSession { tab }]))
    }

    pub(super) fn session_changed(&mut self, tab: TabId, open: bool) -> Result<Applied, Rejection> {
        self.place(tab)?;
        let now = open.then(|| {
            if self.behind.contains(&tab) {
                SessionState::Outdated
            } else {
                SessionState::Current
            }
        });
        let before = match now {
            Some(state) => self.sessions.insert(tab, state),
            None => self.sessions.remove(&tab),
        };
        let event = (before != now).then_some(Event::TabChanged(tab));
        Ok(done(event, None))
    }

    pub(super) fn set_layout(&mut self, layout: Layout) -> Result<Applied, Rejection> {
        let on_top_is_possible = |side| match layout.on_top(side) {
            Some(tab) => self.on_side(side).any(|one| one.id == tab),
            None => self.on_side(side).next().is_none(),
        };
        let focus_is_possible = layout.focused == Side::Left || layout.right.is_some();
        if ![Side::Left, Side::Right]
            .into_iter()
            .all(on_top_is_possible)
            || !focus_is_possible
        {
            return Err(Rejection::UnknownTab);
        }
        let event = (layout != self.layout).then_some(Event::LayoutChanged);
        self.layout = layout;
        Ok(done(event, None))
    }

    // ------------------------------------------------------------ where tabs stand

    fn place(&self, id: TabId) -> Result<usize, Rejection> {
        let at = self.tabs.iter().position(|tab| tab.id == id);
        at.ok_or(Rejection::UnknownTab)
    }

    fn on_side(&self, side: Side) -> impl Iterator<Item = &Arc<Tab>> {
        self.tabs.iter().filter(move |tab| tab.side == side)
    }

    /// How many tabs of its side stand before the one at this place.
    fn index_on_its_side(&self, at: usize) -> usize {
        let before = self.tabs[..at].iter();
        before.filter(|tab| tab.side == self.tabs[at].side).count()
    }

    /// Behind `index` tabs of its side, or at the end if there are fewer.
    fn put(&mut self, tab: Arc<Tab>, index: usize) {
        let on_its_side = self.tabs.iter().enumerate();
        let mut on_its_side = on_its_side.filter(|(_, one)| one.side == tab.side);
        let at = on_its_side.nth(index).map_or(self.tabs.len(), |(at, _)| at);
        self.tabs.insert(at, tab);
    }

    /// The one that comes up when the tab at this place goes: to the right of it, else to the left.
    fn neighbour(&self, at: usize) -> Option<TabId> {
        let side = self.tabs[at].side;
        let (left, right) = (&self.tabs[..at], &self.tabs[at + 1..]);
        let same = |tab: &&Arc<Tab>| tab.side == side;
        let next = right.iter().find(same);
        let next = next.or_else(|| left.iter().rev().find(same))?;
        Some(next.id)
    }

    fn leave_top(&mut self, tab: TabId, side: Side, next: Option<TabId>) {
        let top = self.layout.on_top_mut(side);
        if *top == Some(tab) {
            *top = next;
        }
    }

    fn bring_to_top(&mut self, tab: TabId, side: Side) {
        *self.layout.on_top_mut(side) = Some(tab);
        self.layout.focused = side;
    }

    /// Makes true again what must hold for every layout: a side with tabs shows one of its own, and the right one exists
    /// only beside the left one.
    pub(super) fn settle(&mut self, before: &Layout, applied: &mut Applied) {
        if self.on_side(Side::Left).next().is_none() {
            for tab in &mut self.tabs {
                Arc::make_mut(tab).side = Side::Left;
                if !applied.events.contains(&Event::TabOpened(tab.id)) {
                    note(applied, Event::TabChanged(tab.id));
                }
            }
            self.layout.left = self.layout.right.take();
        }
        for side in [Side::Left, Side::Right] {
            let ids = || self.on_side(side).map(|tab| tab.id);
            let top = self.layout.on_top(side);
            let top = top.filter(|top| ids().any(|id| id == *top));
            let top = top.or_else(|| ids().next());
            *self.layout.on_top_mut(side) = top;
        }
        if self.layout.right.is_none() {
            self.layout.focused = Side::Left;
        }
        if self.layout != *before {
            note(applied, Event::LayoutChanged);
        }
    }
}

/// `None` if there is nothing but space.
pub(super) fn given_name(title: Option<Hidden<String>>) -> Option<Hidden<String>> {
    let title = title?;
    let name = title.trim();
    (!name.is_empty()).then(|| name.to_owned().into())
}

fn opened(tab: &Tab) -> Applied {
    Applied {
        reply: Reply::TabOpened {
            tab: tab.id,
            revision: tab.revision,
        },
        ..done([Event::TabOpened(tab.id)], None)
    }
}

pub(super) fn same_revision(tab: &Tab, seen: Revision) -> Result<(), Rejection> {
    if tab.revision == seen {
        return Ok(());
    }
    Err(Rejection::OldRevision {
        current: tab.revision,
        text: tab.text.clone(),
    })
}
