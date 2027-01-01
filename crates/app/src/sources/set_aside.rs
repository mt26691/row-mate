//! What stands above the start if the file of the last session was damaged: where it is now, and how to go on.

use crate::{
    parts,
    strings::{form::short, storage as text, tabs::ago_in_words, trouble::COPY_PATH},
    tabs::ago,
    theme::{self, tokens},
};
use gpui_kit::{
    App, ClipboardItem, Div, FontWeight, IntoElement, ParentElement, Role, SharedString, Styled,
    component::{ActiveTheme, h_flex, v_flex},
    div, px,
};
use tandem_core::SetAside;

pub fn card(file: &SetAside, cx: &App) -> impl IntoElement + use<> {
    let palette = theme::palette(cx);
    let fact = |name: &'static str, value: Div| {
        h_flex()
            .items_start()
            .gap(px(16.))
            .child(
                div()
                    .flex_none()
                    .w(px(70.))
                    .text_color(palette.text_3)
                    .child(name),
            )
            .child(value.flex_1().min_w_0())
    };
    let says = |id: &'static str, words: SharedString| {
        div().child(parts::said(id, Role::Label, words.clone()).child(words))
    };
    let kept_at = says("set-aside-path", short(&file.path).into())
        .font_family(cx.theme().mono_font_family.clone());
    let written = file.last_written.map(|then| ago_in_words(ago(then)));
    let facts = v_flex()
        .gap(px(5.))
        .child(fact(text::KEPT_AT, kept_at))
        .children(
            written.map(|when| fact(text::LAST_WRITTEN, says("set-aside-written", when.into()))),
        )
        .child(fact(
            text::TO_GO_ON,
            says("set-aside-then", text::ADD_AGAIN.into()),
        ));
    let (shown, copied) = (file.path.clone(), file.path.display().to_string());
    let show = parts::big_button("set-aside-show", text::SHOW_FILE)
        .on_click(move |_, _, cx| cx.reveal_path(&shown));
    let copy = parts::big_button("set-aside-copy", COPY_PATH).on_click(move |_, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
    });
    v_flex()
        .flex_none()
        .overflow_hidden()
        .rounded(tokens::radius::CARD)
        .border_1()
        .border_color(palette.line_strong)
        .bg(palette.raised)
        .text_size(tokens::size::BODY)
        .child(
            div()
                .px(px(14.))
                .py(px(10.))
                .border_b_1()
                .border_color(palette.line)
                .child(
                    parts::said("set-aside", Role::Heading, text::DAMAGED)
                        .text_size(tokens::size::TITLE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text::DAMAGED),
                ),
        )
        .child(
            v_flex()
                .px(px(14.))
                .py(px(12.))
                .gap(px(12.))
                .child(
                    parts::said("set-aside-what", Role::Status, text::DAMAGED_THEN)
                        .child(text::DAMAGED_THEN),
                )
                .child(facts),
        )
        .child(
            h_flex()
                .gap(px(8.))
                .px(px(14.))
                .py(px(10.))
                .border_t_1()
                .border_color(palette.line)
                .bg(palette.chrome)
                .child(show)
                .child(copy),
        )
}
