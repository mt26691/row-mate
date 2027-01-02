//! A question that covers a tab until it is answered: "Questions" in `design/DESIGN.md`. The tab bar above it and
//! everything beside it stays as it is, so the person can go and look at something else first.
//!
//! The focus starts on the safe answer, or in the field if nothing can be lost. Esc gives the safe answer, wherever the
//! focus is in here, and Tab stays in here too: what is below can be seen and not used.

use crate::{
    strings::{ESC, form::Words, sources as text},
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    base::FocusTrapElement,
    component::{
        ActiveTheme, WindowExt, button::Button, h_flex, input::Escape, live_region::LiveRegion,
        v_flex,
    },
    div, px, relative,
};
use std::rc::Rc;
use tandem_core::Environment;

/// What the two kinds of focus in a question are for.
#[derive(Clone)]
pub(crate) struct Focus {
    /// Around all of it.
    pub around: FocusHandle,
    /// Where the next key goes at first, and when somebody presses beside everything.
    pub first: FocusHandle,
}

impl Focus {
    pub fn new(cx: &App) -> Self {
        Self {
            around: cx.focus_handle(),
            first: cx.focus_handle(),
        }
    }

    /// A press on words or on the veil would leave nobody with the focus, and the next keys would be lost.
    fn keep(self) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        move |_, window, cx| {
            if !self.around.contains_focused(window, cx) {
                self.first.focus(window, cx);
            }
            window.prevent_default();
        }
    }
}

type Leave = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub(crate) struct Question {
    id: &'static str,
    title: SharedString,
    environment: Option<Environment>,
    /// What a screen reader says by itself when it changes, behind the title.
    says: SharedString,
    focus: Focus,
    body: Vec<AnyElement>,
    answers: Vec<AnyElement>,
    leave: Leave,
    /// What of the left edge stays free.
    edge: Pixels,
}

impl Question {
    /// `leave` is what Esc does.
    pub fn new(
        id: &'static str,
        title: impl Into<SharedString>,
        says: impl Into<SharedString>,
        focus: Focus,
        leave: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            environment: None,
            says: says.into(),
            focus,
            body: Vec::new(),
            answers: Vec::new(),
            leave: Rc::new(leave),
            // That of production stays to be seen.
            edge: px(3.),
        }
    }

    /// For the one that comes before the window closes. All others cover a tab.
    pub fn over_the_window(mut self) -> Self {
        self.edge = px(0.);
        self
    }

    pub fn environment(mut self, environment: Option<Environment>) -> Self {
        self.environment = environment;
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.body.push(child.into_any_element());
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = impl IntoElement>) -> Self {
        let children = children.into_iter().map(IntoElement::into_any_element);
        self.body.extend(children);
        self
    }

    /// The buttons at its foot: first the actions, last the safe answer.
    pub fn answer(mut self, answer: impl IntoElement) -> Self {
        self.answers.push(answer.into_any_element());
        self
    }
}

/// What is so, in two columns. A screen reader reads each line as one.
pub(crate) fn facts(
    id: &'static str,
    facts: impl IntoIterator<Item = Words>,
    palette: &Palette,
) -> Div {
    let lines = facts.into_iter().enumerate().map(|(at, (what, how))| {
        let line = SharedString::from(format!("{what}: {how}"));
        super::said((id, at), Role::Label, line)
            .flex()
            .gap(px(16.))
            .child(
                div()
                    .flex_none()
                    .w(px(120.))
                    .text_color(palette.text_3)
                    .child(what),
            )
            .child(div().flex_1().min_w_0().child(how))
    });
    v_flex().gap(px(5.)).children(lines)
}

/// The button for the safe answer, which Esc gives too.
pub(crate) fn safe(
    id: &'static str,
    label: impl Into<SharedString>,
    leave: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    super::big_button(id, label)
        .child(div().text_size(tokens::size::META).opacity(0.75).child(ESC))
        .outline()
        .on_click(leave)
}

impl RenderOnce for Question {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme::palette(cx);
        let (by_action, by_key) = (self.leave.clone(), self.leave);
        let trapped = self.focus.around.clone();
        let says = SharedString::from(format!("{}. {}", self.title, self.says));
        let card = v_flex()
            .id(self.id)
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .test_support()
            .w_full()
            .max_w(px(580.))
            .max_h_full()
            .overflow_hidden()
            .bg(palette.raised)
            .border_1()
            .border_color(palette.line_strong)
            .rounded(px(6.))
            .shadow(theme::shadow())
            .text_color(palette.text)
            .text_size(tokens::size::BODY)
            .line_height(relative(tokens::line::UI))
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(8.))
                    .px(px(14.))
                    .py(px(10.))
                    .border_b_1()
                    .border_color(palette.line)
                    .child(
                        div()
                            .id("question-title")
                            .role(Role::Heading)
                            .aria_label(self.title.clone())
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .text_size(tokens::size::TITLE)
                            .line_height(relative(1.3))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title),
                    )
                    .children(self.environment.map(|environment| {
                        super::environment(
                            "question-environment".into(),
                            environment,
                            text::environment_label(environment),
                            palette,
                        )
                    })),
            )
            .child(
                // In a low window it scrolls, and the answers stay.
                v_flex()
                    .id("question-body")
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(14.))
                    .py(px(12.))
                    .gap(px(12.))
                    .children(self.body),
            )
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .gap(px(8.))
                    .px(px(14.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(palette.line)
                    .bg(palette.chrome)
                    .children(self.answers),
            )
            .child(
                div()
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .child(LiveRegion::new("question-news", says).assertive()),
            )
            // Here too, because the card itself would take it before the veil hears of the press.
            .on_mouse_down(MouseButton::Left, self.focus.clone().keep())
            .focus_trap(self.id, &trapped);
        div()
            .id("question-veil")
            .test_support()
            .occlude()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .left(self.edge)
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.))
            .bg(cx.theme().overlay)
            .on_mouse_down(MouseButton::Left, self.focus.keep())
            // Before a field, which ends a composition with it and lets it go on to us.
            .capture_action(move |_: &Escape, window, cx| {
                let input = window.focused_input(cx);
                let input = input.as_ref().and_then(|input| input.as_input());
                if !input.is_some_and(|input| input.read(cx).is_composing()) {
                    cx.stop_propagation();
                    by_action(window, cx);
                }
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let escape = &event.keystroke;
                let escape = escape.key == "escape" && !escape.modifiers.modified();
                // A field has had it by now.
                if escape && window.focused_input(cx).is_none() {
                    cx.stop_propagation();
                    by_key(window, cx);
                }
            })
            .child(card)
    }
}
