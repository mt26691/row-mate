//! The forms for sources. Each is a tab that stands behind those of the workspace, and is gone after a restart.
//!
//! There is one for each source that is changed, one for a new source, and one for each copy. What was added and not
//! touched since makes room for the next new one.

use super::{Place, Tabs};
use crate::sources::{FormEvent, Found, SourceForm};
use gpui_kit::{App, AppContext, Context, Entity, Subscription, Window};
use tandem_core::{GroupName, Side, Source, SourceId};
use tandem_runtime::FoundSource;

/// Counts from 1, and no number comes again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct FormId(u64);

pub(super) struct OpenForm {
    id: FormId,
    pub form: Entity<SourceForm>,
    pub side: Side,
    pub on_top: bool,
    opened_for: OpenedFor,
    _events: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenedFor {
    New,
    Copy,
    Change,
}

impl OpenForm {
    pub fn id(&self) -> FormId {
        self.id
    }
}

impl FormId {
    pub fn number(self) -> u64 {
        self.0
    }
}

impl Tabs {
    pub(super) fn form(&self, id: FormId) -> Option<&Entity<SourceForm>> {
        let mut forms = self.forms.iter();
        forms.find(|open| open.id == id).map(|open| &open.form)
    }

    /// The source that this form changes. `None` as long as it is not added.
    pub(super) fn source_of(&self, form: FormId, cx: &App) -> Option<SourceId> {
        self.form(form)?.read(cx).source()
    }

    pub(super) fn forms_on(&self, side: Side, cx: &App) -> impl Iterator<Item = &OpenForm> {
        let forms = self.forms.iter();
        forms.filter(move |open| self.still(open.side, cx) == side)
    }

    pub(super) fn form_on_top(&self, side: Side, cx: &App) -> Option<FormId> {
        let mut forms = self.forms_on(side, cx);
        forms.find(|open| open.on_top).map(|open| open.id)
    }

    /// On each side, one form or none is on top.
    pub(super) fn bring_form_up(&mut self, side: Side, place: Place, cx: &App) {
        let here: Vec<_> = self.forms_on(side, cx).map(|open| open.id).collect();
        for open in &mut self.forms {
            if here.contains(&open.id) {
                open.on_top = place == Place::Form(open.id);
            }
        }
    }

    /// Goes to the form for a new source, which begins in this group.
    pub fn add_to(
        &mut self,
        group: Option<GroupName>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add(None, window, cx);
        if let Some(form) = self
            .form_on_top(self.side(cx), cx)
            .and_then(|id| self.form(id))
        {
            let form = form.clone();
            form.update(cx, |form, cx| form.suggest_group(group, window, cx));
        }
    }

    /// Goes to the form for a new source, filled with one that was found if there is one.
    pub fn add(
        &mut self,
        found: Option<&FoundSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut forms = self.forms.iter();
        let is_empty = |open: &&OpenForm| {
            open.opened_for == OpenedFor::New && open.form.read(cx).source().is_none()
        };
        let id = match forms.find(is_empty).map(|open| open.id) {
            Some(id) => id,
            None => {
                self.drop_what_was_added(cx);
                self.open_form(OpenedFor::New, window, cx)
            }
        };
        self.turn_to(Place::Form(id), window, cx);
        if let (Some(found), Some(form)) = (found, self.form(id).cloned()) {
            form.update(cx, |form, cx| form.take(found, window, cx));
        }
    }

    /// Otherwise who adds five sources has five forms to close. On the other side one may be all that there is.
    fn drop_what_was_added(&mut self, cx: &App) {
        let side = self.side(cx);
        let forms = self.forms_on(side, cx);
        let done: Vec<_> = forms
            .filter(|open| open.opened_for != OpenedFor::Change)
            .filter(|open| open.form.read(cx).source().is_some())
            .filter(|open| !open.form.read(cx).is_changed(cx))
            .map(|open| open.id)
            .collect();
        self.forms.retain(|open| !done.contains(&open.id));
    }

    /// Goes to the form that changes this source.
    pub fn edit(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let mut forms = self.forms.iter();
        let same = forms.find(|open| open.form.read(cx).source() == Some(source));
        if let Some(id) = same.map(|open| open.id) {
            self.turn_to(Place::Form(id), window, cx);
        } else {
            self.fill_form(source, OpenedFor::Change, SourceForm::edit, window, cx);
        }
    }

    /// Goes to a form for a new source that is like this one.
    pub fn copy(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        self.fill_form(source, OpenedFor::Copy, SourceForm::copy, window, cx);
    }

    fn fill_form(
        &mut self,
        source: SourceId,
        opened_for: OpenedFor,
        fill: fn(&mut SourceForm, &Source, &mut Window, &mut Context<SourceForm>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.desk.read(cx).workspace().source(source).cloned() else {
            return;
        };
        let id = self.open_form(opened_for, window, cx);
        if let Some(form) = self.form(id).cloned() {
            form.update(cx, |form, cx| fill(form, &source, window, cx));
        }
        self.turn_to(Place::Form(id), window, cx);
    }

    fn open_form(
        &mut self,
        opened_for: OpenedFor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FormId {
        self.last_form = FormId(self.last_form.0 + 1);
        let id = self.last_form;
        let form = cx.new(|cx| SourceForm::new(self.desk.clone(), self.found.clone(), window, cx));
        let events = cx.subscribe_in(
            &form,
            window,
            move |tabs, form, event, window, cx| match event {
                FormEvent::Added => cx.notify(),
                FormEvent::OpenTab(source) => {
                    if !form.read(cx).is_changed(cx) {
                        tabs.forms.retain(|open| open.id != id);
                    }
                    tabs.choose(*source, window, cx);
                }
                FormEvent::Close => tabs.close(Place::Form(id), window, cx),
            },
        );
        self.forms.push(OpenForm {
            id,
            form,
            side: self.side(cx),
            on_top: false,
            opened_for,
            _events: events,
        });
        // Somebody may have edited the files since the last look.
        self.found.update(cx, Found::look);
        id
    }

    /// Returns whether the focus was in one of those that go.
    pub(super) fn drop_forms_of(&mut self, source: SourceId, window: &Window, cx: &App) -> bool {
        let goes = |open: &OpenForm| open.form.read(cx).source() == Some(source);
        let mut going = self.forms.iter().filter(|open| goes(open));
        let had_focus = going.any(|open| {
            let side = self.still(open.side, cx);
            open.on_top && self.half(side).below.contains_focused(window, cx)
        });
        self.forms.retain(|open| !goes(open));
        had_focus
    }

    pub(super) fn places_of_forms(&self, side: Side, cx: &App) -> Vec<Place> {
        let forms = self.forms_on(side, cx);
        forms.map(|open| Place::Form(open.id)).collect()
    }
}
