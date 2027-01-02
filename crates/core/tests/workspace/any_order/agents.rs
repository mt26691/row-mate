//! What agents can get at any moment, compared with what the human has said, as somebody would remember it who has never
//! seen how the workspace does it.

use std::collections::{BTreeMap, BTreeSet};

use tandem_core::*;

use super::World;
use crate::desk::{Judge, column, relation};

/// What all sources in these tests start with.
fn has_a_word(name: &str) -> bool {
    ["email", "phone"].contains(&name)
}

#[derive(Default)]
pub struct Agents {
    /// The number of the last order for each.
    pub searches: BTreeMap<SourceId, u64>,
    pub checks: BTreeMap<RunId, u64>,
    sources: BTreeMap<SourceId, Said>,
}

/// What the human has said about a source, as far as it still holds.
#[derive(Clone, Default)]
struct Said {
    draft: bool,
    /// Exactly these columns, by number and name.
    shown: BTreeSet<ColumnRef>,
    /// Table and column. Whatever they are called, they stay masked.
    masked: BTreeSet<(u32, u32)>,
}

fn numbers(column: &ColumnRef) -> (u32, u32) {
    (column.relation.number.unwrap(), column.number.unwrap())
}

fn every_column() -> impl Iterator<Item = ColumnRef> {
    let names = ["email", "phone", "note", "contact"];
    let numbers = [(1, 1), (1, 2), (2, 1), (2, 2)];
    names
        .into_iter()
        .flat_map(move |name| numbers.map(|(table, number)| column(table, number, name)))
}

impl Agents {
    pub fn with_a_draft(source: SourceId) -> Self {
        let mut agents = Self::default();
        agents.said(source).draft = true;
        agents
    }

    pub fn remember(
        &mut self,
        envelope: &Envelope,
        applied: &Applied,
        before: &Workspace,
        after: &Workspace,
    ) {
        for effect in &applied.effects {
            match effect {
                Effect::FindMasked { source, order } => {
                    self.searches.insert(source.id, order.number);
                }
                Effect::StartRun { run, .. } | Effect::CheckResult { run, .. } => {
                    if let ResultCheck::UnderWay(order) = &run.check {
                        self.checks.insert(run.id, order.number);
                    }
                }
                _ => {}
            }
        }
        match &envelope.command {
            Command::SetAgentMode { source, mode, .. } => {
                self.said(*source).draft = *mode == AgentMode::Draft;
            }
            Command::SetMasks {
                source, columns, ..
            } => {
                let said = self.said(*source);
                for (column, wish) in columns {
                    said.shown.retain(|other| numbers(other) != numbers(column));
                    said.masked.remove(&numbers(column));
                    match wish {
                        MaskWish::Show => drop(said.shown.insert(column.clone())),
                        MaskWish::Mask => drop(said.masked.insert(numbers(column))),
                    }
                }
            }
            Command::SourceChanged { source, change } => match change {
                SourceChange::Removed(Ok(())) => drop(self.sources.remove(source)),
                SourceChange::MaskedColumns {
                    found: Ok(list), ..
                } => {
                    let there: BTreeSet<_> =
                        list.masked.iter().map(|one| numbers(&one.column)).collect();
                    let said = self.said(*source);
                    said.masked = there.clone();
                    said.shown.retain(|one| !there.contains(&numbers(one)));
                }
                _ => {}
            },
            Command::ChangeSource { source, .. } => {
                let (old, new) = (before.source(*source), after.source(*source));
                let (old, new) = (old.unwrap(), new.unwrap());
                let said = self.said(*source);
                let production = Environment::Production;
                if new.environment == production && old.environment != production {
                    said.draft = false;
                }
                if old.config != new.config {
                    // These tests change nothing but the host.
                    said.draft = false;
                    said.shown.clear();
                }
            }
            _ => {}
        }
    }

    pub fn restarted(&mut self) {
        self.searches.clear();
        self.checks.clear();
    }

    fn said(&mut self, source: SourceId) -> &mut Said {
        self.sources.entry(source).or_default()
    }
}

impl World {
    /// Opens everything, so that it is not the gate that keeps something back.
    pub fn gate(&self) -> Judge {
        Judge::new(Verdict::Allow(MaskPlan::Columns(vec![])))
    }

    /// What a connector would say if the source had these columns. Of two that cannot exist together it has the first.
    pub fn found(&self, source: SourceId, there: &[ColumnRef]) -> MaskList {
        let masks = self.workspace.policy(source).masks.clone();
        let mut columns: Vec<&ColumnRef> = Vec::new();
        for column in there {
            let same_name = |one: &ColumnRef| {
                one.relation.number == column.relation.number && one.name == column.name
            };
            if !columns
                .iter()
                .any(|one| numbers(one) == numbers(column) || same_name(one))
            {
                columns.push(column);
            }
        }
        let masked = columns.into_iter().filter_map(|column| {
            Some(MaskedColumn {
                column: column.clone(),
                why: vec![masks.reason(column)?],
            })
        });
        MaskList {
            at: Timestamp::from_micros(self.now * 1_000),
            masked: masked.collect(),
            tables: vec![relation(1), relation(2)],
        }
    }

    fn check_policies(&self) {
        let workspace = &self.workspace;
        for source in workspace.sources() {
            let said = self.agents.sources.get(&source.id).cloned();
            let said = said.unwrap_or_default();
            let going = workspace.removal(source.id) == Some(Removal::UnderWay);
            let mode = workspace.agent_mode(source.id);
            assert_eq!(mode == AgentMode::Draft, said.draft && !going);
            let policy = workspace.policy(source.id);
            assert!(!policy.for_production || source.environment == Environment::Production);
        }
    }

    pub fn check_masks(&self, source: SourceId) {
        let said = self.agents.sources.get(&source).cloned();
        let said = said.unwrap_or_default();
        let masks = self.workspace.policy(source).masks.clone();
        for column in every_column() {
            let is_open = masks.reason(&column).is_none();
            let is_shown = said.shown.contains(&column);
            let must_be_masked =
                has_a_word(&column.name) || said.masked.contains(&numbers(&column));
            assert!(!is_open || is_shown || !must_be_masked, "{column:?}");
            assert_eq!(masks.is_shown(&column), is_shown, "{column:?}");
        }
    }

    pub fn check_snapshot(&mut self) {
        self.check_policies();
        let workspace = &self.workspace;
        let snapshot = workspace.snapshot();
        let is_on = |source| workspace.agent_mode(source) > AgentMode::Off;
        let is_allowed = snapshot.state() == AgentsState::Allowed;
        let is_allowed = is_allowed && workspace.clients().next().is_some();
        for source in workspace.sources().map(|source| source.id) {
            let is_there = snapshot.source(source).is_some();
            assert_eq!(is_there, is_allowed && is_on(source));
        }
        for tab in workspace.tabs() {
            let shared = snapshot.tab(tab.id);
            assert_eq!(shared.is_some(), is_allowed && is_on(tab.source));
            let Some(shared) = shared else { continue };
            let work = match &shared.work {
                Ok(work) => work,
                Err(reason) => {
                    self.seen.insert(format!("agents get no tab: {reason:?}"));
                    continue;
                }
            };
            let policy = workspace.policy(tab.source);
            let masked = workspace.masked_columns(tab.source);
            assert!(policy.shares_work && masked.is_some_and(|masked| masked.known().is_some()));
            assert_eq!(work.tab, *tab);
            if let Some(look) = &work.look {
                let is_of_now = look.text.is_none_or(|(of, _)| of == tab.revision)
                    && look
                        .visible
                        .as_ref()
                        .is_none_or(|of| Some(of.run) == tab.run)
                    && look
                        .cells
                        .as_ref()
                        .is_none_or(|(of, _)| Some(*of) == tab.run);
                assert!(is_of_now, "{look:?}");
            }
            if let Some(run) = &work.run {
                assert_eq!(run.source, tab.source);
                self.seen.insert(match run.for_agents() {
                    Ok(_) => "agents get rows".into(),
                    Err(reason) => format!("agents get no rows: {reason:?}"),
                });
            }
        }
        for client in workspace.clients() {
            assert_eq!(snapshot.client_with(&client.token), Some(client.id));
        }
    }
}
