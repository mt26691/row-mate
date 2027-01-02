//! The pages that are no tabs of the workspace: the forms for sources, the page on which an agent is connected, and the
//! masked columns of a source. Each has a tab that stands behind those of the workspace, and is gone after a restart.
//!
//! There is one form for each source that is changed, one for a new source, and one for each copy. What was added and not
//! touched since makes room for the next new one. An agent is connected on one page at a time, and a source has one page
//! for its columns.
//!
//! Nothing brings a form back that is closed. So if something in it would be lost, its tab asks first.

use super::{Place, Tabs, names};
use crate::{
    agents::{Connect, ConnectEvent},
    masks::{self, PageEvent},
    parts::{question::Focus, rest::Back},
    sources::{FormEvent, Found, Leave, LeaveEvent, SourceForm, Unsaved},
    strings::{agents::CONNECT, form::NEW, masks::page as masked_columns},
};
use gpui_kit::{
    AnyView, App, AppContext, Context, Entity, FocusHandle, Focusable, SharedString, Subscription,
    WeakFocusHandle, Window,
};
use tandem_core::{AgentMode, GroupName, Side, Source, SourceConfig, SourceId};
use tandem_runtime::FoundSource;

/// Counts from 1, and no number comes again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct FormId(u64);

pub(super) struct OpenForm {
    id: FormId,
    page: Page,
    pub side: Side,
    pub on_top: bool,
    /// What in the form had the focus when it left.
    last: Option<WeakFocusHandle>,
    /// The question whether it may be closed.
    closing: Option<Closing>,
    _events: Subscription,
}

enum Page {
    Source(Entity<SourceForm>, OpenedFor),
    Agent(Entity<Connect>),
    /// The masked columns of this source.
    Masks(Entity<masks::Page>, SourceId),
}

struct Closing {
    question: Entity<Leave>,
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

    pub fn view(&self) -> AnyView {
        match &self.page {
            Page::Source(form, _) => form.clone().into(),
            Page::Agent(page) => page.clone().into(),
            Page::Masks(page, _) => page.clone().into(),
        }
    }

    pub fn is_for_agent(&self) -> bool {
        matches!(self.page, Page::Agent(_))
    }

    /// The source whose masked columns stand here.
    pub fn masks_of(&self) -> Option<SourceId> {
        match self.page {
            Page::Masks(_, source) => Some(source),
            Page::Source(..) | Page::Agent(_) => None,
        }
    }

    fn form(&self) -> Option<&Entity<SourceForm>> {
        match &self.page {
            Page::Source(form, _) => Some(form),
            Page::Agent(_) | Page::Masks(..) => None,
        }
    }

    /// The source that is changed here. `None` as long as it is not added.
    fn changes(&self, cx: &App) -> Option<SourceId> {
        self.form()?.read(cx).source()
    }

    /// The source that it is about. It goes with it.
    fn source(&self, cx: &App) -> Option<SourceId> {
        self.masks_of().or_else(|| self.changes(cx))
    }

    fn is_for(&self, what: OpenedFor) -> bool {
        matches!(self.page, Page::Source(_, opened_for) if opened_for == what)
    }
}

impl Focusable for OpenForm {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.page {
            Page::Source(form, _) => form.focus_handle(cx),
            Page::Agent(page) => page.focus_handle(cx),
            Page::Masks(page, _) => page.focus_handle(cx),
        }
    }
}

impl FormId {
    pub fn number(self) -> u64 {
        self.0
    }
}

impl Tabs {
    pub(super) fn page(&self, id: FormId) -> Option<&OpenForm> {
        self.forms.iter().find(|open| open.id == id)
    }

    fn form(&self, id: FormId) -> Option<&Entity<SourceForm>> {
        self.page(id)?.form()
    }

    /// Whether this is a source that is not added yet.
    pub(super) fn is_new_source(&self, id: FormId, cx: &App) -> bool {
        self.form(id)
            .is_some_and(|form| form.read(cx).source().is_none())
    }

    /// The source that this page is about. `None` as long as it is not added.
    pub(super) fn source_of(&self, form: FormId, cx: &App) -> Option<SourceId> {
        self.page(form)?.source(cx)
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
        let is_empty = |open: &&OpenForm| open.is_for(OpenedFor::New) && open.source(cx).is_none();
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
            .filter(|open| !open.is_for(OpenedFor::Change) && open.source(cx).is_some())
            .filter(|open| {
                let form = open.form().map(|form| form.read(cx));
                form.is_some_and(|form| !form.is_changed(cx))
            })
            .map(|open| open.id)
            .collect();
        self.forms.retain(|open| !done.contains(&open.id));
    }

    /// Goes to the form that changes this source.
    pub fn edit(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let mut forms = self.forms.iter();
        let same = forms.find(|open| open.changes(cx) == Some(source));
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
        match source.config {
            SourceConfig::Postgres(_) => {}
            // It gets a form of its own (T2113), and this one would make a server of it.
            SourceConfig::BigQuery(_) => return,
        }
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
        let id = self.next_form();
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
                // The button has said what becomes of the changes.
                FormEvent::Close => tabs.close_by_button(id, window, cx),
            },
        );
        self.put_form(id, Page::Source(form, opened_for), events, cx);
        // Somebody may have edited the files since the last look.
        self.found.update(cx, Found::look);
        id
    }

    fn next_form(&mut self) -> FormId {
        self.last_form = FormId(self.last_form.0 + 1);
        self.last_form
    }

    fn put_form(&mut self, id: FormId, page: Page, events: Subscription, cx: &App) {
        self.forms.push(OpenForm {
            id,
            page,
            side: self.side(cx),
            on_top: false,
            last: None,
            closing: None,
            _events: events,
        });
    }

    /// Goes to the page on which an agent is connected.
    pub fn connect_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut forms = self.forms.iter();
        let id = match forms.find(|open| open.is_for_agent()).map(OpenForm::id) {
            Some(id) => id,
            None => {
                // Somebody has copied a command, closed the page and wants to know now what became of it.
                let waiting = self.connecting.take();
                let waiting = waiting.filter(|page| page.read(cx).is_waiting(cx));
                self.open_agent(waiting, window, cx)
            }
        };
        self.turn_to(Place::Form(id), window, cx);
    }

    /// Goes to the page with the masked columns of this source.
    pub(crate) fn show_masked(
        &mut self,
        source: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut forms = self.forms.iter();
        let same = forms.find(|open| open.masks_of() == Some(source));
        let id = match same.map(OpenForm::id) {
            Some(id) => id,
            None => self.open_masked(source, window, cx),
        };
        self.turn_to(Place::Form(id), window, cx);
    }

    fn open_masked(
        &mut self,
        source: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FormId {
        let id = self.next_form();
        let page = cx.new(|cx| masks::Page::new(self.desk.clone(), source, window, cx));
        let events = cx.subscribe_in(&page, window, move |tabs, page, event, window, cx| {
            let page = page.downgrade();
            let back = window.focused(cx).map(|focus| {
                Back::or(focus, move |window, cx| {
                    // Otherwise it has been closed, and the focus is elsewhere.
                    let _ = page.update(cx, |page, cx| page.rest(window, cx));
                })
            });
            match event {
                PageEvent::Unmask(column) => {
                    tabs.ask_to_unmask(source, column.clone(), back, window, cx);
                }
                PageEvent::LetIn => {
                    tabs.set_agent_mode(source, AgentMode::Draft, back, window, cx);
                }
            }
        });
        self.put_form(id, Page::Masks(page, source), events, cx);
        id
    }

    fn open_agent(
        &mut self,
        page: Option<Entity<Connect>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FormId {
        let id = self.next_form();
        let page = page.unwrap_or_else(|| cx.new(|cx| Connect::new(self.desk.clone(), window, cx)));
        let events = cx.subscribe_in(
            &page,
            window,
            move |tabs, _, event, window, cx| match event {
                ConnectEvent::LetIn(source, back) => {
                    tabs.ask_to_let_in(*source, Some(back.clone()), window, cx);
                }
                ConnectEvent::Another => {
                    tabs.forms.retain(|open| open.id != id);
                    let id = tabs.open_agent(None, window, cx);
                    tabs.turn_to(Place::Form(id), window, cx);
                    // Not in the field for the name: one more Enter there would already connect this one.
                    tabs.rest_in_form(id, window, cx);
                }
                ConnectEvent::ToTabs => tabs.close_by_button(id, window, cx),
            },
        );
        self.connecting = Some(page.clone());
        self.put_form(id, Page::Agent(page), events, cx);
        id
    }

    /// The button has gone with its page, and the next key may be a second Enter for it.
    fn close_by_button(&mut self, id: FormId, window: &mut Window, cx: &mut Context<Self>) {
        let place = Place::Form(id);
        let was_seen = self.top(cx) == place;
        self.close_now(place, false, window, cx);
        if was_seen {
            self.rest(window, cx);
        }
    }

    /// For what has gone with the focus in one of them.
    pub(super) fn rest_in_form(&self, id: FormId, window: &mut Window, cx: &mut App) {
        let around = match self.page(id).map(|open| &open.page) {
            Some(Page::Source(form, _)) => form.read(cx).around(),
            Some(Page::Agent(page)) => page.read(cx).around(),
            Some(Page::Masks(page, _)) => {
                return page.update(cx, |page, cx| page.rest(window, cx));
            }
            None => return,
        };
        around.focus(window, cx);
    }

    /// Returns whether the focus was in one of those that go.
    pub(super) fn drop_forms_of(&mut self, source: SourceId, window: &Window, cx: &App) -> bool {
        let goes = |open: &OpenForm| open.source(cx) == Some(source);
        let mut going = self.forms.iter().filter(|open| goes(open));
        let had_focus = going.any(|open| {
            let side = self.still(open.side, cx);
            let question = open.closing.as_ref();
            let question = question.map(|closing| closing.question.read(cx).focus().around);
            let asked = question.is_some_and(|around| around.contains_focused(window, cx));
            asked || (open.on_top && self.half(side).below.contains_focused(window, cx))
        });
        self.forms.retain(|open| !goes(open));
        had_focus
    }

    fn open_mut(&mut self, id: FormId) -> Option<&mut OpenForm> {
        self.forms.iter_mut().find(|open| open.id == id)
    }

    /// As in its tab.
    pub(super) fn name_of_form(&self, id: FormId, cx: &App) -> SharedString {
        if self.page(id).is_some_and(OpenForm::is_for_agent) {
            return CONNECT.into();
        }
        let source = self.source_of(id, cx);
        let workspace = self.desk.read(cx).workspace();
        let name = source.and_then(|source| names::source_name(workspace, source));
        let is_about_masks = self.page(id).is_some_and(|page| page.masks_of().is_some());
        match name {
            Some(name) if is_about_masks => masked_columns(&name).into(),
            Some(name) => name,
            None => NEW.into(),
        }
    }

    /// What is lost if it goes now.
    fn unsaved_in(&self, id: FormId, cx: &App) -> Option<Unsaved> {
        let form = self.form(id)?.read(cx);
        form.would_lose(cx).then(|| Unsaved {
            name: self.name_of_form(id, cx).to_string(),
            is_new: form.source().is_none(),
        })
    }

    // ------------------------------------------------------------ leaving one that is not saved

    /// Returns whether it asks. Otherwise nothing would be lost.
    pub(super) fn ask_to_close(
        &mut self,
        id: FormId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let asks = self
            .forms
            .iter()
            .any(|open| open.id == id && open.closing.is_some());
        if !asks {
            let Some(about) = self.unsaved_in(id, cx) else {
                return false;
            };
            let question = cx.new(|cx| Leave::new(about, cx));
            let events =
                cx.subscribe_in(
                    &question,
                    window,
                    move |tabs, _, event, window, cx| match event {
                        LeaveEvent::Keep => tabs.keep_form(id, window, cx),
                        LeaveEvent::Close => tabs.close_by_button(id, window, cx),
                    },
                );
            if let Some(open) = self.open_mut(id) {
                open.closing = Some(Closing {
                    question,
                    _events: events,
                });
            }
        }
        // It may have been closed with the mouse while another one was on top.
        self.turn_to(Place::Form(id), window, cx);
        true
    }

    pub(super) fn question_of_form(&self, id: FormId, cx: &App) -> Option<(Entity<Leave>, Focus)> {
        let mut forms = self.forms.iter();
        let question = &forms.find(|open| open.id == id)?.closing.as_ref()?.question;
        Some((question.clone(), question.read(cx).focus()))
    }

    fn keep_form(&mut self, id: FormId, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_question_of_form(id);
        self.take_focus_again(window, cx);
        cx.notify();
    }

    /// Its answer is to keep the form.
    pub(super) fn drop_question_of_form(&mut self, id: FormId) {
        if let Some(open) = self.open_mut(id) {
            open.closing = None;
        }
    }

    /// Before something else comes to the top of this side.
    pub(super) fn remember_field(&mut self, side: Side, window: &Window, cx: &App) {
        if self.half(side).below.contains_focused(window, cx)
            && let Some(field) = window.focused(cx)
        {
            self.left(side, field.downgrade(), cx);
        }
    }

    /// The focus has left what is on top of this side.
    pub(super) fn left(&mut self, side: Side, from: WeakFocusHandle, cx: &App) {
        let form = self.form_on_top(side, cx);
        if let Some(open) = form.and_then(|form| self.open_mut(form)) {
            open.last = Some(from);
        }
    }

    /// Where somebody goes on who comes back to this form.
    fn back_in_form(&self, id: FormId, window: &mut Window, cx: &App) -> Option<FocusHandle> {
        let open = self.forms.iter().find(|open| open.id == id)?;
        if let Some((_, question)) = self.question_at(Place::Form(id), cx) {
            return Some(question.first);
        }
        let below = &self.half(self.still(open.side, cx)).below;
        let here = open.on_top && below.contains_focused(window, cx);
        let now = window.focused(cx).filter(|_| here);
        let last = open.last.as_ref().and_then(WeakFocusHandle::upgrade);
        let last = last.filter(|last| last.is_rendered(window));
        Some(now.or(last).unwrap_or_else(|| open.focus_handle(cx)))
    }

    /// Those with something in them that would be lost. What is seen now comes first, then they follow the bars.
    fn unsaved_places(&self, cx: &App) -> Vec<(FormId, Unsaved)> {
        let top = self.top(cx);
        let mut places = self.all_places(cx);
        places.sort_by_key(|place| *place != top);
        places.dedup();
        let forms = places.into_iter().filter_map(|place| match place {
            Place::Form(id) => Some((id, self.unsaved_in(id, cx)?)),
            Place::Start | Place::Nothing | Place::Tab(_) => None,
        });
        forms.collect()
    }

    pub(crate) fn unsaved_forms(&self, cx: &App) -> Vec<Unsaved> {
        let forms = self.unsaved_places(cx).into_iter();
        forms.map(|(_, unsaved)| unsaved).collect()
    }

    /// Brings the first of them to the front.
    pub(crate) fn show_unsaved_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let forms = self.unsaved_places(cx);
        // The question that comes is about all of them.
        for (id, _) in &forms {
            self.drop_question_of_form(*id);
        }
        if let Some((first, _)) = forms.first() {
            self.bring_up(Place::Form(*first), window, cx);
        }
    }

    /// The same as [`Self::take_focus`], but in a form it goes to where it was.
    pub(crate) fn take_focus_again(&self, window: &mut Window, cx: &mut App) {
        let form = match self.top(cx) {
            Place::Form(form) => self.back_in_form(form, window, cx),
            Place::Start | Place::Nothing | Place::Tab(_) => None,
        };
        match form {
            Some(back) => back.focus(window, cx),
            None => self.take_focus(window, cx),
        }
    }

    pub(super) fn places_of_forms(&self, side: Side, cx: &App) -> Vec<Place> {
        let forms = self.forms_on(side, cx);
        forms.map(|open| Place::Form(open.id)).collect()
    }
}
