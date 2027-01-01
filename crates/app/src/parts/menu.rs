//! A menu that opens where it is told to: by a key, from another menu, or at the mouse. Those of the kit open only by
//! themselves, when somebody presses what they belong to.

use crate::{
    commands::Command,
    parts,
    theme::{self, tokens},
};
use gpui_kit::{
    Anchored, AnyElement, Context, DismissEvent, Entity, FocusHandle, Focusable, IntoElement,
    ParentElement, Pixels, Point, SharedString, Styled, Subscription, Window, anchored,
    component::{
        h_flex,
        menu::{PopupMenu, PopupMenuItem},
    },
    deferred, div,
    prelude::FluentBuilder,
    px, relative,
};

/// The owner keeps it, draws it with [`Self::draw`], and has it no more once it is closed.
pub(crate) struct OpenMenu {
    at: Option<Point<Pixels>>,
    menu: Entity<PopupMenu>,
    /// What had the focus before, and has it again afterwards, unless what was chosen takes the focus itself.
    before: Option<FocusHandle>,
    _closes: Subscription,
}

impl OpenMenu {
    /// `slot` is where the owner keeps it. Without `at` it opens where the owner draws it.
    pub fn open<T: 'static>(
        at: Option<Point<Pixels>>,
        slot: fn(&mut T) -> &mut Option<Self>,
        build: impl FnOnce(PopupMenu) -> PopupMenu,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Self {
        let before = window.focused(cx);
        let menu = PopupMenu::build(window, cx, |menu, _, _| match &before {
            Some(before) => build(menu).action_context(before.clone()),
            None => build(menu),
        });
        let closes = cx.subscribe(&menu, move |owner, _, _: &DismissEvent, cx| {
            *slot(owner) = None;
            cx.notify();
        });
        menu.focus_handle(cx).focus(window, cx);
        Self {
            at,
            menu,
            before,
            _closes: closes,
        }
    }

    pub fn before(&self) -> Option<&FocusHandle> {
        self.before.as_ref()
    }

    /// Above everything else, and never outside of the window.
    pub fn draw(&self) -> AnyElement {
        let menu = anchored()
            .when_some(self.at, Anchored::position)
            .snap_to_window_with_margin(px(8.))
            .child(self.menu.clone());
        deferred(menu).with_priority(1).into_any_element()
    }
}

/// An entry with the keys of its command at the end.
pub(crate) fn entry(label: impl Into<SharedString>, command: &'static Command) -> PopupMenuItem {
    let label = label.into();
    PopupMenuItem::element({
        let label = label.clone();
        move |_, _| {
            line()
                .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                .children(parts::keys(command))
        }
    })
    .accessibility_label(label)
}

/// The content of an entry, in the sizes of the design.
pub(crate) fn line() -> gpui_kit::Div {
    h_flex()
        .flex_1()
        .min_w_0()
        .gap(px(8.))
        .text_size(tokens::size::BODY)
        .line_height(relative(1.5))
}

/// Words at the foot that nobody can choose.
pub(crate) fn foot(words: impl Into<SharedString>) -> PopupMenuItem {
    let words = words.into();
    PopupMenuItem::element({
        let words = words.clone();
        move |_, cx| {
            line()
                .text_size(tokens::size::META)
                .text_color(theme::palette(cx).text_2)
                .child(words.clone())
        }
    })
    .accessibility_label(words)
    .disabled(true)
}
