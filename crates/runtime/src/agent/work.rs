//! What an agent gets for each of its calls. All of this is on a thread of its own, and comes from what is known already:
//! nothing here asks a database.

mod search;
mod tabs;

use tandem_core::{AgentMode, Environment, Hidden, NameRule, Reason, SharedSource};
use tandem_policy::text_for_agent;
use tokio::time::Instant;

use super::answer::{Content, Done, Draft, Flag};
use super::ground::Ground;
use super::{Call, Visitor};
use crate::Catalogs;

pub(super) fn answer(
    catalogs: &Catalogs,
    ground: &Ground,
    visitor: &Visitor,
    call: &Call,
    until: Instant,
) -> Result<Done, Reason> {
    match call {
        Call::SourcesList => sources(ground),
        Call::WorkspaceContext => tabs::context(ground, visitor),
        Call::TabRead { tab, from } => tabs::read(ground, visitor, *tab, *from),
        Call::SchemaSearch { source, text } => {
            search::search(catalogs, ground, *source, text, until)
        }
        // T317 reads the rows, and what stands in the catalog about a table.
        Call::SchemaDescribe { .. } | Call::ResultRead { .. } => Err(Reason::NotBuilt),
    }
}

fn sources(ground: &Ground) -> Result<Done, Reason> {
    let mut draft = Draft::new();
    let all = ground.snapshot.sources();
    draft.list(
        "sources",
        all,
        source,
        "Ask the human which source they mean.",
    );
    draft.finish()
}

fn source(source: &SharedSource) -> Content {
    Content::object([
        ("id", source.id().into()),
        ("kind", source.kind().into()),
        ("name", name(source.name(), source.masks().names())),
        ("environment", environment(source.environment()).into()),
        ("mode", mode(source.mode()).into()),
        (
            "human_shares_their_work",
            yes_if(source.shares_work()).into(),
        ),
        ("is_ready", yes_if(source.masked.is_some()).into()),
    ])
}

/// What somebody has called something. Whatever does not come from us is masked first and cut afterwards.
fn name(text: &str, names: &NameRule) -> Content {
    Content::short(text_for_agent(text, names))
}

fn hidden(text: Option<&Hidden<String>>, names: &NameRule) -> Content {
    text.map(|text| name(text, names)).into()
}

fn yes_if(is_so: bool) -> Flag {
    match is_so {
        true => Flag::Yes,
        false => Flag::No,
    }
}

fn environment(of: Environment) -> &'static str {
    match of {
        Environment::Local => "local",
        Environment::Development => "development",
        Environment::Staging => "staging",
        Environment::Production => "production",
    }
}

fn mode(mode: AgentMode) -> &'static str {
    match mode {
        AgentMode::Off => "off",
        AgentMode::Draft => "draft",
        AgentMode::Read => "read",
        AgentMode::WriteWithApproval => "write_with_approval",
    }
}
