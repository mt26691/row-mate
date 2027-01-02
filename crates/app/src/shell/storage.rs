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
/// The runtime gives a text up after so long, until the disk answers after all. A source is given up here.
const GIVES_UP_AFTER: Duration = Duration::from_secs(5);

pub struct Storage {
    desk: Entity<Desk>,
    tabs: Entity<Tabs>,
    button: FocusHandle,
    /// Why the tabs are not being saved.
    trouble: Option<StoreError>,
    trying: Option<Trying>,
    /// The disk has not answered about some source for too long. Until it does, no other try can begin there.
    sources_hang: bool,
    /// Somebody has tried again, and since then something was never saved.
    still: bool,
    /// It works again, and a screen reader says so.
    is_over: bool,
    _changes: Subscription,
}

struct Trying {
    slow: bool,
    /// The disk has answered about the tabs, and maybe not about every source.
    tabs_are_done: bool,
    /// For the human.
    tried: bool,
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
            sources_hang: false,
            still: false,
            is_over: false,
            _changes: changes,
        };
        line.follow(window, cx);
        line
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.desk.read(cx).workspace().storage();
        self.is(state, window, cx);
        self.has_answered(cx);
    }

    /// The try is over when the disk has answered about everything, or is not expected to.
    fn has_answered(&mut self, cx: &mut Context<Self>) {
        let desk = self.desk.read(cx);
        let is_saving = desk.is_saving_sources();
        self.sources_hang &= is_saving;
        if is_saving && !self.sources_hang {
            return;
        }
        let trying = self.trying.take_if(|trying| trying.tabs_are_done);
        self.still |= trying.is_some_and(|trying| trying.tried);
        self.still &= self.trouble.is_some() || !desk.unsaved_sources().is_empty();
        cx.notify();
    }

    fn is(&mut self, state: StorageState, window: &mut Window, cx: &mut Context<Self>) {
        match state {
            StorageState::NotSaved(why) => {
                self.trouble = Some(why);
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

    /// Why the tabs are not being saved, if that is so.
    pub fn trouble(&self) -> Option<StoreError> {
        self.trouble
    }

    /// The disk says nothing about some source, and nobody waits for it any more.
    pub fn do_sources_hang(&self) -> bool {
        self.sources_hang
    }

    /// Somebody has tried again, and it did not help.
    pub fn is_still_not_saved(&self) -> bool {
        self.still
    }

    /// For the human, who then reads that it did not help.
    pub fn try_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_now(true, window, cx);
    }

    pub fn save_now(&mut self, tried: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(trying) = &mut self.trying {
            trying.tried |= tried;
            return;
        }
        // A disk that is full refuses both, and about the sources nobody else asks it again.
        self.desk.update(cx, |desk, _| desk.save_sources_again());
        let answer = self.desk.read(cx).runtime().save_again();
        let answered = cx.spawn_in(window, async move |line, cx| {
            let state = answer.await;
            // The only error is that the window is gone.
            let _ = line.update_in(cx, |line, window, cx| {
                if let Some(trying) = &mut line.trying {
                    trying.tabs_are_done = true;
                }
                // The workspace says so too, but only if it is news, and later.
                line.is(state, window, cx);
                line.has_answered(cx);
            });
        });
        let clock = cx.spawn(async move |line, cx| {
            cx.background_executor().timer(SAYS_SO_AFTER).await;
            let _ = line.update(cx, |line, cx| {
                if let Some(trying) = &mut line.trying {
                    trying.slow = true;
                    cx.notify();
                }
            });
            let rest = GIVES_UP_AFTER - SAYS_SO_AFTER;
            cx.background_executor().timer(rest).await;
            let _ = line.update(cx, |line, cx| {
                line.sources_hang = true;
                line.has_answered(cx);
            });
        });
        self.trying = Some(Trying {
            slow: false,
            tabs_are_done: false,
            tried,
            _for: [answered, clock],
        });
        cx.notify();
    }
}

impl Render for Storage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let line = div().flex_none();
        let Some(why) = self.trouble else {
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
        let what = match self.still {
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
