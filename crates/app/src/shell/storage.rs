//! The line that says that our own storage does not work, over everything that would be lost.

use super::agents;
use crate::{
    desk::Desk,
    parts,
    strings::{form::Words, storage as text},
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
use tandem_core::{AgentsState, Event, StorageState, StoreError, Workspace};

/// The disk usually answers sooner, and a word that is gone at once cannot be read.
const SAYS_SO_AFTER: Duration = Duration::from_millis(300);
/// The runtime gives a text up after so long, until the disk answers after all. A source is given up here.
const GIVES_UP_AFTER: Duration = Duration::from_secs(5);

pub struct Storage {
    desk: Entity<Desk>,
    tabs: Entity<Tabs>,
    button: FocusHandle,
    trouble: Option<Trouble>,
    trying: Option<Trying>,
    /// The disk has not answered about some source for too long. Until it does, no other try can begin there.
    sources_hang: bool,
    /// Somebody has tried again, and since then something was never saved.
    still: bool,
    /// It works again, and a screen reader says so.
    is_over: Option<&'static str>,
    _changes: Subscription,
}

/// Each has its own error: one can work while the other does not, or has not answered yet. One of the two is there.
struct Trouble {
    tabs: Option<StoreError>,
    /// With what the human has decided about agents and what the next start would not know. At least one.
    agents: Option<(StoreError, Vec<Words>)>,
}

impl Trouble {
    fn of(tabs: StorageState, agents: StorageState, workspace: &Workspace) -> Option<Self> {
        let decided = || agents::not_saved(workspace).into_iter();
        let decided: Vec<_> = decided().map(|decision| decision.says).collect();
        let why = |state| match state {
            StorageState::NotSaved(why) => Some(why),
            StorageState::Works => None,
        };
        let agents = why(agents).filter(|_| !decided.is_empty());
        let trouble = Self {
            tabs: why(tabs),
            agents: agents.map(|why| (why, decided)),
        };
        (trouble.tabs.is_some() || trouble.agents.is_some()).then_some(trouble)
    }

    /// First what stands out.
    fn words(&self, still: bool) -> Words {
        let agents = self.agents.as_ref();
        let agents = agents.and_then(|(why, all)| Some((why, all.split_first()?)));
        let Some((why, ((what, then), more))) = agents else {
            let what = match still {
                true => text::STILL_NOT_SAVED,
                false => text::NOT_SAVED,
            };
            let why = self.tabs.map(text::why);
            return (what.to_owned(), why.unwrap_or_default().to_owned());
        };
        let what = format!("{what}{}", text::could_not_be_saved(more.len(), still));
        let why = text::why_only(*why);
        let tabs = match self.tabs {
            Some(_) => text::TABS_NEITHER,
            None => "",
        };
        (what, [why, then, tabs].join(" ").trim_end().to_owned())
    }

    fn over(&self) -> &'static str {
        match (self.tabs, &self.agents) {
            (Some(_), None) => text::SAVED_AGAIN,
            (Some(_), Some(_)) => text::ALL_SAVED_AGAIN,
            (None, _) => text::DECIDED_IS_SAVED,
        }
    }
}

struct Trying {
    slow: bool,
    /// The disk has answered about tabs and agents, and maybe not about every source.
    is_answered: bool,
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
            sources_hang: false,
            still: false,
            is_over: None,
            _changes: changes,
        };
        line.follow(window, cx);
        line
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let agents = match workspace.agents_state() {
            AgentsState::Stopped(why) => StorageState::NotSaved(why),
            AgentsState::Allowed | AgentsState::Paused => StorageState::Works,
        };
        self.is(workspace.storage(), agents, window, cx);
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
        let trying = self.trying.take_if(|trying| trying.is_answered);
        self.still |= trying.is_some_and(|trying| trying.tried);
        self.still &= self.trouble.is_some() || !desk.unsaved_sources().is_empty();
        cx.notify();
    }

    fn is(
        &mut self,
        tabs: StorageState,
        agents: StorageState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match Trouble::of(tabs, agents, self.desk.read(cx).workspace()) {
            Some(trouble) => {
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

    pub fn is_trying(&self) -> bool {
        self.trying.is_some()
    }

    /// Long enough that somebody wants to know why nothing happens.
    pub fn is_slow(&self) -> bool {
        self.trying.as_ref().is_some_and(|trying| trying.slow)
    }

    /// Why the tabs are not being saved, if that is so.
    pub fn trouble_with_tabs(&self) -> Option<StoreError> {
        self.trouble.as_ref()?.tabs
    }

    /// The same for what was decided about agents.
    pub fn trouble_with_agents(&self) -> Option<StoreError> {
        let agents = self.trouble.as_ref()?.agents.as_ref();
        agents.map(|(why, _)| *why)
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
        // A disk that is full refuses all of it, and about the sources nobody else asks it again.
        self.desk.update(cx, |desk, cx| desk.save_sources_again(cx));
        let runtime = self.desk.read(cx).runtime();
        let (tabs, agents) = (runtime.save_again(), runtime.save_agents_again());
        let answered = cx.spawn_in(window, async move |line, cx| {
            let (tabs, agents) = (tabs.await, agents.await);
            // The only error is that the window is gone.
            let _ = line.update_in(cx, |line, window, cx| {
                if let Some(trying) = &mut line.trying {
                    trying.is_answered = true;
                }
                // The workspace says so too, but only if it is news, and later.
                line.is(tabs, agents, window, cx);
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
            is_answered: false,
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
        let (what, why) = trouble.words(self.still);
        let all = SharedString::from(format!("{what} {why}"));
        let label = match self.is_slow() {
            true => text::TRYING,
            false => text::TRY_AGAIN,
        };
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
                        .on_click(cx.listener(|line, _, window, cx| line.try_again(window, cx))),
                ),
        )
    }
}
