//! The group of the source, in a field that knows the groups that exist. Unlike the other fields it goes to no server,
//! so a test stays right when it changes.

use super::SourceForm;
use crate::{
    groups::{self, Choose, ChooseEvent},
    sources::rows::{column, row},
    strings::groups as text,
    theme,
};
use gpui_kit::{
    App, AppContext, Context, Div, Entity, Focusable, ParentElement, Subscription, Window,
};
use tandem_core::{GroupName, SourceId};

pub(super) struct GroupField {
    pub choose: Entity<Choose>,
    /// What we have put there ourselves. As long as it stands there, the field follows the source.
    was: Option<GroupName>,
    _events: Subscription,
}

impl GroupField {
    pub fn new(
        desk: &Entity<crate::desk::Desk>,
        window: &mut Window,
        cx: &mut Context<SourceForm>,
    ) -> Self {
        let desk = desk.clone();
        let choose = cx.new(|cx| Choose::in_form(desk, window, cx));
        let events = cx.subscribe_in(&choose, window, |form, _, event, window, cx| match event {
            ChooseEvent::Changed => cx.notify(),
            ChooseEvent::Enter => form.save(window, cx),
            // Only where the field stands alone.
            ChooseEvent::Chosen(_) | ChooseEvent::Leave => {}
        });
        Self {
            choose,
            was: None,
            _events: events,
        }
    }
}

fn is_same(one: Option<&GroupName>, other: Option<&GroupName>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => one.is_same(other),
        (one, other) => one.is_none() && other.is_none(),
    }
}

impl SourceForm {
    pub(super) fn set_group(
        &mut self,
        group: Option<GroupName>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.group.was = group.clone();
        let choose = self.group.choose.clone();
        choose.update(cx, |choose, cx| choose.set(group, window, cx));
    }

    /// For a new source, from where the person was. What somebody has written there stays.
    pub fn suggest_group(
        &mut self,
        group: Option<GroupName>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_other_group(self.group.was.as_ref(), cx) {
            self.set_group(group, window, cx);
            // Nobody has typed it, so nobody is asked about it. About the other fields nothing is decided here.
            let group = self.chosen_group(cx);
            if let Some(first) = &mut self.at_first {
                first.group = group;
            }
        }
    }

    /// The source has another group since, and nobody has touched the field.
    pub(super) fn follow_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(now) = self.old(cx).map(|old| old.group.clone()) else {
            return;
        };
        let written = self.group.choose.read(cx).chosen(cx);
        let is_ours = written.is_ok_and(|one| is_same(one.as_ref(), self.group.was.as_ref()));
        if is_ours && now != self.group.was {
            self.set_group(now, window, cx);
        }
    }

    /// Whether saving would put the source into another group. A name that cannot be one counts, so that Save can say so.
    pub(super) fn has_other_group(&self, now: Option<&GroupName>, cx: &App) -> bool {
        let written = self.group.choose.read(cx).chosen(cx);
        !written.is_ok_and(|one| is_same(one.as_ref(), now))
    }

    /// `None` if the name cannot be one.
    pub(super) fn chosen_group(&self, cx: &App) -> Option<Option<GroupName>> {
        self.group.choose.read(cx).chosen(cx).ok()
    }

    /// Whether the name can be one. If not, the field says why, and gets the cursor.
    pub(super) fn written_group(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<GroupName>, ()> {
        let choose = &self.group.choose;
        let written = choose.read(cx).chosen(cx);
        written.map_err(|_| choose.focus_handle(cx).focus(window, cx))
    }

    /// Once everything else is saved. Who puts a source somewhere wants to see it there.
    pub(super) fn save_group(
        &mut self,
        source: SourceId,
        group: Option<GroupName>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_other_group(self.old(cx).and_then(|old| old.group.as_ref()), cx) {
            // Refused only if the source is being removed, and then nothing else was saved either.
            let _ = self
                .desk
                .update(cx, |desk, cx| groups::put(desk, source, group, cx));
        }
        let now = self.old(cx).and_then(|old| old.group.clone());
        self.set_group(now, window, cx);
    }

    pub(super) fn group_row(&self, cx: &App) -> Div {
        let field = column().child(self.group.choose.clone());
        row(text::GROUP, theme::palette(cx), field)
    }
}
