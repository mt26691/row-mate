//! How far the newest run of a tab has come, in the middle of the lower half. `grid` shows it while there are no rows.
//!
//! For a run that failed, the error stands here, below the rows if some had arrived.
//!
//! The counting time draws only this view. What is beside it has to be drawn with `cached`.

use super::{Editor, can_cancel, cancel, newest_run, press};
use crate::{
    commands::editor as actions,
    desk::Desk,
    errors::{self, Failure, foreign},
    parts,
    strings::{progress as words, tabs::no_result},
    theme::{self, tokens},
};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, FontFeatures, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, TestSupportExt, WeakEntity, Window,
    component::{button::ButtonVariants, v_flex},
    div,
    prelude::FluentBuilder,
    px,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tandem_core::{Event, NoRun, Run, RunId, RunState, Tab, TabId};
use words::Said;

/// The time is written in tenths of a second.
const TICK: Duration = Duration::from_millis(100);

pub(crate) struct Progress {
    desk: Entity<Desk>,
    editor: WeakEntity<Editor>,
    tab: TabId,
    since: Option<Since>,
    ticking: Option<Task<()>>,
    /// Takes the focus from a button that goes, or no key would work in the tab any more.
    focus: FocusHandle,
    cancel: FocusHandle,
    /// Of the button that stands here when the rows are gone and the text is not.
    run: FocusHandle,
    failure: Entity<Failure>,
    _events: Subscription,
}

/// When the run got where it is, on the clock that the timers follow. The workspace's clock can be set back.
struct Since {
    run: RunId,
    cancelling: bool,
    at: Instant,
}

impl Progress {
    pub fn new(
        desk: Entity<Desk>,
        editor: Entity<Editor>,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = cx.subscribe_in(&desk, window, |progress, _, event, window, cx| {
            match event {
                Event::RunChanged { tab, .. } | Event::TabChanged(tab) if *tab == progress.tab => {
                    progress.follow(window, cx);
                }
                // While nothing has run, its name can be in the words.
                Event::SourceChanged(_) | Event::SourceRemoved(_) => cx.notify(),
                _ => {}
            }
        });
        let mut progress = Self {
            failure: cx.new(|cx| Failure::new(desk.clone(), editor.clone(), tab, window, cx)),
            editor: editor.downgrade(),
            desk,
            tab,
            since: None,
            ticking: None,
            focus: cx.focus_handle(),
            cancel: cx.focus_handle(),
            run: cx.focus_handle(),
            _events: events,
        };
        progress.follow(window, cx);
        progress
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let run = newest_run(self.desk.read(cx).workspace(), self.tab).cloned();
        let state = run.as_ref().map(|run| &run.state);
        let counts = matches!(
            state,
            Some(RunState::Running | RunState::Streaming | RunState::Cancelling(_))
        );
        self.since = match &run {
            Some(run) if counts => Some(self.since(run, cx)),
            _ => None,
        };
        match counts {
            true if self.ticking.is_none() => self.ticking = Some(tick(cx)),
            true => {}
            false => self.ticking = None,
        }
        let offers = state.is_some_and(offers_cancel);
        let runs = self.offers_run(cx);
        let failed = run.as_deref().is_some_and(errors::has_failed);
        let goes = (!offers && self.cancel.is_focused(window))
            || (!runs && self.run.is_focused(window))
            || (!failed && self.failure.read(cx).has_focus(window, cx));
        if goes {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Whether something had run here, and nothing of it is left but the text.
    fn offers_run(&self, cx: &App) -> bool {
        let workspace = self.desk.read(cx).workspace();
        let tab = workspace.tab(self.tab);
        tab.is_some_and(|tab| tab.run.is_none() && tab.no_run != NoRun::Never)
    }

    fn since(&self, run: &Run, cx: &Context<Self>) -> Since {
        let cancelling = matches!(run.state, RunState::Cancelling(_));
        let known = self.since.as_ref();
        let known = known.filter(|since| since.run == run.id && since.cancelling == cancelling);
        Since {
            run: run.id,
            cancelling,
            at: known.map_or_else(|| cx.background_executor().now(), |since| since.at),
        }
    }
}

fn tick(cx: &mut Context<Progress>) -> Task<()> {
    cx.spawn(async move |progress, cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            if progress.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
        }
    })
}

/// While there is nothing else to look at. At the limit there are rows, and the button above the text is enough.
fn offers_cancel(state: &RunState) -> bool {
    can_cancel(state) && !matches!(state, RunState::Paused { .. })
}

fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)]))
}

impl Render for Progress {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let run = newest_run(workspace, self.tab);
        let region = v_flex()
            .id("run")
            .role(Role::Region)
            .aria_label(words::RESULTS)
            .test_support()
            .track_focus(&self.focus)
            .w_full()
            .min_h_0();
        if run.is_some_and(|run| errors::has_failed(run)) {
            // Below rows it is only as high as it has to be.
            return region
                .when(
                    !run.is_some_and(|run| errors::has_rows_above(run)),
                    |region| region.h_full(),
                )
                .child(self.failure.clone())
                .into_any_element();
        }
        let works = run.is_some_and(|run| {
            !matches!(run.state, RunState::Finished(_) | RunState::Paused { .. })
        });
        let Said { title, more } = match run {
            None => {
                let tab = workspace.tab(self.tab);
                let source = tab.and_then(|tab| workspace.source(tab.source));
                let source = source.map(|source| foreign::name(&source.name));
                let works =
                    |tab: &Arc<Tab>| tab.run.is_some() || workspace.session(tab.id).is_some();
                let connected = workspace.tabs().iter().any(works);
                no_result(
                    tab.map_or(NoRun::Never, |tab| tab.no_run),
                    source.as_deref().unwrap_or(words::THE_SOURCE),
                    connected,
                )
            }
            Some(run) => {
                let source = workspace.source(run.source);
                let source = source.map_or(words::THE_SOURCE, |source| source.name.as_str());
                let now = cx.background_executor().now();
                let since = self.since.as_ref();
                words::of(
                    run,
                    source,
                    since.map_or(Duration::ZERO, |since| now - since.at),
                )
            }
        };
        let (title, more) = (SharedString::from(title), SharedString::from(more));
        // A screen reader reads a status whenever it changes, and the time changes ten times a second.
        let role = if works { Role::Label } else { Role::Status };
        let offers = run.is_some_and(|run| offers_cancel(&run.state));
        let runs = self.offers_run(cx);
        region
            .h_full()
            .child(match works {
                true => parts::running_line(palette),
                false => div().flex_none().h(px(2.)),
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .p(px(16.))
                    .text_center()
                    .text_size(tokens::size::BODY)
                    .child(
                        div()
                            .id("run-state")
                            .role(role)
                            .aria_label(title.clone())
                            .test_support()
                            // Digits of one width, or the line would tremble while the time counts.
                            .font_features(tabular())
                            .text_size(tokens::size::UI)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .id("run-more")
                            .role(role)
                            .aria_label(more.clone())
                            .test_support()
                            .max_w(px(420.))
                            .text_color(palette.text_2)
                            .child(more),
                    )
                    .children(offers.then(|| {
                        press("run-cancel", &actions::CANCEL)
                            .track_focus(&self.cancel)
                            .on_click(cx.listener(|progress, _, _, cx| {
                                // Too late only if it has just ended, and the view says so itself.
                                let _ = cancel(&progress.desk, progress.tab, cx);
                            }))
                    }))
                    .children(runs.then(|| {
                        press("run-run", &actions::RUN)
                            .primary()
                            .track_focus(&self.run)
                            .on_click(cx.listener(|progress, _, window, cx| {
                                // Otherwise the tab is closed.
                                let _ = progress
                                    .editor
                                    .update(cx, |editor, cx| editor.run(window, cx));
                            }))
                    })),
            )
            .into_any_element()
    }
}
