//! What stands at the foot of the sidebar while a source is removed. The system has a question of its own then, and it
//! can come up without saying why.

use super::Sidebar;
use crate::{strings::removing as text, theme::tokens};
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Task, TestSupportExt, component::live_region::LiveRegion,
    div, px,
};
use std::time::Duration;
use tandem_core::{Removal, Workspace};

/// Mostly nobody is asked, and words that are gone at once only disturb.
const SAYS_SO_AFTER: Duration = Duration::from_millis(300);

#[derive(Default)]
pub(super) enum Foot {
    #[default]
    Nothing,
    Waits {
        _for: Task<()>,
    },
    Says,
}

impl Sidebar {
    pub(super) fn follow_removals(&mut self, cx: &mut Context<Self>) {
        let goes = is_something_going(self.desk.read(cx).workspace());
        match self.foot {
            _ if !goes => self.foot = Foot::Nothing,
            Foot::Nothing => {
                let patience = cx.background_executor().timer(SAYS_SO_AFTER);
                self.foot = Foot::Waits {
                    _for: cx.spawn(async move |side, cx| {
                        patience.await;
                        // The only error is that the window is gone.
                        let _ = side.update(cx, |side, cx| {
                            side.foot = Foot::Says;
                            cx.notify();
                        });
                    }),
                };
            }
            Foot::Waits { .. } | Foot::Says => {}
        }
    }

    pub(super) fn draw_foot(&self, palette: &tokens::Palette) -> Option<impl IntoElement + use<>> {
        if !matches!(self.foot, Foot::Says) {
            return None;
        }
        let words = SharedString::from(text::keychain_may_ask());
        let foot = div()
            .id("sidebar-foot")
            .role(Role::Label)
            .aria_label(words.clone())
            .test_support()
            .relative()
            .flex_none()
            .px(px(12.))
            .py(px(8.))
            .border_t_1()
            .border_color(palette.line)
            .text_size(tokens::size::META)
            .text_color(palette.text_2)
            .child(words.clone())
            .child(
                div()
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .child(LiveRegion::new("sidebar-news", words)),
            );
        Some(foot)
    }
}

fn is_something_going(workspace: &Workspace) -> bool {
    let readable = workspace.sources().map(|source| source.id);
    let others = workspace.unreadable_sources().iter().map(|one| one.id);
    let mut all = readable.chain(others);
    all.any(|source| workspace.removal(source) == Some(Removal::UnderWay))
}
