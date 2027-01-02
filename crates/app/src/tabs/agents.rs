//! What the tabs have to do with agents: where the questions stand that come before agents get more, what becomes of the
//! focus, and the line that says that they no longer see a source.

use super::{Place, Tabs};
use crate::{
    agents::{self, LettingEvent},
    errors::foreign,
    masks::{Unmask, UnmaskEvent},
    parts::{Tone, line::Line, question::Focus, rest::Back},
    strings::agents::{masked_again, off_again},
};
use gpui_kit::{AnyView, App, AppContext, Context, Entity, FocusHandle, Subscription, Window};
use std::{collections::BTreeMap, sync::Arc};
use tandem_core::{
    AgentMode, ColumnRef, Command, MaskRule, Masks, Rejection, Removal, Side, Source, SourceId,
};

/// There is one at a time.
pub(super) struct Asking {
    /// As it was when somebody was asked. A yes is for that server and that role.
    source: Arc<Source>,
    question: Question,
    pub at: Place,
    back: Option<Back>,
    _events: Subscription,
}

enum Question {
    /// Whether agents may see a source of production.
    LetIn(Entity<agents::Letting>),
    /// Whether they may have the values of a column.
    Unmask(Entity<Unmask>),
}

impl Asking {
    pub fn question(&self, cx: &App) -> (AnyView, Focus) {
        match &self.question {
            Question::LetIn(question) => (question.clone().into(), question.read(cx).focus()),
            Question::Unmask(question) => (question.clone().into(), question.read(cx).focus()),
        }
    }
}

/// What agents may see of each source, and the one of which that has just become less.
pub(super) struct Seen {
    now: BTreeMap<SourceId, May>,
    off: Option<Off>,
    /// Hides the line about it.
    hide: FocusHandle,
}

struct May {
    see: bool,
    masks: Arc<Masks>,
    source: Arc<Source>,
}

#[derive(Clone, Copy)]
struct Off {
    source: SourceId,
    /// Otherwise they did not see it before either.
    was_seen: bool,
    /// What the human had unmasked there is masked again.
    are_masked_again: bool,
}

impl May {
    /// What has become less since then, apart from what the human has masked.
    fn less_than(&self, before: &Self) -> Option<Off> {
        let is_another = (self.source.environment, &self.source.config)
            != (before.source.environment, &before.source.config);
        let off = Off {
            source: self.source.id,
            was_seen: before.see && !self.see,
            are_masked_again: is_another
                && has_unmasked(&before.masks)
                && !has_unmasked(&self.masks),
        };
        (off.was_seen || (!self.see && off.are_masked_again)).then_some(off)
    }
}

fn has_unmasked(masks: &Masks) -> bool {
    let mut columns = masks.columns();
    columns.any(|one| matches!(one.rule, MaskRule::Shown { .. }))
}

impl Seen {
    pub fn new(cx: &App) -> Self {
        Self {
            now: BTreeMap::new(),
            off: None,
            hide: cx.focus_handle(),
        }
    }
}

impl Tabs {
    /// Changes the mode of a source, and asks first if it is one of production.
    pub(crate) fn set_agent_mode(
        &mut self,
        source: SourceId,
        mode: AgentMode,
        back: Option<Back>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let command = Command::SetAgentMode {
            source,
            mode,
            for_production: false,
        };
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        // Refused for another reason only if the source goes. Nobody can choose while the rules cannot be read.
        if sent.err() == Some(Rejection::AsksFirst) {
            self.ask_to_let_in(source, back, window, cx);
        }
    }

    /// Over what the person looks at now.
    pub(crate) fn ask_to_let_in(
        &mut self,
        source: SourceId,
        back: Option<Back>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let question = cx.new(|cx| agents::Letting::new(self.desk.clone(), source, cx));
        let events =
            cx.subscribe_in(
                &question,
                window,
                move |tabs, _, event, window, cx| match event {
                    LettingEvent::Keep => tabs.leave_asking(true, window, cx),
                    LettingEvent::Done => tabs.leave_asking(false, window, cx),
                    LettingEvent::ShowMasked => {
                        tabs.asking = None;
                        tabs.show_masked(source, window, cx);
                    }
                },
            );
        self.ask(source, Question::LetIn(question), events, back, window, cx);
    }

    pub(super) fn ask_to_unmask(
        &mut self,
        source: SourceId,
        column: ColumnRef,
        back: Option<Back>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let question = cx.new(|cx| Unmask::new(self.desk.clone(), source, column, cx));
        if question.read(cx).is_settled() {
            return;
        }
        let events = cx.subscribe_in(
            &question,
            window,
            |tabs, _, event, window, cx| match event {
                UnmaskEvent::Keep => tabs.leave_asking(true, window, cx),
                UnmaskEvent::Done => tabs.leave_asking(false, window, cx),
                UnmaskEvent::Settled => tabs.follow_asking(window, cx),
            },
        );
        self.ask(source, Question::Unmask(question), events, back, window, cx);
    }

    fn ask(
        &mut self,
        source: SourceId,
        question: Question,
        events: Subscription,
        back: Option<Back>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.desk.read(cx).workspace().source(source).cloned() else {
            return;
        };
        self.list = None;
        self.asking = Some(Asking {
            source,
            question,
            at: self.top(cx),
            back,
            _events: events,
        });
        self.take_focus(window, cx);
        cx.notify();
    }

    /// `kept` is whether somebody has given the safe answer.
    fn leave_asking(&mut self, kept: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(asking) = self.asking.take() {
            self.go_back(asking.back, kept, window, cx);
            cx.notify();
        }
    }

    /// The focus goes to where it was before a question came, or beside it if more has changed than that the question is
    /// gone.
    pub(super) fn go_back(
        &self,
        back: Option<Back>,
        kept: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        match back.filter(|back| back.to.is_rendered(window)) {
            Some(back) if kept => back.to.focus(window, cx),
            Some(Back {
                rest: Some(rest), ..
            }) => rest(window, cx),
            _ => self.rest(window, cx),
        }
    }

    /// It goes if nobody has to answer any more: the source is gone or is another one now, agents get it already, or its tab
    /// was closed.
    pub(super) fn follow_asking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asking) = &self.asking else {
            return;
        };
        let workspace = self.desk.read(cx).workspace();
        let asked = &asking.source;
        let is_there = workspace.source(asked.id).is_some_and(|now| {
            (now.environment, &now.config) == (asked.environment, &asked.config)
        }) && workspace.removal(asked.id) != Some(Removal::UnderWay);
        let is_settled = match &asking.question {
            Question::LetIn(_) => workspace.agent_mode(asked.id) > AgentMode::Off,
            Question::Unmask(question) => question.read(cx).is_settled(),
        };
        if is_there && !is_settled && self.all_places(cx).contains(&asking.at) {
            return;
        }
        let around = asking.question(cx).1.around;
        match around.contains_focused(window, cx) {
            true => self.leave_asking(false, window, cx),
            false => self.asking = None,
        }
    }

    // ------------------------------------------------------------ a source that agents no longer see

    /// Whoever switched it off: the human in its menu, or a new label or address in its form.
    pub(super) fn follow_seen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let now = workspace.sources().map(|source| {
            let may = May {
                see: workspace.agent_mode(source.id) > AgentMode::Off,
                masks: workspace.policy(source.id).masks.clone(),
                source: source.clone(),
            };
            (source.id, may)
        });
        let now: BTreeMap<_, _> = now.collect();
        let stays = |source: SourceId| workspace.removal(source).is_none();
        let mut all = now.iter().filter(|(source, _)| stays(**source));
        let before = &self.seen_by_agents.now;
        let off = all.find_map(|(source, now)| now.less_than(before.get(source)?));
        let before = self.seen_by_agents.off.filter(|off| {
            let now = now.get(&off.source);
            stays(off.source) && now.is_some_and(|now| !now.see)
        });
        // That page says it itself, beside the button.
        let off = off.filter(|_| !self.connects_agent(cx)).or(before);
        let had_focus = off.is_none() && self.seen_by_agents.hide.is_focused(window);
        self.seen_by_agents.now = now;
        self.seen_by_agents.off = off;
        if had_focus {
            self.rest(window, cx);
        }
    }

    fn hide_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_focus = self.seen_by_agents.hide.is_focused(window);
        self.seen_by_agents.off = None;
        if had_focus {
            self.rest(window, cx);
        }
        cx.notify();
    }

    /// Over whatever is open there.
    pub(super) fn draw_off(&self, side: Side, cx: &Context<Self>) -> Option<Line> {
        let off = self.seen_by_agents.off.filter(|_| side == self.side(cx))?;
        let source = self.desk.read(cx).workspace().source(off.source)?;
        let name = foreign::name(&source.name);
        let words = match off.was_seen {
            true => off_again(&name, off.are_masked_again),
            false => masked_again(&name),
        };
        let line = Line::new("agents-off", Tone::Plain, words);
        let hide = cx.listener(|tabs, _, window, cx| tabs.hide_off(window, cx));
        Some(line.hide("agents-off-hide", &self.seen_by_agents.hide, hide))
    }
}
