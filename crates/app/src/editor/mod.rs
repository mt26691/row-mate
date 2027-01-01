//! The upper half of a SQL tab: a row with its source and what can be done, and the text below.
//!
//! **Not built yet.** T110 puts the editor here, and its buttons into the row.

use crate::{
    desk::Desk,
    parts,
    strings::{editor as text, sources},
    theme::{self, tokens},
};
use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, TestSupportExt,
    Window,
    assets::IconName,
    component::{h_flex, v_flex},
    div, px,
};
use tandem_core::{Event, TabId};

pub struct Editor {
    desk: Entity<Desk>,
    tab: TabId,
    focus: FocusHandle,
    _events: Subscription,
}

impl Editor {
    pub fn new(desk: Entity<Desk>, tab: TabId, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(&desk, move |_, desk, event, cx| {
            let workspace = desk.read(cx).workspace();
            let source = workspace.tab(tab).map(|tab| tab.source);
            if let Event::SourceChanged(changed) = event
                && source == Some(*changed)
            {
                cx.notify();
            }
        });
        Self {
            desk,
            tab,
            focus: cx.focus_handle(),
            _events: events,
        }
    }

    fn row(&self, cx: &App) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let source = workspace
            .tab(self.tab)
            .and_then(|tab| workspace.source(tab.source));
        h_flex()
            .flex_none()
            .h(px(36.))
            .px(px(10.))
            .gap(px(8.))
            .border_b_1()
            .border_color(palette.line)
            .text_size(tokens::size::BODY)
            .children(source.map(|source| {
                let name = SharedString::from((*source.name).clone());
                h_flex()
                    .gap(px(6.))
                    .min_w_0()
                    .child(parts::small(IconName::Database).text_color(palette.text_2))
                    .child(
                        div()
                            .id("editor-source")
                            .role(Role::Label)
                            .aria_label(name.clone())
                            .test_support()
                            .truncate()
                            .child(name),
                    )
                    .child(parts::environment(
                        "editor-environment".into(),
                        source.environment,
                        sources::environment_label(source.environment),
                        palette,
                    ))
            }))
    }
}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        v_flex().size_full().child(self.row(cx)).child(
            div()
                .id("editor")
                .role(Role::Label)
                .aria_label(text::NOT_BUILT)
                .test_support()
                .track_focus(&self.focus)
                .flex_1()
                .p(px(14.))
                .text_color(palette.text_2)
                .child(text::NOT_BUILT),
        )
    }
}
