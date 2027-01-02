//! The question before agents see a source of production. Everywhere else they see it at once.

use super::connect::refusal;
use crate::{
    desk::Desk,
    errors::foreign,
    parts::{
        self, Tone, note,
        question::{Focus, Question, safe},
        quiet, said,
    },
    strings::{agents as text, form::Words},
    theme::{self, tokens::Palette},
};
use gpui_kit::{
    App, Context, Div, Entity, EventEmitter, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Subscription, Window, component::v_flex, div, px,
};
use tandem_core::{AgentMode, Command, Event, SourceConfig, SourceId};

pub(crate) struct Letting {
    desk: Entity<Desk>,
    source: SourceId,
    /// Why nothing came of yes.
    trouble: Option<Words>,
    focus: Focus,
    _changes: Subscription,
}

pub(crate) enum LettingEvent {
    /// They see it, or the human does not want that.
    Done,
}

impl EventEmitter<LettingEvent> for Letting {}

impl Letting {
    pub fn new(desk: Entity<Desk>, source: SourceId, cx: &mut Context<Self>) -> Self {
        let changes = cx.subscribe(&desk, move |_, _, event, cx| {
            if matches!(event, Event::SourceChanged(one) if *one == source) {
                cx.notify();
            }
        });
        Self {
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
        let facts = text::what_they_see(&foreign::name(&config.role));
        let for_good = text::for_good();
        let says = [text::EVERY_AGENT.to_owned()]
            .into_iter()
            .chain(facts.iter().map(|(what, how)| format!("{what}: {how}.")))
            .chain([format!("{} {}", for_good.0, for_good.1)]);
        let says = says.collect::<Vec<_>>().join(" ");

        let this = cx.weak_entity();
        let keep = move |_: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |_, cx| cx.emit(LettingEvent::Done));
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
        .child(draw_facts(facts, palette))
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
            safe("agents-keep-off", text::KEEP_OFF, move |_, window, cx| {
                keep(window, cx);
            })
            .track_focus(&self.focus.first),
        )
        .into_any_element()
    }
}

/// Two columns. A screen reader reads each line as one.
fn draw_facts(facts: [Words; 4], palette: &Palette) -> Div {
    let lines = facts.into_iter().enumerate().map(|(at, (what, how))| {
        let line = SharedString::from(format!("{what}: {how}"));
        said(("agents-question-fact", at), Role::Label, line)
            .flex()
            .gap(px(16.))
            .child(
                div()
                    .flex_none()
                    .w(px(120.))
                    .text_color(palette.text_3)
                    .child(what),
            )
            .child(div().flex_1().min_w_0().child(how))
    });
    v_flex().gap(px(5.)).children(lines)
}
