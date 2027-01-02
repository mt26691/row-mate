//! Below everything else on the page: which sources agents see, and what our questions leave in the log of a server.

use super::{
    connect::{At, Connect, ConnectEvent, Problem, code, heading, refusal},
    marked,
};
use crate::{
    errors::foreign,
    groups,
    parts::{self, Tone, copy::Copy, note, quiet, rest::Back, said},
    strings::{agents as text, sources::environment_label},
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, App, Context, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    assets::IconName,
    component::{Disableable, h_flex, v_flex},
    div,
    prelude::FluentBuilder,
    px, relative,
};
use std::{collections::BTreeMap, sync::Arc};
use tandem_core::{
    AgentMode, Command, Environment, Rejection, Removal, Source, SourceConfig, SourceId, Workspace,
};

/// What agents get of a source now.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gets {
    /// They do not know of it.
    Nothing,
    /// Nobody can tell yet which columns are masked.
    NotReadYet,
    NotRead,
    Schema,
    All,
}

impl Gets {
    fn of(source: SourceId, workspace: &Workspace) -> Self {
        if workspace.agent_mode(source) == AgentMode::Off {
            return Self::Nothing;
        }
        let masked = workspace.masked_columns(source);
        if masked.is_none_or(|masked| masked.known().is_none()) {
            return match masked.and_then(|masked| masked.error()) {
                Some(_) => Self::NotRead,
                None => Self::NotReadYet,
            };
        }
        match workspace.policy(source).shares_work {
            true => Self::All,
            false => Self::Schema,
        }
    }

    const fn words(self) -> &'static str {
        match self {
            Self::Nothing => text::OFF,
            Self::NotReadYet => text::NOT_READ_YET,
            Self::NotRead => text::NOT_READ,
            Self::Schema => text::SEE_SCHEMA,
            Self::All => text::SEE_YOUR_WORK,
        }
    }
}

/// What has the focus in the row of a source.
#[derive(Clone)]
pub(super) struct RowButtons {
    /// Around both. Has it for a button that has gone, or that does the opposite now.
    row: FocusHandle,
    again: FocusHandle,
    turn: FocusHandle,
}

impl Connect {
    fn buttons_of(&self, source: SourceId, cx: &App) -> RowButtons {
        let mut rows = self.rows.borrow_mut();
        let buttons = rows.entry(source).or_insert_with(|| RowButtons {
            row: cx.focus_handle(),
            again: cx.focus_handle(),
            turn: cx.focus_handle(),
        });
        buttons.clone()
    }

    fn is_being_read(&self, source: SourceId, cx: &App) -> bool {
        let workspace = self.desk.read(cx).workspace();
        let masked = workspace.masked_columns(source);
        masked.is_some_and(|masked| masked.is_being_read())
    }

    /// The button that reads the columns again waits until they are there.
    pub(super) fn follow_tries(&mut self, cx: &App) {
        let mut tries = std::mem::take(&mut self.tries);
        tries.retain(|source| self.is_being_read(*source, cx));
        self.tries = tries;
    }

    fn try_again(&mut self, source: SourceId, cx: &mut Context<Self>) {
        let again = Command::FindMasked { source };
        // Refused only if the source goes.
        if self
            .desk
            .update(cx, |desk, cx| desk.send(again, cx))
            .is_ok()
        {
            self.tries.insert(source);
        }
        cx.notify();
    }

    fn sources(&self, cx: &Context<Self>) -> Vec<Arc<Source>> {
        let workspace = self.desk.read(cx).workspace();
        let mut sources = groups::in_order(workspace);
        sources.retain(|source| workspace.removal(source.id) != Some(Removal::UnderWay));
        sources
    }

    /// The mode of the source is that of all agents.
    fn set_mode(
        &mut self,
        source: SourceId,
        mode: AgentMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let command = Command::SetAgentMode {
            source,
            mode,
            for_production: false,
        };
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        self.switched_off = None;
        self.problem = None;
        match sent {
            Ok(_) => {
                self.switched_off = (mode == AgentMode::Off).then_some(source);
                let RowButtons { row, turn, .. } = self.buttons_of(source, cx);
                // The button does the opposite now. Pressed twice, it would let agents in again.
                if turn.is_focused(window) {
                    row.focus(window, cx);
                }
            }
            Err(Rejection::AsksFirst) => {
                let RowButtons { row, turn, .. } = self.buttons_of(source, cx);
                let back = Back::or(turn, move |window, cx| row.focus(window, cx));
                cx.emit(ConnectEvent::LetIn(source, back));
            }
            Err(why) => {
                self.problem = Some(Problem {
                    at: At::Source(source),
                    words: refusal(&why),
                });
            }
        }
        cx.notify();
    }

    pub(super) fn draw_seen(&self, cx: &Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let sources = self.sources(cx);
        let workspace = self.desk.read(cx).workspace();
        let off_again = self.switched_off.filter(|source| {
            // Or somebody has let them in again somewhere else.
            workspace.agent_mode(*source) == AgentMode::Off
        });
        let off_again = off_again.and_then(|source| workspace.source(source));
        let off_again = off_again.map(|source| {
            let words = text::off_again(&foreign::name(&source.name), false);
            note("agents-off-again", Tone::Plain, &words, palette)
        });
        let list = match sources.is_empty() {
            true => quiet("agents-no-sources", text::NO_SOURCES, palette).into_any_element(),
            false => {
                let rows = sources.iter().enumerate();
                v_flex()
                    .rounded(tokens::radius::CARD)
                    .border_1()
                    .border_color(palette.line)
                    .children(rows.map(|(at, source)| {
                        self.draw_source(source, cx)
                            .when(at > 0, |row| row.border_t_1().border_color(palette.line))
                    }))
                    .into_any_element()
            }
        };
        v_flex()
            .gap(px(8.))
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(heading("agents-seen", text::SEEN))
                    .child(
                        marked("agents-seen-means", text::SEEN_MEANS, cx)
                            .text_color(palette.text_2),
                    ),
            )
            .children(off_again)
            .child(list)
    }

    fn draw_source(&self, source: &Source, cx: &Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let (id, number) = (source.id, source.id.number());
        let gets = Gets::of(id, self.desk.read(cx).workspace());
        let name = foreign::name(&source.name);
        let is_production = source.environment == Environment::Production;
        let focus = self.buttons_of(id, cx);
        let turn = |label, says: String, to: AgentMode| {
            parts::button(("agents-turn", number), label)
                .track_focus(&focus.turn)
                .accessibility_label(says)
                .on_click(cx.listener(move |page, _, window, cx| {
                    page.set_mode(id, to, window, cx);
                }))
        };
        let turn = match gets {
            Gets::Nothing => {
                let label = match is_production {
                    true => text::LET_IN_ASKS,
                    false => text::LET_IN,
                };
                turn(label, text::let_in(&name), AgentMode::Draft)
            }
            _ => turn(text::SWITCH_OFF, text::switch_off(&name), AgentMode::Off),
        };
        let tries = gets == Gets::NotReadYet && self.tries.contains(&id);
        let again = (gets == Gets::NotRead || tries).then(|| {
            parts::button(("agents-read-again", number), text::TRY_AGAIN)
                .track_focus(&focus.again)
                .accessibility_label(text::read_again(&name))
                .disabled(tries)
                .on_click(cx.listener(move |page, _, _, cx| page.try_again(id, cx)))
        });
        let says = format!("{name}: {}", gets.words());
        let environment = source.environment;
        let name = SharedString::from(name);
        let row = h_flex()
            .gap(px(12.))
            .child(parts::small(IconName::Database).text_color(palette.text_3))
            .child(
                // What agents get takes a second line before the name of a source loses a letter.
                h_flex()
                    .flex_none()
                    .max_w(relative(0.5))
                    .gap(px(8.))
                    .child(
                        said(("agents-source", number), Role::Label, name.clone())
                            .min_w_0()
                            .truncate()
                            .child(name),
                    )
                    .child(parts::environment(
                        ("agents-environment", number).into(),
                        environment,
                        environment_label(environment),
                        palette,
                    )),
            )
            .child(
                quiet(("agents-gets", number), gets.words(), palette)
                    .flex_1()
                    .min_w_0()
                    .text_right(),
            )
            .children(again)
            .child(turn);
        div().child(
            v_flex()
                .id(("agents-row", number))
                .role(Role::Group)
                .aria_label(says)
                .test_support()
                .track_focus(&focus.row)
                .focus_visible(|row| row.bg(palette.hover))
                .px(px(12.))
                .py(px(9.))
                .gap(px(6.))
                .child(row)
                .children(self.problem_at(At::Source(id), palette)),
        )
    }

    /// Nobody here knows what a role may do before its source is connected, so this says it for all that agents see. Of the
    /// others nothing is asked for them.
    pub(super) fn draw_log(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let palette = theme::palette(cx);
        let sources = self.sources(cx);
        if sources.is_empty() {
            return None;
        }
        let workspace = self.desk.read(cx).workspace();
        let seen = sources.iter();
        let seen = seen.filter(|source| workspace.agent_mode(source.id) > AgentMode::Off);
        let mut roles: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for source in seen {
            let config = match &source.config {
                SourceConfig::Postgres(config) => config,
                // It has no role and no such setting.
                SourceConfig::BigQuery(_) => continue,
            };
            let sources = roles.entry(config.role.clone()).or_default();
            sources.push(foreign::name(&source.name));
        }
        let log = v_flex()
            .gap(px(2.))
            .child(heading("agents-log", text::LOG))
            .child(marked("agents-log-means", text::LOG_MEANS, cx).text_color(palette.text_2));
        if roles.is_empty() {
            return Some(log.into_any_element());
        }
        let grants = roles.iter().map(|(role, sources)| {
            let sources = sources.join(", ");
            format!(
                "-- {sources}\nGRANT SET ON PARAMETER log_min_messages TO {};",
                identifier(role)
            )
        });
        let grants = grants.collect::<Vec<_>>().join("\n");
        let copy = Copy::new(
            "agents-copy-grants",
            text::COPY,
            grants.clone(),
            &self.copy_grants,
        );
        let log = v_flex().gap(px(8.)).child(log).child(
            v_flex()
                .gap(px(6.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(quiet("agents-ask-admin", text::ASK_ADMIN, palette))
                        .child(div().flex_1())
                        .child(copy),
                )
                .child(code("agents-grants", foreign::shown(&grants), None, cx)),
        );
        Some(log.into_any_element())
    }
}

/// Always between quotation marks, because a role can be called like a word of the language.
fn identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
