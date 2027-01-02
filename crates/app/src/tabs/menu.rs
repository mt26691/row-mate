//! The menu of a tab.

use super::{Place, Tabs, names};
use crate::{
    commands::{self, tabs as actions},
    parts::menu::{OpenMenu, entry},
    strings::tabs as text,
};
use gpui_kit::{Context, Pixels, Point, SharedString, Window, component::menu::PopupMenuItem, px};
use tandem_core::{ClosedTab, TabId, Workspace};

const WIDTH: Pixels = px(250.);

impl Tabs {
    pub(super) fn open_menu(
        &mut self,
        tab: TabId,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.list = None;
        let workspace = self.desk.read(cx).workspace();
        let Some(side) = workspace.tab(tab).map(|tab| tab.side) else {
            return;
        };
        let beside = workspace.tabs().iter().filter(|other| other.side == side);
        let beside: Vec<_> = beside.map(|tab| tab.id).collect();
        let (first, last) = (beside.first() == Some(&tab), beside.last() == Some(&tab));
        let name = self.names.get(&tab).map(|name| name.text.clone());
        let reopens = workspace.closed_tabs().first().map(|closed| closed.tab.id);
        let reopen = reopen_says(workspace.closed_tabs().first(), workspace);
        let can_change = workspace.sources().next().is_some();
        let can_leave = workspace.tabs().len() > 1 || self.beside(tab, cx).is_some();

        let this = cx.weak_entity();
        let item = |label: SharedString,
                    command: &'static commands::Command,
                    act: fn(&mut Tabs, TabId, &mut Window, &mut Context<Tabs>)| {
            let this = this.clone();
            entry(label, command).on_click(move |_, window, cx| {
                // Otherwise the window is going.
                let _ = this.update(cx, |tabs, cx| act(tabs, tab, window, cx));
            })
        };
        let rename = item(
            text::RENAME.into(),
            &actions::RENAME,
            |tabs, tab, window, cx| {
                // The focus is in the menu now, and that goes.
                let before = tabs.menu.as_ref().and_then(|menu| menu.before().cloned());
                tabs.rename(tab, before, window, cx);
            },
        );
        let duplicate = item(
            text::DUPLICATE.into(),
            &actions::DUPLICATE,
            |tabs, tab, window, cx| tabs.duplicate(tab, window, cx),
        );
        let change = item(
            text::CHANGE_SOURCE.into(),
            &actions::CHANGE_SOURCE,
            |tabs, tab, window, cx| tabs.choose_source(tab, window, cx),
        );
        let left = item(
            text::MOVE_LEFT.into(),
            &actions::MOVE_LEFT,
            |tabs, tab, _, cx| {
                tabs.shift(Place::Tab(tab), -1, cx);
            },
        );
        let right = item(
            text::MOVE_RIGHT.into(),
            &actions::MOVE_RIGHT,
            |tabs, tab, _, cx| {
                tabs.shift(Place::Tab(tab), 1, cx);
            },
        );
        let other = item(
            text::OTHER_SIDE.into(),
            &actions::TO_OTHER_SIDE,
            |tabs, tab, window, cx| tabs.move_over(tab, window, cx),
        );
        let new = item(text::NEW.into(), &actions::NEW, |tabs, _, window, cx| {
            tabs.new_tab(window, cx);
        });
        let close = item(
            text::CLOSE.into(),
            &actions::CLOSE,
            |tabs, tab, window, cx| {
                tabs.close(Place::Tab(tab), window, cx);
            },
        );
        let reopen = entry(reopen, &actions::REOPEN).on_click({
            let this = this.clone();
            move |_, window, cx| {
                if let Some(closed) = reopens {
                    let _ = this.update(cx, |tabs, cx| tabs.reopen(closed, window, cx));
                }
            }
        });
        let menu = OpenMenu::open(
            Some(at),
            |tabs: &mut Self| &mut tabs.menu,
            |menu| {
                menu.min_w(WIDTH)
                    .max_w(px(360.))
                    .accessibility_label(text::menu_of(&name.unwrap_or_default()))
                    .item(rename)
                    .item(duplicate)
                    .item(change.disabled(!can_change))
                    .item(PopupMenuItem::separator())
                    .item(left.disabled(first))
                    .item(right.disabled(last))
                    .item(other.disabled(!can_leave))
                    .item(PopupMenuItem::separator())
                    .item(new)
                    .item(close)
                    .item(reopen.disabled(reopens.is_none()))
            },
            window,
            cx,
        );
        self.menu = Some(menu);
        cx.notify();
    }
}

/// `Reopen “refunds today”`, or only the word if there is nothing to reopen.
pub(super) fn reopen_says(closed: Option<&ClosedTab>, workspace: &Workspace) -> SharedString {
    match closed {
        Some(closed) => text::reopen(&names::of(&closed.tab, workspace)).into(),
        None => text::REOPEN.into(),
    }
}
