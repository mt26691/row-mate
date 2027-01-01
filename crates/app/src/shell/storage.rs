//! The line that says that our own storage does not work, over everything that would be lost.

use crate::{
    desk::Desk,
    parts,
    strings::storage as text,
    tabs::Tabs,
    theme::{self, tokens},
};
use gpui_kit::{
    Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    TestSupportExt, Window,
    component::{h_flex, live_region::LiveRegion},
    div, px,
};
use std::time::Duration;
use tandem_core::{Event, StorageState, StoreError};

/// The disk usually answers sooner, and a word that is gone at once cannot be read.
const SAYS_SO_AFTER: Duration = Duration::from_millis(300);

pub struct Storage {
    desk: Entity<Desk>,
    tabs: Entity<Tabs>,
    button: FocusHandle,
    /// Since when it does not work, and whether somebody has tried again without success.
    trouble: Option<(StoreError, bool)>,
    trying: Option<Trying>,
    /// It works again, and a screen reader says so.
    is_over: bool,
    _changes: Subscription,
}

struct Trying {
    slow: bool,
    _for: [Task<()>; 2],
}

impl Storage {
    pub fn new(
        desk: Entity<Desk>,
        tabs: Entity<Tabs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = cx.subscribe_in(&desk, window, |line, _, event, window, cx| {
            if matches!(event, Event::StorageChanged) {
                line.follow(window, cx);
            }
        });
        let mut line = Self {
            desk,
            tabs,
            button: cx.focus_handle(),
            trouble: None,
            trying: None,
            is_over: false,
            _changes: changes,
        };
        line.follow(window, cx);
        line
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.desk.read(cx).workspace().storage() {
            StorageState::NotSaved(why) => {
                let tried = self.trouble.is_some_and(|(_, tried)| tried);
                self.trouble = Some((why, tried));
                self.is_over = false;
            }
            StorageState::Works => {
                self.is_over |= self.trouble.take().is_some();
                // The button goes, and nobody would have the focus.
                if self.button.is_focused(window) {
                    self.tabs.update(cx, |tabs, cx| tabs.take_focus(window, cx));
                }
            }
        }
        cx.notify();
    }

    fn try_again(&mut self, cx: &mut Context<Self>) {
        if self.trying.is_some() {
            return;
        }
        let answer = self.desk.read(cx).runtime().save_again();
        let answered = cx.spawn(async move |line, cx| {
            let state = answer.await;
            // The only error is that the window is gone.
            let _ = line.update(cx, |line: &mut Self, cx| {
                line.trying = None;
                // If it works, the workspace says so, and then the line goes.
                if let (StorageState::NotSaved(why), Some(trouble)) = (state, &mut line.trouble) {
                    *trouble = (why, true);
                }
                cx.notify();
            });
        });
        let patience = cx.background_executor().timer(SAYS_SO_AFTER);
        let clock = cx.spawn(async move |line, cx| {
            patience.await;
            let _ = line.update(cx, |line, cx| {
                if let Some(trying) = &mut line.trying {
                    trying.slow = true;
                    cx.notify();
                }
            });
        });
        self.trying = Some(Trying {
            slow: false,
            _for: [answered, clock],
        });
    }
}

impl Render for Storage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let line = div().flex_none();
        let Some((why, tried)) = self.trouble else {
            // A region that appears with words in it is read.
            return line.children(self.is_over.then(|| {
                let words: SharedString = text::SAVED_AGAIN.into();
                div()
                    .id("storage-announced")
                    .aria_label(words.clone())
                    .test_support()
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .child(LiveRegion::new("storage-over", words).assertive())
            }));
        };
        let what = match tried {
            true => text::STILL_NOT_SAVED,
            false => text::NOT_SAVED,
        };
        let why = text::why(why);
        let slow = self.trying.as_ref().is_some_and(|trying| trying.slow);
        let label = if slow { text::TRYING } else { text::TRY_AGAIN };
        line.child(
            h_flex()
                .id("storage")
                .role(Role::Group)
                .aria_label(what)
                .test_support()
                .min_h(px(36.))
                .pl(px(12.))
                .pr(px(10.))
                .py(px(5.))
                .gap(px(8.))
                .border_b_1()
                .border_color(palette.line)
                .bg(palette.warning_tint)
                .text_size(tokens::size::BODY)
                .child(
                    h_flex()
                        .id("storage-says")
                        .aria_label(format!("{what} {why}"))
                        .test_support()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_none()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.warning)
                                .child(what),
                        )
                        .child(div().flex_1().min_w_0().child(why))
                        .child(div().absolute().size_0().overflow_hidden().child(
                            LiveRegion::new("storage-trouble", format!("{what} {why}")).assertive(),
                        )),
                )
                .child(
                    parts::button("storage-again", label)
                        .track_focus(&self.button)
                        .on_click(cx.listener(|line, _, _, cx| line.try_again(cx))),
                ),
        )
    }
}
