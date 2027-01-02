//! What the human has decided about agents and the disk does not have, in words: for the line about our storage and for the
//! question before quitting.

use crate::{
    errors::foreign,
    strings::{form::Words, storage as text},
};
use tandem_core::{ComesBack, Forgotten, SourceId, Workspace};

pub struct Decision {
    /// For the title of a question, in the middle of a sentence.
    pub about: String,
    /// What was decided, and what becomes of it.
    pub says: Words,
    /// Agents could do again what they may not do any more.
    pub opens: bool,
}

/// What opens something again comes first.
pub fn not_saved(workspace: &Workspace) -> Vec<Decision> {
    let source = |source: SourceId| {
        let source = workspace.source(source);
        source.map(|source| foreign::name(&source.name))
    };
    // Of a save that failed a part can be on the disk. So an agent can have another token than there, and not be there at all.
    let is_unknown = |agent: &ComesBack| match agent {
        ComesBack::OldToken(agent) => {
            let unknown = Forgotten::Client(agent.clone());
            workspace.is_forgotten().contains(&unknown)
        }
        _ => false,
    };
    let closed = workspace.comes_back().iter().map(|closed| {
        let name = match closed {
            ComesBack::Client(agent) | ComesBack::OldToken(agent) => Some(foreign::name(agent)),
            ComesBack::WhatWasThere | ComesBack::AllOfThem => None,
            ComesBack::Source(id) => source(*id),
        };
        Decision {
            about: text::decided_about(name.as_deref()),
            says: match is_unknown(closed) {
                true => text::may_not_know(&name.unwrap_or_default()),
                false => text::comes_back(closed, &name.unwrap_or_default()),
            },
            opens: true,
        }
    });
    let others = workspace.is_forgotten().iter().filter(|forgotten| {
        let Forgotten::Client(agent) = forgotten else {
            return true;
        };
        let said = ComesBack::OldToken(agent.clone());
        !workspace.comes_back().contains(&said)
    });
    let others = others.map(|forgotten| {
        let name = match forgotten {
            Forgotten::Client(agent) | Forgotten::Name(agent) => Some(foreign::name(agent)),
            Forgotten::Resume => None,
            Forgotten::Source(id) => source(*id),
        };
        Decision {
            about: text::decided_about(name.as_deref()),
            says: text::is_forgotten(forgotten, &name.unwrap_or_default()),
            opens: false,
        }
    });
    closed.chain(others).collect()
}
