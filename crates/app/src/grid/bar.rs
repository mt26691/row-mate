//! The bar above the rows: how many there are, whether there are more, and how to get them.
//!
//! The counting time draws only this view. The rows beside it are drawn with `cached`.

use super::{again, newest_run};
use crate::{
    desk::Desk,
    parts,
    strings::{
        editor::run_refused,
        grid as words,
        progress::{self, Said},
    },
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    Context, Entity, FocusHandle, FontFeatures, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, Styled, Task, TestSupportExt, Window,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
    },
    prelude::FluentBuilder,
    px,
};
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};
use tandem_core::{
    Command, Extent, Revision, Run, RunEnd, RunError, RunId, RunLimits, RunState, RunTarget, TabId,
    Timestamp,
};

/// Where this view stands.
pub enum Place {
    Hidden,
    Above,
    /// There are no rows, and these words fill the whole half.
    Alone(Said),
}

/// The time is written in tenths of a second.
const TICK: Duration = Duration::from_millis(100);

pub struct Bar {
    desk: Entity<Desk>,
    tab: TabId,
    alone: Option<Said>,
    clock: Option<Clock>,
    ticking: Option<Task<()>>,
    /// What its button does. At most one fits in one moment.
    offer: Option<Offer>,
    /// The revision the rows are of, if the person sees another text now.
    older: Option<Revision>,
    /// Why the last press did nothing.
    refused: Option<SharedString>,
    button: FocusHandle,
}

/// Since when the run is in its state, and until when it waits at the limit, on the clock that the timers follow. The
/// workspace's clock can be set back.
struct Clock {
    run: RunId,
    what: Counts,
    since: Instant,
    until: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Counts {
    Work,
    Cancelling,
    Wait,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Reads on where the run has stopped.
    LoadMore(RunId),
    /// From the start, and further.
    Rerun(RunTarget, RunLimits),
    /// As before.
    RunAgain(RunTarget, RunLimits, Again),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Again {
    Same,
    Reconnect,
}

impl Bar {
    pub fn new(desk: Entity<Desk>, tab: TabId, cx: &mut Context<Self>) -> Self {
        Self {
            desk,
            tab,
            alone: None,
            clock: None,
            ticking: None,
            offer: None,
            older: None,
            refused: None,
            button: cx.focus_handle(),
        }
    }

    /// Looks at the run again. Answers whether the button had the focus and is gone.
    pub fn follow(&mut self, place: Place, window: &Window, cx: &mut Context<Self>) -> bool {
        let workspace = self.desk.read(cx).workspace();
        let hidden = matches!(place, Place::Hidden);
        let run = newest_run(workspace, self.tab).filter(|_| !hidden).cloned();
        let run = run.as_deref();
        let offer = run.and_then(|run| offer(run, again::target(workspace, self.tab, run)));
        let changed = |run: &&Run| again::has_changed(workspace, self.tab, run);
        self.older = run.filter(changed).map(|run| run.revision);
        self.alone = match place {
            Place::Alone(said) => Some(said),
            Place::Hidden | Place::Above => None,
        };
        self.clock = run.and_then(|run| self.clock(run, cx));
        match &self.clock {
            Some(_) if self.ticking.is_none() => self.ticking = Some(tick(cx)),
            Some(_) => {}
            None => self.ticking = None,
        }
        let gone = self.offer.is_some() && offer.is_none() && self.button.is_focused(window);
        if offer != self.offer {
            self.offer = offer;
            self.refused = None;
        }
        cx.notify();
        gone
    }

    fn clock(&self, run: &Run, cx: &Context<Self>) -> Option<Clock> {
        let what = match run.state {
            RunState::Queued | RunState::Running | RunState::Streaming => Counts::Work,
            RunState::Cancelling(_) => Counts::Cancelling,
            RunState::Paused { .. } => Counts::Wait,
            RunState::Finished(_) => return None,
        };
        let now = cx.background_executor().now();
        let known = self.clock.as_ref();
        let known = known.filter(|clock| clock.run == run.id && clock.what == what);
        let until = match (known, &run.state) {
            (Some(clock), _) => clock.until,
            (None, RunState::Paused { until }) => {
                Some(now + until.since(Timestamp::from(SystemTime::now())))
            }
            (None, _) => None,
        };
        Some(Clock {
            run: run.id,
            what,
            since: known.map_or(now, |clock| clock.since),
            until,
        })
    }

    fn press(&mut self, cx: &mut Context<Self>) {
        let sent = match self.offer {
            None => return,
            Some(Offer::LoadMore(run)) => self
                .desk
                .update(cx, |desk, cx| desk.send(Command::LoadMore { run }, cx))
                .map(|_| ())
                .map_err(|_| words::TOO_LATE_TO_LOAD),
            Some(Offer::Rerun(target, limits) | Offer::RunAgain(target, limits, _)) => {
                again::run(&self.desk, self.tab, target, limits, cx).map_err(run_refused)
            }
        };
        self.refused = sent.err().map(Into::into);
        cx.notify();
    }
}

fn tick(cx: &mut Context<Bar>) -> Task<()> {
    cx.spawn(async move |bar, cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            if bar.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
        }
    })
}

/// What a person can do about the rows that are not there. `target` runs the same statement again, if it still stands
/// in the text.
pub fn offer(run: &Run, target: Option<RunTarget>) -> Option<Offer> {
    let (loaded, limit) = (run.tally.rows, run.limits.max_rows());
    let more = RunLimits::rows(loaded.saturating_add(limit));
    let rerun = target
        .filter(|_| loaded < RunLimits::MOST_ROWS)
        .map(|target| Offer::Rerun(target, more));
    let again = |how| target.map(|target| Offer::RunAgain(target, run.limits, how));
    match &run.state {
        RunState::Paused { .. } | RunState::Finished(_) if run.evicted => again(Again::Same),
        RunState::Paused { .. } if loaded.saturating_add(limit) <= RunLimits::MOST_ROWS => {
            Some(Offer::LoadMore(run.id))
        }
        RunState::Paused { .. } | RunState::Finished(RunEnd::Succeeded(Extent::Limit)) => rerun,
        // The same statement would stop at the same place.
        RunState::Finished(RunEnd::Succeeded(_)) => None,
        RunState::Finished(RunEnd::Failed(RunError::ConnectionLost)) => again(Again::Reconnect),
        RunState::Finished(_) => again(Again::Same),
        _ => None,
    }
}

impl Offer {
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::LoadMore(_) => ("load-more", words::LOAD_MORE),
            Self::Rerun(..) => ("rerun", words::RERUN),
            Self::RunAgain(.., Again::Same) => ("run-again", words::RUN_AGAIN),
            Self::RunAgain(.., Again::Reconnect) => ("run-again", words::CONNECT_AND_RUN_AGAIN),
        }
    }
}

impl Bar {
    fn button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let offer = self.offer?;
        let (id, label) = offer.words();
        let main = self.alone.is_some() || matches!(offer, Offer::RunAgain(.., Again::Reconnect));
        let button = parts::button(id, label)
            .when(main, |button| button.primary())
            .track_focus(&self.button)
            .on_click(cx.listener(|bar, _, _, cx| bar.press(cx)));
        Some(button)
    }

    fn refused(&self, palette: &Palette) -> Option<impl IntoElement + use<>> {
        let why = self.refused.clone()?;
        let words = parts::said("rows-refused", Role::Alert, why.clone());
        Some(words.text_color(palette.error).child(why))
    }
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        if let Some(said) = &self.alone {
            let said = match self.offer {
                Some(_) => &words::run_again_to_load(said),
                None => said,
            };
            return super::message(("run-state", "run-more"), said, palette)
                .children(self.button(cx))
                .children(self.refused(palette))
                .into_any_element();
        }
        let workspace = self.desk.read(cx).workspace();
        let now = cx.background_executor().now();
        let clock = self.clock.as_ref();
        let said = newest_run(workspace, self.tab).map(|run| {
            let source = workspace.source(run.source);
            let source = source.map_or(progress::THE_SOURCE, |source| source.name.as_str());
            let since = clock.map_or(Duration::ZERO, |clock| now - clock.since);
            let left = clock.and_then(|clock| clock.until);
            let left = left.map_or(Duration::ZERO, |until| until.saturating_duration_since(now));
            let strong = matches!(
                run.state,
                RunState::Finished(
                    RunEnd::Succeeded(Extent::Memory) | RunEnd::Cancelled(_) | RunEnd::Failed(_)
                )
            );
            let offers = matches!(self.offer, Some(Offer::Rerun(..)));
            (words::bar(run, source, since, left, offers), strong)
        });
        let (Said { title, more }, strong) = said.unwrap_or_default();
        // A screen reader reads a status whenever it changes, and the time changes ten times a second.
        let role = match clock {
            Some(_) => Role::Label,
            None => Role::Status,
        };
        let older = self.older.map(|revision| {
            let older = words::older(revision);
            parts::quiet("run-older", older, palette)
        });
        h_flex()
            .id("results-bar")
            .test_support()
            .flex_none()
            .min_h(px(32.))
            .px(px(12.))
            .py(px(3.))
            .gap(px(12.))
            .bg(palette.chrome)
            .border_b_1()
            .border_color(palette.line)
            .text_size(tokens::size::BODY)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .gap_x(px(8.))
                    .child(
                        parts::said("run-state", role, title.clone())
                            .flex_none()
                            // Digits of one width, or the line would tremble while the time counts.
                            .font_features(tabular())
                            .when(strong, |title| title.font_weight(FontWeight::SEMIBOLD))
                            .child(title),
                    )
                    .child(
                        parts::said("run-more", role, more.clone())
                            .min_w_0()
                            .font_features(tabular())
                            .text_color(palette.text_2)
                            .child(more),
                    )
                    .children(older),
            )
            .children(self.refused(palette))
            .children(self.button(cx))
            .into_any_element()
    }
}

fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)]))
}
