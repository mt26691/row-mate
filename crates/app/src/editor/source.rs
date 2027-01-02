//! The button that shows on which source and environment the tab is, and the menu that changes it.

use super::{Editor, newest_run};
use crate::{
    errors::foreign,
    groups,
    parts::{
        self,
        menu::{OpenMenu, foot, heading, line},
    },
    strings::{sources, tabs as text},
    theme::{self, tokens},
};
use gpui_kit::{
    Context, Focusable, IntoElement, ParentElement, SharedString, Styled, Window,
    assets::IconName,
    component::{Disableable, h_flex, menu::PopupMenuItem},
    div, px,
};
use std::sync::Arc;
use tandem_core::{Command, Source, SourceId};

const WIDTH: f32 = 300.;

impl Editor {
    pub(super) fn source_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let source = workspace.tab(self.tab);
        let source = source.and_then(|tab| workspace.source(tab.source));
        let none = workspace.sources().next().is_none();
        let (name, says): (SharedString, SharedString) = match source {
            Some(source) => {
                let name = foreign::name(&source.name);
                let says = text::source_of_tab(&name, source.environment);
                (name.into(), says.into())
            }
            // It was removed. The text is still there, and it can run on another one.
            None => (text::CHOOSE_SOURCE.into(), text::CHOOSE_SOURCE.into()),
        };
        let environment = source.map(|source| {
            parts::environment(
                "editor-environment".into(),
                source.environment,
                sources::environment_label(source.environment),
                palette,
            )
        });
        let button = parts::plain_button("editor-source", says)
            .track_focus(&self.source)
            .aria_expanded(self.menu.is_some())
            .child(
                h_flex()
                    .gap(px(6.))
                    // The kit sets its own size between the button and what is in it.
                    .text_size(tokens::size::BODY)
                    .child(parts::small(IconName::Database))
                    .child(div().max_w(px(280.)).truncate().child(name))
                    .children(environment)
                    .child(parts::small(IconName::ChevronDown)),
            )
            .disabled(none)
            .on_click(cx.listener(|editor, _, window, cx| editor.choose_source(window, cx)));
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(self.menu.as_ref().map(|menu| {
                let below = div().absolute().left_0().top(px(27.));
                below.child(menu.draw())
            }))
    }

    /// Opens the menu with all sources, under the one that the tab is on.
    pub(crate) fn choose_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let Some(tab) = workspace.tab(self.tab) else {
            return;
        };
        let now = tab.source;
        let goes = newest_run(workspace, self.tab).filter(|run| run.tally.rows > 0);
        let goes = goes.or_else(|| workspace.rows_before(self.tab));
        let goes = goes.and_then(|run| workspace.source(run.source));
        let changing = text::changing(goes.map(|source| foreign::name(&source.name)).as_deref());
        let all = groups::in_order(workspace);
        let items: Vec<_> = all
            .chunk_by(|one, other| groups::are_together(one, other))
            .enumerate()
            .flat_map(|(at, group)| {
                let name = group[0].group.as_ref();
                let name = name.map(|name| heading(foreign::name(name.as_str())));
                let line = (at > 0).then(PopupMenuItem::separator);
                let sources = group
                    .iter()
                    .map(|source| item(source, source.id == now, cx));
                line.into_iter().chain(name).chain(sources)
            })
            .collect();
        if items.is_empty() {
            return;
        }
        let menu = OpenMenu::open(
            None,
            |editor: &mut Self| &mut editor.menu,
            move |menu| {
                items
                    .into_iter()
                    .fold(menu, |menu, item| menu.item(item))
                    .min_w(px(WIDTH))
                    .max_w(px(420.))
                    .max_h(px(480.))
                    .scrollable(true)
                    .accessibility_label(text::CHOOSE_SOURCE)
                    .item(PopupMenuItem::separator())
                    .item(foot(changing))
            },
            window,
            cx,
        );
        self.menu = Some(menu);
        cx.notify();
    }

    /// Puts the tab on another source, and the cursor into the text: what comes next is to look at it and run it.
    fn change_source(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        // So that nothing of the last letters is missing, should somebody look at the text there.
        self.look(window, cx);
        let command = Command::SetTabSource {
            tab: self.tab,
            source,
        };
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        if sent.is_err() {
            self.say(Err(text::SOURCE_GONE), cx);
        }
        window.focus(&self.state.focus_handle(cx), cx);
    }
}

fn item(source: &Arc<Source>, now: bool, cx: &Context<Editor>) -> PopupMenuItem {
    let (id, environment) = (source.id, source.environment);
    let name = SharedString::from(foreign::name(&source.name));
    let editor = cx.weak_entity();
    PopupMenuItem::element({
        let name = name.clone();
        move |_, cx| {
            line()
                .child(parts::small(IconName::Database))
                .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                .child(parts::environment(
                    ("source-environment", id.number()).into(),
                    environment,
                    sources::environment_label(environment),
                    theme::palette(cx),
                ))
        }
    })
    .checked(now)
    .accessibility_label(text::source(&name, environment))
    .on_click(move |_, window, cx| {
        // Otherwise the tab was closed while its menu was open.
        let _ = editor.update(cx, |editor, cx| editor.change_source(id, window, cx));
    })
}
