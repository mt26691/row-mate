//! The menu of a source. What an entry does is where that is at home; here is only which of them there are.

use super::{Sidebar, mark::Mark};
use crate::{
    commands::{self, sources::REMOVE, tabs::NEW},
    parts::menu::{OpenMenu, entry, line},
    strings::sources as text,
};
use gpui_kit::{
    Context, ParentElement, Pixels, Point, SharedString, Window, component::menu::PopupMenuItem,
    point, px,
};
use tandem_core::{Command, RunState, SourceId, TabId, Workspace};

const WIDTH: Pixels = px(230.);

impl Sidebar {
    /// Below the row that has the focus. `false` if none has it.
    pub(super) fn menu_by_key(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut rows = self.rows.iter().enumerate();
        let Some((at, (source, _))) = rows.find(|(_, (_, row))| row.is_focused(window)) else {
            return false;
        };
        let source = *source;
        let row = self.scroll.bounds_for_item(at).unwrap_or_default();
        self.open_menu(
            source,
            point(row.left() + px(10.), row.bottom()),
            window,
            cx,
        );
        true
    }

    pub(super) fn open_menu(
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
        let menu = OpenMenu::open(
            Some(at),
            |side: &mut Self| &mut side.menu,
            |menu| {
                menu.min_w(WIDTH)
                    .max_w(px(360.))
                    .accessibility_label(text::menu_of(&name))
                    .item(new)
                    .separator()
                    .item(edit)
                    .item(copy)
                    .item(close.disabled(idle.is_empty()))
                    .separator()
                    .item(remove)
            },
            window,
            cx,
        );
        self.menu = Some(menu);
        self.menu_of = Some(source);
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
