//! What covers the content of a tab until somebody has answered: the question for a password.
//!
//! The content below it is drawn, and nobody can get into it, neither with the mouse nor with Tab.

use super::{Place, Tabs};
use crate::sources::Ask;
use gpui_kit::{
    AnyElement, AppContext, Context, Div, Entity, InteractiveElement, ParentElement, Styled,
    Window,
    component::{WindowExt, v_flex},
    div,
};
use std::collections::BTreeMap;
use tandem_core::SourceId;

/// The questions that are open.
pub(super) type Covers = BTreeMap<SourceId, Asked>;

pub(super) struct Asked {
    ask: Entity<Ask>,
    /// Where it stands.
    at: Place,
}

impl Tabs {
    /// The question that covers this place.
    pub(super) fn question_at(&self, place: Place) -> Option<&Entity<Ask>> {
        let mut asked = self.covers.values();
        asked
            .find(|asked| asked.at == place)
            .map(|asked| &asked.ask)
    }

    /// Makes of the workspace what is here.
    pub(super) fn follow_questions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let top = self.top(cx);
        let before = self.question_at(top).cloned();
        let workspace = self.desk.read(cx).workspace();
        let asked = workspace.sources().filter_map(|source| {
            let question = workspace.password_question(source.id)?;
            let run = question.run.and_then(|run| workspace.run(run));
            Some((source.id, run.map(|run| Place::Tab(run.tab))))
        });
        let asked: BTreeMap<_, _> = asked.collect();
        let places = self.places(cx);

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
            let stands = |at: &Place| places.contains(at) || *at == top;
            match self.covers.get_mut(&source) {
                Some(open) => match tab {
                    Some(tab) => open.at = tab,
                    None if !stands(&open.at) => open.at = top,
                    None => {}
                },
                None => {
                    let ask = cx.new(|cx| Ask::new(self.desk.clone(), source, window, cx));
                    let at = tab.unwrap_or(top);
                    self.covers.insert(source, Asked { ask, at });
                }
            }
        }
        let now = self.question_at(top);
        let is_new = now.is_some() && now != before.as_ref();
        let elsewhere = self.covers.values();
        had_focus |= elsewhere
            .filter(|open| open.at != top)
            .any(|open| open.ask.read(cx).has_focus(window, cx));
        // It is there because of something that the person has just done. Only who is writing somewhere goes on there.
        if had_focus || (is_new && !self.writes_elsewhere(window, cx)) {
            self.take_focus(window, cx);
        }
    }

    /// Whether the next key goes into a field outside of what is on top, or chooses something.
    fn writes_elsewhere(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let chooses = self.menu.is_some() || self.list.is_some();
        chooses || (window.has_focused_input(cx) && !self.below.contains_focused(window, cx))
    }

    /// What is on top, with the question over it if there is one.
    pub(super) fn covered(&self, place: Place, content: AnyElement, cx: &Context<Self>) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .track_focus(&self.below)
                    .size_full()
                    .children(self.draw_unstored(place, cx))
                    .child(content),
            )
            .children(self.question_at(place).cloned())
    }

    /// Somebody came into the content with Tab, although a question covers it.
    pub(super) fn entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.question_at(self.top(cx)).is_some() {
            self.take_focus(window, cx);
        }
    }
}
