//! A line across a tab: one thing to know, with its buttons at the right. It covers nothing.

use super::{Tone, icon_button};
use crate::{
    strings::{HIDE, form::Words},
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, FontWeight, HighlightStyle,
    InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, StyledText, TestSupportExt, Window,
    assets::IconName,
    component::{h_flex, live_region::LiveRegion},
    div, px, relative,
};

#[derive(IntoElement)]
pub(crate) struct Line {
    id: ElementId,
    tone: Tone,
    words: Words,
    buttons: Vec<AnyElement>,
}

impl Line {
    pub fn new(id: impl Into<ElementId>, tone: Tone, words: Words) -> Self {
        Self {
            id: id.into(),
            tone,
            words,
            buttons: Vec::new(),
        }
    }

    pub fn button(mut self, button: impl IntoElement) -> Self {
        self.buttons.push(button.into_any_element());
        self
    }

    pub fn hide(
        self,
        id: impl Into<ElementId>,
        focus: &FocusHandle,
        hide: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        let cross = icon_button(id, IconName::Close, HIDE);
        self.button(cross.track_focus(focus).on_click(hide))
    }
}

impl RenderOnce for Line {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = theme::palette(cx);
        let (ground, ink) = match self.tone {
            Tone::Plain => (palette.chrome, palette.text),
            Tone::Warning => (palette.warning_tint, palette.warning),
            Tone::Error => (palette.error_tint, palette.error),
        };
        let (what, then) = self.words;
        let all = SharedString::from(format!("{what} {then}"));
        let strong = HighlightStyle {
            color: Some(ink.into()),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        h_flex()
            .id(self.id)
            .role(Role::Group)
            .aria_label(what.clone())
            .test_support()
            .flex_none()
            .min_h(px(36.))
            .pl(px(12.))
            .pr(px(10.))
            .py(px(5.))
            .gap(px(8.))
            .border_b_1()
            .border_color(palette.line)
            .bg(ground)
            .text_size(tokens::size::BODY)
            .line_height(relative(tokens::line::UI))
            .child(
                div()
                    .id("line-says")
                    .aria_label(all.clone())
                    .test_support()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(StyledText::new(all.clone()).with_highlights([(0..what.len(), strong)]))
                    .child(
                        div()
                            .absolute()
                            .size_0()
                            .overflow_hidden()
                            .child(LiveRegion::new("line-news", all).assertive()),
                    ),
            )
            .children(self.buttons)
    }
}
