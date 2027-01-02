//! Where the question stands whether agents may see a source of production, and what becomes of the focus.

use super::{Place, Tabs};
use crate::{
    agents::{self, LettingEvent},
    parts::question::Focus,
};
use gpui_kit::{AnyView, App, AppContext, Context, Entity, FocusHandle, Subscription, Window};
use tandem_core::{AgentMode, Removal, SourceId};

/// There is one at a time.
pub(super) struct Letting {
    source: SourceId,
    question: Entity<agents::Letting>,
    pub at: Place,
    /// What had the focus before.
    back: Option<FocusHandle>,
    _events: Subscription,
}

impl Letting {
    pub fn question(&self, cx: &App) -> (AnyView, Focus) {
        (self.question.clone().into(), self.question.read(cx).focus())
    }
}

impl Tabs {
    /// Over what the person looks at now. `back` has the focus again when they have answered.
    pub(crate) fn ask_to_let_in(
        &mut self,
        source: SourceId,
        back: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let question = cx.new(|cx| agents::Letting::new(self.desk.clone(), source, cx));
        let events = cx.subscribe_in(&question, window, |tabs, _, event, window, cx| {
            let LettingEvent::Done = event;
            tabs.leave_letting(window, cx);
        });
        self.list = None;
        self.letting = Some(Letting {
            source,
            question,
            at: self.top(cx),
            back,
            _events: events,
        });
        self.take_focus(window, cx);
        cx.notify();
    }

    fn leave_letting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(letting) = self.letting.take() else {
            return;
        };
        let back = letting.back.filter(|back| back.is_rendered(window));
        match back {
            Some(back) => back.focus(window, cx),
            None => self.take_focus(window, cx),
        }
        cx.notify();
    }

    /// It goes if nobody has to answer any more: the source is gone, agents see it already, or its tab was closed.
    pub(super) fn follow_letting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(letting) = &self.letting else {
            return;
        };
        let workspace = self.desk.read(cx).workspace();
        let is_there = workspace.source(letting.source).is_some()
            && workspace.removal(letting.source) != Some(Removal::UnderWay);
        let is_off = workspace.agent_mode(letting.source) == AgentMode::Off;
        if is_there && is_off && self.all_places(cx).contains(&letting.at) {
            return;
        }
        let around = letting.question(cx).1.around;
        match around.contains_focused(window, cx) {
            true => self.leave_letting(window, cx),
            false => self.letting = None,
        }
    }
}
