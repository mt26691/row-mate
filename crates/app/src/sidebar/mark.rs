//! What stands in the place of a source's icon while something is up with it.

use crate::{parts, strings::sources as text, theme::tokens::Palette};
use gpui_kit::{
    App, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Window, assets::IconName,
    component::tooltip::Tooltip, div, px,
};
use tandem_core::{Removal, SourceId, Workspace};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    /// The human is asked for its password, and has not answered yet.
    Waits,
    Removing,
}

impl Mark {
    pub fn of(source: SourceId, workspace: &Workspace) -> Option<Self> {
        if workspace.removal(source) == Some(Removal::UnderWay) {
            return Some(Self::Removing);
        }
        let question = workspace.password_question(source);
        question
            .is_some_and(|question| !question.answered)
            .then_some(Self::Waits)
    }

    /// Behind the name of the source, for a screen reader.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Waits => text::WAITS,
            Self::Removing => text::REMOVING,
        }
    }
}

/// As wide as the icon whose place it takes.
pub(super) fn icon(
    source: SourceId,
    name: &str,
    mark: Option<Mark>,
    palette: &Palette,
) -> impl IntoElement + use<> {
    let icon = div()
        .id(("source-icon", source.number()))
        .test_support()
        .flex_none()
        .size(px(14.));
    match mark {
        Some(Mark::Waits) => {
            let tip = SharedString::from(text::waits_for_password(name));
            icon.tooltip(move |window, cx| {
                let tip = tip.clone();
                let says = move |_: &mut Window, _: &mut App| {
                    parts::said("source-tip", Role::Label, tip.clone()).child(tip.clone())
                };
                Tooltip::element(says).build(window, cx)
            })
            // As dark as the name, because there is something to do.
            .child(parts::small(IconName::Key).text_color(palette.text))
        }
        Some(Mark::Removing) => icon.child(parts::ring(("source-ring", source.number()))),
        None => icon.child(parts::small(IconName::Database).text_color(palette.text_3)),
    }
}
