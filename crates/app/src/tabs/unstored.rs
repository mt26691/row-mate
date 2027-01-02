//! The line that says that the keychain did not take a password which somebody had just typed for it.
//!
//! It stands in the tab where the question was. Without it, the person would be asked again after the next start and
//! not know why.

use super::{Place, Tabs};
use crate::{
    parts::{self, Tone, line::Line},
    strings::{form, password as text},
};
use gpui_kit::{Context, FocusHandle, Window};
use std::collections::BTreeMap;
use tandem_core::{Command, PasswordState, SourceId};

/// Passwords that somebody wanted in the keychain, until they are there.
#[derive(Default)]
pub(super) struct Unstored(BTreeMap<SourceId, One>);

struct One {
    at: Place,
    /// It was refused once, so there is a line.
    refused: bool,
    again: FocusHandle,
    hide: FocusHandle,
}

impl Tabs {
    /// Somebody has typed it here, and the server has taken it.
    pub(super) fn expect_stored(&mut self, source: SourceId, at: Place, cx: &Context<Self>) {
        let one = One {
            at,
            refused: false,
            again: cx.focus_handle(),
            hide: cx.focus_handle(),
        };
        self.unstored.0.insert(source, one);
    }

    pub(super) fn follow_unstored(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let mut lost = false;
        self.unstored.0.retain(|id, one| {
            let stays = match workspace.source(*id).map(|source| source.password) {
                Some(PasswordState::OnlyThisSession) => {
                    one.refused = true;
                    true
                }
                Some(PasswordState::Saving) => true,
                // The server's answer comes before the one of the keychain.
                Some(PasswordState::NotGiven) => !one.refused,
                Some(
                    PasswordState::InKeychain
                    | PasswordState::OnlyThisSessionByChoice
                    | PasswordState::NotNeeded,
                )
                | None => false,
            };
            lost |= !stays && one.has_focus(window);
            stays
        });
        if lost {
            self.take_focus(window, cx);
        }
    }

    fn hide_unstored(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(one) = self.unstored.0.remove(&source) else {
            return;
        };
        if one.has_focus(window) {
            self.take_focus(window, cx);
        }
        cx.notify();
    }

    /// The lines of this place.
    pub(super) fn draw_unstored(&self, place: Place, cx: &Context<Self>) -> Vec<Line> {
        let workspace = self.desk.read(cx).workspace();
        let here = self.unstored.0.iter();
        here.filter(|(_, one)| one.at == place && one.refused)
            .map(|(id, one)| {
                let id = *id;
                let saving = workspace
                    .source(id)
                    .is_some_and(|source| source.password == PasswordState::Saving);
                let label = match saving {
                    true => text::STORING,
                    false => form::STORE_AGAIN,
                };
                Line::new("unstored", Tone::Warning, text::not_stored())
                    .button(
                        parts::button("unstored-again", label)
                            .track_focus(&one.again)
                            .on_click(cx.listener(move |tabs, _, _, cx| {
                                // While it is being stored this changes nothing.
                                let again = Command::StorePassword { source: id };
                                let _ = tabs.desk.update(cx, |desk, cx| desk.send(again, cx));
                            })),
                    )
                    .hide(
                        "unstored-hide",
                        &one.hide,
                        cx.listener(move |tabs, _, window, cx| tabs.hide_unstored(id, window, cx)),
                    )
            })
            .collect()
    }
}

impl One {
    fn has_focus(&self, window: &Window) -> bool {
        self.again.is_focused(window) || self.hide.is_focused(window)
    }
}
