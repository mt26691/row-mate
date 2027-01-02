//! The line that says that our own storage does not work, over everything that would be lost, and the question before the
//! human quits although the disk does not have what they typed.

use crate::{
    desk::Desk,
    parts::{
        self,
        question::{Focus, Question, safe},
        quiet,
    },
    strings::storage as text,
    tabs::{self, Tabs},
    theme::{self, tokens},
};
use gpui_kit::{
    App, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    TestSupportExt, Window,
    base::actions::Cancel,
    component::{button::ButtonVariants, h_flex, live_region::LiveRegion},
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

    /// For the human, who then reads that it did not help.
    fn try_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_now(true, window, cx);
    }

    fn save_now(&mut self, tried: bool, window: &mut Window, cx: &mut Context<Self>) {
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
                        .on_click(cx.listener(|line, _, window, cx| line.try_again(window, cx))),
                ),
        )
    }
}

/// What the kit calls every menu.
const MENU: &str = "PopupMenu";

/// Somebody wants to quit, and the disk does not have all of their text.
pub struct Leaving {
    desk: Entity<Desk>,
    storage: Entity<Storage>,
    focus: Focus,
    /// Who had the focus before the question. `None` while nobody was asked.
    before: Option<Option<FocusHandle>>,
}

/// What is to be done about somebody who wants to quit.
pub enum Next {
    /// The disk usually answers before anybody could read a question.
    Wait,
    Ask,
    /// Everything is saved.
    Go,
}

impl Leaving {
    /// Tries to save at once. `None` if nothing would be lost, and so there is nothing to ask.
    pub fn of(
        desk: &Entity<Desk>,
        storage: &Entity<Storage>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        if desk.read(cx).unsaved_tabs().is_empty() {
            return None;
        }
        storage.update(cx, |storage, cx| storage.save_now(false, window, cx));
        Some(Self {
            desk: desk.clone(),
            storage: storage.clone(),
            focus: Focus {
                around: cx.focus_handle(),
                first: cx.focus_handle(),
            },
            before: None,
        })
    }

    pub fn next(&self, cx: &App) -> Next {
        let storage = self.storage.read(cx);
        match (&storage.trying, storage.trouble) {
            (Some(trying), _) if !trying.slow => Next::Wait,
            (None, None) => Next::Go,
            _ => Next::Ask,
        }
    }

    pub fn asks(&self) -> bool {
        self.before.is_some()
    }

    pub fn ask(&mut self, window: &mut Window, cx: &mut App) {
        if self.asks() {
            return;
        }
        // A menu would lie above the question. Closed in its own way, it gives the focus back.
        let in_menu = window.context_stack();
        let in_menu = in_menu.iter().any(|context| context.contains(MENU));
        if let Some(menu) = window.focused(cx).filter(|_| in_menu) {
            menu.dispatch_action(&Cancel, window, cx);
        }
        self.before = Some(window.focused(cx));
        self.take_focus(window, cx);
        // Quitting works from the menu too, while the window is behind another one or minimised.
        if !window.is_window_active() {
            cx.activate(true);
            window.activate_window();
        }
    }

    /// Nobody gets to what lies below.
    pub fn take_focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.first.focus(window, cx);
    }

    /// Returns `false` if nobody had it, and then somebody else has to take it.
    pub fn give_back(self, window: &mut Window, cx: &mut App) -> bool {
        match self.before {
            None => true,
            Some(before) => {
                let before = before.inspect(|before| before.focus(window, cx));
                before.is_some()
            }
        }
    }

    pub fn draw(
        &self,
        stay: impl Fn(&mut Window, &mut App) + Clone + 'static,
        palette: &tokens::Palette,
        cx: &App,
    ) -> Option<Question> {
        let desk = self.desk.read(cx);
        let unsaved = desk.unsaved_tabs();
        // What somebody sees before them comes first, if it is among them.
        let workspace = desk.workspace();
        let layout = workspace.layout();
        let on_top = layout.on_top(layout.focused);
        let first = unsaved.iter().find(|tab| Some(tab.id) == on_top);
        let first = first.or(unsaved.first())?;
        let (name, more) = (tabs::full_name(first, workspace), unsaved.len() - 1);

        let storage = self.storage.read(cx);
        let slow = storage.trying.as_ref().is_some_and(|trying| trying.slow);
        let (title, why) = match storage.trouble {
            Some((why, tried)) => (text::not_saved(&name, more, tried), text::why_only(why)),
            None => (text::saving(&name, more), text::DISK_IS_SLOW),
        };
        let why = format!("{why} {}", text::WHAT_IS_LOST);
        let says = format!("{why} {}", text::GOES_BY_ITSELF);
        let label = if slow { text::TRYING } else { text::TRY_AGAIN };
        let (again, by_button) = (self.storage.clone(), stay.clone());
        let question = Question::new("quit-question", title, says, self.focus.clone(), stay)
            .over_the_window()
            .child(quiet("quit-why", why, palette).text_color(palette.text))
            .child(quiet("quit-then", text::GOES_BY_ITSELF, palette))
            .answer(
                parts::big_button("quit-try-again", label)
                    .primary()
                    .on_click(move |_, window, cx| {
                        again.update(cx, |storage, cx| storage.try_again(window, cx));
                    }),
            )
            .answer(
                // Not blue, because it destroys something.
                parts::big_button("quit-all-the-same", text::quit_all_the_same(unsaved.len()))
                    .outline()
                    // It is the last one, and the app ends with it.
                    .on_click(|_, window, _| window.remove_window()),
            )
            .answer(
                safe("quit-stay", text::STAY, move |_, window, cx| {
                    by_button(window, cx)
                })
                .track_focus(&self.focus.first),
            );
        Some(question)
    }
}
