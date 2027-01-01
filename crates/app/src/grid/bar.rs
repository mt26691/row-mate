//! The bar above the rows: how many there are, whether there are more, and how to get them.
//!
//! The counting time draws only this view. The rows beside it are drawn with `cached`.

use super::newest_run;
use crate::{
    desk::Desk,
    editor::{self, Editor},
    errors::{self, foreign},
    parts,
    strings::{
        errors::RUN_AGAIN,
        grid as words,
        progress::{self, Said},
    },
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    App, Context, Entity, FocusHandle, FontFeatures, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Task,
    TestSupportExt, Window,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        live_region::LiveRegion,
    },
    div,
    prelude::FluentBuilder,
    px,
};
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};
use tandem_core::{
    Command, Extent, Revision, Run, RunEnd, RunId, RunLimits, RunState, TabId, Timestamp,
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
/// How long the words for a screen reader are there.
const TOLD_FOR: Duration = Duration::from_secs(3);

pub struct Bar {
    desk: Entity<Desk>,
    /// Knows whether the statement can run again, and runs it.
    editor: Entity<Editor>,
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
    /// What a screen reader has to say by itself, as soon as somebody sees this tab.
    news: Option<SharedString>,
    told: Option<Told>,
    /// The newest result that was news: of which run, and what about it.
    result: Option<(RunId, String)>,
}

/// A screen reader follows neither roles nor changes, only a live region. An id that is new makes it read the same words
/// again, and a region that is gone is not read once more by whoever comes back to this tab.
struct Told {
    id: usize,
    words: SharedString,
    _over: Task<()>,
}

/// Since when the run is in its state, and until when it waits at the limit, on the clock that the timers follow. The
/// workspace's clock can be set back. What it worked before a pause counts as if there had been none.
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
enum Offer {
    /// Reads on where the run has stopped.
    LoadMore(RunId),
    /// From the start, and further.
    Rerun(RunLimits),
    /// As before.
    RunAgain(RunLimits),
}

impl Bar {
    pub fn new(
        desk: Entity<Desk>,
        editor: Entity<Editor>,
        tab: TabId,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            desk,
            editor,
            tab,
            alone: None,
            clock: None,
            ticking: None,
            offer: None,
            older: None,
            refused: None,
            button: cx.focus_handle(),
            news: None,
            told: None,
            result: None,
        }
    }

    /// Looks at the run again. Answers whether the button had the focus and is gone.
    pub fn follow(&mut self, place: Place, window: &Window, cx: &mut Context<Self>) -> bool {
        let workspace = self.desk.read(cx).workspace();
        let hidden = matches!(place, Place::Hidden);
        let newest = newest_run(workspace, self.tab).cloned();
        let run = newest.clone().filter(|_| !hidden);
        let run = run.as_deref();
        let can_run_again = self.editor.read(cx).can_run_again();
        let offer = run.and_then(|run| offer(run, can_run_again));
        let changed = |run: &&Run| editor::has_changed(workspace, self.tab, run);
        self.older = run.filter(changed).map(|run| run.revision);
        self.alone = match place {
            Place::Alone(said) => Some(said),
            Place::Hidden | Place::Above => None,
        };
        // Also while this is hidden, because the time counts from the start of the run and not from its first row.
        self.clock = newest.as_deref().and_then(|run| self.clock(run, cx));
        match self.clock.is_some() && !hidden {
            true if self.ticking.is_none() => self.ticking = Some(tick(cx)),
            true => {}
            false => self.ticking = None,
        }
        let gone = self.offer.is_some() && offer.is_none() && self.button.is_focused(window);
        if offer != self.offer {
            self.offer = offer;
            self.refused = None;
        }
        // An error is read out by itself, and nobody wants to hear how the rows are counted.
        let rests = run.filter(|run| match run.state {
            RunState::Paused { .. } => true,
            RunState::Finished(_) => !errors::has_failed(run),
            _ => false,
        });
        let result = rests.map(|run| {
            let said = self.said(run, Duration::ZERO, Duration::ZERO, cx);
            (run.id, self.alone.as_ref().unwrap_or(&said).title.clone())
        });
        if result.is_some() && result != self.result {
            self.news = result.as_ref().map(|(_, title)| title.clone().into());
            self.result = result;
        }
        cx.notify();
        gone
    }

    fn said(&self, run: &Run, since: Duration, left: Duration, cx: &App) -> Said {
        let source = self.desk.read(cx).workspace().source(run.source);
        let source = source.map(|source| foreign::name(&source.name));
        let source = source.as_deref().unwrap_or(progress::THE_SOURCE);
        // What the words promise is what the button does.
        let loads = matches!(self.offer, Some(Offer::LoadMore(_))).then_some(left);
        let reruns = matches!(self.offer, Some(Offer::Rerun(_)));
        words::bar(run, source, since, loads, reruns)
    }

    fn tell(&mut self, cx: &mut Context<Self>) {
        let Some(words) = self.news.take() else {
            return;
        };
        let over = cx.spawn(async move |bar, cx| {
            cx.background_executor().timer(TOLD_FOR).await;
            // The only error is that the tab is gone.
            let _ = bar.update(cx, |bar, cx| {
                bar.told = None;
                cx.notify();
            });
        });
        self.told = Some(Told {
            id: self.told.as_ref().map_or(0, |told| told.id + 1),
            words,
            _over: over,
        });
    }

    fn clock(&self, run: &Run, cx: &Context<Self>) -> Option<Clock> {
        let what = match run.state {
            RunState::Queued => return None,
            RunState::Running | RunState::Streaming => Counts::Work,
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
        let before = match what {
            Counts::Work => run.tally.took,
            Counts::Cancelling | Counts::Wait => Duration::ZERO,
        };
        Some(Clock {
            run: run.id,
            what,
            since: known.map_or_else(
                || now.checked_sub(before).unwrap_or(now),
                |clock| clock.since,
            ),
            until,
        })
    }

    fn press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sent = match self.offer {
            None => return,
            Some(Offer::LoadMore(run)) => self
                .desk
                .update(cx, |desk, cx| desk.send(Command::LoadMore { run }, cx))
                .map(|_| ())
                .map_err(|_| words::TOO_LATE_TO_LOAD),
            Some(Offer::Rerun(limits) | Offer::RunAgain(limits)) => self
                .editor
                .update(cx, |editor, cx| editor.run_again(limits, window, cx)),
        };
        self.refused = sent.err().map(Into::into);
        self.news.clone_from(&self.refused);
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

/// What a person can do about the rows that are not there.
fn offer(run: &Run, can_run_again: bool) -> Option<Offer> {
    let (loaded, limit) = (run.tally.rows, run.limits.max_rows());
    let more = RunLimits::rows(loaded.saturating_add(limit));
    let rerun = (can_run_again && loaded < RunLimits::MOST_ROWS).then_some(Offer::Rerun(more));
    let again = can_run_again.then_some(Offer::RunAgain(run.limits));
    match &run.state {
        // The error below offers what can help.
        RunState::Finished(RunEnd::Failed(_)) => None,
        RunState::Paused { .. } | RunState::Finished(_) if run.evicted => again,
        RunState::Paused { .. } if loaded.saturating_add(limit) <= RunLimits::MOST_ROWS => {
            Some(Offer::LoadMore(run.id))
        }
        RunState::Paused { .. } | RunState::Finished(RunEnd::Succeeded(Extent::Limit)) => rerun,
        // Now that somebody looks at this tab, the other results make room.
        RunState::Finished(RunEnd::Succeeded(Extent::Memory)) if loaded == 0 => again,
        // The same statement would stop at the same place.
        RunState::Finished(RunEnd::Succeeded(_)) => None,
        RunState::Finished(RunEnd::Cancelled(_) | RunEnd::Abandoned(_)) => again,
        _ => None,
    }
}

impl Offer {
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::LoadMore(_) => ("load-more", words::LOAD_MORE),
            Self::Rerun(..) => ("rerun", words::RERUN),
            Self::RunAgain(..) => ("run-again", RUN_AGAIN),
        }
    }
}

impl Bar {
    fn button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let offer = self.offer?;
        let (id, label) = offer.words();
        let button = parts::button(id, label)
            .when(self.alone.is_some(), |button| button.primary())
            .track_focus(&self.button)
            .on_click(cx.listener(|bar, _, window, cx| bar.press(window, cx)));
        Some(button)
    }

    fn told(&self) -> Option<impl IntoElement + use<>> {
        let Told { id, words, .. } = self.told.as_ref()?;
        Some(
            div()
                .id("rows-announced")
                .aria_label(words.clone())
                .test_support()
                .absolute()
                .size_0()
                .overflow_hidden()
                .child(LiveRegion::new(("rows-announced", *id), words.clone())),
        )
    }

    fn refused(&self, palette: &Palette) -> Option<impl IntoElement + use<>> {
        let why = self.refused.clone()?;
        let words = parts::said("rows-refused", Role::Label, why.clone());
        Some(words.text_color(palette.error).child(why))
    }
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tell(cx);
        let palette = theme::palette(cx);
        if let Some(said) = &self.alone {
            let said = match self.offer {
                Some(_) => &words::run_again_to_load(said),
                None => said,
            };
            return super::message(("run-state", "run-more"), said, palette)
                .children(self.button(cx))
                .children(self.refused(palette))
                .children(self.told())
                .into_any_element();
        }
        let workspace = self.desk.read(cx).workspace();
        let now = cx.background_executor().now();
        let clock = self.clock.as_ref();
        let said = newest_run(workspace, self.tab).map(|run| {
            let since = clock.map_or(Duration::ZERO, |clock| now - clock.since);
            let left = clock.and_then(|clock| clock.until);
            let left = left.map_or(Duration::ZERO, |until| until.saturating_duration_since(now));
            let strong = matches!(
                run.state,
                RunState::Finished(
                    RunEnd::Succeeded(Extent::Memory)
                        | RunEnd::Cancelled(_)
                        | RunEnd::Abandoned(_)
                        | RunEnd::Failed(_)
                )
            );
            (self.said(run, since, left, cx), strong)
        });
        let (Said { title, more }, strong) = said.unwrap_or_default();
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
                        parts::said("run-state", Role::Label, title.clone())
                            .flex_none()
                            // Digits of one width, or the line would tremble while the time counts.
                            .font_features(tabular())
                            .when(strong, |title| title.font_weight(FontWeight::SEMIBOLD))
                            .child(title),
                    )
                    .child(
                        parts::said("run-more", Role::Label, more.clone())
                            .min_w_0()
                            .font_features(tabular())
                            .text_color(palette.text_2)
                            .child(more),
                    )
                    .children(older),
            )
            .children(self.refused(palette))
            .children(self.button(cx))
            .children(self.told())
            .into_any_element()
    }
}

fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)]))
}
