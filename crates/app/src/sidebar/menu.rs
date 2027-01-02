//! The menu of a source. What an entry does is where that is at home; here is only which of them there are.

use super::mark::Mark;
use crate::{
    commands::{
        self,
        sources::{GROUP, REMOVE},
        tabs::NEW,
    },
    parts::menu::{OpenMenu, entry, line},
    schema::{Key, Tree},
    strings::{groups, sources as text},
};
use gpui_kit::{
    Context, ParentElement, Pixels, Point, SharedString, Window,
    component::menu::{PopupMenu, PopupMenuItem},
    prelude::FluentBuilder,
    px,
};
use tandem_core::{Command, RunState, SourceId, TabId, Workspace};

const WIDTH: Pixels = px(230.);

impl Tree {
    pub(crate) fn open_source_menu(
        &mut self,
        source: SourceId,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = self.desk.read(cx).workspace();
        // One that is being removed can do nothing any more, and says so in its row.
        let busy = Mark::of(source, workspace) == Some(Mark::Removing);
        let Some(of) = workspace.source(source).filter(|_| !busy) else {
            return;
        };
        let (name, idle) = (of.name.clone(), idle_sessions(source, workspace));

        let this = cx.weak_entity();
        let item =
            |label: SharedString,
             command: Option<&'static commands::Command>,
             act: fn(&mut Self, SourceId, &mut Window, &mut Context<Self>)| {
                let this = this.clone();
                let entry = match command {
                    Some(command) => entry(label, command),
                    None => PopupMenuItem::element({
                        let label = label.clone();
                        move |_, _| line().child(label.clone())
                    })
                    .accessibility_label(label),
                };
                entry.on_click(move |_, window, cx| {
                    // Otherwise the window is going.
                    let _ = this.update(cx, |side, cx| act(side, source, window, cx));
                })
            };
        let new = item(
            text::NEW_TAB.into(),
            Some(&NEW),
            |side, source, window, cx| {
                side.tabs
                    .update(cx, |tabs, cx| tabs.open(source, window, cx));
            },
        );
        let edit = item(text::EDIT.into(), None, |side, source, window, cx| {
            side.tabs
                .update(cx, |tabs, cx| tabs.edit(source, window, cx));
        });
        let copy = item(text::COPY.into(), None, |side, source, window, cx| {
            side.tabs
                .update(cx, |tabs, cx| tabs.copy(source, window, cx));
        });
        let group = item(
            groups::CHOOSE.into(),
            Some(&GROUP),
            |side, source, window, cx| side.choose_group(source, window, cx),
        );
        let close = item(
            text::close_sessions(idle.len()).into(),
            None,
            |side, source, _, cx| {
                side.desk.update(cx, |desk, cx| {
                    for tab in idle_sessions(source, desk.workspace()) {
                        // Refused only if the tab is closed, and its session with it.
                        let _ = desk.send(Command::EndSession { tab }, cx);
                    }
                });
            },
        );
        let remove = item(
            text::REMOVE.into(),
            Some(&REMOVE),
            |side, source, window, cx| side.ask_to_remove(source, window, cx),
        );
        let read = self.read_again(source, None, cx);
        let agents = self.agents_part(source, cx);
        let menu = OpenMenu::open(
            Some(at),
            |side: &mut Self| &mut side.menu,
            |menu| {
                menu.min_w(WIDTH)
                    .max_w(px(360.))
                    .accessibility_label(text::menu_of(&name))
                    .item(new)
                    .when_some(read, PopupMenu::item)
                    .separator()
                    .when(!agents.is_empty(), |menu| {
                        let menu = agents.into_iter().fold(menu, PopupMenu::item);
                        menu.separator()
                    })
                    .item(edit)
                    .item(copy)
                    .item(group)
                    .item(close.disabled(idle.is_empty()))
                    .separator()
                    .item(remove)
            },
            window,
            cx,
        );
        self.menu = Some(menu);
        self.menu_of = Some(Key::Source(source));
        cx.notify();
    }
}

/// The tabs that hold a connection to this source while nothing runs on it.
fn idle_sessions(source: SourceId, workspace: &Workspace) -> Vec<TabId> {
    let tabs = workspace.tabs().iter();
    let of_source = tabs.filter(|tab| tab.source == source);
    of_source
        .filter(|tab| workspace.session(tab.id).is_some())
        .filter(|tab| {
            let run = tab.run.and_then(|run| workspace.run(run));
            run.is_none_or(|run| matches!(run.state, RunState::Finished(_)))
        })
        .map(|tab| tab.id)
        .collect()
}
