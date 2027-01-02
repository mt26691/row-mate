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

/// What came of saving, as far as anybody knows.
pub enum Outcome {
    /// It has only just begun.
    Trying,
    /// The disk takes its time.
    Slow,
    /// It works, or did the last time.
    Saved,
    /// And whether somebody has tried again.
    Failed(StoreError, bool),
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
        let state = self.desk.read(cx).workspace().storage();
        self.is(state, false, window, cx);
    }

    fn is(
        &mut self,
        state: StorageState,
        tried: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match state {
            StorageState::NotSaved(why) => {
                let tried = tried || self.trouble.is_some_and(|(_, tried)| tried);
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

    pub fn is_trying(&self) -> bool {
        self.trying.is_some()
    }

    /// Long enough that somebody wants to know why nothing happens.
    pub fn is_slow(&self) -> bool {
        self.trying.as_ref().is_some_and(|trying| trying.slow)
    }

    pub fn outcome(&self) -> Outcome {
        match (&self.trying, self.trouble) {
            (Some(trying), _) if !trying.slow => Outcome::Trying,
            (_, Some((why, tried))) => Outcome::Failed(why, tried),
            (Some(_), None) => Outcome::Slow,
            (None, None) => Outcome::Saved,
        }
    }

    /// For the human, who then reads that it did not help.
    pub fn try_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_now(true, window, cx);
    }

    pub fn save_now(&mut self, tried: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.trying.is_some() {
            return;
        }
        let answer = self.desk.read(cx).runtime().save_again();
        let answered = cx.spawn_in(window, async move |line, cx| {
            let state = answer.await;
            // The only error is that the window is gone.
            let _ = line.update_in(cx, |line, window, cx| {
                line.trying = None;
                // The workspace says so too, but only if it is news, and later.
                line.is(state, tried, window, cx);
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
        let label = match self.is_slow() {
            true => text::TRYING,
            false => text::TRY_AGAIN,
        };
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
                        .on_click(cx.listener(|line, _, window, cx| line.try_again(window, cx))),
                ),
        )
    }
}
