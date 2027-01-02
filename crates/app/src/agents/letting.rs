//! The question before agents see a source of production. Everywhere else they see it at once.

use super::connect::refusal;
use crate::{
    desk::Desk,
    errors::foreign,
    masks::Known,
    parts::{
        self, Tone, note,
        question::{self, Focus, Question, safe},
        quiet,
    },
    strings::{agents as text, form::Words},
    theme,
};
use gpui_kit::{
    App, Context, Entity, EventEmitter, IntoElement, Render, Styled, Subscription, Window, div,
};
use tandem_core::{AgentMode, Command, Event, SourceConfig, SourceId};

pub(crate) struct Letting {
    desk: Entity<Desk>,
    source: SourceId,
    /// How many columns are masked, as far as somebody knows. Counted once for each change: there can be tens of thousands.
    masked: Option<usize>,
    /// Why nothing came of yes.
    trouble: Option<Words>,
    focus: Focus,
    _changes: Subscription,
}

pub(crate) enum LettingEvent {
    /// The human does not want that.
    Keep,
    /// They see it.
    Done,
    /// The human wants to know first which columns are masked.
    ShowMasked,
}

impl EventEmitter<LettingEvent> for Letting {}

impl Letting {
    pub fn new(desk: Entity<Desk>, source: SourceId, cx: &mut Context<Self>) -> Self {
        let count = move |desk: &Desk| {
            let known = Known::of(source, desk.workspace());
            known.masked().map(|masked| masked.len())
        };
        let changes = cx.subscribe(&desk, move |question: &mut Self, desk, event, cx| {
            if matches!(event, Event::SourceChanged(one) if *one == source) {
                question.masked = count(desk.read(cx));
                cx.notify();
            }
        });
        Self {
            masked: count(desk.read(cx)),
            desk,
            source,
            trouble: None,
            focus: Focus::new(cx),
            _changes: changes,
        }
    }

    pub fn focus(&self) -> Focus {
        self.focus.clone()
    }

    fn let_in(&mut self, cx: &mut Context<Self>) {
        let command = Command::SetAgentMode {
            source: self.source,
            mode: AgentMode::Draft,
            for_production: true,
        };
        match self.desk.update(cx, |desk, cx| desk.send(command, cx)) {
            Ok(_) => cx.emit(LettingEvent::Done),
            Err(why) => self.trouble = Some(refusal(&why)),
        }
        cx.notify();
    }
}

impl Render for Letting {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let source = self.desk.read(cx).workspace().source(self.source);
        let Some(source) = source.cloned() else {
            // The tabs close it in this moment.
            return div().into_any_element();
        };
        let config = match &source.config {
            SourceConfig::Postgres(config) => config,
            // `core` lets nobody in there, so nothing asks.
            SourceConfig::BigQuery(_) => return div().into_any_element(),
        };
        let facts = text::what_they_see(&foreign::name(&config.role), self.masked);
        let for_good = text::for_good();
        let says = [text::EVERY_AGENT.to_owned()]
            .into_iter()
            .chain(facts.iter().map(|(what, how)| format!("{what}: {how}.")))
            .chain([format!("{} {}", for_good.0, for_good.1)]);
        let says = says.collect::<Vec<_>>().join(" ");

        let this = cx.weak_entity();
        let keep = move |_: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |_, cx| cx.emit(LettingEvent::Keep));
        };
        Question::new(
            "agents-question",
            text::asks(&foreign::name(&source.name)),
            says,
            self.focus.clone(),
            keep.clone(),
        )
        .environment(Some(source.environment))
        .children(
            self.trouble
                .iter()
                .map(|words| note("agents-question-trouble", Tone::Error, words, palette)),
        )
        .child(quiet("agents-question-who", text::EVERY_AGENT, palette).text_color(palette.text))
        .child(question::facts("agents-question-fact", facts, palette))
        .child(note(
            "agents-question-for-good",
            Tone::Plain,
            &for_good,
            palette,
        ))
        .answer(
            parts::big_button("agents-let-in", text::DO_LET_IN)
                .on_click(cx.listener(|question, _, _, cx| question.let_in(cx))),
        )
        .answer(
            parts::big_button("agents-show-masked", text::SHOW_MASKED)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(LettingEvent::ShowMasked))),
        )
        .answer(
            safe("agents-keep-off", text::KEEP_OFF, move |_, window, cx| {
                keep(window, cx);
            })
            .track_focus(&self.focus.first),
        )
        .into_any_element()
    }
}
