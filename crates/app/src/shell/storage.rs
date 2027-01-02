//! The line that says that our own storage does not work, over everything that would be lost, and the question before the
//! human quits although it would bring something back that they have closed to agents.

use crate::{
    desk::Desk,
    errors::foreign,
    parts::{
        self,
        question::{Focus, Question, safe},
        quiet, said,
    },
    strings::{form::Words, storage as text},
    tabs::Tabs,
    theme::{self, tokens},
};
use gpui_kit::{
    App, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    TestSupportExt, Window,
    component::{h_flex, live_region::LiveRegion, v_flex},
    div, px,
};
use std::time::Duration;
use tandem_core::{AgentsState, ComesBack, Event, StorageState, StoreError, Workspace};

/// The disk usually answers sooner, and a word that is gone at once cannot be read.
const SAYS_SO_AFTER: Duration = Duration::from_millis(300);

pub struct Storage {
    desk: Entity<Desk>,
    tabs: Entity<Tabs>,
    button: FocusHandle,
    trouble: Option<Trouble>,
    trying: Option<Trying>,
    /// It works again, and a screen reader says so.
    is_over: Option<&'static str>,
    _changes: Subscription,
}

struct Trouble {
    why: StoreError,
    /// Whether it is about the tabs.
    tabs: bool,
    /// What the human has closed to agents and what the next start would open again.
    agents: Vec<Words>,
    /// Somebody has tried again without success.
    tried: bool,
}

impl Trouble {
    fn of(workspace: &Workspace) -> Option<Self> {
        let agents = comes_back(workspace);
        let (why, tabs) = match (workspace.storage(), workspace.agents_state()) {
            (StorageState::NotSaved(why), _) => (why, true),
            (StorageState::Works, AgentsState::Stopped(why)) if !agents.is_empty() => (why, false),
            (StorageState::Works, _) => return None,
        };
        Some(Self {
            why,
            tabs,
            agents,
            tried: false,
        })
    }

    /// First what stands out.
    fn words(&self) -> Words {
        let Some(((what, then), more)) = self.agents.split_first() else {
            let what = match self.tried {
                true => text::STILL_NOT_SAVED,
                false => text::NOT_SAVED,
            };
            return (what.to_owned(), text::why(self.why).to_owned());
        };
        let what = format!("{what}{}", text::could_not_be_saved(more.len(), self.tried));
        let why = text::why_only(self.why);
        let tabs = match self.tabs {
            true => text::TABS_NEITHER,
            false => "",
        };
        (what, [why, then, tabs].join(" ").trim_end().to_owned())
    }

    fn over(&self) -> &'static str {
        match self.tabs {
            true => text::SAVED_AGAIN,
            false => text::CLOSED_IS_SAVED,
        }
    }
}

/// What the next start would open again, because saving it has failed.
///
/// Until T215 is here, nobody is asked about what is still on its way to the disk. From then on, whoever quits in that
/// moment waits for the disk as for the text of a tab, and is asked if it does not answer.
pub fn not_saved(workspace: &Workspace) -> &[ComesBack] {
    match workspace.agents_state() {
        AgentsState::Stopped(_) => workspace.comes_back(),
        AgentsState::Allowed | AgentsState::Paused => &[],
    }
}

/// The same in words.
fn comes_back(workspace: &Workspace) -> Vec<Words> {
    let closed = not_saved(workspace).iter().map(|closed| {
        let name = match closed {
            ComesBack::Client(agent) | ComesBack::OldToken(agent) => foreign::name(agent),
            ComesBack::WhatWasThere | ComesBack::AllOfThem => String::new(),
            ComesBack::Source(source) => workspace
                .source(*source)
                .map(|source| foreign::name(&source.name))
                .unwrap_or_default(),
        };
        text::comes_back(closed, &name)
    });
    closed.collect()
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
            if matches!(event, Event::StorageChanged | Event::AgentsChanged) {
                line.follow(window, cx);
            }
        });
        let mut line = Self {
            desk,
            tabs,
            button: cx.focus_handle(),
            trouble: None,
            trying: None,
            is_over: None,
            _changes: changes,
        };
        line.follow(window, cx);
        line
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match Trouble::of(self.desk.read(cx).workspace()) {
            Some(mut trouble) => {
                trouble.tried = self.trouble.as_ref().is_some_and(|before| before.tried);
                self.trouble = Some(trouble);
                self.is_over = None;
            }
            None => {
                let over = self.trouble.take().map(|trouble| trouble.over());
                self.is_over = over.or(self.is_over);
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
                    (trouble.why, trouble.tried) = (why, true);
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
        let Some(trouble) = &self.trouble else {
            // A region that appears with words in it is read.
            return line.children(self.is_over.map(|words| {
                let words: SharedString = words.into();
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
        let (what, why) = trouble.words();
        let all = SharedString::from(format!("{what} {why}"));
        let slow = self.trying.as_ref().is_some_and(|trying| trying.slow);
        let label = if slow { text::TRYING } else { text::TRY_AGAIN };
        line.child(
            h_flex()
                .id("storage")
                .role(Role::Group)
                .aria_label(what.clone())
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
                        .aria_label(all.clone())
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
                        .child(
                            div()
                                .absolute()
                                .size_0()
                                .overflow_hidden()
                                .child(LiveRegion::new("storage-trouble", all).assertive()),
                        ),
                )
                .child(
                    parts::button("storage-again", label)
                        .track_focus(&self.button)
                        .on_click(cx.listener(|line, _, _, cx| line.try_again(cx))),
                ),
        )
    }
}

/// Covers the window while the human decides whether to quit all the same.
pub struct Leaving {
    focus: Focus,
    /// Who had the focus before.
    before: Option<FocusHandle>,
}

impl Leaving {
    /// `None` if nothing would come back, and so there is nothing to ask.
    pub fn ask(desk: &Entity<Desk>, window: &mut Window, cx: &mut App) -> Option<Self> {
        if not_saved(desk.read(cx).workspace()).is_empty() {
            return None;
        }
        let before = window.focused(cx);
        let focus = Focus {
            around: cx.focus_handle(),
            first: cx.focus_handle(),
        };
        focus.first.focus(window, cx);
        Some(Self { focus, before })
    }

    /// Nobody gets to what lies below.
    pub fn take_focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.first.focus(window, cx);
    }

    /// Returns `false` if nobody had it, and then somebody else has to take it.
    pub fn give_back(self, window: &mut Window, cx: &mut App) -> bool {
        let before = self.before.inspect(|before| before.focus(window, cx));
        before.is_some()
    }

    pub fn draw(
        &self,
        workspace: &Workspace,
        stay: impl Fn(&mut Window, &mut App) + Clone + 'static,
        palette: &tokens::Palette,
    ) -> Question {
        let why = match workspace.agents_state() {
            AgentsState::Stopped(why) => text::why_only(why),
            AgentsState::Allowed | AgentsState::Paused => "",
        };
        let tabs = matches!(workspace.storage(), StorageState::NotSaved(_));
        let tabs = tabs.then_some(text::TABS_ARE_LOST);
        let closed = comes_back(workspace);
        let says = [why.to_owned()]
            .into_iter()
            .chain(closed.iter().map(|(what, then)| format!("{what}. {then}")))
            .chain(tabs.map(str::to_owned));
        let says = says.collect::<Vec<_>>().join(" ");
        let closed = closed.into_iter().enumerate().map(|(at, (what, then))| {
            said(("quit-closed", at), Role::Label, format!("{what}. {then}"))
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(what))
                .child(div().text_color(palette.text_2).child(then))
        });
        let by_button = stay.clone();
        Question::new("quit-question", text::QUIT, says, self.focus.clone(), stay)
            .over_the_window()
            .child(quiet("quit-why", why, palette))
            .child(v_flex().gap(px(8.)).children(closed))
            .children(tabs.map(|tabs| quiet("quit-tabs", tabs, palette)))
            .answer(
                // Not blue, because it weakens a protection.
                parts::big_button("quit-all-the-same", text::QUIT_ALL_THE_SAME)
                    .outline()
                    // It is the last one, and the app ends with it.
                    .on_click(|_, window, _| window.remove_window()),
            )
            .answer(
                safe("quit-stay", text::STAY, move |_, window, cx| {
                    by_button(window, cx)
                })
                .track_focus(&self.focus.first),
            )
    }
}
