//! What a tab says about its newest run while the person is in another one.

use crate::{parts, strings::tabs as text, theme::tokens::Palette};
use gpui_kit::{AnyElement, ElementId, IntoElement, Styled, assets::IconName, div, px};
use std::collections::HashMap;
use tandem_core::{Run, RunEnd, RunId, RunState, TabId};

/// The weakest first. Where there is room for only one, the strongest shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Done,
    Running,
    NoAnswer,
    Failed,
}

impl Mark {
    /// `None` after a run that the person cancelled. There is nothing to look at.
    pub fn of(run: &Run) -> Option<Self> {
        match &run.state {
            RunState::Queued
            | RunState::Running
            | RunState::Streaming
            | RunState::Cancelling(_) => Some(Self::Running),
            RunState::Paused { .. } | RunState::Finished(RunEnd::Succeeded(_)) => Some(Self::Done),
            RunState::Finished(RunEnd::Failed(_)) => Some(Self::Failed),
            RunState::Finished(RunEnd::Abandoned(_)) => Some(Self::NoAnswer),
            RunState::Finished(RunEnd::Cancelled(_)) => None,
        }
    }

    pub const fn word(self) -> &'static str {
        match self {
            Self::Running => text::RUNNING,
            Self::Done => text::DONE,
            Self::NoAnswer => text::NO_ANSWER,
            Self::Failed => text::FAILED,
        }
    }

    /// As wide as the icon whose place it takes. `id` is for the ring.
    pub fn draw(self, id: impl Into<ElementId>, palette: &Palette) -> AnyElement {
        match self {
            Self::Running => parts::ring(id).into_any_element(),
            Self::Done => div()
                .flex_none()
                .m(px(3.))
                .size(px(8.))
                .rounded_full()
                .bg(palette.text)
                .into_any_element(),
            Self::NoAnswer => parts::small(IconName::TriangleAlert)
                .text_color(palette.warning)
                .into_any_element(),
            Self::Failed => parts::small(IconName::CircleAlert)
                .text_color(palette.error)
                .into_any_element(),
        }
    }
}

/// What each tab shows while it is not on top. Nothing of it is stored.
#[derive(Default)]
pub struct Unseen {
    /// The newest run of a tab, and whether it was at work at the last look.
    runs: HashMap<TabId, (RunId, bool)>,
    marks: HashMap<TabId, Mark>,
}

impl Unseen {
    /// Takes over what the newest run of a tab does now. Answers how it ended, if that was just now and nobody saw it.
    pub fn follow(&mut self, tab: TabId, run: &Run, seen: bool) -> Option<Mark> {
        let mark = Mark::of(run);
        let works = mark == Some(Mark::Running);
        let before = self.runs.insert(tab, (run.id, works));
        if works {
            self.marks.insert(tab, Mark::Running);
            return None;
        }
        // At the row limit a run is over for the person, and later it ends. That is no news.
        if before == Some((run.id, false)) {
            return None;
        }
        match mark.filter(|_| !seen) {
            Some(mark) => self.marks.insert(tab, mark),
            None => self.marks.remove(&tab),
        };
        mark.filter(|_| !seen)
    }

    /// The person looks at this tab.
    pub fn see(&mut self, tab: TabId) {
        if self.mark(tab) != Some(Mark::Running) {
            self.marks.remove(&tab);
        }
    }

    pub fn forget(&mut self, tab: TabId) {
        self.runs.remove(&tab);
        self.marks.remove(&tab);
    }

    pub fn keep(&mut self, open: impl Fn(TabId) -> bool) {
        self.runs.retain(|tab, _| open(*tab));
        self.marks.retain(|tab, _| open(*tab));
    }

    pub fn mark(&self, tab: TabId) -> Option<Mark> {
        self.marks.get(&tab).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Mark::{Done, NoAnswer, Running};
    use tandem_core::{
        Actor, CancelReason, Extent, ResultCheck, Revision, RunLimits, RunTarget, SourceId, Tally,
        Timestamp,
    };

    const TAB: TabId = TabId::new(1);
    const CANCELLED: RunState = RunState::Finished(RunEnd::Cancelled(CancelReason::ByHuman));
    const SUCCEEDED: RunState = RunState::Finished(RunEnd::Succeeded(Extent::All));
    const PAUSED: RunState = RunState::Paused {
        until: Timestamp::from_micros(0),
    };

    fn run(id: u64, state: RunState) -> Run {
        Run {
            id: RunId::new(id),
            tab: TAB,
            source: SourceId::new(1),
            actor: Actor::Human,
            revision: Revision::FIRST,
            text: "SELECT 1".into(),
            target: RunTarget::All,
            statement: None,
            limits: RunLimits::default(),
            reason: None,
            state,
            tally: Tally::default(),
            evicted: false,
            check: ResultCheck::NotWanted,
            created_at: Timestamp::from_micros(0),
            started_at: None,
            finished_at: None,
        }
    }

    #[test]
    fn what_ends_in_another_tab_is_news_once_and_marked_until_it_is_seen() {
        let mut unseen = Unseen::default();
        assert_eq!(unseen.follow(TAB, &run(1, RunState::Queued), false), None);
        assert_eq!(unseen.mark(TAB), Some(Running));
        assert_eq!(unseen.follow(TAB, &run(1, SUCCEEDED), false), Some(Done));
        assert_eq!(unseen.follow(TAB, &run(1, SUCCEEDED), false), None);
        assert_eq!(unseen.mark(TAB), Some(Done));
        unseen.see(TAB);
        assert_eq!(unseen.mark(TAB), None);
    }

    #[test]
    fn a_run_goes_on_being_marked_after_somebody_looked() {
        let mut unseen = Unseen::default();
        unseen.follow(TAB, &run(1, RunState::Running), true);
        unseen.see(TAB);
        assert_eq!(unseen.mark(TAB), Some(Running));
    }

    /// Later the time is over in which more rows could be loaded. For the person nothing has happened.
    #[test]
    fn a_run_at_its_limit_is_done_and_its_end_is_no_news() {
        let ends = [
            SUCCEEDED,
            RunState::Finished(RunEnd::Abandoned(None)),
            CANCELLED,
        ];
        for end in ends {
            let mut unseen = Unseen::default();
            unseen.follow(TAB, &run(1, RunState::Streaming), false);
            assert_eq!(unseen.follow(TAB, &run(1, PAUSED), false), Some(Done));
            assert_eq!(unseen.follow(TAB, &run(1, end.clone()), false), None);
            assert_eq!(unseen.mark(TAB), Some(Done), "{end:?}");
            unseen.see(TAB);
            unseen.follow(TAB, &run(1, end), false);
            assert_eq!(unseen.mark(TAB), None, "it was seen");
        }
    }

    #[test]
    fn a_cancelled_run_leaves_nothing_and_one_without_an_answer_does() {
        let mut unseen = Unseen::default();
        let cancelling = RunState::Cancelling(CancelReason::ByHuman);
        unseen.follow(TAB, &run(1, cancelling.clone()), false);
        assert_eq!(unseen.mark(TAB), Some(Running), "until the server says so");
        assert_eq!(unseen.follow(TAB, &run(1, CANCELLED), false), None);
        assert_eq!(unseen.mark(TAB), None);
        unseen.follow(TAB, &run(2, cancelling), false);
        let end = RunState::Finished(RunEnd::Abandoned(Some(CancelReason::ByHuman)));
        assert_eq!(unseen.follow(TAB, &run(2, end), false), Some(NoAnswer));
    }

    /// It can be over before anybody here has heard of it.
    #[test]
    fn a_quick_run_after_another_one_is_news_too() {
        let mut unseen = Unseen::default();
        unseen.follow(TAB, &run(1, SUCCEEDED), true);
        assert_eq!(unseen.follow(TAB, &run(2, SUCCEEDED), false), Some(Done));
    }

    #[test]
    fn the_strongest_mark_shows_where_there_is_room_for_one() {
        let all = [Done, Mark::Failed, Running, NoAnswer];
        assert_eq!(all.into_iter().max(), Some(Mark::Failed));
        assert_eq!([Done, Running, NoAnswer].into_iter().max(), Some(NoAnswer));
    }
}
