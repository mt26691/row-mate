//! What the human is looking at, and the text of one tab.

use tandem_core::{
    Actor, NameRule, Reason, SharedRun, SharedSource, SharedState, SharedTab, SharedWork, TabId,
};
use tandem_policy::AgentValue;

use super::super::Visitor;
use super::super::answer::{Content, Count, Done, Draft, Flag};
use super::super::error::AgentError;
use super::super::ground::Ground;
use super::{hidden, yes_if};

/// Characters of what the human has selected.† The whole text is one call away.
const MOST_SELECTED: usize = 2_000;

/// Without the rows that they see and have selected, and without what the server said about an error. T317 adds these.
pub(super) fn context(ground: &Ground, visitor: &Visitor) -> Result<Done, Reason> {
    let snapshot = &ground.snapshot;
    let in_front = snapshot.in_front();
    let place = |tab: &SharedTab| {
        let place = in_front.iter().position(|front| *front == tab.id);
        place.unwrap_or(in_front.len())
    };
    let mut tabs: Vec<_> = snapshot.tabs(visitor.client).collect();
    tabs.sort_by_key(|tab| place(tab));
    let mut draft = Draft::new();
    draft.put(
        "in_front",
        in_front
            .iter()
            .copied()
            .map(Content::from)
            .collect::<Vec<_>>(),
    );
    let hide = snapshot.sources().iter();
    let hide: Vec<_> = hide.filter(|source| !source.shares_work()).collect();
    draft.list(
        "hidden_by_the_human",
        &hide,
        |source| is_hidden(source),
        "Call sources_list.",
    );
    let tab = |tab: &&SharedTab| match snapshot.source(tab.source) {
        Some(source) => about(tab, in_front.contains(&tab.id), source, visitor),
        None => tab.id.into(),
    };
    draft.list("tabs", &tabs, tab, "Ask the human to close some tabs.");
    draft.finish()
}

fn is_hidden(source: &SharedSource) -> Content {
    Content::object([
        ("source", source.id().into()),
        ("why", why(Reason::WorkIsHidden)),
    ])
}

fn why(reason: Reason) -> Content {
    AgentError::from(reason).message.into()
}

fn about(tab: &SharedTab, is_in_front: bool, source: &SharedSource, me: &Visitor) -> Content {
    let names = source.masks().names();
    let work = match &tab.work {
        Ok(work) => work,
        Err(reason) => {
            return Content::object([
                ("id", tab.id.into()),
                ("source", tab.source.into()),
                ("not_shown", why(reason.clone())),
            ]);
        }
    };
    Content::object([
        ("id", tab.id.into()),
        ("source", tab.source.into()),
        ("title", hidden(work.tab.name(), names)),
        ("in_front", yes_if(is_in_front).into()),
        ("revision", Count::from(work.tab.revision).into()),
        ("characters", Count::characters_of(&work.tab).into()),
        ("selected_text", selected(work)),
        (
            "latest_run",
            work.run.as_ref().map(|one| run(one, me)).into(),
        ),
    ])
}

fn selected(work: &SharedWork) -> Content {
    let text = work.look.as_ref().and_then(|look| look.text);
    let selected = text.and_then(|(_, part)| AgentValue::of_selection(&work.tab, part));
    selected
        .map(|text| Content::cut(text, MOST_SELECTED))
        .into()
}

pub(super) fn read(
    ground: &Ground,
    visitor: &Visitor,
    tab: TabId,
    from: usize,
) -> Result<Done, Reason> {
    let tab = ground.snapshot.tab(visitor.client, tab)?;
    let source = ground.snapshot.source(tab.source);
    let names = source.ok_or(Reason::NoSuchThing)?.masks().names();
    let work = tab.work.as_ref().map_err(Clone::clone)?;
    let mut draft = Draft::new();
    draft.put("tab", tab.id);
    draft.put("source", tab.source);
    draft.put("title", title(work, names));
    draft.put("revision", Count::from(work.tab.revision));
    draft.put("opened_by_you", opened_by(work, visitor));
    draft.put("latest_run", work.run.as_ref().map(|one| run(one, visitor)));
    let text = AgentValue::of_tab(&work.tab);
    draft.text(text, from, "Call tab_read again with from set to next.");
    draft.finish()
}

fn title(work: &SharedWork, names: &NameRule) -> Content {
    hidden(work.tab.name(), names)
}

fn opened_by(work: &SharedWork, me: &Visitor) -> Flag {
    yes_if(work.tab.opened_by == Some(me.client))
}

fn run(run: &SharedRun, me: &Visitor) -> Content {
    Content::object([
        ("id", run.id().into()),
        ("state", state(run.state()).into()),
        ("started_by", started_by(run.actor(), me).into()),
        ("revision", Count::from(run.revision()).into()),
        ("rows_loaded", Count::rows(&run.tally()).into()),
        ("took_ms", Count::milliseconds(run.tally().took).into()),
    ])
}

fn started_by(actor: &Actor, me: &Visitor) -> &'static str {
    match actor {
        Actor::Human => "human",
        Actor::Agent { client, .. } if *client == me.client => "you",
        Actor::Agent { .. } => "another_agent",
        Actor::System => "tandem",
    }
}

fn state(state: SharedState) -> &'static str {
    match state {
        SharedState::Queued => "queued",
        SharedState::Running => "running",
        SharedState::Streaming => "streaming",
        SharedState::Paused { .. } => "paused",
        SharedState::Cancelling(_) => "cancelling",
        SharedState::Succeeded(_) => "succeeded",
        SharedState::Failed => "failed",
        SharedState::Cancelled(_) => "cancelled",
        SharedState::Abandoned(_) => "abandoned",
    }
}
