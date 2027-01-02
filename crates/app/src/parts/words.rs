//! Words that are more than a label: with parts that stand out, and above everything else.

use crate::theme::{self, tokens};
use gpui_kit::{
    AnyView, App, AppContext, EmptyView, FontWeight, HighlightStyle, InteractiveElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledText, TestSupportExt,
    Window, component::tooltip::Tooltip, div, px, relative,
};
use std::ops::Range;

/// With these parts bold. Two words can have found the same place.
pub(crate) fn bold(words: &SharedString, parts: &[Range<usize>]) -> StyledText {
    let mut parts = parts.to_vec();
    parts.sort_by_key(|part| part.start);
    let mut apart: Vec<Range<usize>> = Vec::new();
    for part in parts {
        match apart.last_mut() {
            Some(last) if part.start <= last.end => last.end = last.end.max(part.end),
            _ => apart.push(part),
        }
    }
    let strong = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..HighlightStyle::default()
    };
    StyledText::new(words.clone()).with_highlights(apart.into_iter().map(|part| (part, strong)))
}

/// Above the mouse, in the colours of the design, one line under the other. Without lines there is none.
pub(crate) fn tip(
    id: &'static str,
    lines: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    if lines.is_empty() {
        return cx.new(|_| EmptyView).into();
    }
    let palette = theme::palette(cx);
    Tooltip::element(move |_, _| {
        div()
            .id(id)
            .aria_label(lines.join(". "))
            .test_support()
            .children(lines.iter().cloned().map(|line| div().child(line)))
    })
    .max_w(px(420.))
    .px(px(9.))
    .py(px(5.))
    .border_0()
    .rounded(tokens::radius::CONTROL)
    .bg(palette.text)
    .text_color(palette.canvas)
    .text_size(tokens::size::META)
    .font_features(theme::no_ligatures())
    .line_height(relative(1.5))
    .build(window, cx)
}
