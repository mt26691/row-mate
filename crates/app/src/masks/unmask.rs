//! The question before agents get the values of a column. It says which copies open with it, and what leaves from then on:
//! not everything, because every value is looked into all the same, and nothing finds all that is sensitive.

use super::{known::Known, words};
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
use tandem_core::{AgentMode, ColumnRef, Command, Event, MaskReason, MaskWish, SourceId};

/// So many copies are named, and the others counted.
const NAMED: usize = 8;

pub(crate) struct Unmask {
    desk: Entity<Desk>,
    source: SourceId,
    column: ColumnRef,
    /// Why nothing came of yes.
    trouble: Option<Words>,
    focus: Focus,
    _changes: Subscription,
}

pub(crate) enum UnmaskEvent {
    /// It is unmasked, or the human does not want that.
    Done,
}

impl EventEmitter<UnmaskEvent> for Unmask {}

impl Unmask {
    pub fn new(
        desk: Entity<Desk>,
        source: SourceId,
        column: ColumnRef,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = cx.subscribe(&desk, move |_, _, event, cx| {
            if matches!(event, Event::SourceChanged(one) if *one == source) {
                cx.notify();
            }
        });
        Self {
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
    pub fn is_settled(&self, cx: &App) -> bool {
        let known = Known::of(self.source, self.desk.read(cx).workspace());
        known.is_shown(&self.column)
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

    /// The copies that open with it.
    fn copies(&self, known: &Known) -> Vec<String> {
        let copies = known
            .list
            .iter()
            .flat_map(|list| list.going_with(&self.column));
        let copies = copies.filter(|copy| !known.is_shown(copy));
        copies.map(words::column).collect()
    }

    /// What else there is to know of this one: where its values come from, if that stays as it is.
    fn about(&self, known: &Known) -> Vec<String> {
        let listed = known.list.iter().flat_map(|list| &list.masked);
        let mut same = listed.filter(|one| one.column == self.column);
        let Some(one) = same.next() else {
            return Vec::new();
        };
        let about = one.why.iter().filter_map(|why| match why {
            MaskReason::Copy { of, .. } if known.is_listed(of) => {
                Some(text::original_stays(&words::column(of)))
            }
            MaskReason::NotKnown => Some(text::MAY_HAVE_MASKED.to_owned()),
            _ => None,
        });
        let mut about: Vec<_> = about.collect();
        about.dedup();
        let why = words::why(&self.column, known.with_originals(&one.why));
        about.insert(0, format!("{why}."));
        about
    }
}

/// One name under the other, as they are written in a statement.
fn draw_copies(copies: &[String], palette: &Palette, cx: &App) -> AnyElement {
    let heading = text::copies_go_with(copies.len());
    let named = copies.iter().take(NAMED).enumerate().map(|(at, copy)| {
        let copy = SharedString::from(copy.clone());
        said(("unmask-copy", at), Role::ListItem, copy.clone())
            .font_family(cx.theme().mono_font_family.clone())
            .child(copy)
    });
    let more = copies.len().checked_sub(NAMED).filter(|more| *more > 0);
    v_flex()
        .gap(px(3.))
        .child(quiet("unmask-copies", heading, palette).text_color(palette.text))
        .child(
            v_flex()
                .pl(px(12.))
                .gap(px(1.))
                .children(named)
                .children(more.map(|more| quiet("unmask-more", text::more_copies(more), palette))),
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
        let known = Known::of(self.source, workspace);
        let is_seen = workspace.agent_mode(self.source) > AgentMode::Off;
        let (copies, about) = (self.copies(&known), self.about(&known));
        let leaves = text::what_leaves(is_seen);
        let for_good = text::for_good();
        let go_with = (!copies.is_empty()).then(|| {
            let named = copies.iter().take(NAMED).map(String::as_str);
            let more = copies.len().checked_sub(NAMED).filter(|more| *more > 0);
            let named = named.collect::<Vec<_>>().join(", ");
            let more =
                more.map_or_else(String::new, |more| format!(" {}", text::more_copies(more)));
            format!("{} {named}{more}.", text::copies_go_with(copies.len()))
        });
        let says = about
            .iter()
            .cloned()
            .chain(go_with)
            .chain(leaves.iter().map(|(what, how)| format!("{what}: {how}.")))
            .chain([format!("{} {}", for_good.0, for_good.1)]);
        let says = says.collect::<Vec<_>>().join(" ");
        let name = written_out(&self.column.name);

        let this = cx.weak_entity();
        let keep = move |_: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |_, cx| cx.emit(UnmaskEvent::Done));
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
        .child(
            v_flex().children(about.into_iter().enumerate().map(|(at, words)| {
                quiet(("unmask-about", at), words, palette).text_color(palette.text)
            })),
        )
        .children((!copies.is_empty()).then(|| draw_copies(&copies, palette, cx)))
        .child(facts("unmask-fact", leaves, palette))
        .child(note("unmask-for-good", Tone::Plain, &for_good, palette))
        .answer(
            parts::big_button("unmask-yes", text::unmask(&name, copies.len()))
                .on_click(cx.listener(|question, _, _, cx| question.unmask(cx))),
        )
        .answer(
            safe(
                "unmask-keep",
                text::keep(copies.len()),
                move |_, window, cx| {
                    keep(window, cx);
                },
            )
            .track_focus(&self.focus.first),
        )
        .into_any_element()
    }
}
