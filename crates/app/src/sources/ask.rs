//! The question for the password of a source, which covers the tab that needs it. There is one for each source, however
//! many tabs wait, and one answer is for all of them.
//!
//! What is asked and why is in the workspace. Here is only what the human types, which is nowhere else until it is sent.

use super::{
    field::Problem,
    rows::{Choices, FIELD, column, paste_password, row, wrong},
};
use crate::{
    desk::Desk,
    errors::foreign,
    parts::{
        self, Tone, note,
        question::{Focus, Question, safe},
        quiet, said,
    },
    strings::{self, form, password as text, sources},
    theme::{self, tokens},
};
use gpui_kit::{
    App, AppContext, Context, Div, Entity, FocusHandle, Focusable, FontWeight, HighlightStyle,
    IntoElement, ParentElement, Render, Role, SharedString, Styled, StyledText, Subscription,
    Window,
    component::{
        ActiveTheme, Disableable,
        button::ButtonVariants,
        h_flex,
        input::{Input, InputContentType, InputEvent, InputState},
    },
    div,
    prelude::FluentBuilder,
    px,
};
use tandem_core::{
    Command, ConnectError, Event, KeepPassword, PasswordAnswer, PasswordNeed, PasswordQuestion,
    PasswordState, RunState, Secret, Source, SourceConfig, SourceId,
};

/// What PostgreSQL says when it is the password alone that is wrong. Our words say the same.
const INVALID_PASSWORD: &str = "28P01";

pub(crate) struct Ask {
    desk: Entity<Desk>,
    source: SourceId,
    field: Entity<InputState>,
    /// What the human chose. Until then the keychain keeps it, unless that has just refused.
    keep: Option<KeepPassword>,
    gave: Option<Gave>,
    /// The human wanted to connect without typing anything.
    nothing_typed: bool,
    around: FocusHandle,
    keeps: FocusHandle,
    _events: [Subscription; 2],
}

/// The last answer that was sent from here.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gave {
    Password(KeepPassword),
    /// The keychain is asked once more.
    Keychain,
}

impl Ask {
    pub fn new(
        desk: Entity<Desk>,
        source: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).masked(true));
        let events = [
            cx.subscribe_in(&field, window, |ask, _, event, window, cx| match event {
                InputEvent::Change => {
                    ask.nothing_typed = false;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => ask.connect(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            }),
            cx.subscribe_in(&desk, window, |ask, _, event, window, cx| match event {
                Event::SourceChanged(source) if *source == ask.source => ask.follow(window, cx),
                _ => {}
            }),
        ];
        Self {
            desk,
            source,
            field,
            keep: None,
            gave: None,
            nothing_typed: false,
            around: cx.focus_handle(),
            keeps: cx.focus_handle(),
            _events: events,
        }
    }

    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.around.contains_focused(window, cx)
    }

    pub fn focus(&self, cx: &App) -> Focus {
        Focus {
            around: self.around.clone(),
            first: self.field.focus_handle(cx),
        }
    }

    /// Whether the password that was typed here should be in the keychain by now.
    pub fn wants_it_stored(&self) -> bool {
        self.gave == Some(Gave::Password(KeepPassword::InKeychain))
    }

    fn question<'a>(&self, cx: &'a App) -> Option<&'a PasswordQuestion> {
        self.desk
            .read(cx)
            .workspace()
            .password_question(self.source)
    }

    fn is_answered(&self, cx: &App) -> bool {
        self.question(cx).is_some_and(|question| question.answered)
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let question = self.question(cx);
        let refused = question
            .is_some_and(|one| !one.answered && matches!(one.why, PasswordNeed::Refused(_)));
        if refused && !self.is_empty(cx) {
            // The next key replaces it, as most people begin again after a typing error.
            self.field
                .update(cx, |field, cx| field.select_all(window, cx));
        }
        cx.notify();
    }

    fn is_empty(&self, cx: &App) -> bool {
        self.field.read(cx).value().is_empty()
    }

    fn keep(&self, cx: &App) -> KeepPassword {
        let refuses = self
            .question(cx)
            .is_some_and(|question| question.why == PasswordNeed::NotHandedOver);
        self.keep.unwrap_or(match refuses {
            true => KeepPassword::ThisSession,
            false => KeepPassword::InKeychain,
        })
    }

    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.focus_handle(cx).focus(window, cx);
        if self.is_empty(cx) {
            self.nothing_typed = true;
            cx.notify();
            return;
        }
        let keep = self.keep(cx);
        let password = Secret::new(self.field.read(cx).value().as_str());
        self.give(
            Gave::Password(keep),
            PasswordAnswer::Use { password, keep },
            cx,
        );
    }

    fn ask_keychain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button goes.
        self.field.focus_handle(cx).focus(window, cx);
        self.give(Gave::Keychain, PasswordAnswer::AskKeychainAgain, cx);
    }

    fn give(&mut self, gave: Gave, answer: PasswordAnswer, cx: &mut Context<Self>) {
        let command = Command::AnswerPassword {
            source: self.source,
            answer,
        };
        // Refused if somebody was faster, and then the question is about to change or to go.
        if self
            .desk
            .update(cx, |desk, cx| desk.send(command, cx))
            .is_ok()
        {
            self.gave = Some(gave);
        }
        cx.notify();
    }

    /// Ends everything that waits for this password.
    fn do_not_connect(&mut self, cx: &mut Context<Self>) {
        let (id, answered) = (self.source, self.is_answered(cx));
        // What was typed is not wanted any more, in the keychain neither.
        self.gave = None;
        let commands = match answered {
            false => vec![Command::AnswerPassword {
                source: id,
                answer: PasswordAnswer::DoNotConnect,
            }],
            // The server is being asked already, so the question cannot be answered once more. The runs can be ended.
            true => self.waiting(cx),
        };
        self.desk.update(cx, |desk, cx| {
            for command in commands {
                // Refused if it is over already.
                let _ = desk.send(command, cx);
            }
        });
    }

    fn waiting(&self, cx: &App) -> Vec<Command> {
        let workspace = self.desk.read(cx).workspace();
        let runs = workspace.tabs().iter().filter_map(|tab| tab.run);
        let runs = runs.filter_map(|run| workspace.run(run));
        runs.filter(|run| run.source == self.source && run.state == RunState::Queued)
            .map(|run| Command::CancelRun { run: run.id })
            .collect()
    }

    /// Why it is asked, and what was wrong with the answer before, which stands at the field.
    fn why(&self, question: &PasswordQuestion, source: &Source, cx: &App) -> Why {
        let role = match &source.config {
            SourceConfig::Postgres(config) => foreign::name(&config.role),
            // It has no password, so nobody asks for one.
            SourceConfig::BigQuery(_) => String::new(),
        };
        if question.answered {
            return match self.gave {
                Some(Gave::Keychain) => Why::AskingKeychain,
                _ => Why::Asked { role, more: None },
            };
        }
        match &question.why {
            PasswordNeed::Missing(error) => Why::Asked {
                role,
                more: beyond_our_words(error).map(foreign::whole),
            },
            PasswordNeed::NotHandedOver => Why::NotHandedOver,
            PasswordNeed::Refused(error) => {
                let which = match (self.gave, source.password) {
                    (Some(Gave::Password(_)), _) if !self.is_empty(cx) => text::Refused::Typed,
                    (_, PasswordState::NotGiven) => text::Refused::InFile,
                    _ => text::Refused::Kept,
                };
                let code = error.code.as_deref();
                let said = form::said(code, error.message.trim());
                let said = (code != Some(INVALID_PASSWORD) && !said.is_empty())
                    .then(|| foreign::shown(&said).into());
                Why::Refused(Problem {
                    words: text::refused(which, &role),
                    said,
                    certificate: false,
                })
            }
        }
    }

    fn password_row(
        &self,
        problem: Option<&Problem>,
        refused: bool,
        answered: bool,
        cx: &Context<Self>,
    ) -> Div {
        let palette = theme::palette(cx);
        let this = cx.weak_entity();
        let input = Input::new(&self.field)
            .id("password")
            .aria_label(match problem {
                Some(problem) => form::wrong(form::PASSWORD, &problem.words),
                None => form::PASSWORD.to_owned(),
            })
            .readonly(answered)
            .content_type(InputContentType::Password)
            .on_paste(move |pasted, window, cx| {
                this.update(cx, |ask, cx| paste_password(&ask.field, pasted, window, cx))
                    .unwrap_or(true)
            })
            .px(px(8.))
            .text_size(tokens::size::BODY)
            .font_family(cx.theme().mono_font_family.clone())
            .when(answered, |input| {
                input.bg(palette.canvas).border_color(palette.line)
            })
            .when(problem.is_some(), |input| input.border_color(palette.error));
        row(
            form::PASSWORD,
            palette,
            column()
                // The kit's own `h` is for text of several lines.
                .child(Styled::h(input, px(FIELD)))
                .children(problem.map(|problem| wrong("password-note", problem, palette, cx)))
                // The role may be wrong too, and that is no answer to this question.
                .when(refused, |column| {
                    let edit = super::Edit(self.source);
                    column.child(h_flex().mt(px(3.)).child(
                        parts::button("password-settings", sources::OPEN_SETTINGS).on_click(
                            move |_, window, cx| window.dispatch_action(Box::new(edit.clone()), cx),
                        ),
                    ))
                }),
        )
    }

    fn keep_row(&self, answered: bool, window: &Window, cx: &Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let this = cx.weak_entity();
        let choices = Choices {
            id: "password-keep",
            name: text::KEEP.to_owned(),
            all: &[
                (KeepPassword::InKeychain, text::IN_KEYCHAIN),
                (KeepPassword::ThisSession, text::THIS_SESSION),
            ],
            on: Some(self.keep(cx)),
            open: !answered,
            wrong: false,
        };
        let choose = move |keep, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |ask, cx| {
                ask.keep = Some(keep);
                cx.notify();
            });
        };
        row(
            text::KEEP,
            palette,
            column().child(choices.draw(&self.keeps, choose, palette, window, cx)),
        )
    }
}

enum Why {
    Asked { role: String, more: Option<String> },
    AskingKeychain,
    NotHandedOver,
    Refused(Problem),
}

impl Why {
    /// For a screen reader, without what stands in the field.
    fn says(&self) -> String {
        match self {
            Self::Asked { role, more } => {
                let (before, behind) = text::ASKED;
                let more = more.as_deref().unwrap_or_default();
                format!("{before}{role}{behind} {more}")
            }
            Self::AskingKeychain => text::asking_keychain(),
            Self::NotHandedOver => {
                let (what, then) = text::not_handed_over();
                format!("{what} {then}")
            }
            Self::Refused(Problem { words, said, .. }) => {
                let said = said.as_deref().unwrap_or_default();
                format!("{} {} {said}", words.0, words.1)
            }
        }
    }
}

/// The connector says first that a password is missing, as we do, and then why a file that may have it was not used.
fn beyond_our_words(error: &ConnectError) -> Option<&str> {
    let (_, more) = error.message.trim().split_once(". ")?;
    Some(more).filter(|more| !more.is_empty())
}

impl Render for Ask {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        // Both go in the same moment as this does.
        let (Some(question), Some(source)) = (
            workspace.password_question(self.source),
            workspace.source(self.source),
        ) else {
            return div().into_any_element();
        };
        let answered = question.answered;
        let why = self.why(question, source, cx);
        let connect = match question.run {
            _ if answered => text::CONNECTING,
            Some(_) => text::CONNECT_AND_RUN,
            None => text::CONNECT_AND_READ,
        };
        // A run can be ended at any time, and the schema is read until the server has answered.
        let can_leave = !answered || !self.waiting(cx).is_empty();
        let (title, environment) = (
            text::title(&foreign::name(&source.name)),
            source.environment,
        );
        let nothing_typed = self.nothing_typed.then(|| {
            let words = (text::NOTHING_TYPED.to_owned(), String::new());
            Problem::from(words)
        });
        let problem = match &why {
            Why::Refused(problem) => Some(problem),
            _ => nothing_typed.as_ref(),
        };
        let this = cx.weak_entity();
        let leave = move |_: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |ask, cx| ask.do_not_connect(cx));
        };
        let focus = self.focus(cx);
        let said = why.says();
        let question = Question::new("password-question", title, said, focus, leave.clone())
            .environment(Some(environment))
            .children(match &why {
                Why::Asked { role, .. } => Some(asked(role)),
                Why::AskingKeychain => {
                    Some(quiet("password-why", text::asking_keychain(), palette))
                }
                Why::NotHandedOver => Some(note(
                    "password-why",
                    Tone::Plain,
                    &text::not_handed_over(),
                    palette,
                )),
                Why::Refused(_) => None,
            })
            .children(match &why {
                Why::Asked { more, .. } => more
                    .clone()
                    .map(|more| quiet("password-more", more, palette)),
                _ => None,
            })
            .children(matches!(why, Why::NotHandedOver).then(|| {
                h_flex().child(
                    parts::button("password-keychain", text::ASK_KEYCHAIN)
                        .on_click(cx.listener(|ask, _, window, cx| ask.ask_keychain(window, cx))),
                )
            }))
            .child(self.password_row(problem, matches!(why, Why::Refused(_)), answered, cx))
            .child(self.keep_row(answered, window, cx));
        question
            .answer(
                parts::big_button("password-connect", connect)
                    .primary()
                    .when(!answered, |button| {
                        button.child(
                            div()
                                .text_size(tokens::size::META)
                                .opacity(0.75)
                                .child(strings::ENTER),
                        )
                    })
                    .disabled(answered)
                    .on_click(cx.listener(|ask, _, window, cx| ask.connect(window, cx))),
            )
            .answer(
                safe(
                    "password-leave",
                    text::DO_NOT_CONNECT,
                    move |_, window, cx| {
                        leave(window, cx);
                    },
                )
                .disabled(!can_leave),
            )
            .into_any_element()
    }
}

/// Our own words, with the role that stands out.
fn asked(role: &str) -> parts::Said {
    let (before, behind) = text::ASKED;
    let all = SharedString::from(format!("{before}{role}{behind}"));
    let strong = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        ..HighlightStyle::default()
    };
    let role = before.len()..before.len() + role.len();
    said("password-why", Role::Label, all.clone())
        .child(StyledText::new(all).with_highlights([(role, strong)]))
}
