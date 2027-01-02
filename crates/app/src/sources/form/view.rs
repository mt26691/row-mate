//! How the form looks: the left column of "Source form" in the design. Its right column comes with S2.

use super::{Address, SourceForm, Test, strictness};
use crate::{
    parts::{self, Said, Tone, copy::Copy, line::Line, note, quiet, said},
    sources::{
        field::{Field, Problem},
        rows::{Choices, FIELD, beside, column, row, wrong},
    },
    strings::{form as text, sources},
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    StyledText, TestSupportExt, Window,
    assets::IconName,
    component::{
        ActiveTheme, Disableable,
        button::ButtonVariants,
        h_flex,
        input::{Input, InputContentType},
        live_region::LiveRegion,
        menu::{DropdownMenu, PopupMenuItem},
        scroll::ScrollableElement,
        v_flex,
    },
    div,
    prelude::FluentBuilder,
    px, relative,
};
use std::time::Duration;
use tandem_core::{Environment, PasswordState, TlsMode};
use tandem_runtime::DatabaseReport;
use tokens::{Color, Palette};

/// As wide as the column is in the design's window of 1440 px.
const COLUMN: f32 = 592.;

impl SourceForm {
    /// What a screen reader says by itself when it changes, wherever the focus is.
    fn news(&self, cx: &App) -> SharedString {
        let of = |problem: &Problem| {
            let (what, then) = &problem.words;
            let said = problem.said.as_deref().unwrap_or_default();
            format!("{what} {then} {said}")
        };
        let news = match (&self.test, &self.address) {
            (Test::Running { .. }, _) => text::testing(0),
            (Test::Passed(took, found), _) => {
                let (connected, rights) = passed(*took, found);
                format!("{connected} {}", rights.concat())
            }
            (Test::Failed(_, problem), _) => of(problem),
            (Test::None, Address::Filled { .. }) => text::filled(false).0,
            (Test::None, _) => match self.problems.values().next() {
                Some(problem) => of(problem),
                None => {
                    let fate = self.password_fate(cx).or_else(|| self.fate(cx));
                    let because = self.chosen_environment(cx).1.map(text::production_because);
                    let all = because.into_iter().chain(fate.map(|(_, words)| words));
                    let all: Vec<_> = all.map(|words| text::both(&words)).collect();
                    all.join(" ")
                }
            },
        };
        news.into()
    }

    /// What became of the source after it was added or changed.
    fn fate(&self, cx: &App) -> Option<(Tone, text::Words)> {
        let source = self.old(cx)?;
        let words = if self.is_not_on_disk(cx) {
            return Some((Tone::Warning, text::not_on_disk()));
        } else if self.is_changed(cx) {
            return None;
        } else if self.was_saved {
            // With more to say, the line above the form says it all.
            let more = self.aftermath(cx).is_some();
            (!more).then(|| (text::SAVED.to_owned(), String::new()))?
        } else {
            self.was_added.then(|| text::added(&source.name))?
        };
        Some((Tone::Plain, words))
    }

    /// What becomes of the password, if that is not what one would think.
    fn password_fate(&self, cx: &App) -> Option<(Tone, text::Words)> {
        // After a test the problem at the field says it.
        if self.password(cx).is_some() || self.problem(Field::Password).is_some() {
            return None;
        }
        let words = if let Some(other) = self.other_login(cx).filter(|_| self.elsewhere) {
            text::password_was_for(&other.was, other.only_role)
        } else if self.may_take_back(cx) {
            text::will_be_forgotten()
        } else if self.kept(cx) == Some(PasswordState::OnlyThisSession) {
            return Some((Tone::Warning, text::keychain_refused()));
        } else {
            return None;
        };
        Some((Tone::Plain, words))
    }

    /// The field of the password is empty also if there is one, and says so.
    fn show_placeholder(&self, window: &mut Window, cx: &mut Context<Self>) {
        let says = match self.kept(cx) {
            Some(state) if is_stored(state) => text::PASSWORD_STORED,
            Some(_) => text::PASSWORD_HELD,
            None => text::PASSWORD_IF_EMPTY,
        };
        let input = &self.inputs[&Field::Password];
        if input.read(cx).presentation().placeholder() != says {
            input.update(cx, |input, cx| input.set_placeholder(says, window, cx));
        }
    }

    fn input(&self, field: Field, cx: &Context<Self>) -> Input {
        let palette = theme::palette(cx);
        let problem = self.problem(field);
        let name = match self.kept(cx).filter(|_| field == Field::Password) {
            Some(state) => text::password_there(is_stored(state)),
            None => field.name().to_owned(),
        };
        let input = Input::new(&self.inputs[&field])
            .id(field.id())
            .aria_label(match problem {
                Some(problem) => text::wrong(&name, &problem.words),
                None => name,
            })
            .px(px(8.))
            .text_size(tokens::size::BODY)
            // Not for the words in the field of a password either.
            .when(field != Field::Label && field != Field::Password, |input| {
                input.font_family(cx.theme().mono_font_family.clone())
            })
            .when(problem.is_some(), |input| input.border_color(palette.error));
        let input = match field {
            Field::Address => input.content_type(InputContentType::Url).on_paste({
                let form = cx.weak_entity();
                move |pasted, window, cx| {
                    form.update(cx, |form, cx| form.paste_address(pasted, window, cx))
                        .unwrap_or(true)
                }
            }),
            Field::Password => input.content_type(InputContentType::NewPassword).on_paste({
                let form = cx.weak_entity();
                move |pasted, window, cx| {
                    form.update(cx, |form, cx| form.paste_password(pasted, window, cx))
                        .unwrap_or(true)
                }
            }),
            _ => input,
        };
        // The kit's own `h` is for text of several lines.
        Styled::h(input, px(FIELD))
    }

    fn address_row(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let id = Field::Address.note_id();
        let about = match (&self.address, self.problem(Field::Address)) {
            (_, Some(problem)) => Some(wrong(id, problem, palette, cx)),
            (Address::Filled { had_a_password }, _) => Some(note(
                id,
                Tone::Plain,
                &text::filled(*had_a_password),
                palette,
            )),
            (Address::Reading { .. }, _) => Some(quiet(id, text::READING, palette)),
            _ => None,
        };
        let ignored = self.found.read(cx).ignored().enumerate();
        let ignored: Vec<_> = ignored
            .map(|(at, words)| note(("form-ignored", at), Tone::Warning, &words, palette))
            .collect();
        row(
            text::ADDRESS,
            palette,
            column()
                .child(beside(self.input(Field::Address, cx)).child(self.found_button(cx)))
                .children(about)
                .children(ignored),
        )
    }

    fn found_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let form = cx.weak_entity();
        parts::button("form-found", text::found())
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, cx| {
                let Some(this) = form.upgrade() else {
                    return menu;
                };
                let found = this.read(cx).found.read(cx);
                let none = match (found.sources(), found.is_looking()) {
                    ([], true) => Some(text::LOOKING),
                    ([], false) => Some(text::NONE_FOUND),
                    _ => None,
                };
                let menu = menu.min_w(px(360.)).max_w(px(640.));
                if let Some(none) = none {
                    return menu.item(
                        PopupMenuItem::element(move |_, _| small_print(none, palette))
                            .accessibility_label(none)
                            .disabled(true),
                    );
                }
                let items = found.sources().iter().cloned().map(|source| {
                    let form = form.clone();
                    let (name, from) = (source.name.clone(), text::from(&source.place));
                    PopupMenuItem::element({
                        let (name, from) = (name.clone(), from.clone());
                        move |_, _| {
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(20.))
                                .text_size(tokens::size::BODY)
                                .line_height(relative(1.5))
                                .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                                .child(
                                    div()
                                        .flex_none()
                                        .text_color(palette.text_3)
                                        .child(from.clone()),
                                )
                        }
                    })
                    .icon(parts::small(IconName::Database).text_color(palette.text_3))
                    .accessibility_label(format!("{name}, {from}"))
                    .on_click(move |_, window, cx| {
                        // Otherwise the form was closed while its menu was open.
                        let _ = form.update(cx, |form, cx| form.take(&source, window, cx));
                    })
                });
                items
                    .fold(menu, |menu, item| menu.item(item))
                    .separator()
                    .item(
                        PopupMenuItem::element(move |_, _| {
                            small_print(text::FILLS_THE_FORM, palette)
                        })
                        .accessibility_label(text::FILLS_THE_FORM)
                        .disabled(true),
                    )
            })
    }

    fn environment_row(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let (chosen, because) = self.chosen_environment(cx);
        let missing = self
            .problem(Field::Environment)
            .filter(|_| chosen.is_none());
        let name = match missing {
            Some(problem) => text::wrong(text::ENVIRONMENT, &problem.words),
            None => text::ENVIRONMENT.to_owned(),
        };
        let form = cx.weak_entity();
        let choices = Choices {
            id: Field::Environment.id(),
            name,
            all: text::ENVIRONMENTS,
            on: chosen,
            open: true,
            wrong: missing.is_some(),
        }
        .draw(
            &self.buttons.environment,
            move |one, _, cx| {
                let _ = form.update(cx, |form, cx| form.choose_environment(one, cx));
            },
            palette,
            window,
            cx,
        );
        let id = Field::Environment.note_id();
        let about = match (missing, because) {
            (Some(problem), _) => Some(wrong(id, problem, palette, cx)),
            (None, Some(field)) => Some(note(
                id,
                Tone::Plain,
                &text::production_because(field),
                palette,
            )),
            _ => None,
        };
        row(
            text::ENVIRONMENT,
            palette,
            column().child(choices).children(about),
        )
    }

    fn server_row(&self, cx: &mut Context<Self>) -> Div {
        row(
            text::HOST_AND_PORT,
            theme::palette(cx),
            column()
                .child(
                    beside(self.input(Field::Host, cx)).child(
                        div()
                            .flex_none()
                            .w(px(72.))
                            .child(self.input(Field::Port, cx)),
                    ),
                )
                .children(self.at(Field::Host, cx))
                .children(self.at(Field::Port, cx)),
        )
    }

    fn plain_row(&self, field: Field, cx: &mut Context<Self>) -> Div {
        row(
            field.name(),
            theme::palette(cx),
            column()
                .child(self.input(field, cx))
                .children(self.at(field, cx)),
        )
    }

    fn password_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let typed = self.password(cx).is_some();
        let kept = self.kept(cx);
        let place = match kept {
            _ if typed => Some(text::PASSWORD_GOES_TO_KEYCHAIN),
            None | Some(PasswordState::NotGiven | PasswordState::NotNeeded) => None,
            Some(PasswordState::Saving) => Some(text::PASSWORD_SAVING),
            Some(PasswordState::InKeychain) => Some(text::PASSWORD_IN_KEYCHAIN),
            Some(PasswordState::OnlyThisSession | PasswordState::OnlyThisSessionByChoice) => {
                Some(text::PASSWORD_THIS_SESSION)
            }
        };
        let forget = self.may_forget(cx).then(|| {
            parts::button("form-forget", text::FORGET)
                .track_focus(&self.buttons.forget)
                .on_click(cx.listener(|form, _, _, cx| form.forget(true, cx)))
        });
        // What goes below the field if there is no room beside it.
        let beside = h_flex()
            .flex_wrap()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.))
                    .child(self.input(Field::Password, cx)),
            )
            .children(place.map(|place| {
                quiet("form-password-place", place, palette)
                    .flex_none()
                    .text_color(palette.text_3)
            }))
            .children(forget);
        let fields = row(
            text::PASSWORD,
            palette,
            column()
                .child(beside)
                .children(self.at(Field::Password, cx))
                .when(self.is_copy && !typed, |column| {
                    let words = text::COPY_HAS_NO_PASSWORD;
                    column.child(quiet("form-password-fate", words, palette))
                })
                .children(
                    self.password_fate(cx)
                        .map(|(tone, words)| note("form-password-fate", tone, &words, palette)),
                )
                .when(self.may_store_again(cx), |column| {
                    column.child(
                        h_flex().mt(px(3.)).child(
                            parts::button("form-store", text::STORE_AGAIN)
                                .track_focus(&self.buttons.store)
                                .on_click(
                                    cx.listener(|form, _, window, cx| form.store_again(window, cx)),
                                ),
                        ),
                    )
                })
                .when(self.may_take_back(cx), |column| {
                    column.child(
                        h_flex().mt(px(3.)).child(
                            // In the place of the one that was pressed, so that the focus stays.
                            parts::button("form-keep-password", text::DO_NOT_FORGET)
                                .track_focus(&self.buttons.forget)
                                .on_click(cx.listener(|form, _, _, cx| form.forget(false, cx))),
                        ),
                    )
                }),
        );
        fields
            .id("form-password-row")
            .role(Role::Group)
            .aria_label(text::PASSWORD)
            .test_support()
            .track_focus(&self.buttons.password_row)
            .into_any_element()
    }

    /// The line above the form.
    fn aftermath_line(&self, cx: &Context<Self>) -> Option<Line> {
        let after = self.aftermath(cx)?;
        let plain = |words| (words, String::new());
        let count = after.old.len();
        let mut says = [
            self.was_saved.then(|| plain(text::SAVED.to_owned())),
            after.left.as_deref().map(text::password_left),
            match after.forgotten {
                // That the old one is still somewhere says it too.
                true if after.left.is_none() => {
                    let name = self.old(cx)?.name.trim();
                    Some(plain(text::no_password_now(name)))
                }
                _ => None,
            },
            (count > 0).then(|| plain(text::old_connections(count))),
        ]
        .into_iter()
        .flatten();
        let (what, then) = says.next()?;
        let then = [then]
            .into_iter()
            .chain(says.map(|words| text::both(&words)));
        let then: Vec<_> = then.filter(|words| !words.is_empty()).collect();
        let mut line = Line::new("form-saved", Tone::Plain, (what, then.join(" ")));
        if let Some(account) = after.left {
            let focus = &self.buttons.account;
            line = line.button(Copy::new(
                "form-account",
                sources::COPY_ACCOUNT,
                account,
                focus,
            ));
        }
        if count > 0 {
            line = line.button(
                parts::button("form-connections", text::close_connections(count))
                    .track_focus(&self.buttons.connections)
                    .on_click(cx.listener(|form, _, window, cx| {
                        form.close_connections(window, cx);
                    })),
            );
        }
        Some(line.hide(
            "form-saved-hide",
            &self.buttons.hide,
            cx.listener(|form, _, window, cx| form.hide_aftermath(window, cx)),
        ))
    }

    fn tls_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let mode = self.tls_mode(cx);
        let problem = self.problem(Field::Tls);
        let form = cx.weak_entity();
        let name = format!("{}: {}", text::TLS, text::tls(mode));
        let choice = parts::button(Field::Tls.id(), text::tls(mode))
            .accessibility_label(match problem {
                Some(problem) => text::wrong(&name, &problem.words),
                None => name,
            })
            .dropdown_caret(true)
            .track_focus(&self.buttons.tls)
            .when(problem.is_some(), |button| {
                button.border_color(palette.error)
            })
            .dropdown_menu(move |menu, _, _| {
                text::TLS_MODES.into_iter().fold(
                    menu.min_w(px(420.)).max_w(px(520.)),
                    |menu, one| {
                        let form = form.clone();
                        menu.item(
                            PopupMenuItem::element(move |_, _| tls_choice(one, palette))
                                .accessibility_label(format!(
                                    "{}. {}",
                                    text::tls(one),
                                    text::tls_means(one)
                                ))
                                .checked(one == mode)
                                .on_click(move |_, _, cx| {
                                    let _ = form.update(cx, |form, cx| form.choose_tls(one, cx));
                                }),
                        )
                    },
                )
            });
        // With less, no authority is asked.
        let checks = strictness(mode) >= strictness(TlsMode::VerifyAuthority);
        let authority = self.authority.as_deref().filter(|_| checks);
        let trusts = authority.map(|file| quiet("form-authority", text::trusts(file), palette));
        let helps = authority.is_some() || problem.is_some_and(|problem| problem.certificate);
        let certificate = helps.then(|| {
            let label = match authority {
                Some(_) => text::CHOOSE_OTHER_CERTIFICATE,
                None => text::CHOOSE_CERTIFICATE,
            };
            h_flex()
                .mt(px(3.))
                .gap(px(8.))
                .child(parts::button("form-certificate", label).on_click(
                    cx.listener(|form, _, window, cx| form.choose_certificate(window, cx)),
                ))
                .when(authority.is_some(), |line| {
                    line.child(
                        parts::button("form-certificate-forget", text::FORGET_CERTIFICATE)
                            .on_click(
                                cx.listener(|form, _, window, cx| form.trust(None, window, cx)),
                            ),
                    )
                })
        });
        let fields = row(
            text::TLS,
            palette,
            column()
                .child(h_flex().child(choice))
                .child(quiet("form-tls-means", text::tls_means(mode), palette))
                .children(trusts)
                .children(self.at(Field::Tls, cx))
                .children(certificate),
        );
        fields
            .id("form-tls-row")
            .role(Role::Group)
            .aria_label(text::TLS)
            .test_support()
            .track_focus(&self.buttons.tls_row)
            .into_any_element()
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let (save, can_save) = match self.source {
            None => (text::SAVE, true),
            Some(_) => (text::SAVE_CHANGES, self.can_save(cx)),
        };
        let test = match &self.test {
            Test::Running { .. } => text::STOP_TEST,
            Test::Failed(..) => text::TEST_AGAIN,
            Test::None | Test::Passed(..) => text::TEST,
        };
        let close = match self.is_changed(cx) {
            true => text::DISCARD,
            false => text::CLOSE,
        };
        let open = self.source.filter(|_| self.was_added).map(|source| {
            parts::big_button("form-open", text::OPEN_TAB)
                .track_focus(&self.buttons.open)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(super::FormEvent::OpenTab(source));
                }))
        });
        h_flex()
            .mt(px(4.))
            .gap(px(8.))
            .flex_wrap()
            .child(
                parts::big_button("form-save", save)
                    .primary()
                    .disabled(!can_save)
                    .track_focus(&self.buttons.main)
                    .on_click(cx.listener(|form, _, window, cx| form.save(window, cx))),
            )
            .child(
                parts::big_button("form-test", test)
                    .track_focus(&self.buttons.test)
                    .on_click(cx.listener(|form, _, window, cx| form.test(window, cx))),
            )
            .children(open)
            .child(
                parts::big_button("form-close", close)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(super::FormEvent::Close))),
            )
    }

    /// Below the buttons: what came of the test and of saving.
    fn outcome(&self, cx: &App) -> Div {
        let palette = theme::palette(cx);
        let list = v_flex().gap(px(6.)).text_size(tokens::size::BODY);
        let list = match &self.test {
            Test::None if self.is_changed(cx) => {
                list.child(quiet("form-untested", text::MAY_SAVE_UNTESTED, palette))
            }
            Test::None if !self.was_added && !self.was_saved => {
                list.child(quiet("form-unchanged", text::NOTHING_CHANGED, palette))
            }
            Test::None => list,
            Test::Running { seconds, .. } => {
                list.child(quiet("form-testing", text::testing(*seconds), palette))
            }
            Test::Passed(took, found) => {
                let (connected, rights) = passed(*took, found);
                let role = rights[0].len()..rights[0].len() + rights[1].len();
                let mono = cx.theme().mono_font_family.clone();
                let rights = rights.concat();
                // The font changes only between pieces that the highlights cut, also those that change nothing.
                let right = StyledText::new(rights.clone())
                    .with_highlights([(role.clone(), HighlightStyle::default())])
                    .with_font_family_overrides([(role, mono)]);
                let connected =
                    said("form-connected", Role::Label, connected.clone()).child(connected);
                let rights = said("form-rights", Role::Label, rights).child(right);
                list.child(line(IconName::Check, palette.text, connected))
                    .child(line(IconName::Check, palette.text, rights))
            }
            Test::Failed(field, problem) => {
                let what = match field {
                    Some(Field::Password) if self.password(cx).is_none() => {
                        quiet("form-failed", text::LOGIN_REFUSED, palette)
                    }
                    Some(_) => quiet("form-failed", text::TEST_FAILED, palette),
                    None => wrong("form-failed", problem, palette, cx),
                };
                list.child(line(IconName::Close, palette.error, what))
            }
        };
        let fate = self.fate(cx);
        list.children(fate.map(|(tone, words)| note("form-added", tone, &words, palette)))
    }

    /// The problem below its field, if there is one.
    fn at(&self, field: Field, cx: &App) -> Option<Said> {
        let problem = self.problem(field)?;
        Some(wrong(field.note_id(), problem, theme::palette(cx), cx))
    }
}

impl Render for SourceForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.show_placeholder(window, cx);
        let palette = theme::palette(cx);
        let production = self.chosen_environment(cx).0 == Some(Environment::Production);
        let edge = match production {
            true => palette.production.into(),
            false => gpui_kit::transparent_black(),
        };
        let fields = v_flex()
            .w_full()
            .max_w(px(COLUMN))
            .px(px(24.))
            .py(px(20.))
            .gap(px(14.))
            .child(
                div()
                    .id("form-title")
                    .role(Role::Heading)
                    .aria_label(text::TITLE)
                    .test_support()
                    .text_size(tokens::size::TITLE)
                    .line_height(px(26.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text::TITLE),
            )
            .child(self.address_row(cx))
            .child(self.plain_row(Field::Label, cx))
            .child(self.group_row(cx))
            .child(self.environment_row(window, cx))
            .child(self.server_row(cx))
            .child(self.plain_row(Field::Database, cx))
            .child(self.plain_row(Field::Schema, cx))
            .child(self.plain_row(Field::Role, cx))
            .child(self.password_row(cx))
            .child(self.tls_row(cx))
            .child(self.buttons(cx))
            .child(self.outcome(cx))
            .child(
                LiveRegion::new("form-news", self.news(cx))
                    .absolute()
                    .size_0()
                    .overflow_hidden(),
            );
        let form = div()
            .id("form")
            .role(Role::Form)
            .aria_label(text::TITLE)
            .test_support()
            .track_focus(&self.buttons.form)
            .flex_1()
            .min_h_0()
            .border_l(px(3.))
            .border_color(edge)
            .capture_any_mouse_down(cx.listener(|form, _, _, _| form.pressed = true))
            .capture_any_mouse_up(cx.listener(|form, _, window, cx| form.released(window, cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|form, _, window, cx| form.released(window, cx)),
            )
            .child(div().size_full().child(fields).overflow_y_scrollbar());
        v_flex()
            .size_full()
            .children(self.aftermath_line(cx))
            .child(form)
    }
}

/// Whether the keychain has it, or will in a moment.
fn is_stored(password: PasswordState) -> bool {
    matches!(password, PasswordState::InKeychain | PasswordState::Saving)
}

/// A line of the outcome.
fn line(icon: IconName, color: Color, content: impl IntoElement) -> Div {
    h_flex()
        .items_start()
        .gap(px(8.))
        .child(
            h_flex()
                .flex_none()
                .h(relative(1.))
                .pt(px(2.))
                .child(parts::small(icon).text_color(color)),
        )
        .child(div().flex_1().min_w_0().child(content))
}

fn small_print(words: &'static str, palette: &Palette) -> Div {
    div()
        .text_size(tokens::size::META)
        .line_height(relative(1.5))
        .text_color(palette.text_2)
        .child(words)
}

/// A way to use TLS, and what it is good for.
fn tls_choice(mode: TlsMode, palette: &Palette) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .py(px(4.))
        .text_size(tokens::size::BODY)
        .line_height(relative(1.5))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(text::tls(mode)),
        )
        .child(
            div()
                .text_color(palette.text_2)
                .child(text::tls_means(mode)),
        )
}

/// That it works, and what the role may do, cut where the font changes.
fn passed(took: Duration, found: &DatabaseReport) -> (String, [String; 3]) {
    let tls = found.tls.as_ref();
    let tls = tls.map(|tls| (tls.version.as_str(), tls.verified));
    (
        text::connected(took, &found.server, tls),
        text::rights(&found.role, found.readable_tables, found.writable_tables),
    )
}
