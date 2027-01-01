//! How the form looks: the left column of "Source form" in the design. Its right column comes with S2.

use super::{Address, SourceForm, Test, strictness};
use crate::{
    parts::{self, Said, Tone, note, quiet, said},
    sources::field::{Field, Problem},
    strings::{form as text, sources::environment},
    theme::{self, tokens},
};
use gpui_kit::{
    App, Axis, Context, Div, ElementId, FontWeight, HighlightStyle, Hsla, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, StyledText, TestSupportExt, Window,
    assets::IconName,
    base::{Radio, RadioGroup},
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
use tandem_core::{Environment, PasswordState, TlsMode};
use tandem_runtime::SourceReport;
use tokens::{Color, Palette};

/// As wide as the column is in the design's window of 1440 px.
const COLUMN: f32 = 592.;
const FIELD: f32 = 26.;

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
            (Test::Passed(report), _) => {
                let (connected, rights) = passed(report);
                format!("{connected} {}", rights.concat())
            }
            (Test::Failed(_, problem), _) => of(problem),
            (Test::None, Address::Filled { .. }) if self.saved.is_none() => text::filled(false).0,
            (Test::None, _) => match self.problems.values().next() {
                Some(problem) => of(problem),
                None => self.fate(cx).map(|(what, _)| what).unwrap_or_default(),
            },
        };
        news.into()
    }

    /// What became of the source after it was added.
    fn fate(&self, cx: &App) -> Option<text::Words> {
        let workspace = self.desk.read(cx).workspace();
        let source = workspace.source(self.saved?)?;
        Some(if !workspace.is_saved(source.id) {
            text::not_on_disk()
        } else if source.password == PasswordState::OnlyThisSession {
            text::keychain_refused()
        } else {
            text::added(&source.name)
        })
    }

    fn input(&self, field: Field, cx: &Context<Self>) -> Input {
        let palette = theme::palette(cx);
        let problem = self.problem(field);
        // A password that did not reach the keychain can still be typed again.
        let fixed = self.saved.is_some() && !(field == Field::Password && self.may_store(cx));
        let input = Input::new(&self.inputs[&field])
            .id(field.id())
            .aria_label(match problem {
                Some(problem) => text::wrong(field.name(), &problem.words),
                None => field.name().to_owned(),
            })
            .readonly(fixed)
            .px(px(8.))
            .text_size(tokens::size::BODY)
            .when(field != Field::Label, |input| {
                input.font_family(cx.theme().mono_font_family.clone())
            })
            .when(fixed, |input| {
                input.bg(palette.canvas).border_color(palette.line)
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

    /// Whether the password that is in the field can go to the keychain now.
    fn may_store(&self, cx: &App) -> bool {
        matches!(
            self.password_state(cx),
            Some(PasswordState::NotGiven | PasswordState::OnlyThisSession)
        )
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
        let open = self.saved.is_none();
        let (chosen, because) = self.chosen_environment(cx);
        let missing = self
            .problem(Field::Environment)
            .filter(|_| chosen.is_none());
        let count = text::ENVIRONMENTS.len();
        let choices = text::ENVIRONMENTS.into_iter().enumerate().map(|(at, one)| {
            let on = chosen == Some(one);
            Radio::new(("form-environment", at))
                .checked(on)
                .disabled(!open)
                .accessibility_label(environment(one))
                .set_position(at + 1, count)
                .h_full()
                .px(px(8.))
                .flex()
                .items_center()
                .border_2()
                .border_color(gpui_kit::transparent_black())
                // While none is chosen yet, the line around all of them does not say which one the keyboard is at.
                .when(!on, |choice| {
                    choice.focus_visible(|style| style.border_color(palette.human))
                })
                .map(|choice| match (on, open) {
                    (true, true) => choice.bg(palette.human).text_color(palette.on_human),
                    (true, false) => choice.bg(palette.human_tint),
                    (false, true) => choice
                        .bg(palette.raised)
                        .hover(|style| style.bg(palette.hover)),
                    (false, false) => choice.bg(palette.canvas).text_color(palette.text_3),
                })
                .when(on, |choice| choice.font_weight(FontWeight::SEMIBOLD))
                .child(environment(one))
                // The kit tells only of changes. Whoever presses the one that we proposed has chosen it too.
                .when(on && open, |choice| {
                    choice.on_click(
                        cx.listener(move |form, _, _, cx| form.choose_environment(one, cx)),
                    )
                })
                .on_change({
                    let form = cx.weak_entity();
                    move |_, _, _, cx| {
                        let _ = form.update(cx, |form, cx| form.choose_environment(one, cx));
                    }
                })
        });
        let focused = window.last_input_was_keyboard()
            && self.buttons.environment.contains_focused(window, cx);
        // The lines between the choices are the ground that shows through.
        let group = RadioGroup::new("form-environments")
            .axis(Axis::Horizontal)
            .aria_label(match missing {
                Some(problem) => text::wrong(text::ENVIRONMENT, &problem.words),
                None => text::ENVIRONMENT.to_owned(),
            })
            .flex()
            .h(px(FIELD))
            .gap(px(1.))
            .border_1()
            .border_color(match missing {
                _ if focused => palette.human,
                Some(_) => palette.error,
                None if open => palette.line_strong,
                None => palette.line,
            })
            .rounded(tokens::radius::CONTROL)
            .overflow_hidden()
            .bg(palette.line)
            .line_height(relative(1.5))
            .children(choices);
        let id = Field::Environment.note_id();
        let about = match (missing, because) {
            (Some(problem), _) => Some(wrong(id, problem, palette, cx)),
            (None, Some(field)) if open => Some(note(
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
            column()
                .child(
                    h_flex().child(
                        div()
                            .id(Field::Environment.id())
                            .test_support()
                            .track_focus(&self.buttons.environment)
                            .relative()
                            .child(group)
                            .when(focused, |place| place.child(ring(palette))),
                    ),
                )
                .children(about),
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

    fn password_row(&self, cx: &mut Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let state = self.password_state(cx);
        let typed = self.password(cx).is_some();
        let place = match state {
            None if typed => Some(text::PASSWORD_GOES_TO_KEYCHAIN),
            None | Some(PasswordState::NotGiven) => None,
            Some(PasswordState::Saving) => Some(text::PASSWORD_SAVING),
            Some(PasswordState::InKeychain) => Some(text::PASSWORD_IN_KEYCHAIN),
            Some(PasswordState::OnlyThisSession | PasswordState::OnlyThisSessionByChoice) => {
                Some(text::PASSWORD_THIS_SESSION)
            }
        };
        let refused = state == Some(PasswordState::OnlyThisSession);
        let store = match refused {
            true => text::STORE_AGAIN,
            false => text::STORE_PASSWORD,
        };
        row(
            text::PASSWORD,
            palette,
            column()
                .child(
                    beside(self.input(Field::Password, cx)).children(place.map(|place| {
                        quiet("form-password-place", place, palette)
                            .flex_none()
                            .text_color(palette.text_3)
                    })),
                )
                .children(self.at(Field::Password, cx))
                .when(refused, |column| {
                    column.child(note(
                        "form-keychain",
                        Tone::Warning,
                        &text::keychain_refused(),
                        palette,
                    ))
                })
                .when(self.may_store(cx) && typed, |column| {
                    column.child(h_flex().mt(px(3.)).child(
                        parts::button("form-store", store).on_click(
                            cx.listener(|form, _, window, cx| form.store_password(window, cx)),
                        ),
                    ))
                }),
        )
    }

    fn tls_row(&self, cx: &mut Context<Self>) -> Div {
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
            .disabled(self.saved.is_some())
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
        let certificate = (self.saved.is_none() && helps).then(|| {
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
        row(
            text::TLS,
            palette,
            column()
                .child(h_flex().child(choice))
                .child(quiet("form-tls-means", text::tls_means(mode), palette))
                .children(trusts)
                .children(self.at(Field::Tls, cx))
                .children(certificate),
        )
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let main = match self.saved {
            None => parts::big_button("form-save", text::SAVE)
                .on_click(cx.listener(|form, _, window, cx| form.save(window, cx))),
            Some(source) => parts::big_button("form-open", text::OPEN_TAB).on_click(
                cx.listener(move |_, _, _, cx| cx.emit(super::FormEvent::OpenTab(source))),
            ),
        };
        let test = match &self.test {
            Test::Running { .. } => text::STOP_TEST,
            Test::Failed(..) => text::TEST_AGAIN,
            Test::None | Test::Passed(_) => text::TEST,
        };
        let close = match self.saved {
            None => text::DISCARD,
            Some(_) => text::CLOSE,
        };
        h_flex()
            .mt(px(4.))
            .gap(px(8.))
            .child(main.primary().track_focus(&self.buttons.main))
            .child(
                parts::big_button("form-test", test)
                    .track_focus(&self.buttons.test)
                    .on_click(cx.listener(|form, _, window, cx| form.test(window, cx))),
            )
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
            Test::None if self.saved.is_none() => {
                list.child(quiet("form-untested", text::MAY_SAVE_UNTESTED, palette))
            }
            Test::None => list,
            Test::Running { seconds, .. } => {
                list.child(quiet("form-testing", text::testing(*seconds), palette))
            }
            Test::Passed(report) => {
                let (connected, rights) = passed(report);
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
                    Some(_) => quiet("form-failed", text::TEST_FAILED, palette),
                    None => wrong("form-failed", problem, palette, cx),
                };
                list.child(line(IconName::Close, palette.error, what))
            }
        };
        let workspace = self.desk.read(cx).workspace();
        let added = self.saved.and_then(|id| workspace.source(id));
        list.children(added.map(|source| match workspace.is_saved(source.id) {
            true => note(
                "form-added",
                Tone::Plain,
                &text::added(&source.name),
                palette,
            ),
            false => note("form-added", Tone::Warning, &text::not_on_disk(), palette),
        }))
    }

    /// The problem below its field, if there is one.
    fn at(&self, field: Field, cx: &App) -> Option<Said> {
        let problem = self.problem(field)?;
        Some(wrong(field.note_id(), problem, theme::palette(cx), cx))
    }
}

impl Render for SourceForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            // Then there is nothing left to fill, and a double click on "Save source" does not hit what comes next.
            .when(self.saved.is_none(), |fields| {
                fields.child(self.address_row(cx))
            })
            .child(self.plain_row(Field::Label, cx))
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
        div()
            .id("form")
            .role(Role::Form)
            .aria_label(text::TITLE)
            .test_support()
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
            .child(div().size_full().child(fields).overflow_y_scrollbar())
    }
}

/// Around a control, as the kit draws it around its own.
fn ring(palette: &Palette) -> Div {
    div()
        .absolute()
        .inset(px(-2.))
        .border_2()
        .rounded(tokens::radius::CONTROL + px(2.))
        .border_color(Hsla::from(palette.human).opacity(0.5))
}

/// The label on the left, and everything about the field on its right.
fn row(label: &'static str, palette: &Palette, field: Div) -> Div {
    h_flex()
        .items_start()
        .gap(px(10.))
        .text_size(tokens::size::BODY)
        .child(
            div()
                .flex_none()
                .w(px(96.))
                .line_height(px(FIELD))
                .text_color(palette.text_2)
                .child(label),
        )
        .child(field)
}

fn column() -> Div {
    v_flex().flex_1().min_w_0().gap(px(5.))
}

/// A field that leaves room for something on its right.
fn beside(input: Input) -> Div {
    h_flex()
        .gap(px(8.))
        .child(div().flex_1().min_w_0().child(input))
}

/// What is wrong, with the words of the server below ours.
fn wrong(id: impl Into<ElementId>, problem: &Problem, palette: &Palette, cx: &App) -> Said {
    let mono = cx.theme().mono_font_family.clone();
    note(id, Tone::Error, &problem.words, palette).children(problem.said.clone().map(
        |said_there| {
            // On its own, so that it can be told from our words, also by ear.
            said("form-server", Role::Label, said_there.clone())
                .mt(px(6.))
                .font_family(mono)
                .text_size(tokens::size::META)
                .text_color(palette.text_3)
                .child(said_there)
        },
    ))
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
fn passed(report: &SourceReport) -> (String, [String; 3]) {
    let tls = report.tls.as_ref();
    let tls = tls.map(|tls| (tls.version.as_str(), tls.verified));
    (
        text::connected(report.took, &report.server, tls),
        text::rights(&report.role, report.readable_tables, report.writable_tables),
    )
}
