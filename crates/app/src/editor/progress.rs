//! How far the newest run of a tab has come, in the middle of the lower half. `grid` shows it while there are no rows.
//!
//! For a run that failed, the error stands here, below the rows if some had arrived.
//!
//! The counting time draws only this view. What is beside it has to be drawn with `cached`.

use super::{Editor, PlaceChanged, can_cancel, cancel, newest_run, press};
use crate::{
    commands::editor as actions,
    desk::Desk,
    errors::{self, Failure, foreign},
    parts,
    strings::{password, progress as words, removing, tabs::no_result},
    tabs,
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
use tandem_core::{
    CancelReason, Event, NoRun, Run, RunEnd, RunId, RunLimits, RunState, Tab, TabId, Workspace,
};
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
    /// Of the one that leads to the question for a password.
    password: FocusHandle,
    failure: Entity<Failure>,
    /// Below this stand the rows of the run before, so it takes no more room than it needs.
    above_rows: bool,
    _events: [Subscription; 2],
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
        let events = [
            cx.subscribe_in(&desk, window, |progress, _, event, window, cx| {
                match event {
                    Event::RunChanged { tab, .. } | Event::TabChanged(tab)
                        if *tab == progress.tab =>
                    {
                        progress.follow(window, cx);
                    }
                    // Its name can be in the words, and what the human is asked about it.
                    Event::SourceChanged(_) | Event::SourceRemoved(_) => {
                        progress.follow(window, cx);
                    }
                    _ => {}
                }
            }),
            cx.subscribe_in(
                &editor,
                window,
                |progress, _, _: &PlaceChanged, window, cx| {
                    progress.follow(window, cx);
                },
            ),
        ];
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
            password: cx.focus_handle(),
            above_rows: false,
            _events: events,
        };
        progress.follow(window, cx);
        progress
    }

    pub fn stand_above_rows(&mut self, above: bool, cx: &mut Context<Self>) {
        if above != self.above_rows {
            self.above_rows = above;
            cx.notify();
        }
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
        let workspace = self.desk.read(cx).workspace();
        let offers = run
            .as_deref()
            .is_some_and(|run| offers_cancel(workspace, run));
        let runs = self.offers_run(cx);
        let failed = run.as_deref().is_some_and(errors::has_failed);
        let goes = (!offers && self.cancel.is_focused(window))
            || (!runs && self.run.is_focused(window))
            || (self.to_password(cx).is_none() && self.password.is_focused(window))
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
        tab.is_some_and(|tab| {
            let can_run = workspace.source(tab.source).is_some();
            can_run && tab.run.is_none() && tab.no_run != NoRun::Never
        })
    }

    /// What to say if the tab has no source that it could run on.
    fn without_source(&self, workspace: &Workspace, run: Option<&Arc<Run>>) -> Option<Said> {
        let source = workspace.tab(self.tab)?.source;
        if workspace.source(source).is_some() {
            return None;
        }
        let mut others = workspace.unreadable_sources().iter();
        Some(match others.find(|one| one.id == source) {
            Some(one) => removing::cannot_use(&foreign::name(&one.name)),
            None => removing::gone(run.is_some_and(|run| {
                let changed = RunEnd::Cancelled(CancelReason::SourceChanged);
                run.state == RunState::Finished(changed)
            })),
        })
    }

    /// Where the button leads that stands here because of a password.
    fn to_password(&self, cx: &App) -> Option<ToPassword> {
        let workspace = self.desk.read(cx).workspace();
        let run = newest_run(workspace, self.tab)?;
        if words::had_no_password(run) {
            let can = self.editor.upgrade()?.read(cx).can_run_again();
            return can.then_some(ToPassword::Again);
        }
        match Asked::about(workspace, run)? {
            Asked::In(tab) => Some(ToPassword::Tab(tab)),
            Asked::Here | Asked::ForSchema | Asked::Answered => None,
        }
    }

    fn go_to_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.to_password(cx) {
            Some(ToPassword::Tab(tab)) => {
                // The focus goes along to the other tab only if it is in this one.
                window.focus(&self.focus, cx);
                self.desk.update(cx, |desk, cx| desk.show_tab(tab, cx));
            }
            Some(ToPassword::Again) => {
                // Otherwise the tab is closed.
                let _ = self.editor.update(cx, |editor, cx| {
                    let sent = editor.run_again(RunLimits::default(), window, cx);
                    editor.say(sent, cx);
                });
            }
            None => {}
        }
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

#[derive(Clone, Copy)]
enum ToPassword {
    /// The question is there.
    Tab(TabId),
    /// Nobody asks any more, and a new run does.
    Again,
}

/// What a run waits for while the human is asked for the password that it needs.
pub(crate) enum Asked {
    /// The question covers its tab.
    Here,
    In(TabId),
    /// It is asked because of the schema, and no tab is the reason.
    ForSchema,
    /// Nobody has to do anything now.
    Answered,
}

impl Asked {
    /// `None` if the run waits for something else, or not at all.
    pub fn about(workspace: &Workspace, run: &Run) -> Option<Self> {
        if run.state != RunState::Queued {
            return None;
        }
        let question = workspace.password_question(run.source)?;
        Some(match question.run.and_then(|id| workspace.run(id)) {
            _ if question.answered => Self::Answered,
            Some(first) if first.tab == run.tab => Self::Here,
            Some(first) => Self::In(first.tab),
            None => Self::ForSchema,
        })
    }

    /// `None` behind the question. It says all of it, and covers only some of what stands below it.
    fn says(&self, source: &str, workspace: &Workspace) -> Option<Said> {
        let more = match self {
            Self::Here => return None,
            Self::In(tab) => tabs::name(*tab, workspace)
                .map(|tab| password::asked_in(&tab))
                .unwrap_or_default(),
            Self::ForSchema => password::ASKED_ELSEWHERE.to_owned(),
            Self::Answered => {
                return Some(Said {
                    title: words::CONNECTING.to_owned(),
                    more: password::answered(source),
                });
            }
        };
        Some(Said {
            title: password::waiting(source),
            more,
        })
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
///
/// While the human is asked for a password there is something better to do.
fn offers_cancel(workspace: &Workspace, run: &Run) -> bool {
    let asked = Asked::about(workspace, run);
    let asks = asked.is_some_and(|asked| !matches!(asked, Asked::Answered));
    !asks && can_cancel(&run.state) && !matches!(run.state, RunState::Paused { .. })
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
                    !self.above_rows && !run.is_some_and(|run| errors::has_rows_above(run)),
                    |region| region.h_full(),
                )
                .child(self.failure.clone())
                .into_any_element();
        }
        let works = run.is_some_and(|run| {
            !matches!(run.state, RunState::Finished(_) | RunState::Paused { .. })
        });
        let without_source = match works {
            true => None,
            false => self.without_source(workspace, run),
        };
        let said = match run {
            _ if let Some(said) = without_source => Some(said),
            None => {
                let tab = workspace.tab(self.tab);
                let source = tab.and_then(|tab| workspace.source(tab.source));
                let source = source.map(|source| foreign::name(&source.name));
                let works =
                    |tab: &Arc<Tab>| tab.run.is_some() || workspace.session(tab.id).is_some();
                let connected = workspace.tabs().iter().any(works);
                Some(no_result(
                    tab.map_or(NoRun::Never, |tab| tab.no_run),
                    source.as_deref().unwrap_or(words::THE_SOURCE),
                    connected,
                ))
            }
            Some(run) => {
                let source = workspace.source(run.source);
                let source = source.map(|source| foreign::name(&source.name));
                let source = source.as_deref().unwrap_or(words::THE_SOURCE);
                let now = cx.background_executor().now();
                let since = self.since.as_ref();
                match Asked::about(workspace, run) {
                    Some(asked) => asked.says(source, workspace),
                    None => Some(words::of(
                        run,
                        source,
                        since.map_or(Duration::ZERO, |since| now - since.at),
                    )),
                }
            }
        };
        let region = region
            .when(!self.above_rows, |region| region.h_full())
            .child(match works {
                true => parts::running_line(palette),
                false => div().flex_none().h(px(2.)),
            });
        let Some(Said { title, more }) = said else {
            return region.into_any_element();
        };
        let (title, more) = (SharedString::from(title), SharedString::from(more));
        // A screen reader reads a status whenever it changes, and the time changes ten times a second.
        let role = if works { Role::Label } else { Role::Status };
        let to_password = self.to_password(cx);
        let offers = run.is_some_and(|run| offers_cancel(workspace, run));
        let runs = self.offers_run(cx);
        let words = match self.above_rows {
            // As an error stands there.
            true => v_flex().items_start().px(px(12.)).pt(px(10.)).pb(px(12.)),
            false => v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .p(px(16.))
                .text_center(),
        };
        region
            .child(
                words
                    .gap(px(10.))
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
                    .children(to_password.map(|to| {
                        let name = match to {
                            ToPassword::Tab(_) => password::GO_TO_QUESTION,
                            ToPassword::Again => password::ENTER,
                        };
                        parts::button("run-password", name)
                            .track_focus(&self.password)
                            .on_click(cx.listener(|progress, _, window, cx| {
                                progress.go_to_password(window, cx);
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
