//! What agents can get at any moment, compared with what the human has said, as somebody would remember it who has never
//! seen how the workspace does it.

use std::collections::{BTreeMap, BTreeSet};

use tandem_core::*;

use super::World;
use super::keychain::login_of;
use crate::desk::{CLIENT, Judge, column, relation};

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
    /// Those that have called with the token that they have now.
    called: BTreeSet<ClientId>,
}

/// What the human has said about a source, as far as it still holds.
#[derive(Clone, Default)]
pub struct Said {
    /// The label and the address that the source had then. `None` for what the human says now.
    about: Option<(Environment, SourceConfig)>,
    draft: bool,
    /// Exactly these columns, by number and name.
    shown: BTreeSet<ColumnRef>,
    /// As they were called when somebody saw them last. Until each of them is found again, whatever has its number and
    /// whatever has its name could be it.
    masked: BTreeSet<ColumnRef>,
}

impl Said {
    fn hides(&self, column: &ColumnRef) -> bool {
        let mut masked = self.masked.iter();
        let could_be = |one: &ColumnRef| numbers(one) == numbers(column) || same_name(one, column);
        has_a_word(&column.name) || masked.any(could_be)
    }

    fn finds(&mut self, there: &BTreeSet<ColumnRef>) {
        let has_name = |one: &ColumnRef| there.iter().any(|now| same_name(now, one));
        let has_number = |one: &ColumnRef| there.iter().any(|now| numbers(now) == numbers(one));
        // It is forgotten when there are others with its number and with its name, and both are remembered themselves. A word
        // in its name makes the name no matter.
        let is_found =
            |one: &ColumnRef| has_number(one) && (has_name(one) || has_a_word(&one.name));
        self.masked.retain(|one| !is_found(one));
        self.masked.extend(there.iter().cloned());
        self.shown.retain(|one| !has_number(one) && !has_name(one));
    }
}

fn same_name(one: &ColumnRef, other: &ColumnRef) -> bool {
    one.relation.number == other.relation.number && one.name == other.name
}

fn about(source: &Source) -> (Environment, SourceConfig) {
    (source.environment, source.config.clone())
}

/// These tests change nothing but the address, and all that Google has named is one instance.
fn is_same_database(one: &SourceConfig, other: &SourceConfig) -> bool {
    let address = |config: &SourceConfig| match config {
        SourceConfig::Postgres(config) => config.host.to_string(),
        SourceConfig::BigQuery(config) => config.project.to_string(),
    };
    address(one) == address(other) || (is_from_google(one) && is_from_google(other))
}

/// Google has named the address that is there.
pub fn is_from_google(config: &SourceConfig) -> bool {
    match config {
        SourceConfig::Postgres(config) => {
            let way = config.instance.as_ref().map(|instance| instance.way);
            way.is_some_and(|way| way != Way::ByHand)
        }
        SourceConfig::BigQuery(_) => false,
    }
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
                    said.shown.retain(|other| {
                        numbers(other) != numbers(column) && !same_name(other, column)
                    });
                    said.masked.remove(column);
                    match wish {
                        MaskWish::Show => drop(said.shown.insert(column.clone())),
                        MaskWish::Mask => drop(said.masked.insert(column.clone())),
                    }
                }
            }
            // Also if it stays after all.
            Command::RemoveSource { source, .. } => self.said(*source).draft = false,
            Command::SourceChanged { source, change } => match change {
                SourceChange::Removed(Ok(())) => drop(self.sources.remove(source)),
                SourceChange::MaskedColumns {
                    found: Ok(found),
                    ..
                    // Without rules there is nothing that could remember it.
                } if after.agents_state() != AgentsState::Stopped(StoreError::NotReadable) => {
                    let there = found.list().masked.iter();
                    let there = there.map(|one| one.column.clone()).collect();
                    self.said(*source).finds(&there);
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
                if !is_same_database(&old.config, &new.config) {
                    said.draft = false;
                    said.shown.clear();
                }
            }
            Command::FollowInstances(all) => {
                for id in all.iter().map(|to| to.source) {
                    let (old, new) = (before.source(id), after.source(id));
                    if !is_same_database(&old.unwrap().config, &new.unwrap().config) {
                        let said = self.said(id);
                        said.draft = false;
                        said.shown.clear();
                    }
                }
            }
            Command::ClientSeen(Caller::Client { id, token, .. }) => {
                if before.client(*id).unwrap().token == *token {
                    self.called.insert(*id);
                }
            }
            Command::ChangeClient {
                client,
                token: Some(token),
                ..
            } if before.client(*client).unwrap().token != *token => {
                self.called.remove(client);
            }
            _ => {}
        }
    }

    /// What was written down about a source holds only for the same label and the same database.
    pub fn restarted(&mut self, workspace: &Workspace, mut said: BTreeMap<SourceId, Said>) {
        for (id, said) in &mut said {
            let now = workspace.source(*id).map(|now| about(now));
            let same = match (said.about.take(), now) {
                (Some((then, before)), Some((now, after))) => {
                    then == now && is_same_database(&before, &after)
                }
                (then, now) => then == now,
            };
            if !same {
                said.draft = false;
                said.shown.clear();
            }
        }
        *self = Self {
            sources: said,
            ..Self::default()
        };
    }

    /// With what it is about, to be written down.
    pub fn said_now(&self, workspace: &Workspace) -> BTreeMap<SourceId, Said> {
        let said = self.sources.iter().map(|(id, said)| {
            let about = workspace.source(*id).map(|now| about(now));
            let said = said.clone();
            (*id, Said { about, ..said })
        });
        said.collect()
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
            let mode = workspace.agent_mode(source.id);
            assert_eq!(mode == AgentMode::Draft, said.draft);
            assert!(mode == AgentMode::Off || login_of(source).is_some());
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
            assert!(
                !is_open || is_shown || !said.hides(&column),
                "{column:?} {}",
                column.name
            );
            assert_eq!(
                masks.is_shown(&column),
                is_shown,
                "{column:?} {}",
                column.name
            );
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
        // The one that opens tabs in these tests, and one that only asks.
        let connected = |client| workspace.client(client).is_some();
        let shares = |source| workspace.policy(source).shares_work;
        for client in [CLIENT, ClientId::new(9_998)] {
            let may_see = |tab: TabId, source| {
                let own = self.opened.get(&tab) == Some(&client) && connected(client);
                is_allowed && is_on(source) && (shares(source) || own)
            };
            for tab in workspace.tabs() {
                let shared = match snapshot.tab(client, tab.id) {
                    Ok(shared) => shared,
                    Err(reason) => {
                        assert_eq!(reason, Reason::NoSuchThing);
                        assert!(!may_see(tab.id, tab.source));
                        continue;
                    }
                };
                assert!(may_see(tab.id, tab.source));
                let work = match &shared.work {
                    Ok(work) => work,
                    Err(reason) => {
                        self.seen.insert(format!("agents get no tab: {reason:?}"));
                        continue;
                    }
                };
                let masked = workspace.masked_columns(tab.source);
                assert!(masked.is_some_and(|masked| masked.known().is_some()));
                if shares(tab.source) {
                    assert_eq!(work.tab, *tab);
                    assert_eq!(work.look.as_ref(), workspace.look(tab.id));
                } else {
                    // Whatever the human does in it is not shared. In these tests nobody else runs something.
                    self.seen.insert("an agent sees its own tab".into());
                    assert!(work.look.is_none() && work.run.is_none() && work.tab.run.is_none());
                    assert!(!snapshot.in_front().contains(&tab.id));
                }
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
                    assert_eq!(run.source(), tab.source);
                    self.seen.insert(match run.checked() {
                        Ok(_) => "agents get rows".into(),
                        Err(reason) => format!("agents get no rows: {reason:?}"),
                    });
                }
            }
            for closed in workspace.closed_tabs() {
                let (id, source) = (closed.tab.id, closed.tab.source);
                let expected = match may_see(id, source) {
                    true => Reason::TabClosed,
                    false => Reason::NoSuchThing,
                };
                assert_eq!(snapshot.tab(client, id).err(), Some(expected));
            }
            for run in &self.runs {
                let run = workspace.run(*run).unwrap();
                let tab = workspace.tab(run.tab);
                let expected = if !is_allowed || !is_on(run.source) || !shares(run.source) {
                    Some(Reason::NoSuchThing)
                } else {
                    match tab {
                        None => Some(Reason::TabClosed),
                        Some(tab) if tab.run != Some(run.id) => Some(Reason::OlderRun),
                        Some(tab) => snapshot.tab(client, tab.id).unwrap().work.clone().err(),
                    }
                };
                assert_eq!(snapshot.run(client, run.id).err(), expected);
            }
        }
        for client in workspace.clients() {
            let has_called = self.agents.called.contains(&client.id);
            assert_eq!(workspace.has_called(client.id), has_called);
            assert_eq!(snapshot.client_with(&client.token), Some(client.id));
        }
    }
}
