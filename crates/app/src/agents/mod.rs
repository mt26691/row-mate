//! Agents, as far as the human has to do with them (AGT-1).
//!
//! | File | |
//! | --- | --- |
//! | `connect` | the page on which one is connected, until its first call is there |
//! | `setup` | the command and the JSON that the human copies there |
//! | `seen` | which sources agents see, and what stays in the log of their servers |
//! | `letting` | the question before they see a source of production |
//! | `title` | how agents are, in the title bar |
//!
//! A token is made when somebody presses Copy. It goes to the clipboard, its hash to the workspace, and then it is gone.
//! No view ever has it, so nothing here can draw it, log it or read it out.

mod connect;
mod letting;
mod seen;
mod setup;
#[cfg(test)]
mod tests;
mod title;

pub(crate) use connect::{Connect, ConnectEvent, refusal};
pub(crate) use letting::{Letting, LettingEvent};
pub use setup::Kind;
pub(crate) use title::Title;

use crate::parts::{Said, said};
use gpui_kit::{
    App, ElementId, FontWeight, HighlightStyle, ParentElement, Role, SharedString, StyledText,
    component::ActiveTheme,
};
use tandem_core::{AgentMode, Source, Workspace};

/// A sentence of ours in which parts between ` are code, and those between ** stand out. Never for words of somebody else:
/// these signs can be in them.
pub(crate) fn marked(id: impl Into<ElementId>, words: &str, cx: &App) -> Said {
    let (mut plain, mut code, mut strong) = (String::new(), Vec::new(), Vec::new());
    for (at, part) in words.split("**").enumerate() {
        let from = plain.len();
        for (at, part) in part.split('`').enumerate() {
            let from = plain.len();
            plain.push_str(part);
            if at % 2 == 1 {
                code.push(from..plain.len());
            }
        }
        if at % 2 == 1 {
            strong.push(from..plain.len());
        }
    }
    let bold = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        ..HighlightStyle::default()
    };
    // The font changes only between pieces that the highlights cut, also those that change nothing.
    let cuts = code
        .iter()
        .map(|part| (part.clone(), HighlightStyle::default()));
    let mut cuts: Vec<_> = cuts
        .chain(strong.into_iter().map(|part| (part, bold)))
        .collect();
    cuts.sort_by_key(|(part, _)| part.start);
    let mono = cx.theme().mono_font_family.clone();
    let code = code.into_iter().map(|part| (part, mono.clone()));
    let plain = SharedString::from(plain);
    let shown = StyledText::new(plain.clone()).with_highlights(cuts);
    said(id, Role::Label, plain).child(shown.with_font_family_overrides(code))
}

/// Those that agents know of.
fn seen(workspace: &Workspace) -> impl Iterator<Item = &Source> {
    let sources = workspace.sources();
    sources
        .filter(|source| workspace.agent_mode(source.id) > AgentMode::Off)
        .map(AsRef::as_ref)
}
