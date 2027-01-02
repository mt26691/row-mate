//! What covers the content of a tab until somebody has answered: the question for a password, those of
//! [`super::removing`] and [`super::agents`], which lie above it, and above all of them whether a form may be closed.
//!
//! The content below it is drawn, and nobody can get into it, neither with the mouse nor with Tab. Each side of the
//! window shows the question of its own tab, and only the side that the person works on takes the keys.

use super::{Place, Tabs};
use crate::{parts::question::Focus, sources::Ask};
use gpui_kit::{
    AnyView, App, AppContext, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    Styled, Window,
    component::{WindowExt, v_flex},
    div,
};
use std::collections::BTreeMap;
use tandem_core::{Side, SourceId};

/// The questions that are open.
pub(super) type Covers = BTreeMap<SourceId, Asked>;

pub(super) struct Asked {
    ask: Entity<Ask>,
    /// Where it stands.
    at: Place,
}

impl Tabs {
    /// The question that covers this place. Of several, the one that the person has to answer first.
    pub(super) fn question_at(&self, place: Place, cx: &App) -> Option<(AnyView, Focus)> {
        if let Place::Form(form) = place
            && let Some((question, focus)) = self.question_of_form(form, cx)
        {
            return Some((question.into(), focus));
        }
        if let Some((view, focus)) = self.removing.at(place) {
            return Some((view.clone(), focus.clone()));
        }
        if let Some(asking) = self.asking.as_ref().filter(|asking| asking.at == place) {
            return Some(asking.question(cx));
        }
        let mut asked = self.covers.values();
        let ask = &asked.find(|asked| asked.at == place)?.ask;
        Some((ask.clone().into(), ask.read(cx).focus(cx)))
    }

    /// Every place that somebody can go to, and what stands in the window without being in a bar.
    pub(super) fn all_places(&self, cx: &App) -> Vec<Place> {
        let sides = self.sides(cx).iter();
        sides
            .flat_map(|side| self.places(*side, cx))
            .chain(self.tops(cx))
            .collect()
    }

    /// Makes of the workspace what is here.
    pub(super) fn follow_questions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seen = |tabs: &Self, cx: &App| {
            let question = tabs.question_at(tabs.top(cx), cx);
            question.map(|(view, _)| view.entity_id())
        };
        let before = seen(self, cx);
        let went = self.follow_removals(window, cx);
        self.follow_asking(window, cx);
        // Whoever has given the password goes on where they ran something.
        let answered = self.follow_passwords(window, cx);
        let now = seen(self, cx);
        let is_new = now.is_some() && now != before;
        // It is there because of something that the person has just done. Only who is writing somewhere goes on there.
        if answered || (is_new && (went || !self.writes_elsewhere(window, cx))) {
            self.take_focus(window, cx);
        } else if went {
            self.rest(window, cx);
        }
    }

    /// Returns whether the focus was in a question that nobody sees any more.
    fn follow_passwords(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let top = self.top(cx);
        let workspace = self.desk.read(cx).workspace();
        let asked = workspace.sources().filter_map(|source| {
            let question = workspace.password_question(source.id)?;
            let run = question.run.and_then(|run| workspace.run(run));
            Some((source.id, run.map(|run| Place::Tab(run.tab))))
        });
        let asked: BTreeMap<_, _> = asked.collect();
        let places = self.all_places(cx);

        let mut had_focus = false;
        let mut went = Vec::new();
        self.covers.retain(|source, open| {
            let stays = asked.contains_key(source);
            if !stays {
                // Before its view goes, because afterwards nobody can ask.
                had_focus |= open.ask.read(cx).has_focus(window, cx);
                if open.ask.read(cx).wants_it_stored() {
                    went.push((*source, open.at));
                }
            }
            stays
        });
        for (source, at) in went {
            self.expect_stored(source, at, cx);
        }
        for (source, tab) in asked {
            // Nobody has a tab that waits when it is the schema that is read. Then it covers what the person looks at,
            // and stays there, so that they can go on in another tab.
            match self.covers.get_mut(&source) {
                Some(open) => match tab {
                    Some(tab) => open.at = tab,
                    None if !places.contains(&open.at) => open.at = top,
                    None => {}
                },
                None => {
                    let ask = cx.new(|cx| Ask::new(self.desk.clone(), source, window, cx));
                    let at = tab.unwrap_or(top);
                    self.covers.insert(source, Asked { ask, at });
                }
            }
        }
        let mut elsewhere = self.covers.values().filter(|open| open.at != top);
        had_focus || elsewhere.any(|open| open.ask.read(cx).has_focus(window, cx))
    }

    /// Whether the next key goes into a field outside of what is on top, or chooses something.
    fn writes_elsewhere(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let chooses = self.menu.is_some() || self.list.is_some();
        let below = &self.half(self.side(cx)).below;
        chooses || (window.has_focused_input(cx) && !below.contains_focused(window, cx))
    }

    /// What is on top of this side, with the question over it if there is one.
    pub(super) fn covered(
        &self,
        side: Side,
        place: Place,
        content: impl IntoElement,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .track_focus(&self.half(side).below)
                    .size_full()
                    .children(self.draw_left(side, cx))
                    .children(self.draw_off(side, cx))
                    .children(self.draw_unstored(place, cx))
                    .child(content),
            )
            .children(self.question_at(place, cx).map(|(view, _)| view))
    }

    /// Somebody came into the content with Tab, although a question covers it.
    pub(super) fn entered(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.question_at(self.top_of(side, cx), cx).is_some() {
            self.look_at(side, cx);
            self.take_focus(window, cx);
        }
    }
}
