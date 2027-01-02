//! What the human looks at, and what agents can see of the whole.

use std::sync::Arc;

use super::{Workspace, done, tabs::same_revision};
use crate::{
    AgentMode, AgentsState, Applied, Look, Reason, Rejection, RunId, Selection, SharedSource,
    SharedTab, SharedWork, Side, Snapshot, Tab, TabId, VisibleRows,
};

impl Workspace {
    /// What the human has in front of them in a tab. `None` if the interface has not said anything about the text and the
    /// run of now.
    pub fn look(&self, tab: TabId) -> Option<&Arc<Look>> {
        self.looks.get(&tab)
    }

    pub(super) fn selection_changed(
        &mut self,
        id: TabId,
        selection: Selection,
    ) -> Result<Applied, Rejection> {
        let tab = self.tab(id).ok_or(Rejection::UnknownTab)?;
        let mut look = self.look_at(id);
        match selection {
            Selection::Text { revision, range } => {
                same_revision(tab, revision)?;
                if range.is_some_and(|range| !range.fits(&tab.text)) {
                    return Err(Rejection::OutsideText);
                }
                look.text = range.map(|range| (revision, range));
            }
            Selection::Cells { run, cells } => {
                shows(tab, run)?;
                look.cells = cells.map(|cells| (run, cells));
            }
        }
        self.looks.insert(id, look.into());
        Ok(done(None, None))
    }

    pub(super) fn viewport_changed(
        &mut self,
        id: TabId,
        visible: Option<VisibleRows>,
    ) -> Result<Applied, Rejection> {
        let tab = self.tab(id).ok_or(Rejection::UnknownTab)?;
        if let Some(visible) = &visible {
            shows(tab, visible.run)?;
        }
        let mut look = self.look_at(id);
        look.visible = visible;
        self.looks.insert(id, look.into());
        Ok(done(None, None))
    }

    fn look_at(&self, tab: TabId) -> Look {
        self.look(tab)
            .map_or_else(Look::default, |look| Look::clone(look))
    }

    /// After every command: nobody may take a place in an old text or in old rows for one in the new ones.
    pub(super) fn let_go_of_old_looks(&mut self) {
        let tabs = &self.tabs;
        self.looks.retain(|id, look| {
            let Some(tab) = tabs.iter().find(|tab| tab.id == *id) else {
                return false;
            };
            if !look.fits(tab.revision, tab.run) {
                Arc::make_mut(look).let_go(tab.revision, tab.run);
            }
            !look.is_empty()
        });
    }

    /// For everyone who answers agents. Costs a few pointers for each tab, so it can be made after every command.
    pub fn snapshot(&self) -> Snapshot {
        let state = self.agents_state();
        let clients = self.agents.as_ref().map(|agents| agents.clients.clone());
        let clients = clients.unwrap_or_default();
        let empty = Snapshot {
            state,
            clients,
            ..Snapshot::empty()
        };
        if state != AgentsState::Allowed || empty.clients.is_empty() {
            return empty;
        }
        let is_seen = |source| self.agent_mode(source) > AgentMode::Off;
        let sources = self.sources().filter(|source| is_seen(source.id));
        let sources: Vec<_> = sources
            .map(|source| SharedSource {
                source: source.clone(),
                policy: self.policy(source.id),
                masked: self
                    .masked_columns(source.id)
                    .and_then(|masked| masked.known().cloned()),
            })
            .collect();
        let shared = |tab: &Arc<Tab>| {
            let source = sources.iter().find(|source| source.id() == tab.source)?;
            let work = if !source.policy.shares_work {
                Err(Reason::WorkIsHidden)
            } else if source.masked.is_none() {
                Err(Reason::ColumnsNotKnown)
            } else {
                Ok(SharedWork {
                    tab: tab.clone(),
                    look: self.look(tab.id).cloned(),
                    run: tab.run.and_then(|run| self.run(run)).cloned(),
                })
            };
            Some(SharedTab {
                id: tab.id,
                source: tab.source,
                run: tab.run,
                work,
            })
        };
        let tabs: Vec<_> = self.tabs.iter().filter_map(shared).collect();
        let layout = self.layout();
        let other = match layout.focused {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        };
        let in_front = [layout.focused, other].into_iter();
        let in_front = in_front.filter_map(|side| layout.on_top(side));
        let in_front = in_front.filter(|id| tabs.iter().any(|tab| tab.id == *id));
        Snapshot {
            in_front: in_front.collect(),
            sources,
            tabs,
            ..empty
        }
    }
}

fn shows(tab: &Tab, run: RunId) -> Result<(), Rejection> {
    if tab.run == Some(run) {
        Ok(())
    } else {
        Err(Rejection::UnknownRun)
    }
}
