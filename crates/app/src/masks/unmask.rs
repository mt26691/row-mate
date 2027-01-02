//! The question before agents get the values of a column. It says which copies open with it, and what leaves from then on:
//! not everything, because every value is looked into all the same, and nothing finds all that is sensitive.

use super::{
    known::{Doubt, Known},
    words,
};
use crate::{
    agents::refusal,
    desk::Desk,
    parts::{
        self, Tone,
        hidden::written_out,
        note,
        question::{Focus, Question, facts, safe},
        quiet, said,
    },
    strings::{form::Words, masks as text},
    theme::{self, tokens::Palette},
};
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Subscription, Window,
    component::{ActiveTheme, v_flex},
    div, px,
};
use tandem_core::{AgentMode, ColumnRef, Command, Event, MaskWish, SourceId};

/// So many copies are named, and the others counted.
const NAMED: usize = 8;

pub(crate) struct Unmask {
    desk: Entity<Desk>,
    source: SourceId,
    column: ColumnRef,
    /// What it says about this column. Worked out once for each change, because with tens of thousands of masked columns that
    /// takes longer than a frame. `None` if there is nothing to ask any more.
    means: Option<Means>,
    /// Why nothing came of yes.
    trouble: Option<Words>,
    focus: Focus,
    _changes: Subscription,
}

struct Means {
    /// Where its values come from, and what stays as it is.
    about: Vec<String>,
    /// The copies that open with it.
    copies: Vec<String>,
    /// Why there can be others.
    doubt: Option<&'static str>,
}

impl Means {
    fn of(column: &ColumnRef, source: SourceId, desk: &Desk) -> Option<Self> {
        let known = Known::of(source, desk.workspace());
        let does = known.unmasking(column)?;
        let why = does.why.map(|why| format!("{why}."));
        let stays = does.stays.iter();
        let stays = stays.map(|original| text::original_stays(&words::column(original)));
        let may = does.is_not_known.then(|| text::MAY_HAVE_MASKED.to_owned());
        let mut about: Vec<_> = why.into_iter().chain(stays).chain(may).collect();
        about.dedup();
        Some(Self {
            about,
            copies: does.copies.iter().map(words::column).collect(),
            doubt: known.doubt.map(|doubt| match doubt {
                Doubt::BeingRead => text::BEING_READ_AGAIN,
                Doubt::Failed => text::NOT_READ_AGAIN,
            }),
        })
    }

    /// For a screen reader, which reads it all at once.
    fn says(&self) -> String {
        let copies = (!self.copies.is_empty()).then(|| {
            let named = self.copies.iter().take(NAMED).map(String::as_str);
            let named = named.collect::<Vec<_>>().join(", ");
            let more = self
                .more()
                .map(|more| format!(" {}", text::more_copies(more)));
            let heading = text::copies_go_with(self.copies.len());
            format!("{heading} {named}{}.", more.unwrap_or_default())
        });
        let about = self.about.iter().cloned();
        let says = about.chain(copies).chain(self.doubt.map(str::to_owned));
        says.collect::<Vec<_>>().join(" ")
    }

    /// How many copies are not named.
    fn more(&self) -> Option<usize> {
        let more = self.copies.len().checked_sub(NAMED);
        more.filter(|more| *more > 0)
    }
}

pub(crate) enum UnmaskEvent {
    /// The human does not want that.
    Keep,
    /// It is unmasked.
    Done,
    /// Something has changed, and there is nothing to ask any more.
    Settled,
}

impl EventEmitter<UnmaskEvent> for Unmask {}

impl Unmask {
    pub fn new(
        desk: Entity<Desk>,
        source: SourceId,
        column: ColumnRef,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = cx.subscribe(&desk, move |question: &mut Self, desk, event, cx| {
            if matches!(event, Event::SourceChanged(one) if *one == source) {
                question.means = Means::of(&question.column, source, desk.read(cx));
                if question.means.is_none() {
                    cx.emit(UnmaskEvent::Settled);
                }
                cx.notify();
            }
        });
        Self {
            means: Means::of(&column, source, desk.read(cx)),
            desk,
            source,
            column,
            trouble: None,
            focus: Focus::new(cx),
            _changes: changes,
        }
    }

    pub fn focus(&self) -> Focus {
        self.focus.clone()
    }

    /// Whether there is nothing to ask any more.
    pub fn is_settled(&self) -> bool {
        self.means.is_none()
    }

    fn unmask(&mut self, cx: &mut Context<Self>) {
        let command = Command::SetMasks {
            source: self.source,
            columns: vec![(self.column.clone(), MaskWish::Show)],
            seen: Vec::new(),
        };
        match self.desk.update(cx, |desk, cx| desk.send(command, cx)) {
            Ok(_) => cx.emit(UnmaskEvent::Done),
            Err(why) => self.trouble = Some(refusal(&why)),
        }
        cx.notify();
    }
}

/// One name under the other, as they are written in a statement.
fn draw_copies(means: &Means, palette: &Palette, cx: &App) -> AnyElement {
    let copies = &means.copies;
    let heading = text::copies_go_with(copies.len());
    let named = copies.iter().take(NAMED).enumerate().map(|(at, copy)| {
        let copy = SharedString::from(copy.clone());
        said(("unmask-copy", at), Role::ListItem, copy.clone())
            .font_family(cx.theme().mono_font_family.clone())
            .child(copy)
    });
    let more = means.more().map(text::more_copies);
    v_flex()
        .gap(px(3.))
        .child(quiet("unmask-copies", heading, palette).text_color(palette.text))
        .child(
            v_flex()
                .pl(px(12.))
                .gap(px(1.))
                .children(named)
                .children(more.map(|more| quiet("unmask-more", more, palette))),
        )
        .into_any_element()
}

impl Render for Unmask {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let Some(source) = workspace.source(self.source).cloned() else {
            // The tabs close it in this moment.
            return div().into_any_element();
        };
        let Some(means) = &self.means else {
            return div().into_any_element();
        };
        let is_seen = workspace.agent_mode(self.source) > AgentMode::Off;
        let leaves = text::what_leaves(is_seen);
        let for_good = text::for_good();
        let says = [means.says()]
            .into_iter()
            .chain(leaves.iter().map(|(what, how)| format!("{what}: {how}.")))
            .chain([format!("{} {}", for_good.0, for_good.1)]);
        let says = says.collect::<Vec<_>>().join(" ");
        let about = means.about.iter().cloned().enumerate();
        let about = about.map(|(at, words)| {
            quiet(("unmask-about", at), words, palette).text_color(palette.text)
        });
        let doubt = means
            .doubt
            .map(|doubt| quiet("unmask-doubt", doubt, palette).text_color(palette.text));
        let copies = means.copies.len();
        let name = written_out(&self.column.name);

        let this = cx.weak_entity();
        let keep = move |_: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |_, cx| cx.emit(UnmaskEvent::Keep));
        };
        Question::new(
            "unmask",
            text::asks(&words::column(&self.column)),
            says,
            self.focus.clone(),
            keep.clone(),
        )
        .environment(Some(source.environment))
        .children(
            self.trouble
                .iter()
                .map(|words| note("unmask-trouble", Tone::Error, words, palette)),
        )
        .child(v_flex().children(about))
        .children((copies > 0).then(|| draw_copies(means, palette, cx)))
        .children(doubt)
        .child(facts("unmask-fact", leaves, palette))
        .child(note("unmask-for-good", Tone::Plain, &for_good, palette))
        .answer(
            parts::big_button("unmask-yes", text::unmask(&name, copies))
                .on_click(cx.listener(|question, _, _, cx| question.unmask(cx))),
        )
        .answer(
            safe("unmask-keep", text::keep(copies), move |_, window, cx| {
                keep(window, cx);
            })
            .track_focus(&self.focus.first),
        )
        .into_any_element()
    }
}
