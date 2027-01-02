//! Removing a source: where its question stands, what came of the answer, and the line afterwards if the keychain has
//! still its password.
//!
//! The list of the sources that this version cannot use is here too, because all one can do with them is to remove them.

use super::{Place, Tabs};
use crate::{
    errors::foreign,
    parts::{Tone, copy::Copy, line::Line, question::Focus},
    sources::{Failed, Remove, RemoveEvent, Unreadable, UnreadableEvent},
    strings::{
        removing::{self as text, Gone, Password},
        sources::COPY_ACCOUNT,
    },
};
use gpui_kit::{AnyView, App, AppContext, Context, FocusHandle, Subscription, Window};
use std::{collections::BTreeMap, sync::Arc};
use tandem_core::{
    AgentMode, Command, PasswordState, Removal, Side, Source, SourceId, StoreError, Workspace,
};

#[derive(Default)]
pub(super) struct Removing {
    /// The newest is the last one and lies on top.
    questions: Vec<Open>,
    /// Somebody has answered, and the keychain or the disk has not.
    going: BTreeMap<SourceId, Going>,
    /// These are gone, and their passwords are not.
    left: Vec<Left>,
}

struct Open {
    /// `None` for the list.
    source: Option<SourceId>,
    failed: Option<Failed>,
    view: AnyView,
    focus: Focus,
    at: Place,
    /// What had the focus before.
    back: Option<FocusHandle>,
    _events: Subscription,
}

struct Going {
    /// Nobody can look it up once the source is gone.
    name: String,
    password: Password,
    /// What came of it in an attempt before this one.
    gone: Gone,
    /// Agents saw it until somebody wanted to remove it.
    is_closed: bool,
    side: Side,
    back: Option<FocusHandle>,
}

struct Left {
    source: SourceId,
    name: String,
    /// Whether there is one at all. Otherwise it is only possible.
    is_sure: bool,
    side: Side,
    copy: FocusHandle,
    hide: FocusHandle,
}

impl Going {
    /// The password goes first. So the disk can refuse when it is gone already.
    fn gone_by_now(&self, why: StoreError, now: Option<&Arc<Source>>) -> Gone {
        match (self.password, now.map(|now| now.password)) {
            _ if why == StoreError::KeychainRefused => self.gone,
            (Password::InKeychain, Some(PasswordState::InKeychain)) => self.gone,
            (Password::InKeychain, Some(PasswordState::OnlyThisSession)) => Gone::ExceptHere,
            (Password::InKeychain, _) => Gone::Yes,
            (Password::Unknown, _) => Gone::Maybe,
            _ => self.gone,
        }
    }
}

impl Left {
    fn has_focus(&self, window: &Window) -> bool {
        self.copy.is_focused(window) || self.hide.is_focused(window)
    }
}

impl Removing {
    pub(super) fn at(&self, place: Place) -> Option<(&AnyView, &Focus)> {
        let mut questions = self.questions.iter();
        let open = questions.rfind(|open| open.at == place)?;
        Some((&open.view, &open.focus))
    }

    fn drop_question(&mut self, source: Option<SourceId>) -> Option<Open> {
        let mut questions = self.questions.iter();
        let at = questions.position(|open| open.source == source)?;
        Some(self.questions.remove(at))
    }
}

impl Tabs {
    /// Asks whether this source may go. `back` has the focus again if it stays.
    pub fn ask_to_remove(
        &mut self,
        source: SourceId,
        back: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = self.desk.read(cx).workspace();
        // It is on its way already, and its row says so.
        if workspace.removal(source) != Some(Removal::UnderWay)
            && name_of(source, workspace).is_some()
        {
            self.ask_removal(source, None, back, window, cx);
            self.take_focus(window, cx);
        }
    }

    /// Goes to the list of the sources that this version cannot use.
    pub fn show_unreadable(
        &mut self,
        back: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let list = cx.new(|cx| Unreadable::new(self.desk.clone(), window, cx));
        let focus = list.read(cx).focus();
        let events = cx.subscribe_in(&list, window, |tabs, _, event, window, cx| match event {
            UnreadableEvent::Close => tabs.leave_question(None, window, cx),
            UnreadableEvent::Remove(source, button) => {
                tabs.ask_to_remove(*source, Some(button.clone()), window, cx);
            }
        });
        self.open_question(None, None, (list, focus), events, back, cx);
        self.take_focus(window, cx);
    }

    fn ask_removal(
        &mut self,
        source: SourceId,
        failed: Option<Failed>,
        back: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let question = cx.new(|cx| Remove::new(self.desk.clone(), source, failed, cx));
        let focus = question.read(cx).focus();
        let events =
            cx.subscribe_in(
                &question,
                window,
                move |tabs, _, event, window, cx| match event {
                    RemoveEvent::Keep => tabs.leave_question(Some(source), window, cx),
                    RemoveEvent::Remove {
                        leave_password,
                        password,
                    } => tabs.remove(source, *leave_password, *password, window, cx),
                },
            );
        let question = (question, focus);
        self.open_question(Some(source), failed, question, events, back, cx);
    }

    /// Over what the person looks at now, also if it was open somewhere else.
    fn open_question(
        &mut self,
        source: Option<SourceId>,
        failed: Option<Failed>,
        (view, focus): (impl Into<AnyView>, Focus),
        events: Subscription,
        back: Option<FocusHandle>,
        cx: &mut Context<Self>,
    ) {
        self.list = None;
        self.removing.drop_question(source);
        let at = self.top(cx);
        // Who asks for something else has not closed the form.
        if let Place::Form(form) = at {
            self.drop_question_of_form(form);
        }
        self.removing.questions.push(Open {
            source,
            failed,
            view: view.into(),
            focus,
            at,
            back,
            _events: events,
        });
        cx.notify();
    }

    fn leave_question(
        &mut self,
        source: Option<SourceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(open) = self.removing.drop_question(source) {
            self.go_back(open, window, cx);
            cx.notify();
        }
    }

    fn remove(
        &mut self,
        source: SourceId,
        leave_password: bool,
        password: Password,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.removing.drop_question(Some(source)) else {
            return;
        };
        let workspace = self.desk.read(cx).workspace();
        let name = name_of(source, workspace);
        let is_closed = workspace.agent_mode(source) > AgentMode::Off
            || open.failed.is_some_and(|failed| failed.is_closed);
        let command = Command::RemoveSource {
            source,
            leave_password,
        };
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        // Refused only if it is gone.
        if let (Ok(_), Some(name)) = (sent, name) {
            let going = Going {
                name,
                password,
                gone: open
                    .failed
                    .map(|failed| failed.password)
                    .unwrap_or_default(),
                is_closed,
                side: self.side(cx),
                back: open.back.clone(),
            };
            self.removing.going.insert(source, going);
        }
        self.go_back(open, window, cx);
        cx.notify();
    }

    /// The focus goes to where it was before a question came, if that is still there.
    fn go_back(&self, from: Open, window: &mut Window, cx: &mut App) {
        let (top, workspace) = (self.top(cx), self.desk.read(cx).workspace());
        let now = self.removing.questions.iter().rfind(|open| open.at == top);
        let list = now.is_some_and(|open| open.source.is_none());
        let in_list = |source| workspace.source(source).is_none();
        // The list was not drawn as long as the question lay over it.
        let in_list = list && from.source.is_some_and(in_list);
        let back = from.back;
        match back.filter(|back| in_list || back.is_rendered(window)) {
            Some(back) => back.focus(window, cx),
            None => self.take_focus(window, cx),
        }
    }

    /// Makes of the workspace what is here. Returns whether something went that had the focus.
    pub(super) fn follow_removals(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let desk = self.desk.clone();
        let workspace = desk.read(cx).workspace();
        let mut failed = Vec::new();
        for (source, one) in std::mem::take(&mut self.removing.going) {
            match workspace.removal(source) {
                Some(Removal::UnderWay) => {
                    self.removing.going.insert(source, one);
                }
                Some(Removal::Failed(why)) => {
                    let password = one.gone_by_now(why, workspace.source(source));
                    let failure = Failed {
                        why,
                        password,
                        is_closed: one.is_closed,
                    };
                    failed.push((source, failure, one.back));
                }
                // The source is gone. Without a keychain it says this of every source, and most of them had nothing there.
                None => {
                    let can_be_there =
                        matches!(one.password, Password::InKeychain | Password::Unknown);
                    if can_be_there && workspace.has_left_password(source) {
                        self.removing.left.push(Left {
                            source,
                            name: one.name,
                            is_sure: one.password == Password::InKeychain,
                            side: one.side,
                            copy: cx.focus_handle(),
                            hide: cx.focus_handle(),
                        });
                    }
                }
            }
        }
        for (source, failed, back) in failed {
            // Whoever has gone on since then stays where they are now.
            let back = back.filter(|back| back.is_focused(window));
            self.ask_removal(source, Some(failed), back, window, cx);
        }

        let (top, places) = (self.top(cx), self.all_places(cx));
        let workspace = desk.read(cx).workspace();
        let mut lost = false;
        self.removing.questions.retain_mut(|open| {
            let is_about_something = match open.source {
                Some(source) => {
                    name_of(source, workspace).is_some()
                        && workspace.removal(source) != Some(Removal::UnderWay)
                }
                None => !workspace.unreadable_sources().is_empty(),
            };
            let mut stays = is_about_something;
            if stays && !places.contains(&open.at) {
                // Nobody has read yet what happened. A question that only asks is answered by closing its tab.
                open.at = top;
                stays = open.failed.is_some();
            }
            lost |= !stays && open.focus.around.contains_focused(window, cx);
            stays
        });
        lost
    }

    fn hide_left(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let mut all = self.removing.left.iter();
        let Some(at) = all.position(|left| left.source == source) else {
            return;
        };
        if self.removing.left.remove(at).has_focus(window) {
            self.take_focus(window, cx);
        }
        cx.notify();
    }

    /// Nobody else knows any more where these passwords are. So the lines stand over every tab of their side until
    /// somebody hides them.
    pub(super) fn draw_left(&self, side: Side, cx: &Context<Self>) -> Vec<Line> {
        let desk = self.desk.read(cx);
        let here = self.removing.left.iter();
        here.filter(|left| self.still(left.side, cx) == side)
            .map(|left| {
                let source = left.source;
                let account = desk.account(source);
                let words = text::password_left(&left.name, &account, left.is_sure);
                Line::new(("source-removed", source.number()), Tone::Plain, words)
                    .button(Copy::new(
                        ("removed-account", source.number()),
                        COPY_ACCOUNT,
                        account,
                        &left.copy,
                    ))
                    .hide(
                        ("removed-hide", source.number()),
                        &left.hide,
                        cx.listener(move |tabs, _, window, cx| tabs.hide_left(source, window, cx)),
                    )
            })
            .collect()
    }
}

/// Of a source of any kind, also of one that this version cannot use.
fn name_of(source: SourceId, workspace: &Workspace) -> Option<String> {
    let mut others = workspace.unreadable_sources().iter();
    let name = match workspace.source(source) {
        Some(source) => &source.name,
        None => &others.find(|one| one.id == source)?.name,
    };
    Some(foreign::name(name))
}
