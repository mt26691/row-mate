//! What the human looks at, and what agents can see of the whole.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{Workspace, done, tabs::same_revision};
use crate::snapshot::SeenBy;
use crate::{
    Actor, AgentMode, AgentsState, Applied, ClientId, Look, Reason, Rejection, Run, RunId,
    Selection, SharedRun, SharedSource, SharedTab, SharedWork, Side, Snapshot, Tab, TabId,
    VisibleRows,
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
        let source = |id| sources.iter().find(|source| source.id() == id);
        // What an agent did itself it may always see. What the human did is theirs to hide.
        let seen_by = |id, whose: Option<ClientId>| {
            if source(id)?.shares_work() {
                Some(SeenBy::All)
            } else {
                let whose = whose.filter(|client| empty.clients.contains_key(client));
                whose.map(SeenBy::Only)
            }
        };
        let shared = |tab: &Arc<Tab>| {
            let seen_by = seen_by(tab.source, tab.opened_by)?;
            let run = tab.run.and_then(|run| self.run(run));
            let run = run.filter(|run| match seen_by {
                SeenBy::All => true,
                SeenBy::Only(client) => started_by(run) == Some(client),
            });
            let is_known = source(tab.source).is_some_and(|source| source.masked.is_some());
            let work = is_known.then(|| SharedWork {
                tab: match run {
                    None if tab.run.is_some() => Arc::new(Tab {
                        run: None,
                        ..Tab::clone(tab)
                    }),
                    _ => tab.clone(),
                },
                look: match seen_by {
                    SeenBy::All => self.look(tab.id).cloned(),
                    SeenBy::Only(_) => None,
                },
                run: run.cloned().map(SharedRun),
            });
            Some(SharedTab {
                id: tab.id,
                source: tab.source,
                work: work.ok_or(Reason::ColumnsNotKnown),
                run: run.map(|run| run.id),
                seen_by,
            })
        };
        let tabs: Vec<_> = self.tabs.iter().filter_map(shared).collect();
        let closed = self.closed.iter().filter_map(|closed| {
            let tab = &closed.tab;
            Some((tab.id, seen_by(tab.source, tab.opened_by)?))
        });
        let open: BTreeMap<_, _> = self.tabs.iter().map(|tab| (tab.id, tab.run)).collect();
        let older = self.runs.values().rev().take(OLDER_RUNS);
        let older = older.filter_map(|run| {
            let why = match open.get(&run.tab) {
                Some(shown) if *shown == Some(run.id) => return None,
                Some(_) => Reason::OlderRun,
                None => Reason::TabClosed,
            };
            Some((run.id, (seen_by(run.source, started_by(run))?, why)))
        });
        let layout = self.layout();
        let other = match layout.focused {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        };
        let in_front = [layout.focused, other].into_iter();
        let in_front = in_front.filter_map(|side| layout.on_top(side));
        let is_shared = |id: &TabId| {
            let mut tabs = tabs.iter();
            tabs.any(|tab| tab.id == *id && tab.seen_by == SeenBy::All)
        };
        Snapshot {
            in_front: in_front.filter(is_shared).collect(),
            closed: closed.collect(),
            older: older.collect(),
            sources,
            tabs,
            ..empty
        }
    }
}

/// So many of the newest ones are told from runs that never were. This is done after every key.
const OLDER_RUNS: usize = 1_000;

fn started_by(run: &Run) -> Option<ClientId> {
    match run.actor {
        Actor::Agent { client, .. } => Some(client),
        Actor::Human | Actor::System => None,
    }
}

fn shows(tab: &Tab, run: RunId) -> Result<(), Rejection> {
    if tab.run == Some(run) {
        Ok(())
    } else {
        Err(Rejection::UnknownRun)
    }
}
